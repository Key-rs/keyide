//! 设置核心层（Phase 5d 物理拆分）：typed schema、作用域合并、版本迁移、校验、
//! 变更事件、事务与导入导出；只依赖 keyide-base 与 serde/serde_json。

use std::fmt;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub mod service;
/// 旧版设置存储键的兼容前缀（历史持久化数据读取用；新代码不要在产品无关模块里硬编码产品名）。
pub const LEGACY_PRODUCT_SETTINGS_PREFIX: &str = "idea.settings";

/// 生成旧版按页设置键前缀（仅用于兼容既有持久化键，不改变键名）。
#[macro_export]
macro_rules! product_settings_key_prefix {
    ($suffix:literal) => {
        ::core::concat!("idea.settings.", $suffix)
    };
}

pub use service::{
    ImportMode, SETTINGS_CHANGED, SettingKey, SettingMetadata, SettingMigration, SettingValidator,
    SettingsChanged, SettingsExport, SettingsService, SettingsSubscription, SettingsTransaction,
};

const MAX_KEY_LEN: usize = 128;
const JSON_SUFFIX: &str = ".json";
const TEMP_SUFFIX: &str = ".tmp";

/// 设置层级：读取按 Default ← Application ← Project ← Workspace 合并，后者覆盖前者。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingScope {
    Application,
    Project,
    Workspace,
}

impl fmt::Display for SettingScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Application => f.write_str("application"),
            Self::Project => f.write_str("project"),
            Self::Workspace => f.write_str("workspace"),
        }
    }
}

/// 设置读写失败的分类，调用方据此区分非法 key、IO 错误、坏 JSON、校验与迁移失败。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    InvalidKey {
        key: String,
    },
    Io {
        path: PathBuf,
        message: String,
    },
    Json {
        path: PathBuf,
        message: String,
    },
    DuplicateKey {
        key: String,
    },
    UnknownKey {
        key: String,
    },
    TypeMismatch {
        key: String,
    },
    Validation {
        key: String,
        message: String,
    },
    MigrationMissing {
        key: String,
        from_version: u32,
        to_version: u32,
    },
    MigrationFailed {
        key: String,
        from_version: u32,
        message: String,
    },
    FutureVersion {
        key: String,
        found: u32,
        supported: u32,
    },
    ScopeUnavailable {
        key: String,
        scope: SettingScope,
    },
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKey { key } => write!(
                f,
                "非法设置 key {key:?}：只允许 ASCII 字母数字、_、-、.，首字符必须是字母数字或 _，长度 1..={MAX_KEY_LEN}，且不能是 . 或 .."
            ),
            Self::Io { path, message } => {
                write!(f, "设置文件 IO 失败 {}: {message}", path.display())
            }
            Self::Json { path, message } => {
                write!(f, "设置文件 JSON 错误 {}: {message}", path.display())
            }
            Self::DuplicateKey { key } => write!(f, "设置 key 重复注册: {key}"),
            Self::UnknownKey { key } => write!(f, "设置 key 未注册: {key}"),
            Self::TypeMismatch { key } => write!(f, "设置 key 类型不匹配: {key}"),
            Self::Validation { key, message } => write!(f, "设置校验失败 {key}: {message}"),
            Self::MigrationMissing {
                key,
                from_version,
                to_version,
            } => write!(
                f,
                "设置 {key} 缺少版本迁移路径: v{from_version} → v{to_version}"
            ),
            Self::MigrationFailed {
                key,
                from_version,
                message,
            } => write!(f, "设置 {key} 从 v{from_version} 迁移失败: {message}"),
            Self::FutureVersion {
                key,
                found,
                supported,
            } => write!(
                f,
                "设置 {key} 来自更高版本 v{found}，当前只支持到 v{supported}"
            ),
            Self::ScopeUnavailable { key, scope } => {
                write!(f, "设置 {key} 所在的 {scope} 作用域未挂载")
            }
        }
    }
}

impl std::error::Error for SettingsError {}

/// 设置目录的读写句柄。
#[derive(Debug, Clone)]
pub struct SettingsStore {
    root: PathBuf,
}

