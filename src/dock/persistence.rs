//! 停靠布局存档：唯一的布局 IO 边界，P1 起走平台 `SettingsStore`（原子写 + JSON 错误上报）。
//!
//! 除本文件与 `theme/loader.rs` 外，项目内任何模块不得出现 `std::fs`（CONVENTIONS.md §2）。
//! 这里不引用任何 view 类型，输入输出只有 [`DockAreaState`] 与存档位置。

use std::path::Path;

use gpui_kit::component::dock::DockAreaState;
use keyide_platform::settings::SettingsStore;

use crate::dock::tool_windows::SavedToolWindowState;

/// 磁盘上的布局版本。P8.4a 改为每边主组 + split 组双组模型，抬号让旧存档走重置提示。
pub const LAYOUT_VERSION: usize = 2;
const SETTINGS_KEY: &str = "dock-layout";
const TOOL_WINDOW_KEY: &str = "tool-window-layout";

#[derive(serde::Serialize, serde::Deserialize)]
struct ToolWindowLayoutFile {
    version: usize,
    entries: Vec<SavedToolWindowState>,
}

/// 存档的读取结果。四种情况都要能被调用方区分开，因为降级路径不一样。
#[derive(Debug)]
pub enum LoadOutcome {
    /// 没有存档：首次启动，直接用默认布局。
    Missing,
    /// 存档可用且版本一致。
    Current(DockAreaState),
    /// 存档可读但版本不同：旧数据仍然可用，是否重置由用户决定。
    Stale(DockAreaState),
    /// 存档读不了或不是合法 JSON：退回默认布局，原因要打印出来。
    Corrupt(String),
}

/// 兼容诊断用的存档落点（`<config>/dock-layout.json`，由 SettingsStore 的 key 规则得到）。
#[cfg(test)]
fn state_file_in(root: &std::path::Path) -> std::path::PathBuf {
    SettingsStore::new(root)
        .path_for(SETTINGS_KEY)
        .expect("固定 key 合法")
}

pub fn load_in(config_dir: &Path) -> LoadOutcome {
    load_from_store(&SettingsStore::new(config_dir))
}

/// 保存布局。写失败由调用方打印，不打断用户（CONVENTIONS.md §4）。
pub fn save_in(config_dir: &Path, state: &DockAreaState) -> Result<(), String> {
    save_to_store(&SettingsStore::new(config_dir), state)
}

fn load_from_store(store: &SettingsStore) -> LoadOutcome {
    match store.load_json::<DockAreaState>(SETTINGS_KEY) {
        Ok(None) => LoadOutcome::Missing,
        Ok(Some(state)) => {
            if state.version == Some(LAYOUT_VERSION) {
                LoadOutcome::Current(state)
            } else {
                LoadOutcome::Stale(state)
            }
        }
        Err(err) => LoadOutcome::Corrupt(err.to_string()),
    }
}

fn save_to_store(store: &SettingsStore, state: &DockAreaState) -> Result<(), String> {
    store
        .save_json(SETTINGS_KEY, state)
        .map_err(|err| err.to_string())
}

pub fn save_tool_window_layout_in(
    config_dir: &Path,
    entries: &[SavedToolWindowState],
) -> Result<(), String> {
    save_tool_window_layout_to_store(&SettingsStore::new(config_dir), entries)
}

fn save_tool_window_layout_to_store(
    store: &SettingsStore,
    entries: &[SavedToolWindowState],
) -> Result<(), String> {
    let file = ToolWindowLayoutFile {
        version: LAYOUT_VERSION,
        entries: entries.to_vec(),
    };
    store
        .save_json(TOOL_WINDOW_KEY, &file)
        .map_err(|err| err.to_string())
}

pub fn load_tool_window_layout_in(config_dir: &Path) -> Option<Vec<SavedToolWindowState>> {
    load_tool_window_layout_from_store(&SettingsStore::new(config_dir))
}

fn load_tool_window_layout_from_store(store: &SettingsStore) -> Option<Vec<SavedToolWindowState>> {
    match store.load_json::<ToolWindowLayoutFile>(TOOL_WINDOW_KEY) {
        Ok(Some(file)) if file.version == LAYOUT_VERSION => Some(file.entries),
        _ => None,
    }
}

