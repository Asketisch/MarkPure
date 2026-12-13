//! 跨帧排版缓存（按块哈希记忆未改动块）与超长文档的离屏显示项释放。

use crate::items::{LaidBlock, LaidDocument};
use std::collections::HashMap;
use std::ops::Range;

/// 超过该块数后，视口外较远块的 `DisplayItem` 将被按需释放以控制内存。
pub const SHED_BLOCKS: usize = 512;

/// 参与缓存键的排版开关：任一变化都必须重排，否则切换视图会命中旧图元。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockFlags {
    pub folded: bool,
    pub line_soft_breaks: bool,
}

impl BlockFlags {
    fn pack(self) -> u8 {
        (self.folded as u8) | ((self.line_soft_breaks as u8) << 1)
    }
}

/// 缓存条目软上限：超过后淘汰最久未使用的条目，直到降回 `KEEP_ENTRIES`。
///
/// 旧实现是「超过 4096 条就整体清空」——块数超过该阈值的文档每一帧都会把缓存
/// 清空再全文重排，帧耗时在 4096 块处出现断崖（7800 块约是 3120 块的 70 倍）。
/// 淘汰必须摊还：块数超过上限的文档（如 1.1 万块）首帧写入全部条目，若每次
/// 插入都做一次「O(n log n) 排序 + 清出一半」，下一帧被清出的块再次未命中、
/// 再次重排、再次触发淘汰——每帧反复重排半个文档（实测 1.1 万块时空闲帧 258ms）。
/// 只在条目数翻倍越过上限时整批淘汰一次，摊还后每条插入仍是 O(1)。
const MAX_ENTRIES: usize = 8192;
const KEEP_ENTRIES: usize = 4096;

/// 跨帧排版缓存：按 `(block_hash, 排版开关, 量化宽度, theme_hash)` 记忆未改动块。
#[derive(Debug, Default)]
pub struct LayoutCache {
    /// 值是 `(最近使用序号, 块)`；序号在每次命中 / 写入时推进，淘汰时留大弃小。
    entries: HashMap<(u64, u8, u32, u64), (u64, LaidBlock)>,
    tick: u64,
}

impl LayoutCache {
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn get(&mut self, key: (u64, u8, u32, u64)) -> Option<LaidBlock> {
        self.tick += 1;
        let slot = self.entries.get_mut(&key)?;
        slot.0 = self.tick;
        Some(slot.1.clone())
    }

    /// 缓存里这一块的高度（不拷贝）。命中同样计入最近使用。
    pub(crate) fn height_of(&mut self, key: (u64, u8, u32, u64)) -> Option<f32> {
        self.tick += 1;
        let slot = self.entries.get_mut(&key)?;
        slot.0 = self.tick;
        Some(slot.1.height)
    }

    /// 视口远端块的离屏副本：不拷贝图元 / 热区 / 锚点。
    pub(crate) fn get_shed(&mut self, key: (u64, u8, u32, u64)) -> Option<LaidBlock> {
        self.tick += 1;
        let slot = self.entries.get_mut(&key)?;
        slot.0 = self.tick;
        Some(slot.1.shed_clone())
    }

    pub(crate) fn insert(&mut self, key: (u64, u8, u32, u64), block: LaidBlock) {
        self.tick += 1;
        self.entries.insert(key, (self.tick, block));
        if self.entries.len() > MAX_ENTRIES * 2 {
            self.evict_coldest();
        }
    }

    /// 丢掉最久未使用的条目，只留最近用过的 `KEEP_ENTRIES` 条。
    fn evict_coldest(&mut self) {
        let mut ticks: Vec<u64> = self.entries.values().map(|(t, _)| *t).collect();
        ticks.sort_unstable();
        let cutoff = ticks[ticks.len() - KEEP_ENTRIES];
        self.entries.retain(|_, (t, _)| *t > cutoff);
    }
}

pub(crate) fn cache_key(block_hash: u64, flags: BlockFlags, width_key: u32, theme_hash: u64) -> (u64, u8, u32, u64) {
    (block_hash, flags.pack(), width_key, theme_hash)
}

/// 当文档超过 `SHED_BLOCKS` 阈值时，释放视口远端块的渲染图元以节省内存。
pub fn shed_offscreen(doc: &mut LaidDocument, visible: Range<usize>) {
    if doc.blocks.len() <= SHED_BLOCKS {
        return;
    }
    let keep_start = visible.start.saturating_sub(64);
    let keep_end = (visible.end + 64).min(doc.blocks.len());
    for (idx, b) in doc.blocks.iter_mut().enumerate() {
        if idx < keep_start || idx >= keep_end {
            b.shed_items();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(i: u64) -> (u64, u8, u32, u64) {
        cache_key(i, BlockFlags { folded: false, line_soft_breaks: false }, 780, 9)
    }

    fn block_with_height(h: f32) -> LaidBlock {
        LaidBlock { height: h, ..Default::default() }
    }

    /// 切换「软换行逐行显示」后同一块不得命中旧缓存：旧行为把折叠标志异或进
    /// 块哈希，再加一个开关时两种排版的图元会串用。
    #[test]
    fn flags_are_part_of_the_cache_key() {
        let base = cache_key(42, BlockFlags { folded: false, line_soft_breaks: false }, 780, 9);
        let lines = cache_key(42, BlockFlags { folded: false, line_soft_breaks: true }, 780, 9);
        let folded = cache_key(42, BlockFlags { folded: true, line_soft_breaks: false }, 780, 9);
        assert_ne!(base, lines);
        assert_ne!(base, folded);
        assert_ne!(lines, folded);
        // 块哈希相邻的块也不会因标志位异或而撞键。
        assert_ne!(cache_key(42, BlockFlags { folded: true, line_soft_breaks: false }, 780, 9), cache_key(43, BlockFlags { folded: false, line_soft_breaks: false }, 780, 9));
    }

    /// 超过上限后淘汰的是**最久未使用**的条目，而不是整体清空：视口附近的块
    /// 每帧都被访问，必须留在缓存里。回归：旧实现一到 4096 条就清空，大文档
    /// 每帧全文重排。淘汰是摊还的（翻倍越过上限才触发），块数略超上限的文档
    /// 不会掉进「排了又删、删了又排」的循环。
    #[test]
    fn oversized_cache_evicts_coldest_entries_only() {
        let mut cache = LayoutCache::default();
        for i in 0..(MAX_ENTRIES as u64 * 3) {
            cache.insert(key(i), block_with_height(i as f32));
        }
        // 翻倍越过上限才整批淘汰一次：条目数受控，最新的条目（视口附近的块每帧都在
        // 访问）留在缓存里，最老的被丢掉。
        assert!(cache.len() <= MAX_ENTRIES * 2, "淘汰后应降回上限内: {}", cache.len());
        let newest = MAX_ENTRIES as u64 * 3 - 1;
        assert_eq!(cache.get(key(newest)).map(|b| b.height), Some(newest as f32), "最新的条目不被淘汰");
        assert_eq!(cache.get(key(0)).map(|b| b.height), None, "最久未使用的条目被淘汰");
        // 淘汰后缓存继续可用：写入上百条也不会再次雪崩（条目数不再翻倍增长）。
        for i in 0..100 {
            cache.insert(key(100_000 + i), block_with_height(1.0));
        }
        assert!(cache.len() <= MAX_ENTRIES * 2);
    }
}
