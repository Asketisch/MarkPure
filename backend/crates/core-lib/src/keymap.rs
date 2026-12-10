use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// 「切换专注模式」的默认快捷键。
/// macOS 上裸 F11 被 WKWebView/macOS 本身占用（它会触发系统全屏
/// 切换，与页内处理器竞争），因此改用 macOS 惯例的
/// 「Cmd+Ctrl+F」。其他平台保持 F11。
#[cfg(target_os = "macos")]
const ZEN_MODE_ACCELERATOR: &str = "Cmd+Ctrl+F";
#[cfg(not(target_os = "macos"))]
const ZEN_MODE_ACCELERATOR: &str = "F11";

/// 键盘快捷键定义
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyBinding {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub accelerator: Option<String>,
}

/// 唯一的默认快捷键数据表（私有实现数据）。
///
/// 数据格式为 `(配置 id, 显示标签, 加速器)`。`default_keybindings`
/// 与 [`default_accelerator`] 都从这张表出发，因此设置界面的
/// 默认值与 GPUI 静态绑定不会各自漂移。`None` 表示该命令有意
/// 不绑定加速器（例如 `format.bold` 的 `Cmd/Ctrl+B` 归侧栏）。
const DEFAULT_BINDINGS: &[(&str, &str, Option<&str>)] = &[
    ("file.new", "New File", Some("CmdOrCtrl+N")),
    ("file.open", "Open File", Some("CmdOrCtrl+O")),
    ("file.open_workspace", "Open Folder", Some("CmdOrCtrl+Shift+O")),
    ("file.save", "Save", Some("CmdOrCtrl+S")),
    ("file.save_as", "Save As", Some("CmdOrCtrl+Shift+S")),
    ("file.close_tab", "Close Tab", Some("CmdOrCtrl+W")),
    ("edit.copy", "Copy", Some("CmdOrCtrl+C")),
    ("edit.cut", "Cut", Some("CmdOrCtrl+X")),
    ("edit.paste", "Paste", Some("CmdOrCtrl+V")),
    ("edit.select_all", "Select All", Some("CmdOrCtrl+A")),
    ("edit.undo", "Undo", Some("CmdOrCtrl+Z")),
    ("edit.redo", "Redo", Some("CmdOrCtrl+Shift+Z")),
    ("edit.find", "Find", Some("CmdOrCtrl+F")),
    // 旧 id `edit.find_replace` 是 `edit.replace` 的别名，保留这一行让
    // 已经保存过 keybindings.json 的用户仍能修改替换加速器。
    ("edit.find_replace", "Find and Replace", Some("CmdOrCtrl+H")),
    ("edit.select_next_match", "Select Next Match", Some("CmdOrCtrl+D")),
    ("edit.select_all_matches", "Select All Matches", Some("CmdOrCtrl+Shift+L")),
    ("edit.undo_last_cursor", "Undo Last Cursor", Some("CmdOrCtrl+U")),
    ("edit.clear_multi_cursor", "Clear Multi-Cursor", Some("Escape")),
    ("view.toggle_sidebar", "Toggle Sidebar", Some("CmdOrCtrl+B")),
    ("view.toggle_undo_tree", "Toggle Undo Tree Panel", Some("CmdOrCtrl+\\")),
    ("undoTree.go_to_parent", "Undo Tree: Go to Parent Branch", Some("CmdOrCtrl+Alt+Up")),
    ("undoTree.prune_current", "Undo Tree: Prune Current Branch", Some("CmdOrCtrl+Alt+Backspace")),
    ("view.cycle_theme", "Cycle Theme", Some("CmdOrCtrl+Shift+T")),
    ("view.source_mode", "Toggle Source Mode", Some("CmdOrCtrl+/")),
    ("view.toggle_zen_mode", "Toggle Zen Mode", Some(ZEN_MODE_ACCELERATOR)),
    ("view.toggle_vim_mode", "Toggle Vim Mode", Some("CmdOrCtrl+.")),
    ("workspace.search", "Workspace Search", Some("CmdOrCtrl+Shift+F")),
    // Cmd/Ctrl+B 已归侧栏，加粗故意不绑定，避免双重触发。
    ("format.bold", "Bold", None),
    ("format.italic", "Italic", Some("CmdOrCtrl+I")),
    ("format.strikethrough", "Strikethrough", Some("CmdOrCtrl+Shift+X")),
    ("format.code", "Inline Code", Some("CmdOrCtrl+`")),
    ("search.quick_switcher", "Quick Switcher", Some("CmdOrCtrl+P")),
    ("tools.command_palette", "Command Palette", Some("CmdOrCtrl+Shift+P")),
    ("tools.settings", "Settings", Some("CmdOrCtrl+,")),
    ("block.move_up", "Move Block Up", Some("Alt+Up")),
    ("block.move_down", "Move Block Down", Some("Alt+Down")),
    ("app.quit", "Quit MarkPure", Some("CmdOrCtrl+Q")),
];