#[cfg(test)]
fn sample_state() -> DockAreaState {
    use gpui_kit::component::dock::{DockPlacement, DockState, PanelState};
    use gpui_kit::px;

    let mut left = PanelState::new("project");
    left.add_child(PanelState::new("structure"));

    DockAreaState {
        version: Some(LAYOUT_VERSION),
        center: PanelState::new("editor"),
        left_dock: Some(DockState::new(left, DockPlacement::Left, px(240.), true)),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    /// 测试产物落在工程自己的 `target/` 下，随 `cargo clean` 一起消失。
    fn scratch(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join(name)
    }

    fn store_for(name: &str) -> (SettingsStore, PathBuf) {
        let root = scratch(name);
        if root.exists() {
            std::fs::remove_dir_all(&root).ok();
        }
        (SettingsStore::new(&root), root)
    }

    fn write_raw(root: &Path, content: &str) {
        std::fs::create_dir_all(root).expect("建测试目录");
        std::fs::write(state_file_in(root), content).expect("写测试存档");
    }

    #[test]
    fn a_saved_layout_reads_back_identical() {
        let (store, root) = store_for("layout-roundtrip");
        let state = sample_state();
        save_to_store(&store, &state).expect("保存测试布局");
        match load_from_store(&store) {
            LoadOutcome::Current(loaded) => assert_eq!(loaded, state),
            other => panic!("往返后拿到了另一种结果: {other:?}"),
        }
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn tool_window_layout_roundtrips_at_the_current_version() {
        let (store, root) = store_for("tool-window-roundtrip");
        let entry = SavedToolWindowState {
            name: "structure".to_string(),
            anchor: gpui_kit::component::dock::DockPlacement::Right,
            order: 1,
            is_split: false,
            visible: true,
        };
        save_tool_window_layout_to_store(&store, std::slice::from_ref(&entry))
            .expect("保存工具窗口布局");
        assert_eq!(
            load_tool_window_layout_from_store(&store),
            Some(vec![entry])
        );
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn tool_window_layout_from_an_old_version_is_ignored() {
        let (store, root) = store_for("tool-window-stale");
        write_raw(
            &root,
            &format!(r#"{{"version":{},"entries":[]}}"#, LAYOUT_VERSION - 1),
        );
        assert_eq!(load_tool_window_layout_from_store(&store), None);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_saved_layout_leaves_no_temp_file_behind() {
        let (store, root) = store_for("layout-atomic");
        save_to_store(&store, &sample_state()).expect("保存测试布局");
        let tmp = root.join("dock-layout.json.tmp");
        assert!(!tmp.exists(), "原子替换后不该留下临时文件");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn an_old_version_survives_as_stale_instead_of_vanishing() {
        // 由真实序列化结果改版本号，而不是手写 JSON：磁盘格式一变这个测试会跟着变，
        // 手写则会悄悄测到一个已经不存在的结构。
        let (store, root) = store_for("layout-stale");
        let json = serde_json::to_string(&sample_state()).expect("序列化样本");
        let stale = json.replacen(&format!("\"version\":{LAYOUT_VERSION}"), "\"version\":0", 1);
        write_raw(&root, &stale);
        match load_from_store(&store) {
            LoadOutcome::Stale(state) => assert_eq!(state.version, Some(0)),
            other => panic!("版本不匹配应当报 Stale，实际是 {other:?}"),
        }
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_broken_file_falls_back_without_panicking() {
        let (store, root) = store_for("layout-broken");
        write_raw(&root, "{ this is not json");
        assert!(matches!(load_from_store(&store), LoadOutcome::Corrupt(_)));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn no_file_at_all_reads_as_missing() {
        let (store, root) = store_for("layout-missing");
        assert!(matches!(load_from_store(&store), LoadOutcome::Missing));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn an_explicit_directory_beats_the_system_one() {
        let dir = keyide_platform::paths::resolve_config_dir(|key| match key {
            "KEYIDE_CONFIG_DIR" => Some(OsString::from(r"D:\custom")),
            "APPDATA" => Some(OsString::from(r"C:\Users\me\AppData\Roaming")),
            _ => None,
        });
        assert_eq!(dir, PathBuf::from(r"D:\custom"));
    }

    #[test]
    fn a_missing_host_directory_still_yields_a_writable_relative_path() {
        let dir = keyide_platform::paths::resolve_config_dir(|_| None);
        assert_eq!(dir, PathBuf::from(".keyide"));
    }
}
