//! UI 快照：用户能观察到的界面状态。只用与平台无关的字段（文本、序号、开关），
//! 不含像素坐标、字体或时间戳——这些在 macOS / Linux / Windows 上本来就不同。

use gpui_kit::{ElementId, Window, test::TestQueryExt as _};
use markpure::state::MarkPureWindow;
use serde_json::{Value, json};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UiSnapshot {
    /// 标签页标题；未保存的带 `*` 后缀。
    pub tabs: Vec<String>,
    pub active: Option<String>,
    pub view_mode: String,
    /// Vim 关闭时为 None，否则是当前模式名。
    pub vim: Option<String>,
    pub modal: Option<String>,
    pub popup: Option<String>,
    pub status: Option<String>,
    pub sidebar: bool,
    pub inspector: Option<String>,
    pub tab_bar: bool,
    pub toolbar: bool,
    pub find_open: bool,
    pub find_matches: usize,
    /// 查找栏当前匹配的序号（1 起）；没有匹配时为 0。
    pub find_index: usize,
    pub read_only: bool,
    pub external_conflict: bool,
    /// Zen 模式：顶栏、标签栏、工具栏、侧栏、状态栏全部收起。
    pub zen: bool,
    /// 打字机滚动：光标行保持在视口固定高度。
    pub typewriter: bool,
    /// 专注模式：淡化光标所在块以外的内容。
    pub focus: bool,
    /// 活动文档的字符数。
    pub chars: usize,
    pub dirty: bool,
    /// 光标位置 (行, 列)，1-based。
    pub caret: Option<(usize, usize)>,
    pub selections: usize,
    /// 主选区选中的文字（截到 60 字符）；没有选区时为空串。
    pub selected: String,
    /// 本帧已注册（`.test_support()`）且可见的元素 id。
    pub observed: Vec<String>,
}

impl UiSnapshot {
    pub fn capture(win: &MarkPureWindow, window: &Window) -> Self {
        let tab = win.manager.active_tab();
        let caret = tab.and_then(|t| {
            t.selection.primary_position().map(|pos| {
                let line = t.document.char_to_line(pos);
                (line + 1, pos - t.document.line_to_char(line) + 1)
            })
        });
        let selected = tab
            .and_then(|t| t.selection.primary().filter(|r| !r.is_empty()).map(|r| (t, r)))
            .map(|(t, r)| t.document.rope().slice(r.from()..r.to()).to_string().chars().take(60).collect())
            .unwrap_or_default();
        let observed = window
            .elements()
            .iter()
            .filter(|el| el.visible())
            .filter_map(|el| el.path().last().map(id_name))
            .collect();
        Self {
            tabs: win
                .manager
                .tabs
                .iter()
                .map(|t| {
                    let star = if t.document.is_dirty() { "*" } else { "" };
                    format!("{}{star}", t.document.file_name())
                })
                .collect(),
            active: win.manager.active_tab_id.clone(),
            view_mode: tab.map(|t| format!("{:?}", t.view_mode)).unwrap_or_default(),
            vim: if win.config.vim_mode { tab.map(|t| format!("{:?}", t.vim.mode)) } else { None },
            modal: win.active_modal.as_ref().map(|m| format!("{m:?}")),
            popup: win.popup_menu.as_ref().map(|p| match p {
                markpure::state::EditorPopup::QuickInsert { query, .. } => format!("QuickInsert({query})"),
                markpure::state::EditorPopup::WikiLink { query, .. } => format!("WikiLink({query})"),
                other => format!("{other:?}"),
            }),
            status: win.status_message.clone(),
            sidebar: win.show_sidebar,
            inspector: win.inspector_tab.as_ref().map(|t| format!("{t:?}")),
            tab_bar: win.show_tab_bar,
            toolbar: win.show_toolbar,
            find_open: win.find_open,
            find_matches: win.find_matches.len(),
            find_index: if win.find_matches.is_empty() { 0 } else { win.find_index % win.find_matches.len() + 1 },
            read_only: tab.is_some_and(|t| t.read_only),
            external_conflict: tab.is_some_and(|t| t.external_conflict),
            zen: win.zen_mode,
            typewriter: win.typewriter_mode,
            focus: win.focus_mode,
            chars: tab.map(|t| t.document.len_chars()).unwrap_or(0),
            dirty: tab.is_some_and(|t| t.document.is_dirty()),
            caret,
            selections: tab.map(|t| t.selection.ranges.len()).unwrap_or(0),
            selected,
            observed,
        }
    }

    /// 轨迹表里的一格：只放最常用于定位问题的几个字段。
    pub fn brief(&self) -> String {
        let caret = self.caret.map(|(l, c)| format!("{l}:{c}")).unwrap_or_else(|| "-".into());
        format!(
            "tabs={:?} {}{} 字符={} 光标={}{}{}",
            self.tabs,
            self.view_mode,
            self.vim.as_deref().map(|v| format!(" vim={v}")).unwrap_or_default(),
            self.chars,
            caret,
            self.status.as_deref().map(|s| format!(" 状态={s:?}")).unwrap_or_default(),
            if self.selected.is_empty() { String::new() } else { format!(" 选区={:?}", self.selected) },
        )
    }

    pub fn to_json(&self) -> Value {
        json!({
            "tabs": self.tabs,
            "active": self.active,
            "view_mode": self.view_mode,
            "vim": self.vim,
            "modal": self.modal,
            "popup": self.popup,
            "status": self.status,
            "sidebar": self.sidebar,
            "inspector": self.inspector,
            "tab_bar": self.tab_bar,
            "toolbar": self.toolbar,
            "find_open": self.find_open,
            "find_matches": self.find_matches,
            "find_index": self.find_index,
            "read_only": self.read_only,
            "external_conflict": self.external_conflict,
            "zen": self.zen,
            "typewriter": self.typewriter,
            "focus": self.focus,
            "chars": self.chars,
            "dirty": self.dirty,
            "caret": self.caret,
            "selections": self.selections,
            "selected": self.selected,
            "observed": self.observed,
        })
    }
}

pub fn id_name(id: &ElementId) -> String {
    // ElementId 的 Debug 形如 `Name("sidebar-tree-scroll")` / `NamedInteger("input", 4294967310)`；
    // 取括号内的引号字符串，与场景写的 `.id("...")` 名字对得上。
    let text = format!("{id:?}");
    let start = match text.find('(') {
        Some(i) => i + 1,
        None => return text,
    };
    text[start..]
        .trim_start_matches('"')
        .split('"')
        .next()
        .unwrap_or(&text)
        .to_string()
}