impl SettingsStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 校验 key 并返回对应的设置文件路径。
    pub fn path_for(&self, key: &str) -> Result<PathBuf, SettingsError> {
        validate_key(key)?;
        Ok(self.root.join(format!("{key}{JSON_SUFFIX}")))
    }

    /// 读取设置；文件不存在返回 `Ok(None)`，IO 或 JSON 错误原样上报。
    pub fn load_json<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, SettingsError> {
        let path = self.path_for(key)?;
        let json = match std::fs::read_to_string(&path) {
            Ok(json) => json,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => {
                return Err(SettingsError::Io {
                    path,
                    message: format!("读取失败: {err}"),
                });
            }
        };
        serde_json::from_str(&json)
            .map(Some)
            .map_err(|err| SettingsError::Json {
                path,
                message: err.to_string(),
            })
    }

    /// 原子保存设置：先写同目录 `<key>.json.tmp`，成功后 rename 覆盖目标。
    pub fn save_json<T: Serialize>(&self, key: &str, value: &T) -> Result<(), SettingsError> {
        let path = self.path_for(key)?;
        let json = serde_json::to_string_pretty(value).map_err(|err| SettingsError::Json {
            path: path.clone(),
            message: format!("序列化失败: {err}"),
        })?;

        std::fs::create_dir_all(&self.root).map_err(|err| SettingsError::Io {
            path: self.root.clone(),
            message: format!("创建目录失败: {err}"),
        })?;

        let temp = self.root.join(format!("{key}{JSON_SUFFIX}{TEMP_SUFFIX}"));
        std::fs::write(&temp, json).map_err(|err| {
            let cleanup = match std::fs::remove_file(&temp) {
                Ok(()) => String::new(),
                Err(cleanup) if cleanup.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(cleanup) => format!("；清理临时文件失败: {cleanup}"),
            };
            SettingsError::Io {
                path: temp.clone(),
                message: format!("写入临时文件失败: {err}{cleanup}"),
            }
        })?;

        match std::fs::rename(&temp, &path) {
            Ok(()) => Ok(()),
            // 临时文件留着不删，但把位置说清楚：静默吞掉失败会让调用方以为已经存好了。
            Err(err) => Err(SettingsError::Io {
                path: path.clone(),
                message: format!("替换目标失败，新内容留在 {}: {err}", temp.display()),
            }),
        }
    }

    /// 删除设置文件；文件原本不存在返回 `Ok(false)`，存在并删除返回 `Ok(true)`。
    pub fn remove(&self, key: &str) -> Result<bool, SettingsError> {
        let path = self.path_for(key)?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(err) => Err(SettingsError::Io {
                path,
                message: format!("删除失败: {err}"),
            }),
        }
    }
}

