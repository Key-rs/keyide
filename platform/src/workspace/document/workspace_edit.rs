use std::collections::{BTreeSet, VecDeque};
use std::rc::Weak;

use super::*;
use crate::language::{TextEdit, WorkspaceEdit, apply_text_edits};
use crate::vfs::VirtualFileSystem;

const HISTORY_BYTES: usize = 32 * 1024 * 1024;
const HISTORY_STEPS: usize = 32;

/// The document identities and revisions observed before an asynchronous edit request.
/// For unversioned, unopened files we also reject a disk timestamp newer than the request.
#[derive(Clone)]
pub struct WorkspaceEditGuard {
    owner: Weak<DocumentServiceInner>,
    source: Option<PathBuf>,
    canonical_source: Option<PathBuf>,
    root: Option<PathBuf>,
    started: SystemTime,
    open: BTreeMap<PathBuf, (Weak<RefCell<Document>>, u64)>,
}

type OpenFiles = BTreeMap<PathBuf, Option<(PathBuf, DocumentHandle)>>;

fn resolve_open<'a>(
    open: &'a OpenFiles,
    path: &Path,
    canonical: &Path,
) -> Result<Option<&'a (PathBuf, DocumentHandle)>, WorkspaceEditError> {
    match open.get(canonical) {
        Some(None) => Err(invalid(
            path,
            "同一个文件已通过不同路径打开，请先关闭重复标签",
        )),
        entry => Ok(entry.and_then(Option::as_ref)),
    }
}

#[derive(Debug)]
pub enum WorkspaceEditError {
    Document(DocumentError),
    Invalid {
        path: PathBuf,
        reason: String,
    },
    Conflict(PathBuf),
    Rollback {
        cause: Box<WorkspaceEditError>,
        failures: Vec<(PathBuf, WorkspaceEditError)>,
    },
}

