//! 唯一的 IO 边界：布局存档的位置、读写与版本判定。
//!
//! 除本文件外，项目内任何模块不得出现 `std::fs`（CONVENTIONS.md §2）。
//! 这里不引用任何 view 类型，输入输出只有 [`DockAreaState`] 与路径。

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use gpui_kit::component::dock::DockAreaState;

/// 磁盘上的布局版本。区域划分变了就抬号，旧存档会被识别出来并提示重置。
pub const LAYOUT_VERSION: usize = 1;

const FILE_NAME: &str = "dock-layout.json";
const TEMP_SUFFIX: &str = ".tmp";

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

/// 布局存档的位置。
pub fn state_file() -> PathBuf {
    config_dir().join(FILE_NAME)
}

pub fn load() -> LoadOutcome {
    load_from(&state_file())
}

/// 保存布局。写失败由调用方打印，不打断用户（CONVENTIONS.md §4）。
pub fn save(state: &DockAreaState) -> Result<(), String> {
    save_to(&state_file(), state)
}

pub fn load_from(path: &Path) -> LoadOutcome {
    let json = match std::fs::read_to_string(path) {
        Ok(json) => json,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return LoadOutcome::Missing,
        Err(err) => {
            return LoadOutcome::Corrupt(format!("读取 {} 失败: {err}", path.display()));
        }
    };

    let state = match serde_json::from_str::<DockAreaState>(&json) {
        Ok(state) => state,
        Err(err) => {
            return LoadOutcome::Corrupt(format!("{} 不是合法布局: {err}", path.display()));
        }
    };

    if state.version == Some(LAYOUT_VERSION) {
        LoadOutcome::Current(state)
    } else {
        LoadOutcome::Stale(state)
    }
}

/// 原子替换：先写同目录 `.tmp`，成功后 `rename` 覆盖目标（CONVENTIONS.md §5）。
pub fn save_to(path: &Path, state: &DockAreaState) -> Result<(), String> {
    let json =
        serde_json::to_string_pretty(state).map_err(|err| format!("序列化布局失败: {err}"))?;

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|err| format!("创建 {} 失败: {err}", dir.display()))?;
    }

    let temp = temp_path(path);
    std::fs::write(&temp, json).map_err(|err| format!("写入 {} 失败: {err}", temp.display()))?;

    match std::fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        // 临时文件留着不删，但把位置说清楚：静默吞掉失败会让用户以为已经存好了。
        Err(err) => Err(format!(
            "替换 {} 失败，新布局留在 {}: {err}",
            path.display(),
            temp.display()
        )),
    }
}

fn temp_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| OsString::from(FILE_NAME));
    name.push(TEMP_SUFFIX);
    path.with_file_name(name)
}

fn config_dir() -> PathBuf {
    // 闭包而不是 `std::env::var_os` 本身：那个函数对参数生命周期不是多态的，直接传进去过不了 HRTB。
    resolve_dir(|key| std::env::var_os(key))
}

/// 路径解析成纯函数，环境变量由调用方注入，测试里就能覆盖全部缺失分支。
///
/// 优先级：显式指定 > 系统配置目录 > 当前目录下的相对路径。最后一级是降级，
/// 走到那里说明宿主环境异常，但布局存档只有几 KB，不值得为此拒绝启动。
fn resolve_dir(var: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    if let Some(dir) = var("KEYIDE_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(windows)]
    if let Some(appdata) = var("APPDATA") {
        return PathBuf::from(appdata).join("keyide");
    }
    #[cfg(not(windows))]
    if let Some(xdg) = var("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("keyide");
    }
    #[cfg(not(windows))]
    if let Some(home) = var("HOME") {
        return PathBuf::from(home).join(".config").join("keyide");
    }
    PathBuf::from(".keyide")
}

/// 测试用的状态样本：一块左边栏，两个标签。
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

    /// 测试产物落在工程自己的 `target/` 下，随 `cargo clean` 一起消失。
    fn scratch(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join(name)
    }

    fn write_raw(name: &str, content: &str) -> PathBuf {
        let path = scratch(name);
        std::fs::create_dir_all(path.parent().expect("父目录已拼接")).expect("建测试目录");
        std::fs::write(&path, content).expect("写测试存档");
        path
    }

    #[test]
    fn a_saved_layout_reads_back_identical() {
        let path = scratch("roundtrip.json");
        let state = sample_state();
        save_to(&path, &state).expect("保存测试布局");
        match load_from(&path) {
            LoadOutcome::Current(loaded) => assert_eq!(loaded, state),
            other => panic!("往返后拿到了另一种结果: {other:?}"),
        }
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_saved_layout_leaves_no_temp_file_behind() {
        let path = scratch("atomic.json");
        save_to(&path, &sample_state()).expect("保存测试布局");
        assert!(!temp_path(&path).exists(), "原子替换后不该留下临时文件");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn an_old_version_survives_as_stale_instead_of_vanishing() {
        // 由真实序列化结果改版本号，而不是手写 JSON：磁盘格式一变这个测试会跟着变，
        // 手写则会悄悄测到一个已经不存在的结构。
        let json = serde_json::to_string(&sample_state()).expect("序列化样本");
        let stale = json.replacen(&format!("\"version\":{LAYOUT_VERSION}"), "\"version\":0", 1);
        let path = write_raw("stale.json", &stale);
        match load_from(&path) {
            LoadOutcome::Stale(state) => assert_eq!(state.version, Some(0)),
            other => panic!("版本不匹配应当报 Stale，实际是 {other:?}"),
        }
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_broken_file_falls_back_without_panicking() {
        let path = write_raw("broken.json", "{ this is not json");
        assert!(matches!(load_from(&path), LoadOutcome::Corrupt(_)));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn no_file_at_all_reads_as_missing() {
        assert!(matches!(
            load_from(&scratch("does-not-exist.json")),
            LoadOutcome::Missing
        ));
    }

    #[test]
    fn an_explicit_directory_beats_the_system_one() {
        let dir = resolve_dir(|key| match key {
            "KEYIDE_CONFIG_DIR" => Some(OsString::from(r"D:\custom")),
            "APPDATA" => Some(OsString::from(r"C:\Users\me\AppData\Roaming")),
            _ => None,
        });
        assert_eq!(dir, PathBuf::from(r"D:\custom"));
    }

    #[test]
    fn a_missing_host_directory_still_yields_a_writable_relative_path() {
        let dir = resolve_dir(|_| None);
        assert_eq!(dir, PathBuf::from(".keyide"));
    }

    #[test]
    fn the_temp_file_shares_its_directory_with_the_target() {
        let path = Path::new(r"D:\config\dock-layout.json");
        assert_eq!(
            temp_path(path),
            PathBuf::from(r"D:\config\dock-layout.json.tmp")
        );
    }
}
