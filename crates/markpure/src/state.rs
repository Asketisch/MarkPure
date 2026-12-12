//! 主窗口应用状态定义：配置、多标签页、工作区索引、GPUI 控件实体、面板尺寸与排版主题解析。

pub use crate::state_types::{
    DividerKind, EditorPopup, InspectorTab, ModalKind, SettingsTab, now_ms,
};
use crate::i18n_helpers::{default_ui_font, tr_fmt, tr_map, typeset_labels};
use crate::welcome::welcome_document;
use crate::theme_bridge::{apply_to_gpui, resolved_theme_hash};
use crate::wysiwyg_canvas::{HitTarget, ImageOverlay};
use crate::wysiwyg_gutter::{GUTTER_WIDTH, GutterNumber};
use crate::wysiwyg_measurer::GpuiMeasurer;
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, FocusHandle, Pixels, Point, Window,
    component::input::{EditorState, InputEvent, InputState},
};
use mp_editor::{EditorManager, TabSession, ViewMode, WorkspaceHub};
use mp_typeset::{LaidDocument, LayoutCache, LayoutRect, TypesetOptions, layout_document};
use mt_core::Document;
use mt_core::config::AppConfig;
use mt_core::dirs::app_config_dir;
use mt_core::i18n::{get_translations, resolve_locale};
use mt_core::keymap::{KeyBinding, load_keybindings};
use mt_core::tab::load_tabs;
use mt_core::theme::{ResolvedTheme, Theme, ThemeId, builtin_theme, load_custom_themes};
use search::ReplacePreview;
use spellcheck::SpellError;
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;

pub struct MarkPureWindow {
    pub window_id: String,
    pub config: AppConfig,
    pub active_locale: String,
    pub keybindings: Vec<KeyBinding>,
    pub custom_themes: Vec<Theme>,
    pub active_custom_theme_name: Option<String>,
    pub translations: HashMap<String, String>,
    pub manager: EditorManager,
    pub hub: WorkspaceHub,
    pub layout_cache: LayoutCache,
    pub laid_doc: LaidDocument,
    pub last_paint_hits: Vec<HitTarget>,
    pub last_images: Vec<ImageOverlay>,
    pub last_canvas_bounds: Option<Bounds<Pixels>>,
    pub last_caret_screen: Option<LayoutRect>,
    /// 上一帧画出的行号栏（所见即所得画布）。
    pub last_gutter: Vec<GutterNumber>,
    pub hovered_block: Option<usize>,
    pub active_image_hit: Option<Range<usize>>,
    pub active_table_hit: Option<(Range<usize>, usize, usize)>,
    pub show_sidebar: bool,
    pub show_tab_bar: bool,
    pub show_toolbar: bool,
    pub show_status_bar: bool,
    pub show_hidden_files: bool,
    pub sidebar_width: f32,
    pub inspector_width: f32,
    pub dragging_divider: Option<DividerKind>,
    pub inspector_tab: Option<InspectorTab>,
    pub outline_max_depth: u8,
    pub find_open: bool,
    pub find_matches: Vec<(usize, usize)>,
    pub find_index: usize,
    pub focus_mode: bool,
    pub zen_mode: bool,
    pub typewriter_mode: bool,
    pub active_modal: Option<ModalKind>,
    pub modal_selected_idx: usize,
    pub popup_selected_idx: usize,
    pub diagram_zoom_scale: f32,
    pub settings_tab: SettingsTab,
    pub settings_saved_at_ms: Option<u64>,
    pub popup_menu: Option<EditorPopup>,
    pub spell_errors: Vec<SpellError>,
    pub status_message: Option<String>,
    pub last_saved_ms: Option<u64>,
    pub suppress_source_sync: bool,
    pub source_editor: Entity<EditorState>,
    pub find_input: Entity<InputState>,
    pub replace_input: Entity<InputState>,
    pub modal_query_input: Entity<InputState>,
    pub ws_search_input: Entity<InputState>,
    pub ws_replace_input: Entity<InputState>,
    pub file_filter_input: Entity<InputState>,
    pub outline_filter_input: Entity<InputState>,
    pub theme_hex_inputs: [Entity<InputState>; 3],
    pub ws_search_results: Option<search::SearchResult>,
    pub ws_replace_previews: Vec<ReplacePreview>,
    pub ws_search_all_roots: bool,
    pub ws_regex: bool,
    pub ws_case: bool,
    pub ws_whole: bool,
    pub column_drag_start: Option<Point<Pixels>>,
    pub drag_select_anchor: Option<usize>,
    pub focus_handle: FocusHandle,
    pub cached_resolved_theme: ResolvedTheme,
    pub cached_theme_hash: u64,
}

