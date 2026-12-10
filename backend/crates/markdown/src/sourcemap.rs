//! 展示文本与 Markdown 原文之间的双向字节偏移对照，以及解析滞后时的位置漂移补偿。

use std::ops::Range;

/// 单段连续对照区间：展示文本 `[text_byte..text_byte + len)` 与原文 `[source_byte..source_byte + len)` 一一对应；
/// `len == 0` 表示生成文字（如软换行空格、脚注号等）锚定的原文位置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Anchor {
    pub text_byte: u32,
    pub source_byte: u32,
    pub len: u32,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct SourceMap {
    anchors: Vec<Anchor>,
}

impl SourceMap {
    pub fn is_empty(&self) -> bool {
        self.anchors.is_empty()
    }

    pub fn anchors(&self) -> &[Anchor] {
        &self.anchors
    }

    /// 记录一段与原文一一对应的切片，自动合并紧邻的连续片段。
    pub fn push(&mut self, text_byte: usize, source_byte: usize, len: usize) {
        let (Ok(tb), Ok(sb), Ok(l)) = (
            u32::try_from(text_byte),
            u32::try_from(source_byte),
            u32::try_from(len),
        ) else {
            return;
        };
        if l > 0 {
            if let Some(last) = self.anchors.last_mut() {
                if last.len > 0
                    && last.text_byte + last.len == tb
                    && last.source_byte + last.len == sb
                {
                    last.len += l;
                    return;
                }
            }
        }
        self.anchors.push(Anchor {
            text_byte: tb,
            source_byte: sb,
            len: l,
        });
    }

    /// 展示文本字节偏移 → 原文字节偏移。
    pub fn source_of(&self, text_byte: usize) -> Option<usize> {
        let idx = self
            .anchors
            .partition_point(|a| a.text_byte as usize <= text_byte)
            .checked_sub(1)?;
        let a = self.anchors[idx];
        let off = (text_byte - a.text_byte as usize).min(a.len as usize);
        Some(a.source_byte as usize + off)
    }

    /// 原文字节偏移 → 展示文本字节偏移（用于精确放置光标和选区）。
    pub fn text_of_source(&self, source_byte: usize) -> Option<usize> {
        if self.anchors.is_empty() {
            return None;
        }
        let mut best: Option<usize> = None;
        for a in &self.anchors {
            let sb = a.source_byte as usize;
            let se = sb + a.len as usize;
            if source_byte >= sb && source_byte <= se {
                return Some(a.text_byte as usize + (source_byte - sb));
            }
            if sb <= source_byte {
                best = Some(a.text_byte as usize + a.len as usize);
            }
        }
        best.or_else(|| self.anchors.first().map(|a| a.text_byte as usize))
    }

    /// 整体平移所有原文偏移（局部块在文档中被移位时使用）。
    pub fn shift_source(&mut self, delta: isize) {
        for a in &mut self.anchors {
            a.source_byte = (a.source_byte as isize + delta).max(0) as u32;
        }
    }
}

/// 当解析版本落后于最新 `Rope` 编辑时的字节偏移漂移量。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Drift {
    pub from_byte: usize,
    pub byte_delta: isize,
}

impl Drift {
    pub const NONE: Self = Self {
        from_byte: usize::MAX,
        byte_delta: 0,
    };

    pub fn move_start(self, byte_pos: usize) -> usize {
        if byte_pos > self.from_byte {
            (byte_pos as isize + self.byte_delta).max(self.from_byte as isize) as usize
        } else {
            byte_pos
        }
    }

    pub fn move_end(self, byte_pos: usize) -> usize {
        if byte_pos >= self.from_byte {
            (byte_pos as isize + self.byte_delta).max(self.from_byte as isize) as usize
        } else {
            byte_pos
        }
    }

    pub fn move_range(self, range: &Range<usize>) -> Range<usize> {
        self.move_start(range.start)..self.move_end(range.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sourcemap_merges_contiguous_and_maps_bidirectionally() {
        let mut map = SourceMap::default();
        map.push(0, 2, 3);
        map.push(3, 5, 2);
        assert_eq!(map.anchors().len(), 1);
        assert_eq!(map.source_of(0), Some(2));
        assert_eq!(map.source_of(4), Some(6));
        assert_eq!(map.text_of_source(6), Some(4));
    }

    #[test]
    fn drift_adjusts_offsets_after_edit_point() {
        let d = Drift {
            from_byte: 10,
            byte_delta: 4,
        };
        assert_eq!(d.move_range(&(2..8)), 2..8);
        assert_eq!(d.move_range(&(12..20)), 16..24);
    }
}
