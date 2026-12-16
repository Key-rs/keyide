//! 编辑器标签会话：打开多个真实文件，每个标签一份平台 `Document` + GPUI `EditorState`。
//!
//! `EditorPanel` 只负责画；文档读写、脏标记同步、切换/关闭/保存都在这里。每个标签的
//! `EditorState` 常驻（切换标签不丢内容/光标/撤销栈）；`InputEvent::Change` 在前台同步文本到
//! `Document`，内容变化时 `cx.notify()` 让标签条重画脏点。

use std::path::{Path, PathBuf};

use gpui_kit::component::input::{EditorState, InputEvent};
use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window};
use keyide_platform::document::Document;
use keyide_platform::vfs::VfsService;

pub struct EditorTab {
    id: u64,
    document: Document,
    editor: Entity<EditorState>,
    _subscription: Subscription,
}

impl EditorTab {
    #[cfg(test)]
    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn editor(&self) -> &Entity<EditorState> {
        &self.editor
    }

    pub fn name(&self) -> &str {
        self.document.name()
    }

    pub fn path(&self) -> &Path {
        self.document.path()
    }

    pub fn is_dirty(&self) -> bool {
        self.document.is_dirty()
    }
}

pub struct EditorSession {
    next_id: u64,
    tabs: Vec<EditorTab>,
    active: Option<usize>,
}