/// 读取默认加速器（供桌面端命令注册表在单一 join 中解析）。
/// 返回的是配置风格的原始字符串，例如 `CmdOrCtrl+Shift+F`。
pub fn default_accelerator(id: &str) -> Option<&'static str> {
    DEFAULT_BINDINGS
        .iter()
        .find(|(key, _, _)| *key == id)
        .and_then(|(_, _, acc)| *acc)
}

/// 编辑器的默认快捷键
pub fn default_keybindings() -> Vec<KeyBinding> {
    DEFAULT_BINDINGS
        .iter()
        .map(|(id, label, accelerator)| KeyBinding {
            id: (*id).to_string(),
            label: (*label).to_string(),
            accelerator: accelerator.map(|a| a.to_string()),
        })
        .collect()
}

/// 获取快捷键文件的路径
pub fn keybindings_path() -> PathBuf {
    // 走 `app_config_dir()` 而不是直接 `config_dir().join("markpure")`：
    // 前者尊重 `MARKPURE_CONFIG_DIR` 环境变量，测试 harness 才能把
    // 快捷键隔离到临时目录，不污染用户的真实配置。
    let config_dir = crate::dirs::app_config_dir().unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&config_dir).ok();
    config_dir.join("keybindings.json")
}

/// 从磁盘加载自定义快捷键
pub fn load_keybindings() -> Vec<KeyBinding> {
    let path = keybindings_path();
    if !path.exists() {
        return default_keybindings();
    }
    match fs::read_to_string(&path) {
        Ok(content) => serde_json::from_str(&content).unwrap_or_else(|_| default_keybindings()),
        Err(_) => default_keybindings(),
    }
}

/// 把自定义快捷键保存到磁盘
pub fn save_keybindings(keybindings: &[KeyBinding]) -> Result<(), String> {
    let path = keybindings_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let content = serde_json::to_string_pretty(keybindings).map_err(|e| e.to_string())?;
    crate::atomic::atomic_write(&path, &content).map_err(|e| e.to_string())?;
    Ok(())
}

/// 把快捷键重置为默认值
pub fn reset_keybindings() -> Result<Vec<KeyBinding>, String> {
    let defaults = default_keybindings();
    save_keybindings(&defaults)?;
    Ok(defaults)
}

/// 更新单个快捷键
pub fn update_keybinding(id: &str, accelerator: Option<String>) -> Result<Vec<KeyBinding>, String> {
    let mut keybindings = load_keybindings();
    if let Some(binding) = keybindings.iter_mut().find(|b| b.id == id) {
        binding.accelerator = accelerator;
    } else {
        return Err(format!("Unknown keybinding: {}", id));
    }
    save_keybindings(&keybindings)?;
    Ok(keybindings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_lookup_share_one_table() {
        let all = default_keybindings();
        assert!(all.iter().any(|b| b.id == "file.new"));
        assert_eq!(default_accelerator("file.new"), Some("CmdOrCtrl+N"));
        assert_eq!(default_accelerator("format.bold"), None);
        assert_eq!(default_accelerator("does.not.exist"), None);
        // Cmd/Ctrl+B 归侧栏，加粗不能再拥有加速器。
        assert_eq!(
            default_accelerator("view.toggle_sidebar"),
            Some("CmdOrCtrl+B")
        );
    }
}
