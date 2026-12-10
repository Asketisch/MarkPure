//! 主题系统：内置主题枚举、JSON 自定义主题管理及纯 Rust 渲染解析。

pub mod presets;
pub mod resolve;

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub use presets::builtin_theme;
pub use resolve::{ResolvedTheme, RgbaColor, apply_workspace_css_vars};

/// 可用的主题标识符。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ThemeId {
    Light,
    Dark,
    OneDark,
    Graphite,
    Ulysses,
    MaterialDark,
    BlueTopaz,
}

impl ThemeId {
    pub fn label(&self) -> &str {
        match self {
            ThemeId::Light => "Cadmium Light",
            ThemeId::Dark => "Dark",
            ThemeId::OneDark => "One Dark",
            ThemeId::Graphite => "Graphite",
            ThemeId::Ulysses => "Ulysses",
            ThemeId::MaterialDark => "Material Dark",
            ThemeId::BlueTopaz => "Blue Topaz",
        }
    }

    pub fn css_id(&self) -> &'static str {
        match self {
            ThemeId::Light => "",
            ThemeId::Dark => "theme-dark",
            ThemeId::OneDark => "theme-one-dark",
            ThemeId::Graphite => "theme-graphite",
            ThemeId::Ulysses => "theme-ulysses",
            ThemeId::MaterialDark => "theme-material-dark",
            ThemeId::BlueTopaz => "theme-blue-topaz",
        }
    }

    pub fn is_dark(&self) -> bool {
        matches!(
            self,
            ThemeId::Dark
                | ThemeId::OneDark
                | ThemeId::Graphite
                | ThemeId::MaterialDark
                | ThemeId::BlueTopaz
        )
    }

    pub fn all() -> &'static [ThemeId] {
        &[
            ThemeId::Light,
            ThemeId::Dark,
            ThemeId::OneDark,
            ThemeId::Graphite,
            ThemeId::Ulysses,
            ThemeId::MaterialDark,
            ThemeId::BlueTopaz,
        ]
    }

    pub fn cycle(&self) -> Self {
        let all = Self::all();
        let idx = all.iter().position(|t| *t == *self).unwrap_or(0);
        all[(idx + 1) % all.len()]
    }

    pub fn from_id(s: &str) -> Option<Self> {
        match s {
            "" | "Light" | "Cadmium Light" => Some(ThemeId::Light),
            "Dark" | "theme-dark" => Some(ThemeId::Dark),
            "One Dark" | "OneDark" | "theme-one-dark" => Some(ThemeId::OneDark),
            "Graphite" | "theme-graphite" => Some(ThemeId::Graphite),
            "Ulysses" | "theme-ulysses" => Some(ThemeId::Ulysses),
            "Material Dark" | "MaterialDark" | "theme-material-dark" => {
                Some(ThemeId::MaterialDark)
            }
            "Blue Topaz" | "BlueTopaz" | "theme-blue-topaz" => Some(ThemeId::BlueTopaz),
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for ThemeId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        ThemeId::from_id(&raw).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "unknown theme '{raw}' (expected one of: '', 'Light', 'Dark', 'OneDark', 'Graphite', 'Ulysses', 'MaterialDark', 'BlueTopaz' or matching CSS class)"
            ))
        })
    }
}

impl std::fmt::Display for ThemeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}

/// 自定义主题定义。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub author: String,
    pub description: String,
    pub is_dark: bool,
    pub colors: ThemeColors,
}

/// 主题配色（向后兼容旧版 JSON 主题导出格式）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeColors {
    pub bg: String,
    pub bg_secondary: String,
    pub bg_tab_active: String,
    pub bg_tab_inactive: String,
    pub text: String,
    pub text_secondary: String,
    pub accent: String,
    pub accent_hover: String,
    pub border: String,
    pub menu_hover_bg: String,
    pub menu_hover_text: String,
    pub status_bg: String,
    pub scrollbar_thumb: String,
    pub highlight_bg: String,
    pub cell_selected_bg: String,

    pub heading1_color: String,
    pub heading2_color: String,
    pub heading3_color: String,
    pub heading4_color: String,
    pub heading5_color: String,
    pub heading6_color: String,

    pub heading1_size: String,
    pub heading2_size: String,
    pub heading3_size: String,
    pub heading4_size: String,
    pub heading5_size: String,
    pub heading6_size: String,

    pub code_bg: String,
    pub code_block_bg: String,

    pub link_color: String,
    pub link_hover_color: String,

    pub blockquote_border: String,
    pub blockquote_bg: String,

    pub hr_color: String,
    pub table_border: String,
    pub table_header_bg: String,
}

