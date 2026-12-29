use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

use super::Buffer;
use keyide_base::atomic_file::atomic_write;

const VERSION: u32 = 1;
const LOCK_FILE: &str = "owner.lock";
const WRITE_INTERVAL: Duration = Duration::from_millis(250);

type Snapshot = Draft<Arc<String>>;
type BufferPair = (Buffer<Arc<String>>, Buffer<Arc<String>>);

#[derive(Deserialize, Serialize)]
struct Draft<T> {
    version: u32,
    path: PathBuf,
    base: Buffer<T>,
    edit: Buffer<T>,
}

// A lease excludes live owners (including other IDE processes) from recovery. Keep the lease
// while retaining any old slot, not just while reading its contents.
struct Journal {
    dir: PathBuf,
    lease: Option<File>,
    created_here: bool,
}

impl Drop for Journal {
    fn drop(&mut self) {
        // Only the writer that created a directory can prune it. A scanner may have found a
        // new directory between creation of its lock file and acquisition of the first lease.
        if self.created_here
            && fs::read_dir(&self.dir).is_ok_and(|mut files| {
                files.all(|entry| entry.is_ok_and(|entry| entry.file_name() == LOCK_FILE))
            })
        {
            drop(self.lease.take());
            let _ = fs::remove_file(self.dir.join(LOCK_FILE));
            let _ = fs::remove_dir(&self.dir);
        }
    }
}

impl Journal {
    fn create(root: &Path) -> io::Result<Arc<Self>> {
        fs::create_dir_all(root)?;
        let dir = tempfile::Builder::new()
            .prefix("session-")
            .tempdir_in(root)?;
        let lease = File::create_new(dir.path().join(LOCK_FILE))?;
        lease.lock()?;
        Ok(Arc::new(Self {
            dir: dir.keep(),
            lease: Some(lease),
            created_here: true,
        }))
    }

    fn open_abandoned(dir: PathBuf) -> Option<Arc<Self>> {
        let lease = File::options()
            .read(true)
            .write(true)
            .open(dir.join(LOCK_FILE))
            .ok()?;
        lease.try_lock().ok()?;
        Some(Arc::new(Self {
            dir,
            lease: Some(lease),
            created_here: false,
        }))
    }
}

#[derive(Clone)]
struct Slot {
    path: PathBuf,
    _journal: Arc<Journal>,
}

struct Entry {
    draft: Snapshot,
    slot: Option<Slot>,
}

pub(super) struct RecoveryStore {
    root: PathBuf,
    entries: std::cell::OnceCell<std::cell::RefCell<BTreeMap<PathBuf, Entry>>>,
    writer: std::cell::OnceCell<Writer>,
}

impl RecoveryStore {
    pub(super) fn new(root: PathBuf) -> Self {
        Self {
            root,
            entries: Default::default(),
            writer: Default::default(),
        }
    }

    fn entries(&self) -> &std::cell::RefCell<BTreeMap<PathBuf, Entry>> {
        self.entries
            .get_or_init(|| std::cell::RefCell::new(abandoned_entries(&self.root)))
    }

    pub(super) fn paths(&self) -> Vec<PathBuf> {
        self.entries().borrow().keys().cloned().collect()
    }

    pub(super) fn get(&self, path: &Path) -> Option<BufferPair> {
        self.entries()
            .borrow()
            .get(path)
            .map(|entry| (entry.draft.base.clone(), entry.draft.edit.clone()))
    }

    pub(super) fn stage(
        &self,
        path: &Path,
        base: &Buffer<Arc<String>>,
        edit: &Buffer<Arc<String>>,
    ) -> io::Result<()> {
        let mut entries = self.entries().borrow_mut();
        let entry = entries.entry(path.to_path_buf()).or_insert_with(|| Entry {
            draft: Draft {
                version: VERSION,
                path: path.to_path_buf(),
                base: base.clone(),
                edit: edit.clone(),
            },
            slot: None,
        });
        entry.draft.base = base.clone();
        entry.draft.edit = edit.clone();
        let draft = Draft {
            version: VERSION,
            path: path.to_path_buf(),
            base: base.clone(),
            edit: edit.clone(),
        };
        let slot = entry.slot.clone();
        drop(entries);
        self.writer()?.enqueue(
            path,
            Job {
                draft: Some(draft),
                slot,
                ack: None,
            },
        );
        Ok(())
    }

    pub(super) fn remove(&self, path: &Path) -> io::Result<()> {
        let Some(slot) = self
            .entries()
            .borrow()
            .get(path)
            .map(|entry| entry.slot.clone())
        else {
            return Ok(());
        };
        let (sender, receiver) = mpsc::sync_channel(1);
        self.writer()?.enqueue(
            path,
            Job {
                draft: None,
                slot,
                ack: Some(sender),
            },
        );
        receiver.recv().map_err(io::Error::other)??;
        self.entries().borrow_mut().remove(path);
        Ok(())
    }

    fn writer(&self) -> io::Result<&Writer> {
        if let Some(writer) = self.writer.get() {
            return Ok(writer);
        }
        let writer = Writer::new(self.root.clone())?;
        Ok(self.writer.get_or_init(|| writer))
    }

    pub(super) fn has_abandoned_drafts(root: &Path) -> bool {
        journal_dirs(root).any(|dir| {
            Journal::open_abandoned(dir).is_some_and(|journal| {
                draft_files(&journal.dir).any(|path| read_draft(&path).is_ok())
            })
        })
    }
}

fn journal_dirs(root: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            (entry.file_name().to_string_lossy().starts_with("session-")
                && entry.file_type().ok()?.is_dir())
            .then(|| entry.path())
        })
}

