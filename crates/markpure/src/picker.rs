//! 选择器（命令面板 / 快速切换器 / 内联补全）共用的导航状态机：
//! 查询、候选、选中项、移动与激活集中在这里。渲染与按键处理只是
//! 薄适配——之前 `min(24)` 截断、下标夹取、查询重置在渲染函数与
//! 按键处理器里各写一份，⌘P 的历史回归正出自这些重复。

/// 列表式选择器的一次可观察状态。`len == 0` 时 `selected` 恒为 0。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickerNav {
    pub len: usize,
    pub selected: usize,
}

impl PickerNav {
    /// 统一的截断宽度：命令面板与快速切换器同为 24 行。
    pub const MAX_VISIBLE: usize = 24;

    pub fn new(len: usize, selected: usize) -> Self {
        let len = len.min(Self::MAX_VISIBLE);
        Self { len, selected: selected.min(len.saturating_sub(1)) }
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// 下移（到底回绕）。空列表时返回自身。
    pub fn next(&self) -> Self {
        if self.len == 0 { return *self; }
        Self { len: self.len, selected: (self.selected + 1) % self.len }
    }

    /// 上移（到顶回绕）。空列表时返回自身。
    pub fn prev(&self) -> Self {
        if self.len == 0 { return *self; }
        Self { len: self.len, selected: (self.selected + self.len - 1) % self.len }
    }

    /// 激活当前项；空列表返回 `None`。
    pub fn activate(&self) -> Option<usize> {
        if self.len == 0 { None } else { Some(self.selected) }
    }

    /// 查询变化后的下标重置：候选仍在且选中项越界时夹回，否则归零。
    pub fn reset_for_query(&self) -> Self {
        Self::new(self.len, 0)
    }
}

/// 按键 → 选择器意图。命令面板、快速切换器与内联补全共用。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerKey {
    Down,
    Up,
    Activate,
    Backspace,
    Other,
}

impl PickerKey {
    pub fn from_key(key: &str) -> Self {
        match key {
            "down" => Self::Down,
            "up" => Self::Up,
            "enter" | "return" => Self::Activate,
            "backspace" => Self::Backspace,
            _ => Self::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_len_is_clamped_to_24() {
        let p = PickerNav::new(60, 0);
        assert_eq!(p.len, PickerNav::MAX_VISIBLE);
        let p = PickerNav::new(3, 0);
        assert_eq!(p.len, 3);
    }

    #[test]
    fn empty_list_never_moves_or_activates() {
        let p = PickerNav::new(0, 5);
        assert!(p.is_empty());
        assert_eq!(p.next(), p);
        assert_eq!(p.prev(), p);
        assert_eq!(p.activate(), None);
    }

    #[test]
    fn selection_wraps_in_both_directions() {
        let p = PickerNav::new(3, 2);
        assert_eq!(p.next().selected, 0);
        let p = PickerNav::new(3, 0);
        assert_eq!(p.prev().selected, 2);
    }

    #[test]
    fn out_of_range_selection_is_clamped_not_panicking() {
        assert_eq!(PickerNav::new(2, 9).selected, 1);
        assert_eq!(PickerNav::new(2, 9).activate(), Some(1));
    }

    #[test]
    fn query_reset_zeroes_but_keeps_len() {
        let p = PickerNav::new(7, 6);
        assert_eq!(p.reset_for_query(), PickerNav { len: 7, selected: 0 });
    }

    #[test]
    fn key_mapping_covers_the_shared_keys() {
        assert_eq!(PickerKey::from_key("down"), PickerKey::Down);
        assert_eq!(PickerKey::from_key("up"), PickerKey::Up);
        assert_eq!(PickerKey::from_key("enter"), PickerKey::Activate);
        assert_eq!(PickerKey::from_key("return"), PickerKey::Activate);
        assert_eq!(PickerKey::from_key("backspace"), PickerKey::Backspace);
        assert_eq!(PickerKey::from_key("a"), PickerKey::Other);
    }

    #[test]
    fn the_command_palette_bug_class_stays_fixed() {
        // 历史回归：列表长度变化后 selected 越界导致无限循环。
        let stale_selected = 23;
        let p = PickerNav::new(2, stale_selected);
        assert_eq!(p.selected, 1);
        assert_eq!(p.next().selected, 0);
        assert_eq!(p.next().next().selected, 1);
        assert_eq!(p.prev().selected, 0);
        assert_eq!(p.activate(), Some(1));
    }
}