impl EditorSession {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            next_id: 0,
            tabs: Vec::new(),
            active: None,
        }
    }

    pub fn tabs(&self) -> &[EditorTab] {
        &self.tabs
    }

    pub fn active_index(&self) -> Option<usize> {
        self.active
    }

    pub fn active_tab(&self) -> Option<&EditorTab> {
        self.active.and_then(|index| self.tabs.get(index))
    }

    pub fn has_dirty(&self) -> bool {
        self.tabs.iter().any(|tab| tab.document.is_dirty())
    }

    pub fn open_index(&self, path: &Path) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.document.path() == path)
    }

    /// 打开真实文本文件为活动标签；已打开则切回该标签。
    pub fn open_file(
        &mut self,
        path: &Path,
        vfs: &VfsService,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(index) = self.open_index(path) {
            self.active = Some(index);
            if let Some(tab) = self.tabs.get(index) {
                let editor = tab.editor.clone();
                editor.update(cx, |state, cx| state.focus(window, cx));
            }
            cx.notify();
            return Ok(());
        }
        let text = vfs.read_text(path).map_err(|err| err.to_string())?;
        let document = Document::new(path, text);
        let initial_text = document.text().to_string();
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .default_value(initial_text)
                .line_number(true)
                .folding(false)
                .soft_wrap(false)
        });
        let id = self.next_id;
        self.next_id += 1;
        let subscription = cx.subscribe(
            &editor,
            move |session: &mut EditorSession,
                  source: Entity<EditorState>,
                  event: &InputEvent,
                  cx: &mut Context<EditorSession>| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let text = source.read(cx).value().to_string();
                if let Some(tab) = session.tabs.iter_mut().find(|tab| tab.id == id)
                    && tab.document.set_text(text)
                {
                    cx.notify();
                }
            },
        );
        self.tabs.push(EditorTab {
            id,
            document,
            editor,
            _subscription: subscription,
        });
        self.active = Some(self.tabs.len() - 1);
        if let Some(tab) = self.tabs.last() {
            let editor = tab.editor.clone();
            editor.update(cx, |state, cx| state.focus(window, cx));
        }
        cx.notify();
        Ok(())
    }

    pub fn set_active(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.tabs.len() && self.active != Some(index) {
            self.active = Some(index);
            cx.notify();
        }
    }

    /// 把所有脏文档写回磁盘；每个脏文件返回一条结果（成功路径/失败原因）。
    pub fn save_all(
        &mut self,
        vfs: &VfsService,
        cx: &mut Context<Self>,
    ) -> Vec<Result<PathBuf, String>> {
        let mut results = Vec::new();
        let mut changed = false;
        for tab in &mut self.tabs {
            if !tab.document.is_dirty() {
                continue;
            }
            match tab.document.save(vfs) {
                Ok(()) => {
                    changed = true;
                    results.push(Ok(tab.document.path().to_path_buf()));
                }
                Err(err) => results.push(Err(format!("{}: {err}", tab.document.name()))),
            }
        }
        if changed {
            cx.notify();
        }
        results
    }

    pub fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        self.active = match self.active {
            None => None,
            Some(_) if self.tabs.is_empty() => None,
            Some(active) if active == index => Some(index.min(self.tabs.len() - 1)),
            Some(active) if active > index => Some(active - 1),
            Some(active) => Some(active),
        };
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if self.tabs.is_empty() && self.active.is_none() {
            return;
        }
        self.tabs.clear();
        self.active = None;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AnyWindowHandle, Context, IntoElement, Render, Styled as _, TestAppContext, Window, div,
        px, size,
    };
    use keyide_platform::Application;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "keyide-editor-session-{}-{tag}",
            std::process::id()
        ));
        if root.exists() {
            std::fs::remove_dir_all(&root).ok();
        }
        std::fs::create_dir_all(&root).expect("建测试目录");
        root
    }

    struct Host;
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }

    fn open_window(cx: &mut TestAppContext) -> AnyWindowHandle {
        cx.update(crate::app::init);
        cx.open_window(size(px(800.), px(600.)), |_, _| Host).into()
    }

    #[gpui_kit::test]
    fn opening_a_real_file_creates_a_clean_tab_and_saving_round_trips(cx: &mut TestAppContext) {
        let root = temp_root("open-save");
        let path = root.join("demo.txt");
        std::fs::write(&path, "first line\nsecond line\n").expect("写真实文件");
        let app = Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();

        let window = open_window(cx);
        let session = cx.update(|cx| cx.new(EditorSession::new));
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session
                    .open_file(&path, &vfs, window, cx)
                    .expect("打开文件");
            });
        })
        .expect("窗口更新");
        cx.read(|cx| {
            let session = session.read(cx);
            assert_eq!(session.tabs().len(), 1);
            assert_eq!(session.active_index(), Some(0));
            assert_eq!(session.tabs()[0].name(), "demo.txt");
            assert!(!session.tabs()[0].is_dirty());
            assert_eq!(
                session.tabs()[0].document().text(),
                "first line\nsecond line\n"
            );
        });

        let editor = cx.read(|cx| session.read(cx).tabs()[0].editor().clone());
        cx.update_window(window, |_, window, cx| {
            editor.update(cx, |state, cx| state.insert("third line\n", window, cx));
            window.render_frame(cx);
        })
        .expect("窗口更新");
        cx.read(|cx| {
            let session = session.read(cx);
            assert!(session.tabs()[0].is_dirty(), "编辑后 Document 必须变脏");
            assert_eq!(
                session.tabs()[0].document().text(),
                "third line\nfirst line\nsecond line\n"
            );
        });

        let results = cx.update(|cx| session.update(cx, |session, cx| session.save_all(&vfs, cx)));
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].as_ref().expect("保存成功"), &path);
        assert_eq!(
            std::fs::read_to_string(&path).expect("读回磁盘"),
            "third line\nfirst line\nsecond line\n"
        );
        cx.read(|cx| assert!(!session.read(cx).tabs()[0].is_dirty()));

        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn multiple_tabs_keep_independent_documents_and_close_adjusts_active(cx: &mut TestAppContext) {
        let root = temp_root("multi-tabs");
        let a = root.join("a.txt");
        let b = root.join("b.txt");
        std::fs::write(&a, "alpha\n").expect("写 a");
        std::fs::write(&b, "beta\n").expect("写 b");
        let app = Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();

        let window = open_window(cx);
        let session = cx.update(|cx| cx.new(EditorSession::new));
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                session.open_file(&a, &vfs, window, cx).expect("打开 a");
                session.open_file(&b, &vfs, window, cx).expect("打开 b");
                assert_eq!(session.tabs().len(), 2);
                assert_eq!(session.active_index(), Some(1));
                session.open_file(&a, &vfs, window, cx).expect("切回 a");
                assert_eq!(session.tabs().len(), 2);
                assert_eq!(session.active_index(), Some(0));
                session.set_active(1, cx);
                session.close_tab(1, cx);
                assert_eq!(session.tabs().len(), 1);
                assert_eq!(session.active_index(), Some(0));
                session.close_tab(0, cx);
                assert_eq!(session.tabs().len(), 0);
                assert_eq!(session.active_index(), None);
            });
        })
        .expect("窗口更新");
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn opening_a_non_text_or_missing_file_reports_an_error_and_adds_no_tab(
        cx: &mut TestAppContext,
    ) {
        let root = temp_root("errors");
        let binary = root.join("data.bin");
        std::fs::write(&binary, [0u8, 1, 2, 0]).expect("写二进制");
        let app = Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();

        let window = open_window(cx);
        let session = cx.update(|cx| cx.new(EditorSession::new));
        cx.update_window(window, |_, window, cx| {
            session.update(cx, |session, cx| {
                assert!(session.open_file(&binary, &vfs, window, cx).is_err());
                assert!(
                    session
                        .open_file(&root.join("missing.txt"), &vfs, window, cx)
                        .is_err()
                );
                assert!(session.tabs().is_empty());
            });
        })
        .expect("窗口更新");
        std::fs::remove_dir_all(&root).ok();
    }
}