impl Default for ThemeColors {
    fn default() -> Self {
        Self {
            bg: "#ffffff".to_string(),
            bg_secondary: "#f6f8fa".to_string(),
            bg_tab_active: "#ffffff".to_string(),
            bg_tab_inactive: "#e8e8e8".to_string(),
            text: "#24292e".to_string(),
            text_secondary: "#586069".to_string(),
            accent: "#0969da".to_string(),
            accent_hover: "#0550ae".to_string(),
            border: "#d0d7de".to_string(),
            menu_hover_bg: "#0969da".to_string(),
            menu_hover_text: "#ffffff".to_string(),
            status_bg: "#f6f8fa".to_string(),
            scrollbar_thumb: "#c1c1c1".to_string(),
            highlight_bg: "#fff3b0".to_string(),
            cell_selected_bg: "rgba(9, 105, 218, 0.1)".to_string(),
            heading1_color: "#24292e".to_string(),
            heading2_color: "#24292e".to_string(),
            heading3_color: "#24292e".to_string(),
            heading4_color: "#24292e".to_string(),
            heading5_color: "#24292e".to_string(),
            heading6_color: "#586069".to_string(),
            heading1_size: "2em".to_string(),
            heading2_size: "1.5em".to_string(),
            heading3_size: "1.25em".to_string(),
            heading4_size: "1.1em".to_string(),
            heading5_size: "1em".to_string(),
            heading6_size: "0.9em".to_string(),
            code_bg: "#f6f8fa".to_string(),
            code_block_bg: "#f6f8fa".to_string(),
            link_color: "#0969da".to_string(),
            link_hover_color: "#0550ae".to_string(),
            blockquote_border: "#0969da".to_string(),
            blockquote_bg: "#f6f8fa".to_string(),
            hr_color: "#d0d7de".to_string(),
            table_border: "#d0d7de".to_string(),
            table_header_bg: "#f6f8fa".to_string(),
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            id: "custom".to_string(),
            name: "Custom".to_string(),
            author: "User".to_string(),
            description: "Custom theme".to_string(),
            is_dark: false,
            colors: ThemeColors::default(),
        }
    }
}

pub fn themes_dir() -> PathBuf {
    let config_dir = crate::dirs::app_config_dir().unwrap_or_else(|| PathBuf::from("."));
    let themes = config_dir.join("themes");
    fs::create_dir_all(&themes).ok();
    themes
}

pub fn load_custom_themes() -> Vec<Theme> {
    let dir = themes_dir();
    let mut themes = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e == "json").unwrap_or(false)
                && let Ok(content) = fs::read_to_string(&path)
                && let Ok(theme) = serde_json::from_str::<Theme>(&content)
            {
                themes.push(theme);
            }
        }
    }
    themes
}

pub fn validate_theme_id(id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("theme ID is empty".into());
    }
    if id.contains("..") || id.contains('/') || id.contains('\\') || id.contains('\0') {
        return Err(format!("invalid theme ID: '{}'", id));
    }
    let upper = id.to_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || upper.starts_with("COM")
        || upper.starts_with("LPT")
    {
        return Err(format!("theme ID '{}' is a reserved Windows filename", id));
    }
    Ok(())
}

pub fn save_custom_theme(theme: &Theme) -> Result<(), String> {
    validate_theme_id(&theme.id)?;
    let dir = themes_dir();
    let file_path = dir.join(format!("{}.json", theme.id));
    let content = serde_json::to_string_pretty(theme).map_err(|e| e.to_string())?;
    crate::atomic::atomic_write(&file_path, &content).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn delete_custom_theme(id: &str) -> Result<bool, String> {
    validate_theme_id(id)?;
    let dir = themes_dir();
    let file_path = dir.join(format!("{}.json", id));
    let canonical_dir = dir.canonicalize().map_err(|e| e.to_string())?;
    let canonical_file = file_path.canonicalize().unwrap_or_else(|_| file_path.clone());
    if !canonical_file.starts_with(&canonical_dir) {
        return Err("invalid theme ID: path escapes themes directory".into());
    }
    if file_path.exists() {
        fs::remove_file(&file_path).map_err(|e| e.to_string())?;
        Ok(true)
    } else {
        Ok(false)
    }
}

pub fn import_theme_from_path(file_path: &str) -> Result<Theme, String> {
    let content = fs::read_to_string(file_path).map_err(|e| e.to_string())?;
    let mut theme: Theme = serde_json::from_str(&content).map_err(|e| e.to_string())?;
    theme.id = format!("custom_{}", generate_id());
    save_custom_theme(&theme)?;
    Ok(theme)
}

pub fn export_theme_to_path(id: &str, dest_path: &str) -> Result<bool, String> {
    let themes = load_custom_themes();
    let theme = themes.iter().find(|t| t.id == id).ok_or("Theme not found")?;
    let content = serde_json::to_string_pretty(theme).map_err(|e| e.to_string())?;
    fs::write(dest_path, content).map_err(|e| e.to_string())?;
    Ok(true)
}

fn generate_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let rand_suffix = (now as u64).wrapping_mul(2654435761).rotate_left(17);
    format!("{:x}{:08x}", now, rand_suffix & 0xFFFFFFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_id_accepts_css_enum_and_labels() {
        assert_eq!(ThemeId::from_id(""), Some(ThemeId::Light));
        assert_eq!(ThemeId::from_id("theme-dark"), Some(ThemeId::Dark));
        assert_eq!(ThemeId::from_id("OneDark"), Some(ThemeId::OneDark));
        assert_eq!(ThemeId::from_id("theme-blue-topaz"), Some(ThemeId::BlueTopaz));
        assert_eq!(ThemeId::from_id("nonsense"), None);
    }

    #[test]
    fn deserializes_and_rejects_unknown_theme() {
        #[derive(serde::Deserialize)]
        struct ThemeOnly {
            theme: ThemeId,
        }
        let cfg: ThemeOnly = toml::from_str("theme = \"theme-dark\"\n").unwrap();
        assert_eq!(cfg.theme, ThemeId::Dark);
        assert!(toml::from_str::<ThemeOnly>("theme = \"bad\"\n").is_err());
    }
}
