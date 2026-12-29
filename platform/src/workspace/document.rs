//! Document 文档模型与 DocumentService：共享文档实例、版本/监听、编码/换行、冲突检测与大文件阈值。
//!
//! 所有权契约：`Document` 拥有当前/已保存文本、脏标记、版本、编码与换行；撤销/重做栈由编辑器
//! 层（GPUI `EditorState`）拥有，`Document` 不复制编辑器的撤消历史。外部修改通过磁盘戳
//! （大小 + 修改时间）与 `SavePolicy` 处理冲突；DocumentService 按路径共享同一 `Rc<RefCell<Document>>`。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::SystemTime;

use futures::channel::mpsc;
use serde::{Deserialize, Serialize};

use crate::bus::{MessageBus, Subscription, Topic};
use crate::vfs::{FileKind, FileMetadata, VfsError, VfsService};

mod recovery;
mod workspace_edit;
use recovery::RecoveryStore;
pub use workspace_edit::{WorkspaceEditError, WorkspaceEditGuard};

/// 文档操作失败的分类；VFS 错误原样透传。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentError {
    Vfs(VfsError),
    Binary {
        path: PathBuf,
    },
    TooLarge {
        path: PathBuf,
        size: u64,
        limit: u64,
    },
    ReadOnly {
        path: PathBuf,
    },
    Conflict {
        path: PathBuf,
    },
    NotOpen {
        path: PathBuf,
    },
    Recovery {
        path: PathBuf,
        message: String,
    },
}

impl fmt::Display for DocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vfs(error) => write!(f, "文档读写失败: {error}"),
            Self::Binary { path } => {
                write!(f, "不是可编辑的文本文件（二进制）: {}", path.display())
            }
            Self::TooLarge { path, size, limit } => write!(
                f,
                "文件过大，拒绝打开 {}: {size} 字节（上限 {limit}）",
                path.display()
            ),
            Self::ReadOnly { path } => write!(f, "文档只读，不能保存: {}", path.display()),
            Self::Conflict { path } => {
                write!(
                    f,
                    "磁盘文件已被外部修改，保存前需要确认: {}",
                    path.display()
                )
            }
            Self::NotOpen { path } => write!(f, "文档未打开: {}", path.display()),
            Self::Recovery { path, message } => {
                write!(f, "无法清理 {} 的恢复草稿: {message}", path.display())
            }
        }
    }
}

impl std::error::Error for DocumentError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Vfs(error) => Some(error),
            _ => None,
        }
    }
}

