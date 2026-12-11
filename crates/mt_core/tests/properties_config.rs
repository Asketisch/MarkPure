//! config 迁移与持久化的性质测试：迁移幂等、load→save→load 收敛。

use mt_core::config::AppConfig;
use proptest::prelude::*;
use tempfile::tempdir;

fn config_toml() -> impl Strategy<Value = String> {
    // 各种合法/边界 TOML：缺字段、旧单根、expanded_dirs 扁平、未知键。
    proptest::prop_oneof![
        Just("".to_string()),
        Just("theme = \"dark\"\n".to_string()),
        Just("vim_mode = true\n".to_string()),
        Just("_legacy_last_workspace = \"/tmp/ws\"\n".to_string()),
        Just("expanded_dirs = [\"/a\", \"/b\"]\n".to_string()),
        Just("workspace_roots = [{ id = \"r1\", path = \"/tmp/ws\", label = \"ws\" }]\n".to_string()),
        Just("editor = { font_size = 16, soft_tabs = true }\nunknown = 1\n".to_string()),
    ]
    .boxed()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// 迁移幂等：migrate_workspace_roots 调用两次结果一致。
    #[test]
    fn prop_config_migrate_idempotent(toml in config_toml()) {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("config.toml");
        std::fs::write(&path, &toml).expect("write");
        let mut a = AppConfig::load(&path);
        a.migrate_workspace_roots();
        let mut b = AppConfig::load(&path);
        b.migrate_workspace_roots();
        b.migrate_workspace_roots();
        // 迁移后的关键状态一致（工作区根、活动根、语言）。
        prop_assert_eq!(a.workspace_roots, b.workspace_roots);
        prop_assert_eq!(a.active_workspace_root_id, b.active_workspace_root_id);
        prop_assert_eq!(a.language, b.language);
    }

    /// load → save → load 收敛：第二次 save 后文件不再变化。
    #[test]
    fn prop_config_save_converges(toml in config_toml()) {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("config.toml");
        std::fs::write(&path, &toml).expect("write");
        let cfg = AppConfig::load(&path);
        cfg.save(&path).expect("save");
        let first = std::fs::read_to_string(&path).expect("read back");
        let cfg2 = AppConfig::load(&path);
        cfg2.save(&path).expect("save again");
        let second = std::fs::read_to_string(&path).expect("read back");
        prop_assert_eq!(first, second, "config.toml stabilizes after one save");
    }
}