//! Document 文档模型：持有路径、当前文本与上次保存文本，负责脏标记和保存/重载。

use std::fmt;
use std::path::{Path, PathBuf};

use crate::vfs::{VfsError, VfsService};

/// 文档操作失败的分类；目前只来自 VFS 读写。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentError {
    Vfs(VfsError),
}

impl fmt::Display for DocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vfs(error) => write!(f, "文档读写失败: {error}"),
        }
    }
}

impl std::error::Error for DocumentError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Vfs(error) => Some(error),
        }
    }
}

impl From<VfsError> for DocumentError {
    fn from(error: VfsError) -> Self {
        Self::Vfs(error)
    }
}

/// 单个文本文件的编辑模型；`text != saved_text` 即视为脏。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    path: PathBuf,
    name: String,
    text: String,
    saved_text: String,
}

impl Document {
    /// 以给定文本建立干净文档；`name` 取路径最后一段，无文件名时退回完整路径。
    pub fn new(path: impl Into<PathBuf>, text: impl Into<String>) -> Self {
        let path = path.into();
        let text = text.into();
        let name = match path.file_name() {
            Some(file_name) => file_name.to_string_lossy().into_owned(),
            None => path.to_string_lossy().into_owned(),
        };
        Self {
            path,
            name,
            saved_text: text.clone(),
            text,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// 当前文本与上次保存文本不同。
    pub fn is_dirty(&self) -> bool {
        self.text != self.saved_text
    }

    /// 替换当前文本；内容确有变化返回 `true`，相同内容返回 `false`。
    pub fn set_text(&mut self, text: impl Into<String>) -> bool {
        let text = text.into();
        if self.text == text {
            return false;
        }
        self.text = text;
        true
    }

    /// 把当前文本标记为已保存（不写盘）。
    pub fn mark_clean(&mut self) {
        self.saved_text.clone_from(&self.text);
    }

    /// 通过 VFS 写回磁盘；成功后清除脏标记，失败时文档保持脏且内容不变。
    pub fn save(&mut self, vfs: &VfsService) -> Result<(), DocumentError> {
        vfs.write_text(&self.path, &self.text)?;
        self.mark_clean();
        Ok(())
    }

    /// 通过 VFS 重新读取磁盘内容；成功后替换文本并视为干净，失败时文档不变。
    pub fn reload_from(&mut self, vfs: &VfsService) -> Result<(), DocumentError> {
        let text = vfs.read_text(&self.path)?;
        self.saved_text.clone_from(&text);
        self.text = text;
        Ok(())
    }
}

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
        assert_eq!(*events.borrow(), vec![VfsEvent::FileWritten { path }]);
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
}
