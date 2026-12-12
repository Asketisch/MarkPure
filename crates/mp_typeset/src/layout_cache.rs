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

/// 跨帧排版缓存：按 `(block_hash, 排版开关, 量化宽度, theme_hash)` 记忆未改动块。
#[derive(Debug, Default)]
pub struct LayoutCache {
    entries: HashMap<(u64, u8, u32, u64), LaidBlock>,
}

/// 缓存条目上限：超过后整体清空（块哈希随内容变化，旧条目不会再被命中）。
const MAX_ENTRIES: usize = 4096;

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

    pub(crate) fn is_crowded(&self) -> bool {
        self.entries.len() > MAX_ENTRIES
    }

    pub(crate) fn get(&self, key: (u64, u8, u32, u64)) -> Option<LaidBlock> {
        self.entries.get(&key).cloned()
    }

    pub(crate) fn insert(&mut self, key: (u64, u8, u32, u64), block: LaidBlock) {
        self.entries.insert(key, block);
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
}
