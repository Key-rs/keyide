//! 索引磁盘缓存：带 schema 版本信封的原子读写、校验与清理。

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::model::{FileIndexEntry, IndexSnapshot, SymbolIndexEntry, TextIndexEntry};
use crate::language::analysis_exclusions::AnalysisExclusions;

/// 当前索引缓存 schema 版本；不匹配时丢弃缓存并重建。
pub const INDEX_CACHE_SCHEMA_VERSION: u32 = 1;
/// 工程索引缓存文件名（位于工程状态目录的 `index/` 下）。
pub const INDEX_CACHE_FILE: &str = "index-cache.json";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CacheError {
    Io {
        path: PathBuf,
        message: String,
    },
    Corrupt {
        path: PathBuf,
        message: String,
    },
    SchemaVersion {
        path: PathBuf,
        found: u32,
        supported: u32,
    },
    RootMismatch {
        path: PathBuf,
        expected: PathBuf,
        found: PathBuf,
    },
}

impl fmt::Display for CacheError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => {
                write!(f, "索引缓存 IO 失败 {}: {message}", path.display())
            }
            Self::Corrupt { path, message } => {
                write!(f, "索引缓存损坏 {}: {message}", path.display())
            }
            Self::SchemaVersion {
                path,
                found,
                supported,
            } => write!(
                f,
                "索引缓存 schema 版本不兼容 {}: 缓存 v{found}，当前 v{supported}",
                path.display()
            ),
            Self::RootMismatch {
                path,
                expected,
                found,
            } => write!(
                f,
                "索引缓存根路径不匹配 {}: 期望 {}，缓存为 {}",
                path.display(),
                expected.display(),
                found.display()
            ),
        }
    }
}

impl std::error::Error for CacheError {}

#[derive(Serialize, Deserialize)]
struct CacheEnvelope {
    schema_version: u32,
    root: PathBuf,
    #[serde(default)]
    analysis_exclusions: AnalysisExclusions,
    files: Vec<FileIndexEntry>,
    texts: Vec<TextIndexEntry>,
    symbols: Vec<SymbolIndexEntry>,
}

/// 工程索引缓存管理器；只持有目录路径，可跨线程使用。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheManager {
    dir: PathBuf,
}

impl CacheManager {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn cache_path(&self) -> PathBuf {
        self.dir.join(INDEX_CACHE_FILE)
    }

    /// 读取缓存；不存在返回 `Ok(None)`，版本不兼容/损坏/根路径不匹配返回分类错误。
    pub fn load(&self, expected_root: &Path) -> Result<Option<IndexSnapshot>, CacheError> {
        self.load_matching(expected_root, None)
    }

    pub(super) fn load_matching(
        &self,
        expected_root: &Path,
        exclusions: Option<&AnalysisExclusions>,
    ) -> Result<Option<IndexSnapshot>, CacheError> {
        let path = self.cache_path();
        let json = match std::fs::read_to_string(&path) {
            Ok(json) => json,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => {
                return Err(CacheError::Io {
                    path,
                    message: format!("读取失败: {err}"),
                });
            }
        };
        let raw: serde_json::Value =
            serde_json::from_str(&json).map_err(|err| CacheError::Corrupt {
                path: path.clone(),
                message: err.to_string(),
            })?;
        let version = raw
            .get("schema_version")
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| CacheError::Corrupt {
                path: path.clone(),
                message: "缺少 schema_version".to_owned(),
            })?;
        if version != INDEX_CACHE_SCHEMA_VERSION {
            return Err(CacheError::SchemaVersion {
                path,
                found: version,
                supported: INDEX_CACHE_SCHEMA_VERSION,
            });
        }
        let envelope: CacheEnvelope =
            serde_json::from_value(raw).map_err(|err| CacheError::Corrupt {
                path: path.clone(),
                message: err.to_string(),
            })?;
        if envelope.root != expected_root {
            return Err(CacheError::RootMismatch {
                path,
                expected: expected_root.to_path_buf(),
                found: envelope.root,
            });
        }
        if exclusions.is_some_and(|exclusions| *exclusions != envelope.analysis_exclusions) {
            return Ok(None);
        }
        let mut snapshot = IndexSnapshot::new();
        for entry in envelope.files {
            let path = entry.path.clone();
            snapshot.files.insert(path, entry);
        }
        for entry in envelope.texts {
            snapshot.texts.insert(entry.path.clone(), entry);
        }
        for symbol in envelope.symbols {
            snapshot
                .symbols
                .entry(symbol.path.clone())
                .or_default()
                .push(symbol);
        }
        Ok(Some(snapshot))
    }

    /// 原子写入缓存：先写同目录临时文件，再替换正式文件。
    pub fn save(&self, root: &Path, snapshot: &IndexSnapshot) -> Result<(), CacheError> {
        self.save_matching(root, snapshot, &AnalysisExclusions::default())
    }

    pub(super) fn save_matching(
        &self,
        root: &Path,
        snapshot: &IndexSnapshot,
        exclusions: &AnalysisExclusions,
    ) -> Result<(), CacheError> {
        #[derive(Serialize)]
        struct CacheWrite<'a> {
            schema_version: u32,
            root: &'a Path,
            analysis_exclusions: &'a AnalysisExclusions,
            files: Vec<&'a FileIndexEntry>,
            texts: Vec<&'a TextIndexEntry>,
            symbols: Vec<&'a SymbolIndexEntry>,
        }
        let envelope = CacheWrite {
            schema_version: INDEX_CACHE_SCHEMA_VERSION,
            root,
            analysis_exclusions: exclusions,
            files: snapshot.files.values().collect(),
            texts: snapshot.texts.values().collect(),
            symbols: snapshot.symbols.values().flatten().collect(),
        };
        let path = self.cache_path();
        let json = serde_json::to_string(&envelope).map_err(|err| CacheError::Corrupt {
            path: path.clone(),
            message: format!("序列化失败: {err}"),
        })?;
        std::fs::create_dir_all(&self.dir).map_err(|err| CacheError::Io {
            path: self.dir.clone(),
            message: format!("创建目录失败: {err}"),
        })?;
        let temp = self.dir.join(format!("{INDEX_CACHE_FILE}.tmp"));
        std::fs::write(&temp, json).map_err(|err| {
            let cleanup = match std::fs::remove_file(&temp) {
                Ok(()) => String::new(),
                Err(cleanup) if cleanup.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(cleanup) => format!("；清理临时文件失败: {cleanup}"),
            };
            CacheError::Io {
                path: temp.clone(),
                message: format!("写入临时文件失败: {err}{cleanup}"),
            }
        })?;
        match std::fs::rename(&temp, &path) {
            Ok(()) => Ok(()),
            Err(err) => Err(CacheError::Io {
                path,
                message: format!("替换目标失败，新内容留在 {}: {err}", temp.display()),
            }),
        }
    }

    /// 删除缓存文件；不存在返回 `Ok(false)`。
    pub fn clear(&self) -> Result<bool, CacheError> {
        let path = self.cache_path();
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(err) => Err(CacheError::Io {
                path,
                message: format!("删除失败: {err}"),
            }),
        }
    }
}