impl fmt::Display for WorkspaceEditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Document(error) => error.fmt(f),
            Self::Invalid { path, reason } => write!(f, "{}：{reason}", path.display()),
            Self::Conflict(path) => write!(
                f,
                "文件已变化或无法确认版本，请重新发起操作：{}",
                path.display()
            ),
            Self::Rollback { cause, failures } => {
                write!(f, "{cause}；以下文件未能恢复：")?;
                for (path, error) in failures {
                    write!(f, "\n{}：{error}", path.display())?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for WorkspaceEditError {}

impl From<DocumentError> for WorkspaceEditError {
    fn from(error: DocumentError) -> Self {
        Self::Document(error)
    }
}

impl From<VfsError> for WorkspaceEditError {
    fn from(error: VfsError) -> Self {
        Self::Document(error.into())
    }
}

fn invalid(path: &Path, reason: impl Into<String>) -> WorkspaceEditError {
    WorkspaceEditError::Invalid {
        path: path.to_path_buf(),
        reason: reason.into(),
    }
}

fn conflict(path: &Path) -> WorkspaceEditError {
    WorkspaceEditError::Conflict(path.to_path_buf())
}

struct RawChange {
    before: Rc<String>,
    after: Rc<String>,
}

struct Change {
    path: PathBuf,
    canonical: PathBuf,
    before: Buffer<Arc<String>>,
    after: Buffer<Arc<String>>,
    disk: Option<RawChange>,
}

impl Change {
    fn bytes(&self) -> usize {
        self.before.text.len()
            + self.after.text.len()
            + self
                .disk
                .as_ref()
                .map_or(0, |disk| disk.before.len() + disk.after.len())
    }
}

#[derive(Default)]
pub(super) struct History {
    changes: VecDeque<Vec<Change>>,
    bytes: usize,
}

impl History {
    fn push(&mut self, edits: Vec<Change>) {
        self.bytes += edits.iter().map(Change::bytes).sum::<usize>();
        self.changes.push_back(edits);
        while self.changes.len() > HISTORY_STEPS
            || (self.changes.len() > 1 && self.bytes > HISTORY_BYTES)
        {
            self.bytes -= self
                .changes
                .pop_front()
                .unwrap()
                .iter()
                .map(Change::bytes)
                .sum::<usize>();
        }
    }

    fn pop(&mut self) -> Option<Vec<Change>> {
        let result = self.changes.pop_back()?;
        self.bytes -= result.iter().map(Change::bytes).sum::<usize>();
        Some(result)
    }
}

// Prepared against the live state. Raw bytes are retained for exact rollback, including a BOM
// and mixed line endings. Memory is not changed until every disk replacement has succeeded.
struct PlannedFile {
    path: PathBuf,
    canonical: PathBuf,
    disk_before: Rc<String>,
    disk_after: Option<Rc<String>>,
    buffer: Option<(DocumentHandle, Buffer<Arc<String>>)>,
}

impl DocumentService {
    pub fn begin_workspace_edit(
        &self,
        root: Option<&Path>,
        source: &Path,
    ) -> Result<WorkspaceEditGuard, WorkspaceEditError> {
        let started = SystemTime::now();
        let fs = self.inner.vfs.file_system();
        let canonical_source = fs.canonical_path(source)?;
        let root = root.map(|root| fs.canonical_path(root)).transpose()?;
        let open = self.open_files(fs.as_ref());
        let Some((source_key, _)) = resolve_open(&open, source, &canonical_source)? else {
            return Err(DocumentError::NotOpen {
                path: source.to_path_buf(),
            }
            .into());
        };
        let source = source_key.clone();
        let open = open
            .into_iter()
            .filter_map(|(identity, entry)| {
                let (_, handle) = entry?;
                Some((
                    identity,
                    (Rc::downgrade(&handle), handle.borrow().version()),
                ))
            })
            .collect();
        Ok(WorkspaceEditGuard {
            owner: Rc::downgrade(&self.inner),
            source: Some(source),
            canonical_source: Some(canonical_source),
            root,
            started,
            open,
        })
    }

    /// A guard for explicit project-wide edits such as Replace in Files. It needs no
    /// open source document; targets are bounded by the project root and every open
    /// document revision observed at request time is retained for validation.
    pub fn begin_project_workspace_edit(
        &self,
        root: &Path,
    ) -> Result<WorkspaceEditGuard, WorkspaceEditError> {
        let started = SystemTime::now();
        let fs = self.inner.vfs.file_system();
        let canonical_root = fs.canonical_path(root)?;
        if !fs.is_dir(&canonical_root) {
            return Err(invalid(root, "工程根目录不存在"));
        }
        let open = self
            .open_files(fs.as_ref())
            .into_iter()
            .filter_map(|(identity, entry)| {
                let (_, handle) = entry?;
                Some((
                    identity,
                    (Rc::downgrade(&handle), handle.borrow().version()),
                ))
            })
            .collect();
        Ok(WorkspaceEditGuard {
            owner: Rc::downgrade(&self.inner),
            source: None,
            canonical_source: None,
            root: Some(canonical_root),
            started,
            open,
        })
    }

    /// Verify the request, preflight all edits, then publish changes as a single operation.
    /// Closed files are replaced individually; a failed write is compensated, not a filesystem
    /// transaction. Other processes can observe those individual replacements.
    pub fn apply_workspace_edit(
        &self,
        guard: &WorkspaceEditGuard,
        edit: &WorkspaceEdit,
    ) -> Result<usize, WorkspaceEditError> {
        let fs = self.inner.vfs.file_system();
        if !Weak::ptr_eq(&guard.owner, &Rc::downgrade(&self.inner)) {
            return Err(invalid(Path::new("."), "工作区编辑凭据不属于当前文档服务"));
        }
        let source_snapshot = match (&guard.source, &guard.canonical_source) {
            (Some(source), Some(canonical_source)) => {
                let source_handle = self.get(source).ok_or_else(|| conflict(source))?;
                if fs.canonical_path(source)? != *canonical_source {
                    return Err(conflict(source));
                }
                guard.verify_open(canonical_source, source, &source_handle)?;
                let (disk, metadata) = self.read_disk(source)?;
                verify_open_disk(source, &disk, &source_handle.borrow())?;
                Some((Rc::new(disk), metadata))
            }
            (None, None) => {
                let root = guard
                    .root
                    .as_ref()
                    .ok_or_else(|| invalid(Path::new("."), "工作区编辑凭据缺少工程范围"))?;
                if fs.canonical_path(root)? != *root || !fs.is_dir(root) {
                    return Err(invalid(root, "工程根目录已不可用"));
                }
                None
            }
            _ => return Err(invalid(Path::new("."), "工作区编辑凭据范围不完整")),
        };
        let open = self.open_files(fs.as_ref());

        let mut plans = Vec::with_capacity(edit.changes.len());
        let mut history = Vec::with_capacity(edit.changes.len());
        let mut targets = BTreeSet::new();
        let mut source_snapshot = source_snapshot;
        for change in &edit.changes {
            if change.edits.is_empty() {
                continue;
            }
            let canonical = fs.canonical_path(&change.path)?;
            if guard.canonical_source.as_ref() == Some(&canonical) {
                // The open source path may lie outside guard.root when it was supplied separately.
            } else if !guard
                .root
                .as_ref()
                .is_some_and(|root| canonical.starts_with(root))
            {
                return Err(invalid(&change.path, "不能修改工作区之外的文件"));
            }
            if !targets.insert(canonical.clone()) {
                return Err(invalid(&change.path, "同一文件在批量编辑中出现多次"));
            }
            let live = resolve_open(&open, &change.path, &canonical)?;
            let path = live.map_or_else(|| change.path.clone(), |(path, _)| path.clone());
            let (disk, metadata) = if guard.canonical_source.as_ref() == Some(&canonical) {
                source_snapshot.take().expect("unique edit target")
            } else {
                let (raw, metadata) = self.read_disk(&path)?;
                (Rc::new(raw), metadata)
            };
            if metadata.readonly {
                return Err(DocumentError::ReadOnly { path }.into());
            }
            let before = if let Some((_, handle)) = live {
                guard.verify_open(&canonical, &path, handle)?;
                let document = handle.borrow();
                let is_source = guard.canonical_source.as_ref() == Some(&canonical);
                if !is_source {
                    verify_open_disk(&path, &disk, &document)?;
                }
                if change
                    .version
                    .is_some_and(|expected| i64::try_from(document.version()) != Ok(expected))
                    || change
                        .base_fingerprint
                        .is_some_and(|expected| content_fingerprint(document.text()) != expected)
                    || (document.is_dirty()
                        && (change.disk_base
                            || (!is_source
                                && change.version.is_none()
                                && change.expected_text.is_none()
                                && change.base_fingerprint.is_none())))
                {
                    return Err(conflict(&path));
                }
                document.current.clone()
            } else {
                let before = Document::decoded(&path, &disk, false).current;
                if change.version.is_some()
                    || guard.open.contains_key(&canonical)
                    || !metadata
                        .modified
                        .is_some_and(|modified| modified <= guard.started)
                    || change
                        .base_fingerprint
                        .is_some_and(|expected| content_fingerprint(&before.text) != expected)
                {
                    return Err(conflict(&path));
                }
                before
            };
            if let Some(expected) = &change.expected_text
                && expected.as_str() != before.text.as_str()
                && normalize_line_endings(expected) != *before.text
            {
                return Err(conflict(&path));
            }

            let mut plan = PlannedFile {
                path: path.clone(),
                canonical: canonical.clone(),
                disk_before: disk,
                disk_after: None,
                buffer: None,
            };
            let (after, raw_change) = if let Some((_, handle)) = live {
                let text = edit_text(&path, before.text.as_str(), &change.edits, LineEnding::Lf)?;
                if *before.text == text {
                    if guard.canonical_source.as_ref() == Some(&canonical) {
                        source_snapshot = Some((plan.disk_before, metadata));
                    }
                    continue;
                }
                let after = Buffer {
                    text: Arc::new(text),
                    ..before.clone()
                };
                plan.buffer = Some((Rc::clone(handle), after.clone()));
                (after, None)
            } else {
                let (bom, body) = plan
                    .disk_before
                    .strip_prefix('\u{feff}')
                    .map_or(("", plan.disk_before.as_str()), |body| ("\u{feff}", body));
                let text = edit_text(&path, body, &change.edits, before.line_ending)?;
                if body == text {
                    continue;
                }
                let mut raw = String::with_capacity(bom.len() + text.len());
                raw.push_str(bom);
                raw.push_str(&text);
                let after = Document::decoded(&path, &raw, false).current;
                let raw = Rc::new(raw);
                plan.disk_after = Some(Rc::clone(&raw));
                (
                    after,
                    Some(RawChange {
                        before: Rc::clone(&plan.disk_before),
                        after: raw,
                    }),
                )
            };
            let bytes = plan
                .disk_after
                .as_ref()
                .map_or(after.text.len(), |raw| raw.len());
            if bytes as u64 > self.limits().max_file_bytes {
                return Err(DocumentError::TooLarge {
                    path,
                    size: bytes as u64,
                    limit: self.limits().max_file_bytes,
                }
                .into());
            }
            history.push(Change {
                path,
                canonical,
                before,
                after,
                disk: raw_change,
            });
            plans.push(plan);
        }
        if plans.is_empty() {
            return Ok(0);
        }
        if let (Some((raw, _)), Some(source), Some(canonical_source)) =
            (source_snapshot, &guard.source, &guard.canonical_source)
        {
            plans.push(PlannedFile {
                path: source.clone(),
                canonical: canonical_source.clone(),
                disk_before: raw,
                disk_after: None,
                buffer: None,
            });
        }
        self.commit_disk(fs.as_ref(), &plans)?;
        let count = history.len();
        self.inner.workspace_history.borrow_mut().push(history);
        self.commit_buffers(plans);
        Ok(count)
    }

    pub fn has_workspace_edit_to_undo(&self) -> bool {
        !self.inner.workspace_history.borrow().changes.is_empty()
    }

    /// Undo one entire workspace edit, without overwriting newer manual edits.
    pub fn undo_workspace_edit(&self) -> Result<usize, WorkspaceEditError> {
        let fs = self.inner.vfs.file_system();
        let open = self.open_files(fs.as_ref());
        let plans = {
            let history = self.inner.workspace_history.borrow();
            let Some(changes) = history.changes.back() else {
                return Ok(0);
            };
            let mut plans = Vec::with_capacity(changes.len());
            for change in changes {
                if fs.canonical_path(&change.path)? != change.canonical {
                    return Err(conflict(&change.path));
                }
                let live = resolve_open(&open, &change.path, &change.canonical)?;
                let path = live.map_or_else(|| change.path.clone(), |(path, _)| path.clone());
                let (disk, metadata) = self.read_disk(&path)?;
                if metadata.readonly {
                    return Err(DocumentError::ReadOnly { path }.into());
                }
                let disk_after = if let Some(saved) = &change.disk {
                    if disk != *saved.after {
                        return Err(conflict(&path));
                    }
                    Some(Rc::clone(&saved.before))
                } else if live.is_none() {
                    if Document::decoded(&path, &disk, false).current != change.after {
                        return Err(conflict(&path));
                    }
                    Some(Rc::new(change.before.disk_text()))
                } else {
                    None
                };
                let buffer = if let Some((_, handle)) = live {
                    let document = handle.borrow();
                    verify_open_disk(&path, &disk, &document)?;
                    if document.current != change.after {
                        return Err(conflict(&path));
                    }
                    drop(document);
                    Some((Rc::clone(handle), change.before.clone()))
                } else {
                    None
                };
                plans.push(PlannedFile {
                    path,
                    canonical: change.canonical.clone(),
                    disk_before: Rc::new(disk),
                    disk_after,
                    buffer,
                });
            }
            plans
        };
        self.commit_disk(fs.as_ref(), &plans)?;
        self.inner.workspace_history.borrow_mut().pop();
        let count = plans.len();
        self.commit_buffers(plans);
        Ok(count)
    }

    fn open_files(&self, fs: &dyn VirtualFileSystem) -> OpenFiles {
        let mut found = BTreeMap::new();
        for (path, handle) in self.inner.documents.borrow().iter() {
            // Missing files have no writable identity. They cannot be edit targets.
            if let Ok(identity) = fs.canonical_path(path) {
                found
                    .entry(identity)
                    .and_modify(|slot| *slot = None)
                    .or_insert_with(|| Some((path.clone(), Rc::clone(handle))));
            }
        }
        found
    }

    fn commit_disk(
        &self,
        fs: &dyn VirtualFileSystem,
        plans: &[PlannedFile],
    ) -> Result<(), WorkspaceEditError> {
        let mut written = Vec::new();
        let result = (|| {
            for plan in plans {
                let Some(after) = &plan.disk_after else {
                    continue;
                };
                verify_disk(fs, plan, &plan.disk_before)?;
                // Use the resolved destination so an alias cannot redirect a validated write.
                fs.write_text(&plan.canonical, after)?;
                written.push(plan);
            }
            for plan in plans {
                verify_disk(
                    fs,
                    plan,
                    plan.disk_after.as_ref().unwrap_or(&plan.disk_before),
                )?;
            }
            Ok(())
        })();
        let Err(cause) = result else {
            return Ok(());
        };
        let mut failures = Vec::new();
        for plan in written.into_iter().rev() {
            let result = (|| {
                verify_disk(fs, plan, plan.disk_after.as_ref().expect("written file"))?;
                fs.write_text(&plan.canonical, &plan.disk_before)?;
                Ok(())
            })();
            if let Err(error) = result {
                failures.push((plan.path.clone(), error));
            }
        }
        if failures.is_empty() {
            return Err(cause);
        }
        for (path, _) in &failures {
            self.inner.vfs.publish_content_change(path);
        }
        Err(WorkspaceEditError::Rollback {
            cause: Box::new(cause),
            failures,
        })
    }

    fn commit_buffers(&self, plans: Vec<PlannedFile>) {
        let mut documents = Vec::new();
        let mut disk_changes = Vec::new();
        for plan in plans {
            let wrote_disk = plan.disk_after.is_some();
            if let Some((handle, buffer)) = plan.buffer {
                let mut document = handle.borrow_mut();
                document.current = buffer;
                document.version = document.version.wrapping_add(1).max(1);
                if wrote_disk {
                    document.saved = document.current.clone();
                    document.recovered = false;
                    document.recovery_conflict = false;
                    let mut stamps = self.inner.stamps.borrow_mut();
                    if let Ok(metadata) = self.inner.vfs.metadata(&plan.path) {
                        stamps.insert(plan.path.clone(), DiskStamp::from_metadata(&metadata));
                    } else {
                        stamps.remove(&plan.path);
                    }
                }
                documents.push((plan.path.clone(), document.version(), handle.clone()));
            }
            if wrote_disk {
                disk_changes.push(plan.path);
            }
        }
        for (path, _, handle) in &documents {
            self.stage_document_recovery(path, &handle.borrow());
        }
        for path in disk_changes {
            self.inner.vfs.publish_content_change(&path);
        }
        for (path, version, _) in documents {
            self.emit(&path, version, DocumentEventKind::Changed);
        }
    }
}

impl WorkspaceEditGuard {
    fn verify_open(
        &self,
        canonical: &Path,
        path: &Path,
        handle: &DocumentHandle,
    ) -> Result<(), WorkspaceEditError> {
        if self.open.get(canonical).is_some_and(|(seen, version)| {
            Weak::ptr_eq(seen, &Rc::downgrade(handle)) && *version == handle.borrow().version()
        }) {
            Ok(())
        } else {
            Err(conflict(path))
        }
    }
}

fn verify_open_disk(path: &Path, raw: &str, document: &Document) -> Result<(), WorkspaceEditError> {
    if document.readonly {
        return Err(DocumentError::ReadOnly {
            path: path.to_path_buf(),
        }
        .into());
    }
    if document.recovery_conflict || document.saved != Document::decoded(path, raw, false).current {
        return Err(conflict(path));
    }
    Ok(())
}

fn verify_disk(
    fs: &dyn VirtualFileSystem,
    plan: &PlannedFile,
    expected: &str,
) -> Result<(), WorkspaceEditError> {
    if fs.canonical_path(&plan.path)? != plan.canonical
        || fs.metadata(&plan.canonical)?.size != expected.len() as u64
        || fs.read_text(&plan.canonical)? != expected
    {
        return Err(conflict(&plan.path));
    }
    Ok(())
}

fn edit_text(
    path: &Path,
    text: &str,
    edits: &[TextEdit],
    ending: LineEnding,
) -> Result<String, WorkspaceEditError> {
    let converted;
    let edits = if edits.iter().any(|edit| {
        edit.new_text.contains('\r') || (ending != LineEnding::Lf && edit.new_text.contains('\n'))
    }) {
        converted = edits
            .iter()
            .map(|edit| TextEdit {
                range: edit.range,
                new_text: ending.encode(&edit.new_text),
            })
            .collect::<Vec<_>>();
        &converted
    } else {
        edits
    };
    if edits.iter().any(|edit| edit.new_text.contains('\0')) {
        return Err(invalid(path, "文本编辑包含 NUL 字符"));
    }
    apply_text_edits(text, edits, None)
        .map(|(text, _)| text)
        .map_err(|error| invalid(path, error))
}

#[cfg(test)]
mod tests;