pub(crate) fn validate_key(key: &str) -> Result<(), SettingsError> {
    let invalid = || SettingsError::InvalidKey {
        key: key.to_owned(),
    };
    if key.is_empty() || key.len() > MAX_KEY_LEN || key == "." || key == ".." {
        return Err(invalid());
    }
    let mut bytes = key.bytes();
    let first = bytes.next().expect("非空已检查");
    if !(first.is_ascii_alphanumeric() || first == b'_') {
        return Err(invalid());
    }
    let rest_ok =
        bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'));
    if !rest_ok {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::sync::atomic::{AtomicU64, Ordering};

    use serde::Deserialize;

    use super::*;

    /// 每个测试独占一个临时目录，Drop 时清理。
    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(name: &str) -> Self {
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "keyide-platform-settings-{}-{name}-{id}",
                std::process::id()
            ));
            Self { path }
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            match std::fs::remove_dir_all(&self.path) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => eprintln!("清理测试目录 {} 失败: {err}", self.path.display()),
            }
        }
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Sample {
        theme: String,
        font_size: u32,
        recent: Vec<String>,
    }

    fn sample(theme: &str, font_size: u32) -> Sample {
        Sample {
            theme: theme.to_owned(),
            font_size,
            recent: vec!["project".to_owned(), "structure".to_owned()],
        }
    }

    #[test]
    fn a_saved_setting_reads_back_and_overwrites_atomically() {
        let dir = TestDir::new("roundtrip");
        let root = dir.path.join("nested").join("settings");
        let store = SettingsStore::new(&root);

        let first = sample("dark", 13);
        store.save_json("ui", &first).expect("首次保存");
        assert_eq!(
            store.load_json::<Sample>("ui").expect("首次读取"),
            Some(first)
        );

        let second = sample("light", 15);
        store.save_json("ui", &second).expect("覆盖保存");
        assert_eq!(
            store.load_json::<Sample>("ui").expect("覆盖后读取"),
            Some(second)
        );

        let temp = root.join("ui.json.tmp");
        assert!(!temp.exists(), "原子替换后不该留下临时文件");
        let mut names: Vec<OsString> = std::fs::read_dir(&root)
            .expect("读取设置目录")
            .map(|entry| entry.expect("目录项").file_name())
            .collect();
        names.sort();
        assert_eq!(names, vec![OsString::from("ui.json")]);
    }

    #[test]
    fn a_missing_setting_reads_as_none() {
        let dir = TestDir::new("missing");
        let store = SettingsStore::new(dir.path.join("does-not-exist"));
        assert_eq!(store.load_json::<Sample>("ui").expect("缺失不是错误"), None);
    }

    #[test]
    fn a_corrupt_setting_file_is_reported_as_json_error() {
        let dir = TestDir::new("corrupt");
        let root = dir.path.join("settings");
        std::fs::create_dir_all(&root).expect("建设置目录");
        let path = root.join("ui.json");
        std::fs::write(&path, "{ this is not json").expect("写坏 JSON");

        let store = SettingsStore::new(&root);
        match store.load_json::<Sample>("ui") {
            Err(SettingsError::Json { path: reported, .. }) => assert_eq!(reported, path),
            other => panic!("坏 JSON 应当报 Json 错误，实际是 {other:?}"),
        }
    }

    #[test]
    fn invalid_keys_are_rejected_by_every_operation() {
        let dir = TestDir::new("invalid");
        let store = SettingsStore::new(&dir.path);
        let too_long = "a".repeat(MAX_KEY_LEN + 1);
        let invalid_keys: [&str; 11] = [
            "",
            "a/b",
            r"a\b",
            "..",
            ".",
            "../escape",
            ".hidden",
            "-leading",
            "has space",
            "设置",
            &too_long,
        ];

        for key in invalid_keys {
            let expected = SettingsError::InvalidKey {
                key: key.to_owned(),
            };
            assert_eq!(
                store.path_for(key),
                Err(expected.clone()),
                "path_for({key:?})"
            );
            assert_eq!(
                store.load_json::<Sample>(key),
                Err(expected.clone()),
                "load_json({key:?})"
            );
            assert_eq!(
                store.save_json(key, &sample("dark", 13)),
                Err(expected.clone()),
                "save_json({key:?})"
            );
            assert_eq!(store.remove(key), Err(expected), "remove({key:?})");
        }
        assert!(!dir.path.exists(), "非法 key 不应触发目录创建");
    }

    #[test]
    fn valid_key_boundaries_are_accepted() {
        let dir = TestDir::new("valid");
        let store = SettingsStore::new(&dir.path);

        let max_len = "a".repeat(MAX_KEY_LEN);
        assert_eq!(
            store.path_for(&max_len).expect("128 字符上限内合法"),
            dir.path.join(format!("{max_len}.json"))
        );

        for key in ["a", "0", "_", "A-z_0.9", "a..b"] {
            assert_eq!(
                store.path_for(key).expect("合法 key"),
                dir.path.join(format!("{key}.json"))
            );
        }

        let over = "a".repeat(MAX_KEY_LEN + 1);
        assert_eq!(
            store.path_for(&over),
            Err(SettingsError::InvalidKey { key: over })
        );
    }

    #[test]
    fn remove_reports_whether_the_file_existed() {
        let dir = TestDir::new("remove");
        let store = SettingsStore::new(&dir.path);
        let path = store.path_for("ui").expect("合法 key");

        assert!(!store.remove("ui").expect("缺失文件删除"));
        store.save_json("ui", &sample("dark", 13)).expect("保存");
        assert!(path.exists());
        assert!(store.remove("ui").expect("删除已有文件"));
        assert!(!path.exists());
        assert!(!store.remove("ui").expect("重复删除"));
    }

    #[test]
    fn root_and_path_for_expose_the_layout() {
        let root = std::env::temp_dir().join("keyide-platform-settings-root-probe");
        let store = SettingsStore::new(root.clone());
        assert_eq!(store.root(), root.as_path());
        assert_eq!(
            store.path_for("editor.font").expect("合法 key"),
            root.join("editor.font.json")
        );
    }

    #[test]
    fn io_failures_are_reported_with_the_path() {
        let dir = TestDir::new("io");
        std::fs::create_dir_all(&dir.path).expect("建测试目录");

        // 根路径被文件占用：创建目录失败应当上报 Io，而不是静默成功。
        let blocked_root = dir.path.join("occupied");
        std::fs::write(&blocked_root, "not a directory").expect("占位文件");
        let blocked_store = SettingsStore::new(&blocked_root);
        match blocked_store.save_json("ui", &sample("dark", 13)) {
            Err(SettingsError::Io { path, .. }) => assert_eq!(path, blocked_root),
            other => panic!("根目录不可创建应当报 Io，实际是 {other:?}"),
        }

        // 目标路径是目录：读取失败属于 IO 错误，而不是“文件不存在”。
        let store = SettingsStore::new(&dir.path);
        let directory_target = dir.path.join("folder.json");
        std::fs::create_dir_all(&directory_target).expect("建目录占位");
        match store.load_json::<Sample>("folder") {
            Err(SettingsError::Io { path, .. }) => assert_eq!(path, directory_target),
            other => panic!("读取目录路径应当报 Io，实际是 {other:?}"),
        }
    }

    #[test]
    fn error_display_carries_the_key_or_path() {
        let invalid = SettingsError::InvalidKey {
            key: "a/b".to_owned(),
        };
        assert!(invalid.to_string().contains("a/b"));

        let io = SettingsError::Io {
            path: PathBuf::from(r"D:\config\ui.json"),
            message: "denied".to_owned(),
        };
        let io_text = io.to_string();
        assert!(io_text.contains(r"D:\config\ui.json"));
        assert!(io_text.contains("denied"));

        let json = SettingsError::Json {
            path: PathBuf::from(r"D:\config\ui.json"),
            message: "expected value".to_owned(),
        };
        let json_text = json.to_string();
        assert!(json_text.contains(r"D:\config\ui.json"));
        assert!(json_text.contains("expected value"));
    }
}