fn draft_files(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir).into_iter().flatten().filter_map(|entry| {
        let entry = entry.ok()?;
        let path = entry.path();
        (entry.file_type().ok()?.is_file() && path.extension().is_some_and(|ext| ext == "draft"))
            .then_some(path)
    })
}

fn read_draft(path: &Path) -> io::Result<Draft<String>> {
    let file = io::BufReader::new(File::open(path)?);
    let draft: Draft<String> = serde_json::from_reader(file)?;
    if draft.version != VERSION || !draft.path.is_absolute() {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "unknown recovery snapshot format",
        ));
    }
    Ok(draft)
}

fn abandoned_entries(root: &Path) -> BTreeMap<PathBuf, Entry> {
    let mut entries = BTreeMap::<PathBuf, (SystemTime, Entry)>::new();
    for dir in journal_dirs(root) {
        let Some(journal) = Journal::open_abandoned(dir) else {
            continue;
        };
        for file in draft_files(&journal.dir) {
            let draft = match read_draft(&file) {
                Ok(draft) => draft,
                Err(error) => {
                    crate::debug_log::warn(format!("无法读取恢复草稿 {}: {error}", file.display()));
                    continue;
                }
            };
            let modified = fs::metadata(&file)
                .and_then(|attr| attr.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            if entries
                .get(&draft.path)
                .is_some_and(|(seen, _)| *seen >= modified)
            {
                continue;
            }
            entries.insert(
                draft.path.clone(),
                (
                    modified,
                    Entry {
                        draft: Draft {
                            version: VERSION,
                            path: draft.path,
                            base: draft.base.map(Arc::new),
                            edit: draft.edit.map(Arc::new),
                        },
                        slot: Some(Slot {
                            path: file,
                            _journal: Arc::clone(&journal),
                        }),
                    },
                ),
            );
        }
    }
    entries
        .into_iter()
        .map(|(path, (_, entry))| (path, entry))
        .collect()
}

struct Job {
    draft: Option<Snapshot>,
    slot: Option<Slot>,
    ack: Option<mpsc::SyncSender<io::Result<()>>>,
}

#[derive(Default)]
struct Queue {
    pending: BTreeMap<PathBuf, Job>,
    stopping: bool,
}

struct Writer {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    fn new(root: PathBuf) -> io::Result<Self> {
        let queue = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let shared = Arc::clone(&queue);
        let thread = thread::Builder::new()
            .name("document-recovery".into())
            .spawn(move || {
                write_loop(&root, &shared);
            })?;
        Ok(Self {
            queue,
            thread: Some(thread),
        })
    }

    fn enqueue(&self, path: &Path, job: Job) {
        let (mutex, wake) = &*self.queue;
        mutex
            .lock()
            .unwrap()
            .pending
            .insert(path.to_path_buf(), job);
        wake.notify_one();
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        let (mutex, wake) = &*self.queue;
        mutex.lock().unwrap().stopping = true;
        wake.notify_one();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn write_loop(root: &Path, (mutex, wake): &(Mutex<Queue>, Condvar)) {
    let mut journal = None;
    let mut next_id = 0u64;
    let mut slots = BTreeMap::new();
    let mut next_write = Instant::now();
    loop {
        let mut queue = mutex.lock().unwrap();
        while !queue.stopping && queue.pending.is_empty() {
            queue = wake.wait(queue).unwrap();
        }
        if queue.stopping && queue.pending.is_empty() {
            return;
        }
        while !queue.stopping && !queue.pending.values().any(|job| job.ack.is_some()) {
            let wait = next_write.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                break;
            }
            queue = wake.wait_timeout(queue, wait).unwrap().0;
        }
        let pending = std::mem::take(&mut queue.pending);
        drop(queue);
        for (path, job) in pending {
            let result = if let Some(draft) = job.draft {
                let slot = match slots.entry(path.clone()) {
                    std::collections::btree_map::Entry::Occupied(entry) => Ok(entry.into_mut()),
                    std::collections::btree_map::Entry::Vacant(entry) => match job.slot {
                        Some(slot) => Ok(entry.insert(slot)),
                        None => {
                            let owner = match &journal {
                                Some(owner) => Ok(Arc::clone(owner)),
                                None => Journal::create(root)
                                    .inspect(|owner| journal = Some(Arc::clone(owner))),
                            };
                            owner.map(|owner| {
                                next_id += 1;
                                entry.insert(Slot {
                                    path: owner.dir.join(format!("{next_id}.draft")),
                                    _journal: owner,
                                })
                            })
                        }
                    },
                };
                slot.and_then(|slot| {
                    atomic_write(&slot.path, |file| {
                        let borrowed = Draft {
                            version: VERSION,
                            path: draft.path,
                            base: draft.base.as_text(),
                            edit: draft.edit.as_text(),
                        };
                        serde_json::to_writer(file, &borrowed).map_err(io::Error::from)
                    })
                })
            } else if let Some(slot) = slots.get(&path).or(job.slot.as_ref()) {
                match fs::remove_file(&slot.path) {
                    Ok(()) => {
                        slots.remove(&path);
                        Ok(())
                    }
                    Err(error) if error.kind() == ErrorKind::NotFound => {
                        slots.remove(&path);
                        Ok(())
                    }
                    Err(error) => Err(error),
                }
            } else {
                Ok(())
            };
            if let Some(ack) = job.ack {
                let _ = ack.send(result);
            } else if let Err(error) = result {
                crate::debug_log::warn(format!("无法保存 {} 的恢复草稿: {error}", path.display()));
            }
        }
        next_write = Instant::now() + WRITE_INTERVAL;
    }
}