impl From<VfsError> for DocumentError {
    fn from(error: VfsError) -> Self {
        Self::Vfs(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineEnding {
    Lf,
    CrLf,
    Cr,
}

impl LineEnding {
    fn detect(text: &str) -> Self {
        let bytes = text.as_bytes();
        let (mut crlf, mut lf, mut cr) = (0usize, 0usize, 0usize);
        let mut index = 0usize;
        while index < bytes.len() {
            match bytes[index] {
                b'\r' if bytes.get(index + 1) == Some(&b'\n') => {
                    crlf += 1;
                    index += 2;
                }
                b'\r' => {
                    cr += 1;
                    index += 1;
                }
                b'\n' => {
                    lf += 1;
                    index += 1;
                }
                _ => index += 1,
            }
        }
        if crlf >= lf && crlf >= cr && crlf > 0 {
            Self::CrLf
        } else if cr > lf && cr > 0 {
            Self::Cr
        } else {
            Self::Lf
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Buffer<T> {
    text: T,
    encoding: TextEncoding,
    line_ending: LineEnding,
}

impl<T> Buffer<T> {
    fn map<U>(self, map: impl FnOnce(T) -> U) -> Buffer<U> {
        Buffer {
            text: map(self.text),
            encoding: self.encoding,
            line_ending: self.line_ending,
        }
    }
}

impl Buffer<Arc<String>> {
    fn as_text(&self) -> Buffer<&str> {
        Buffer {
            text: self.text.as_str(),
            encoding: self.encoding,
            line_ending: self.line_ending,
        }
    }
}

/// 单个文本文件的编辑模型。当前内容与磁盘基线可共享至后台恢复日志。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    path: PathBuf,
    name: String,
    current: Buffer<Arc<String>>,
    saved: Buffer<Arc<String>>,
    version: u64,
    readonly: bool,
    recovered: bool,
    recovery_conflict: bool,
}

impl Document {
    /// 以给定文本建立干净文档；`name` 取路径最后一段，无文件名时退回完整路径。
    pub fn new(path: impl Into<PathBuf>, text: impl Into<String>) -> Self {
        let path = path.into();
        let text = text.into();
        let name = file_name_for_path(&path);
        let encoding = if text.starts_with('\u{feff}') {
            TextEncoding::Utf8Bom
        } else {
            TextEncoding::Utf8
        };
        let line_ending = LineEnding::detect(&text);
        let current = Buffer {
            text: Arc::new(text),
            encoding,
            line_ending,
        };
        Self {
            path,
            name,
            saved: current.clone(),
            current,
            version: 1,
            readonly: false,
            recovered: false,
            recovery_conflict: false,
        }
    }

    fn recovered(
        path: &Path,
        saved: Buffer<Arc<String>>,
        current: Buffer<Arc<String>>,
        recovery_conflict: bool,
    ) -> Self {
        Self {
            path: path.to_path_buf(),
            name: file_name_for_path(path),
            current,
            saved,
            version: 1,
            // Even a missing or newly read-only source may be recovered into an editable buffer.
            // Saving still checks the real source, independently of this editor state.
            readonly: false,
            recovered: true,
            recovery_conflict,
        }
    }

    fn decoded(path: &Path, raw: &str, readonly: bool) -> Self {
        let (encoding, body) = match raw.strip_prefix('\u{feff}') {
            Some(body) => (TextEncoding::Utf8Bom, body),
            None => (TextEncoding::Utf8, raw),
        };
        let line_ending = LineEnding::detect(body);
        let current = Buffer {
            text: Arc::new(normalize_line_endings(body)),
            encoding,
            line_ending,
        };
        Self {
            path: path.to_path_buf(),
            name: file_name_for_path(path),
            saved: current.clone(),
            current,
            version: 1,
            readonly,
            recovered: false,
            recovery_conflict: false,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn text(&self) -> &str {
        self.current.text.as_str()
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn encoding(&self) -> TextEncoding {
        self.current.encoding
    }

    pub fn line_ending(&self) -> LineEnding {
        self.current.line_ending
    }

    pub fn was_recovered(&self) -> bool {
        self.recovered
    }

    pub fn recovery_conflicts_with_disk(&self) -> bool {
        self.recovery_conflict
    }

    pub fn is_readonly(&self) -> bool {
        self.readonly
    }

    pub fn set_encoding(&mut self, encoding: TextEncoding) {
        if self.current.encoding != encoding {
            self.current.encoding = encoding;
            self.version += 1;
        }
    }

    pub fn set_line_ending(&mut self, line_ending: LineEnding) {
        if self.current.line_ending != line_ending {
            self.current.line_ending = line_ending;
            self.version += 1;
        }
    }

    pub fn set_readonly(&mut self, readonly: bool) {
        self.readonly = readonly;
    }

    pub fn is_dirty(&self) -> bool {
        self.current != self.saved || self.recovery_conflict
    }

    /// 替换当前文本；内容确有变化返回 `true`，相同内容返回 `false`。
    pub fn set_text(&mut self, text: impl Into<String>) -> bool {
        let text = text.into();
        if *self.current.text == text {
            return false;
        }
        self.current.text = Arc::new(text);
        self.version = self.version.wrapping_add(1).max(1);
        true
    }

    /// 把当前文本标记为已保存（不写盘）。
    pub fn mark_clean(&mut self) {
        if self.is_dirty() {
            self.saved = self.current.clone();
            self.version = self.version.wrapping_add(1).max(1);
        }
        self.recovered = false;
        self.recovery_conflict = false;
    }

    /// 按当前编码/换行设置生成写盘文本（逻辑文本为 LF，落盘按选定换行与 BOM 编码）。
    pub fn disk_text(&self) -> String {
        self.current.disk_text()
    }

    fn apply_disk_read(&mut self, raw: &str, readonly: bool) {
        let decoded = Self::decoded(&self.path, raw, readonly);
        self.readonly = decoded.readonly;
        self.saved = decoded.saved;
        self.current = decoded.current;
        self.recovered = false;
        self.recovery_conflict = false;
        self.version = self.version.wrapping_add(1).max(1);
    }

    /// 通过 VFS 写回磁盘；成功后清除脏标记，失败时文档保持脏且内容不变。
    pub fn save(&mut self, vfs: &VfsService) -> Result<(), DocumentError> {
        if self.readonly {
            return Err(DocumentError::ReadOnly {
                path: self.path.clone(),
            });
        }
        vfs.write_text(&self.path, &self.disk_text())?;
        self.mark_clean();
        Ok(())
    }

    /// 通过 VFS 重新读取磁盘内容；成功后替换文本并视为干净，失败时文档不变。
    pub fn reload_from(&mut self, vfs: &VfsService) -> Result<(), DocumentError> {
        let raw = vfs.read_text(&self.path)?;
        self.apply_disk_read(&raw, self.readonly);
        Ok(())
    }
}

fn file_name_for_path(path: &Path) -> String {
    match path.file_name() {
        Some(file_name) => file_name.to_string_lossy().into_owned(),
        None => path.to_string_lossy().into_owned(),
    }
}

/// Canonical logical text used by search, fingerprints and versioned range checks.
pub fn logical_text_from_disk(raw: &str) -> String {
    let body = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    normalize_line_endings(body)
}

/// Stable content fingerprint for stale-edit checks. This is not a cryptographic signature.
pub fn content_fingerprint(text: &str) -> u128 {
    const OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    let mut hash = OFFSET;
    for byte in text.bytes() {
        hash ^= u128::from(byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash ^= text.len() as u128;
    hash.wrapping_mul(PRIME)
}

fn normalize_line_endings(text: &str) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.to_owned()
    }
}

impl LineEnding {
    fn encode(self, text: &str) -> String {
        let normalized = normalize_line_endings(text);
        match self {
            Self::Lf => normalized,
            Self::CrLf => normalized.replace('\n', "\r\n"),
            Self::Cr => normalized.replace('\n', "\r"),
        }
    }
}

impl Buffer<Arc<String>> {
    fn disk_text(&self) -> String {
        let body = self.line_ending.encode(&self.text);
        if self.encoding == TextEncoding::Utf8Bom {
            format!("\u{feff}{body}")
        } else {
            body
        }
    }
}

pub type DocumentHandle = Rc<RefCell<Document>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentEventKind {
    Opened,
    Changed,
    Saved,
    Reloaded,
    Closed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentEvent {
    pub path: PathBuf,
    pub version: u64,
    pub kind: DocumentEventKind,
}

pub const DOCUMENT_EVENTS: Topic<DocumentEvent> = Topic::new("keyide.document.events");

/// 文档事件异步流（供 GPUI/异步调用方订阅，不阻塞主线程）。
pub struct DocumentEventStream {
    receiver: mpsc::UnboundedReceiver<DocumentEvent>,
}

impl DocumentEventStream {
    pub async fn next(&mut self) -> Option<DocumentEvent> {
        use futures::StreamExt as _;
        self.receiver.next().await
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavePolicy {
    FailOnConflict,
    Overwrite,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentLimits {
    pub max_file_bytes: u64,
}

impl Default for DocumentLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 8 * 1024 * 1024,
        }
    }
}

impl DocumentLimits {
    pub fn new(max_file_bytes: u64) -> Self {
        Self { max_file_bytes }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DiskStamp {
    size: u64,
    modified: Option<SystemTime>,
}

impl DiskStamp {
    fn from_metadata(metadata: &FileMetadata) -> Self {
        Self {
            size: metadata.size,
            modified: metadata.modified,
        }
    }
}

struct DocumentServiceInner {
    vfs: VfsService,
    limits: DocumentLimits,
    documents: RefCell<BTreeMap<PathBuf, DocumentHandle>>,
    stamps: RefCell<BTreeMap<PathBuf, DiskStamp>>,
    recovery: Option<RecoveryStore>,
    workspace_history: RefCell<workspace_edit::History>,
    bus: MessageBus,
    streams: RefCell<Vec<mpsc::UnboundedSender<DocumentEvent>>>,
}

/// 按路径共享文档实例的服务：打开/编辑/保存/重载/关闭均发布版本化事件。
#[derive(Clone)]
pub struct DocumentService {
    inner: Rc<DocumentServiceInner>,
}

impl DocumentService {
    pub fn new(vfs: VfsService) -> Self {
        Self::with_limits(vfs, DocumentLimits::default())
    }

    pub fn with_limits(vfs: VfsService, limits: DocumentLimits) -> Self {
        Self::with_storage(vfs, limits, None)
    }

    fn with_storage(
        vfs: VfsService,
        limits: DocumentLimits,
        recovery: Option<RecoveryStore>,
    ) -> Self {
        let bus = vfs.message_bus().clone();
        Self {
            inner: Rc::new(DocumentServiceInner {
                vfs,
                limits,
                documents: RefCell::new(BTreeMap::new()),
                stamps: RefCell::new(BTreeMap::new()),
                recovery,
                workspace_history: RefCell::default(),
                bus,
                streams: RefCell::new(Vec::new()),
            }),
        }
    }

    pub fn event_stream(&self) -> DocumentEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.inner.streams.borrow_mut().push(sender);
        DocumentEventStream { receiver }
    }

    pub fn vfs(&self) -> &VfsService {
        &self.inner.vfs
    }

    pub fn limits(&self) -> &DocumentLimits {
        &self.inner.limits
    }

    pub fn message_bus(&self) -> &MessageBus {
        &self.inner.bus
    }

    pub fn subscribe(&self, handler: impl Fn(&DocumentEvent) + 'static) -> Subscription {
        self.inner.bus.subscribe(&DOCUMENT_EVENTS, handler)
    }

    fn emit(&self, path: &Path, version: u64, kind: DocumentEventKind) {
        let event = DocumentEvent {
            path: path.to_path_buf(),
            version,
            kind,
        };
        self.inner.bus.publish(&DOCUMENT_EVENTS, &event);
        let mut streams = self.inner.streams.borrow_mut();
        streams.retain(|sender| sender.unbounded_send(event.clone()).is_ok());
    }

    fn read_disk(&self, path: &Path) -> Result<(String, FileMetadata), DocumentError> {
        let metadata = self.inner.vfs.metadata(path)?;
        if metadata.kind == FileKind::Directory {
            return Err(DocumentError::Vfs(VfsError::NotText {
                path: path.to_path_buf(),
            }));
        }
        if metadata.size > self.inner.limits.max_file_bytes {
            return Err(DocumentError::TooLarge {
                path: path.to_path_buf(),
                size: metadata.size,
                limit: self.inner.limits.max_file_bytes,
            });
        }
        let raw = match self.inner.vfs.read_text(path) {
            Ok(raw) => raw,
            Err(VfsError::NotText { path }) => return Err(DocumentError::Binary { path }),
            Err(error) => return Err(DocumentError::Vfs(error)),
        };
        Ok((raw, metadata))
    }

    pub fn open(&self, path: &Path) -> Result<DocumentHandle, DocumentError> {
        if let Some(existing) = self.get(path) {
            return Ok(existing);
        }
        let disk = self.read_disk(path).map(|(raw, metadata)| {
            let document = Document::decoded(path, &raw, metadata.readonly);
            (document, DiskStamp::from_metadata(&metadata))
        });
        let draft = self
            .inner
            .recovery
            .as_ref()
            .and_then(|recovery| recovery.get(path));
        let (document, stamp) = if let Some((base, edit)) = draft {
            match disk {
                Ok((document, stamp)) if document.current == edit => {
                    // A crash between saving the source and removing the journal is harmless.
                    self.finished_recovery(path);
                    (document, Some(stamp))
                }
                Ok((document, stamp)) => {
                    let conflicted = document.current != base;
                    (
                        Document::recovered(path, base, edit, conflicted),
                        Some(stamp),
                    )
                }
                Err(_) => (Document::recovered(path, base, edit, true), None),
            }
        } else {
            let (document, stamp) = disk?;
            (document, Some(stamp))
        };
        let handle = Rc::new(RefCell::new(document));
        self.inner
            .documents
            .borrow_mut()
            .insert(path.to_path_buf(), Rc::clone(&handle));
        if let Some(stamp) = stamp {
            self.inner
                .stamps
                .borrow_mut()
                .insert(path.to_path_buf(), stamp);
        }
        let version = handle.borrow().version();
        self.emit(path, version, DocumentEventKind::Opened);
        Ok(handle)
    }

    pub fn get(&self, path: &Path) -> Option<DocumentHandle> {
        self.inner.documents.borrow().get(path).cloned()
    }

    pub fn documents(&self) -> Vec<DocumentHandle> {
        self.inner.documents.borrow().values().cloned().collect()
    }

    pub fn set_text(&self, path: &Path, text: impl Into<String>) -> Result<bool, DocumentError> {
        let Some(handle) = self.get(path) else {
            return Err(DocumentError::NotOpen {
                path: path.to_path_buf(),
            });
        };
        let changed = handle.borrow_mut().set_text(text);
        if changed {
            let version = {
                let document = handle.borrow();
                self.stage_document_recovery(path, &document);
                document.version()
            };
            self.emit(path, version, DocumentEventKind::Changed);
        }
        Ok(changed)
    }

    fn stage_document_recovery(&self, path: &Path, document: &Document) {
        let Some(recovery) = &self.inner.recovery else {
            return;
        };
        if document.is_dirty() {
            if let Err(error) = recovery.stage(path, &document.saved, &document.current) {
                crate::debug_log::warn(format!("无法保存 {} 的恢复草稿: {error}", path.display()));
            }
        } else {
            self.finished_recovery(path);
        }
    }

    /// 未完成的草稿路径；磁盘原文件已删除的草稿也应交给编辑器恢复。
    pub fn recovery_paths(&self) -> Vec<PathBuf> {
        self.inner
            .recovery
            .as_ref()
            .map_or_else(Vec::new, RecoveryStore::paths)
    }

    /// 仅用于明确放弃草稿。普通关闭文档或销毁工程不会清除它。
    pub fn discard_recovery(&self, path: &Path) -> Result<(), DocumentError> {
        if let Some(recovery) = &self.inner.recovery {
            recovery
                .remove(path)
                .map_err(|error| DocumentError::Recovery {
                    path: path.to_path_buf(),
                    message: error.to_string(),
                })?;
        }
        Ok(())
    }

    fn finished_recovery(&self, path: &Path) {
        if let Err(error) = self.discard_recovery(path) {
            crate::debug_log::warn(error.to_string());
        }
    }

    /// Export a buffer to a new file without overwriting either the source or an existing copy.
    pub fn save_copy(&self, original: &Path, destination: &Path) -> Result<(), DocumentError> {
        let document = self.get(original).ok_or_else(|| DocumentError::NotOpen {
            path: original.to_path_buf(),
        })?;
        self.inner
            .vfs
            .create_file(destination, &document.borrow().disk_text())?;
        Ok(())
    }

    pub fn save(&self, path: &Path) -> Result<(), DocumentError> {
        self.save_with_policy(path, SavePolicy::FailOnConflict)
    }

    pub fn force_save(&self, path: &Path) -> Result<(), DocumentError> {
        self.save_with_policy(path, SavePolicy::Overwrite)
    }

    pub fn save_with_policy(&self, path: &Path, policy: SavePolicy) -> Result<(), DocumentError> {
        let Some(handle) = self.get(path) else {
            return Err(DocumentError::NotOpen {
                path: path.to_path_buf(),
            });
        };
        if handle.borrow().is_readonly() {
            return Err(DocumentError::ReadOnly {
                path: path.to_path_buf(),
            });
        }
        let conflict = || DocumentError::Conflict {
            path: path.to_path_buf(),
        };
        let metadata = match self.inner.vfs.metadata(path) {
            Ok(metadata) => Some(metadata),
            Err(VfsError::NotFound { .. }) if policy == SavePolicy::Overwrite => None,
            Err(VfsError::NotFound { .. }) => return Err(conflict()),
            Err(error) => return Err(error.into()),
        };
        if metadata.as_ref().is_some_and(|metadata| metadata.readonly) {
            return Err(DocumentError::ReadOnly {
                path: path.to_path_buf(),
            });
        }
        if policy == SavePolicy::FailOnConflict {
            let current_stamp = metadata.as_ref().map(DiskStamp::from_metadata);
            if handle.borrow().recovery_conflict
                || self.inner.stamps.borrow().get(path) != current_stamp.as_ref()
            {
                return Err(conflict());
            }
        }
        let disk_text = handle.borrow().disk_text();
        self.inner.vfs.write_text(path, &disk_text)?;
        handle.borrow_mut().mark_clean();
        let mut stamps = self.inner.stamps.borrow_mut();
        match self.inner.vfs.metadata(path) {
            Ok(metadata) => {
                stamps.insert(path.to_path_buf(), DiskStamp::from_metadata(&metadata));
            }
            Err(_) => {
                stamps.remove(path);
            }
        }
        drop(stamps);
        self.finished_recovery(path);
        let version = handle.borrow().version();
        self.emit(path, version, DocumentEventKind::Saved);
        Ok(())
    }

    pub fn reload(&self, path: &Path) -> Result<(), DocumentError> {
        let Some(handle) = self.get(path) else {
            return Err(DocumentError::NotOpen {
                path: path.to_path_buf(),
            });
        };
        let (raw, metadata) = self.read_disk(path)?;
        self.discard_recovery(path)?;
        handle.borrow_mut().apply_disk_read(&raw, metadata.readonly);
        self.inner
            .stamps
            .borrow_mut()
            .insert(path.to_path_buf(), DiskStamp::from_metadata(&metadata));
        let version = handle.borrow().version();
        self.emit(path, version, DocumentEventKind::Reloaded);
        Ok(())
    }

    pub fn close(&self, path: &Path) -> bool {
        let Some(handle) = self.inner.documents.borrow_mut().remove(path) else {
            return false;
        };
        self.inner.stamps.borrow_mut().remove(path);
        let version = handle.borrow().version();
        self.emit(path, version, DocumentEventKind::Closed);
        true
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.inner
            .documents
            .borrow()
            .values()
            .any(|handle| handle.borrow().is_dirty())
    }

    pub fn unsaved_paths(&self) -> Vec<PathBuf> {
        self.inner
            .documents
            .borrow()
            .iter()
            .filter(|(_, handle)| handle.borrow().is_dirty())
            .map(|(path, _)| path.clone())
            .collect()
    }
}

pub(crate) fn has_project_recovery(dir: &Path) -> bool {
    RecoveryStore::has_abandoned_drafts(dir)
}

pub(crate) fn install_project_services(context: &crate::application::ProjectInstallContext<'_>) {
    let vfs = context.require::<VfsService>();
    let dir = context
        .application
        .recovery_dir(context.root.map(|_| context.id));
    let documents = DocumentService::with_storage(
        vfs.as_ref().clone(),
        DocumentLimits::default(),
        Some(RecoveryStore::new(dir)),
    );
    context.services.register(documents);
}

#[cfg(test)]
#[path = "document/recovery_tests.rs"]
mod recovery_tests;
#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io::ErrorKind;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use crate::bus::MessageBus;
    use crate::vfs::VfsEvent;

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
                "keyide-platform-document-{}-{name}-{id}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("创建测试目录");
            Self { path }
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            match std::fs::remove_dir_all(&self.path) {
                Ok(()) => {}
                Err(err) if err.kind() == ErrorKind::NotFound => {}
                Err(err) => eprintln!("清理测试目录 {} 失败: {err}", self.path.display()),
            }
        }
    }

    fn service() -> VfsService {
        VfsService::new(MessageBus::new())
    }

    #[test]
    fn new_document_is_clean_and_exposes_path_name_and_text() {
        let path = PathBuf::from("src").join("lib.rs");
        let mut doc = Document::new(path.clone(), "pub fn x() {}");

        assert_eq!(doc.path(), path.as_path());
        assert_eq!(doc.name(), "lib.rs");
        assert_eq!(doc.text(), "pub fn x() {}");
        assert!(!doc.is_dirty());
        assert!(!doc.set_text("pub fn x() {}"));
    }

    #[test]
    fn name_falls_back_to_full_path_when_file_name_is_missing() {
        let path = PathBuf::from("a").join("..");
        let doc = Document::new(path.clone(), "x");
        assert_eq!(doc.name(), path.to_string_lossy());

        let empty = Document::new(PathBuf::new(), "x");
        assert_eq!(empty.name(), "");
    }

    #[test]
    fn set_text_updates_dirty_state_and_reports_real_changes() {
        let mut doc = Document::new(PathBuf::from("main.rs"), "orig");

        assert!(!doc.set_text("orig"));
        assert!(!doc.is_dirty());
        assert_eq!(doc.text(), "orig");

        assert!(doc.set_text("changed"));
        assert!(doc.is_dirty());
        assert!(!doc.set_text("changed"));
        assert!(doc.is_dirty());

        // 改回上次保存的内容后重新变干净。
        assert!(doc.set_text("orig"));
        assert!(!doc.is_dirty());

        assert!(doc.set_text(String::from("owned")));
        assert!(doc.is_dirty());
        doc.mark_clean();
        assert!(!doc.is_dirty());
        assert!(!doc.set_text("owned"));
        assert!(doc.set_text("next"));
        assert!(doc.is_dirty());
    }

    #[test]
    fn save_writes_text_to_disk_publishes_event_and_marks_clean() {
        let dir = TestDir::new("save");
        let vfs = service();
        let events = Rc::new(RefCell::new(Vec::new()));
        let events_in_handler = Rc::clone(&events);
        let _subscription = vfs.subscribe(move |event| {
            events_in_handler.borrow_mut().push(event.clone());
        });

        let path = dir.path.join("main.rs");
        let mut doc = Document::new(path.clone(), "fn main() {}\n");
        let edited = "fn main() {\n    println!(\"hi\");\n}\n";
        assert!(doc.set_text(edited));
        assert!(doc.is_dirty());

        doc.save(&vfs).expect("保存成功");
        assert!(!doc.is_dirty());
        assert_eq!(doc.text(), edited);
        assert_eq!(
            std::fs::read_to_string(&path).expect("读取磁盘文件"),
            edited
        );
        assert_eq!(*events.borrow(), vec![VfsEvent::Changed { path }]);
    }

    #[test]
    fn save_failure_keeps_document_dirty_and_unchanged() {
        let dir = TestDir::new("save-fail");
        let vfs = service();
        let path = dir.path.join("missing-parent").join("child.txt");
        let mut doc = Document::new(path.clone(), "draft");

        assert!(doc.set_text("dirty draft"));
        let error = doc.save(&vfs).expect_err("父目录缺失应保存失败");
        match &error {
            DocumentError::Vfs(VfsError::Io { path: reported, .. }) => {
                assert_eq!(reported, &path);
            }
            other => panic!("应报 Vfs Io 错误，实际是 {other:?}"),
        }
        assert!(error.to_string().contains("child.txt"));
        assert!(doc.is_dirty());
        assert_eq!(doc.text(), "dirty draft");
        assert!(!doc.set_text("dirty draft"));
        assert!(!path.exists());
    }

    #[test]
    fn reload_from_replaces_text_and_clears_dirty() {
        let dir = TestDir::new("reload");
        let vfs = service();
        let path = dir.path.join("note.txt");
        std::fs::write(&path, "from disk\n").expect("写磁盘文件");

        let mut doc = Document::new(path.clone(), "old");
        assert!(doc.set_text("local edit"));
        assert!(doc.is_dirty());

        doc.reload_from(&vfs).expect("重载成功");
        assert_eq!(doc.text(), "from disk\n");
        assert!(!doc.is_dirty());
        assert!(!doc.set_text("from disk\n"));
    }

    #[test]
    fn reload_from_missing_file_keeps_document_state() {
        let dir = TestDir::new("reload-missing");
        let vfs = service();
        let path = dir.path.join("missing.txt");
        let mut doc = Document::new(path.clone(), "local");
        assert!(doc.set_text("changed"));
        assert!(doc.is_dirty());

        match doc.reload_from(&vfs) {
            Err(DocumentError::Vfs(VfsError::NotFound { path: reported })) => {
                assert_eq!(reported, path);
            }
            other => panic!("缺失文件应报 NotFound，实际是 {other:?}"),
        }
        assert_eq!(doc.text(), "changed");
        assert!(doc.is_dirty());
    }

    #[test]
    fn service_shares_document_handles_by_path_and_tracks_unsaved_global_guard() {
        let dir = TestDir::new("shared");
        let path = dir.path.join("main.rs");
        std::fs::write(&path, "fn main() {\n}\n").expect("写文件");
        let documents = DocumentService::new(service());

        let first = documents.open(&path).expect("首次打开");
        let second = documents.open(&path).expect("再次打开同路径");
        assert!(
            Rc::ptr_eq(&first, &second),
            "同一路径必须共享 Document 实例"
        );
        assert_eq!(documents.documents().len(), 1);
        assert!(!documents.has_unsaved_changes());

        assert!(
            documents
                .set_text(&path, "fn main() {\n    edited();\n}\n")
                .expect("编辑")
        );
        assert!(first.borrow().is_dirty());
        assert!(second.borrow().is_dirty());
        assert!(documents.has_unsaved_changes());
        assert_eq!(documents.unsaved_paths(), vec![path.clone()]);
        assert_eq!(first.borrow().version(), 2);

        documents.save(&path).expect("保存");
        assert!(!documents.has_unsaved_changes());
        assert!(documents.unsaved_paths().is_empty());
        assert!(documents.close(&path));
        assert!(!documents.close(&path));
        assert!(documents.get(&path).is_none());
    }

    #[test]
    fn service_detects_external_conflicts_and_supports_overwrite_or_reload() {
        let dir = TestDir::new("conflict");
        let path = dir.path.join("note.txt");
        std::fs::write(&path, "original\n").expect("写文件");
        let vfs = service();
        let documents = DocumentService::new(vfs.clone());
        documents.open(&path).expect("打开");
        documents.set_text(&path, "local edit\n").expect("本地编辑");

        vfs.write_text(&path, "external longer content\n")
            .expect("外部修改");
        assert!(matches!(
            documents.save(&path),
            Err(DocumentError::Conflict { .. })
        ));
        assert!(documents.has_unsaved_changes());

        documents.reload(&path).expect("重载外部内容");
        assert_eq!(
            documents.get(&path).unwrap().borrow().text(),
            "external longer content\n"
        );
        assert!(!documents.has_unsaved_changes());

        documents.set_text(&path, "overwrite me\n").expect("编辑");
        vfs.write_text(&path, "changed again externally\n")
            .expect("再次外部修改");
        documents.force_save(&path).expect("强制覆盖");
        assert_eq!(
            std::fs::read_to_string(&path).expect("磁盘内容"),
            "overwrite me\n"
        );
        assert!(!documents.has_unsaved_changes());
    }

    #[test]
    fn service_preserves_bom_and_line_endings_across_open_edit_save() {
        let dir = TestDir::new("format");
        let path = dir.path.join("crlf.txt");
        std::fs::write(&path, "\u{feff}a\r\nb\r\n").expect("写 BOM/CRLF 文件");
        let documents = DocumentService::new(service());
        let handle = documents.open(&path).expect("打开");
        {
            let doc = handle.borrow();
            assert_eq!(doc.encoding(), TextEncoding::Utf8Bom);
            assert_eq!(doc.line_ending(), LineEnding::CrLf);
            assert_eq!(doc.text(), "a\nb\n");
        }
        documents.set_text(&path, "a\nb\nc\n").expect("编辑");
        documents.save(&path).expect("保存");
        assert_eq!(
            std::fs::read_to_string(&path).expect("原始磁盘文本"),
            "\u{feff}a\r\nb\r\nc\r\n"
        );
    }

    #[test]
    fn service_rejects_binary_large_and_readonly_documents() {
        let dir = TestDir::new("limits");
        let binary = dir.path.join("binary.dat");
        std::fs::write(&binary, b"a\0b").expect("写二进制");
        let large = dir.path.join("large.txt");
        std::fs::write(&large, "0123456789").expect("写大文件");
        let documents = DocumentService::with_limits(service(), DocumentLimits::new(5));
        assert!(matches!(
            documents.open(&binary),
            Err(DocumentError::Binary { .. })
        ));
        assert!(matches!(
            documents.open(&large),
            Err(DocumentError::TooLarge {
                size: 10,
                limit: 5,
                ..
            })
        ));

        let path = dir.path.join("readonly.txt");
        std::fs::write(&path, "text").expect("写只读文件");
        let documents = DocumentService::new(service());
        let handle = documents.open(&path).expect("打开");
        handle.borrow_mut().set_readonly(true);
        assert!(matches!(
            documents.save(&path),
            Err(DocumentError::ReadOnly { .. })
        ));
    }

    #[test]
    fn service_publishes_versioned_document_events() {
        let dir = TestDir::new("events");
        let path = dir.path.join("a.txt");
        std::fs::write(&path, "one").expect("写文件");
        let documents = DocumentService::new(service());
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&events);
        let _subscription = documents.subscribe(move |event| log.borrow_mut().push(event.clone()));

        documents.open(&path).expect("打开");
        documents.set_text(&path, "two").expect("编辑");
        documents.save(&path).expect("保存");
        std::fs::write(&path, "three").expect("外部修改");
        documents.reload(&path).expect("重载");
        documents.close(&path);

        let kinds: Vec<_> = events
            .borrow()
            .iter()
            .map(|event| (event.kind.clone(), event.version))
            .collect();
        assert_eq!(
            kinds,
            vec![
                (DocumentEventKind::Opened, 1),
                (DocumentEventKind::Changed, 2),
                (DocumentEventKind::Saved, 3),
                (DocumentEventKind::Reloaded, 4),
                (DocumentEventKind::Closed, 4),
            ]
        );
        assert!(events.borrow().iter().all(|event| event.path == path));
    }
}