impl MarkPureWindow {
    pub fn new(initial_tab: Option<TabSession>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut config = AppConfig::load(&AppConfig::config_path());
        config.migrate_workspace_roots();
        let keybindings = load_keybindings();
        let custom_themes = load_custom_themes();
        let locale = resolve_locale(config.language.as_deref()).to_string();
        let translations = get_translations(&locale);
        let soft = config.editor.soft_breaks;

        let mut manager = EditorManager::default();
        if let Some(tab) = initial_tab {
            let id = tab.id.clone();
            manager.tabs.push(tab);
            manager.active_tab_id = Some(id);
        } else {
            if let Some(dir) = app_config_dir()
                && let Ok(wins) = load_tabs(&dir)
                && let Some(w0) = wins.into_iter().next()
            {
                for t in w0.tabs {
                    if let Some(p) = t.path {
                        let path = PathBuf::from(&p);
                        if path.exists() {
                            let _ = manager.open_file(&path, t.workspace_root_id, soft, now_ms());
                        }
                    }
                }
            }
            if manager.tabs.is_empty() {
                let mut tab = TabSession::from_document(
                    manager.next_id(),
                    Document::from_content(
                        welcome_document(&locale),
                        None,
                        mt_core::document::Encoding::Utf8,
                    ),
                    soft,
                    now_ms(),
                );
                tab.selection = mt_core::selection::Selection::single(0);
                let id = tab.id.clone();
                manager.tabs.push(tab);
                manager.active_tab_id = Some(id);
            }
        }

        let mut hub = WorkspaceHub::default();
        hub.sync_roots(config.workspace_roots(), 6, false);

        // 源码模式的行号栏由编辑器组件提供，同样受 `editor.line_numbers` 控制。
        let source_editor =
            cx.new(|cx| EditorState::new(window, cx).language("markdown").line_number(config.editor.line_numbers));
        let find_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr_map(&translations, "search.find_placeholder", "Find").to_string())
        });
        let replace_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr_map(&translations, "search.replace_placeholder", "Replace").to_string())
        });
        let modal_query_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr_map(&translations, "palette.placeholder", "Type a command...").to_string())
        });
        let ws_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr_map(&translations, "search.workspace_title", "Search in workspace...").to_string())
        });
        let ws_replace_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr_map(&translations, "search.replace_placeholder", "Replace...").to_string())
        });
        let file_filter_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr_map(&translations, "workspace.filter_placeholder", "Filter files...").to_string())
        });
        let outline_filter_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr_map(&translations, "outline.search_placeholder", "Filter headings...").to_string())
        });

        let base_t = builtin_theme(config.theme);
        let root_path = config.get_active_workspace_root().map(|r| r.path.as_str());
        let ws_colors = hub.resolve_workspace_theme(root_path, &base_t.colors);
        let resolved = ws_colors.resolve(config.theme.is_dark());
        let theme_hash = resolved_theme_hash(&resolved);
        apply_to_gpui(&resolved, cx);

        let hex_bg = cx.new(|cx| InputState::new(window, cx).placeholder(base_t.colors.bg.clone()));
        let hex_fg = cx.new(|cx| InputState::new(window, cx).placeholder(base_t.colors.text.clone()));
        let hex_ac = cx.new(|cx| InputState::new(window, cx).placeholder(base_t.colors.accent.clone()));

        cx.subscribe_in(&source_editor, window, |this, ed, ev: &InputEvent, _w, cx| {
            if matches!(ev, InputEvent::Change) && !this.suppress_source_sync {
                let text = ed.read(cx).value().to_string();
                if let Some(tab) = this.manager.active_tab_mut()
                    && tab.document.text_normalized() != text
                {
                    tab.document.set_content(&text);
                    tab.commit_snapshot(now_ms());
                    this.spell_errors.clear();
                    cx.notify();
                }
            }
        })
        .detach();

        cx.subscribe_in(&find_input, window, |this, _, ev: &InputEvent, _w, cx| {
            if matches!(ev, InputEvent::Change) {
                this.refresh_find_matches(cx);
            }
        })
        .detach();

        cx.subscribe_in(&modal_query_input, window, |this, _, ev: &InputEvent, _w, cx| {
            if matches!(ev, InputEvent::Change) {
                this.modal_selected_idx = 0;
                cx.notify();
            }
        })
        .detach();

        cx.subscribe_in(&file_filter_input, window, |_this, _, ev: &InputEvent, _w, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();

        cx.subscribe_in(&outline_filter_input, window, |_this, _, ev: &InputEvent, _w, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();

        let mut win = Self {
            window_id: format!("win-{}", now_ms()),
            config,
            active_locale: locale,
            keybindings,
            custom_themes,
            active_custom_theme_name: None,
            translations,
            manager,
            hub,
            layout_cache: LayoutCache::default(),
            laid_doc: LaidDocument::default(),
            last_paint_hits: Vec::new(),
            last_images: Vec::new(),
            last_canvas_bounds: None,
            last_caret_screen: None,
            hovered_block: None,
            active_image_hit: None,
            active_table_hit: None,
            show_sidebar: true,
            show_tab_bar: true,
            show_toolbar: true,
            show_status_bar: true,
            show_hidden_files: false,
            sidebar_width: 252.0,
            inspector_width: 276.0,
            dragging_divider: None,
            inspector_tab: Some(InspectorTab::Outline),
            outline_max_depth: 6,
            find_open: false,
            find_matches: Vec::new(),
            find_index: 0,
            focus_mode: false,
            zen_mode: false,
            typewriter_mode: false,
            active_modal: None,
            modal_selected_idx: 0,
            popup_selected_idx: 0,
            diagram_zoom_scale: 1.0,
            settings_tab: SettingsTab::General,
            settings_saved_at_ms: None,
            popup_menu: None,
            spell_errors: Vec::new(),
            status_message: None,
            last_saved_ms: None,
            suppress_source_sync: false,
            source_editor,
            find_input,
            replace_input,
            modal_query_input,
            ws_search_input,
            ws_replace_input,
            file_filter_input,
            outline_filter_input,
            theme_hex_inputs: [hex_bg, hex_fg, hex_ac],
            ws_search_results: None,
            ws_replace_previews: Vec::new(),
            ws_search_all_roots: true,
            ws_regex: false,
            ws_case: false,
            ws_whole: false,
            last_gutter: Vec::new(),
            column_drag_start: None,
            drag_select_anchor: None,
            focus_handle: cx.focus_handle(),
            cached_resolved_theme: resolved,
            cached_theme_hash: theme_hash,
        };

        if let Some(tab) = win.manager.active_tab() {
            let txt = tab.document.text_normalized();
            win.suppress_source_sync = true;
            win.source_editor.update(cx, |s, cx| s.set_value(txt, window, cx));
            win.suppress_source_sync = false;
        }
        win.refresh_spellcheck();
        win
    }

    pub fn tr<'a>(&'a self, key: &'a str, fallback: &'a str) -> &'a str {
        tr_map(&self.translations, key, fallback)
    }

    pub fn tr_fmt(&self, key: &str, fallback: &str, vars: &[(&str, &str)]) -> String {
        tr_fmt(&self.translations, key, fallback, vars)
    }

    pub fn refresh_input_placeholders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let p_find = self.tr("search.find_placeholder", "Find").to_string();
        let p_repl = self.tr("search.replace_placeholder", "Replace").to_string();
        let p_pal = self.tr("palette.placeholder", "Type a command...").to_string();
        let p_ws = self.tr("search.workspace_title", "Search in workspace...").to_string();
        let p_file = self.tr("workspace.filter_placeholder", "Filter files...").to_string();
        let p_out = self.tr("outline.search_placeholder", "Filter headings...").to_string();
        self.find_input.update(cx, |s, cx| s.set_placeholder(p_find, window, cx));
        self.replace_input.update(cx, |s, cx| s.set_placeholder(p_repl.clone(), window, cx));
        self.modal_query_input.update(cx, |s, cx| s.set_placeholder(p_pal, window, cx));
        self.ws_search_input.update(cx, |s, cx| s.set_placeholder(p_ws, window, cx));
        self.ws_replace_input.update(cx, |s, cx| s.set_placeholder(p_repl, window, cx));
        self.file_filter_input.update(cx, |s, cx| s.set_placeholder(p_file, window, cx));
        self.outline_filter_input.update(cx, |s, cx| s.set_placeholder(p_out, window, cx));
    }

    pub fn save_config_default(&self) {
        let _ = self.config.save(&AppConfig::config_path());
    }

    pub fn mark_settings_saved(&mut self) {
        self.save_config_default();
        self.settings_saved_at_ms = Some(now_ms());
    }

    pub fn apply_theme_id(&mut self, tid: ThemeId, cx: &mut Context<Self>) {
        self.config.theme = tid;
        self.active_custom_theme_name = None;
        self.mark_settings_saved();
        self.rebuild_theme(cx);
    }

    pub fn apply_custom_theme(&mut self, theme: &Theme, cx: &mut Context<Self>) {
        self.active_custom_theme_name = Some(theme.name.clone());
        // 自定义主题与内置主题走同一条装配路径：工作区 `.markpure` CSS
        // 覆写同样生效（此前自定义路径会跳过这一步）。
        let root_path = self.config.get_active_workspace_root().map(|r| r.path.as_str());
        let colors = self.hub.resolve_workspace_theme(root_path, &theme.colors);
        self.cached_resolved_theme = colors.resolve(theme.is_dark);
        self.cached_theme_hash = resolved_theme_hash(&self.cached_resolved_theme);
        self.layout_cache.clear();
        apply_to_gpui(&self.cached_resolved_theme, cx);
        cx.notify();
    }

    pub fn rebuild_theme(&mut self, cx: &mut Context<Self>) {
        let base_t = builtin_theme(self.config.theme);
        let root_path = self.config.get_active_workspace_root().map(|r| r.path.as_str());
        let ws_colors = self.hub.resolve_workspace_theme(root_path, &base_t.colors);
        self.cached_resolved_theme = ws_colors.resolve(self.config.theme.is_dark());
        self.cached_theme_hash = resolved_theme_hash(&self.cached_resolved_theme);
        self.layout_cache.clear();
        apply_to_gpui(&self.cached_resolved_theme, cx);
        cx.notify();
    }

    pub fn sync_source_editor_from_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.manager.active_tab() else { return; };
        let txt = tab.document.text_normalized();
        self.suppress_source_sync = true;
        self.source_editor.update(cx, |s, cx| s.set_value(txt, window, cx));
        self.suppress_source_sync = false;
    }

    pub fn refresh_find_matches(&mut self, cx: &mut Context<Self>) {
        let q = self.find_input.read(cx).value().to_string();
        if let Some(tab) = self.manager.active_tab() {
            self.find_matches = tab.document.search(&q, false, false, false);
            self.find_index = 0;
        } else {
            self.find_matches.clear();
        }
        cx.notify();
    }

    pub fn refresh_spellcheck(&mut self) {
        if !self.config.editor.spellcheck_enabled {
            self.spell_errors.clear();
            return;
        }
        let lang = self
            .config
            .editor
            .spellcheck_language
            .as_deref()
            .unwrap_or(&self.active_locale);
        if let Some(tab) = self.manager.active_tab() {
            self.spell_errors = tab.check_spelling(lang).errors;
        }
    }

    /// 编辑视图（所见即所得 / 分屏右半）的行号栏宽度；预览与关闭行号时为 0。
    pub fn gutter_width(&self) -> f32 {
        if self.config.editor.line_numbers && self.view_mode() != ViewMode::Preview {
            GUTTER_WIDTH
        } else {
            0.0
        }
    }

    pub fn relayout_active_tab(&mut self, viewport_w: f32, window: &Window) {
        let gutter_width = self.gutter_width();
        // 编辑视图里段内软换行各占一行，回车才看得到换行、行号才逐行对应；
        // 预览保持 CommonMark 的折叠。
        let line_soft_breaks = self.view_mode() != ViewMode::Preview;
        let Some(tab) = self.manager.active_tab_mut() else {
            self.laid_doc = LaidDocument::default();
            return;
        };
        let ov = tab.live_override_for_caret();
        tab.ensure_parsed();
        let ui_fam = default_ui_font().to_string();
        let mono_fam = self.config.editor.font_family.clone();
        let mut measurer = GpuiMeasurer {
            window,
            ui_family: ui_fam,
            mono_family: mono_fam,
        };
        let labels = typeset_labels(&self.translations);
        let opts = TypesetOptions {
            viewport_width: viewport_w.max(360.0),
            base_size: (self.config.editor.font_size as f32).clamp(11.0, 32.0),
            text_width: self.config.editor.text_width,
            theme: &self.cached_resolved_theme,
            theme_hash: self.cached_theme_hash,
            live_override: ov,
            folded_headings: &tab.folded_headings,
            labels,
            gutter_width,
            line_soft_breaks,
        };
        self.laid_doc = layout_document(&tab.parsed, &opts, &mut self.layout_cache, &mut measurer);
        if self.typewriter_mode {
            let head_c = tab.selection.primary_position().unwrap_or(0);
            let head_b = tab.document.char_to_byte(head_c);
            if let Some((_, y, _)) = self.laid_doc.byte_to_point(head_b) {
                tab.scroll_y = (y - 260.0).max(0.0);
            }
        }
    }

    pub fn poll_background_events(&mut self, cx: &mut Context<Self>) {
        let events = self.hub.poll_file_events();
        if events.is_empty() {
            return;
        }
        // 根与打开文档按原始拼写登记；规范化路径由 fs 的判定 seam 处理。
        let mut registrations: Vec<fs::RootRegistration> = self
            .config
            .workspace_roots()
            .iter()
            .map(|r| fs::RootRegistration::from_parts(r.id.clone(), r.path.clone(), r.path.clone()))
            .collect();
        for tab in &self.manager.tabs {
            if let (Some(path), Some(root_id)) = (tab.document.path(), tab.workspace_root_id.clone()) {
                registrations.push(fs::RootRegistration::new(root_id, path));
            }
        }
        for ev in events {
            let Some(kind) = fs::ChangeKind::from_kind_label(&ev.kind) else { continue; };
            let Some(decision) = fs::decide_change(&registrations, &ev.path, kind) else { continue; };
            crate::workspace_transitions::apply(
                self,
                crate::workspace_transitions::WorkspaceIntent::ExternalChange {
                    workspace_id: decision.workspace_id,
                    path: decision.path,
                },
                None,
                cx,
            );
        }
    }

    pub fn save_session_tabs(&self) {
        if let Some(dir) = app_config_dir() {
            let _ = self.manager.persist_window_tabs(&dir, &self.window_id);
        }
    }

    pub fn view_mode(&self) -> ViewMode {
        self.manager.active_tab().map(|t| t.view_mode).unwrap_or(ViewMode::Wysiwyg)
    }
}
