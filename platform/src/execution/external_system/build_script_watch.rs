use std::path::{Path, PathBuf};

use futures::StreamExt;
use futures::channel::mpsc;
use notify::event::ModifyKind;
use notify::{Config, Event, EventKind, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};

/// 递归监听工程内匹配谓词的路径变化。监听器随此值销毁，不触发导入或执行命令。
pub struct BuildScriptWatch {
    _watcher: RecommendedWatcher,
    paths: mpsc::UnboundedReceiver<PathBuf>,
}

impl BuildScriptWatch {
    /// 开始监听工程；谓词接收绝对路径，也可能收到已删除或被重命名的原路径。
    pub fn new(root: &Path, filter: fn(&Path) -> bool) -> Result<Self, String> {
        let root = std::path::absolute(root)
            .map_err(|err| format!("无法解析工程路径 {}: {err}", root.display()))?;
        let watched_root = root.clone();
        let (sender, paths) = mpsc::unbounded();
        let config = Config::default()
            .with_follow_symlinks(false)
            .with_event_kinds(
                EventKindMask::CREATE
                    | EventKindMask::REMOVE
                    | EventKindMask::MODIFY_DATA
                    | EventKindMask::MODIFY_NAME,
            );
        let mut watcher = RecommendedWatcher::new(
            move |result: notify::Result<Event>| {
                let event = match result {
                    Ok(event) => event,
                    Err(err) => {
                        crate::debug_log::warn(format!(
                            "构建脚本监听出错 ({}): {err}",
                            watched_root.display()
                        ));
                        return;
                    }
                };
                if event.need_rescan() {
                    // 监听器只转发已知路径，不能把丢失的事件当成真实变化。
                    crate::debug_log::warn(format!(
                        "构建脚本监听可能丢失事件 ({})，请手动同步工程",
                        watched_root.display()
                    ));
                }
                for path in changed_paths(&watched_root, filter, event) {
                    if sender.unbounded_send(path).is_err() {
                        break;
                    }
                }
            },
            config,
        )
        .map_err(|err| format!("无法创建构建脚本监听器 ({}): {err}", root.display()))?;
        watcher
            .watch(&root, RecursiveMode::Recursive)
            .map_err(|err| format!("无法监听工程目录 {}: {err}", root.display()))?;
        Ok(Self {
            _watcher: watcher,
            paths,
        })
    }

    /// 等待下一个变化路径；监听通道关闭时返回 `None`。
    pub async fn next(&mut self) -> Option<PathBuf> {
        self.paths.next().await
    }
}

fn changed_paths(
    root: &Path,
    filter: fn(&Path) -> bool,
    event: Event,
) -> impl Iterator<Item = PathBuf> {
    // Windows 的原生监听器不细分修改类型，文件写入也报告为 Modify(Any)。
    let changed = matches!(
        event.kind,
        EventKind::Create(_)
            | EventKind::Remove(_)
            | EventKind::Modify(
                ModifyKind::Data(_) | ModifyKind::Name(_) | ModifyKind::Any | ModifyKind::Other
            )
    );
    // 重命名的两个端点分别判断，保留事件给出的顺序。
    event
        .paths
        .into_iter()
        .filter(move |path| changed && path != root && path.starts_with(root) && filter(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{AccessKind, MetadataKind, RenameMode};

    #[test]
    fn rename_checks_each_path_and_rejects_paths_outside_the_project() {
        let root = Path::new("project");
        let old = root.join("old.cfg");
        let new = root.join("nested/new.cfg");
        let outside = PathBuf::from("project-other/outside.cfg");
        let kind = EventKind::Modify(ModifyKind::Name(RenameMode::Both));
        let filter = |path: &Path| path.extension().is_some_and(|ext| ext == "cfg");

        let inside = Event::new(kind).add_path(old.clone()).add_path(new.clone());
        assert_eq!(
            changed_paths(root, filter, inside).collect::<Vec<_>>(),
            [old, new.clone()]
        );

        let moved_in = Event::new(kind).add_path(outside).add_path(new.clone());
        assert_eq!(
            changed_paths(root, filter, moved_in).collect::<Vec<_>>(),
            [new]
        );
    }

    #[test]
    fn metadata_and_access_are_not_script_changes() {
        let root = Path::new("project");
        for kind in [
            EventKind::Modify(ModifyKind::Metadata(MetadataKind::WriteTime)),
            EventKind::Access(AccessKind::Any),
        ] {
            let event = Event::new(kind).add_path(root.join("build.cfg"));
            assert_eq!(changed_paths(root, |_| true, event).next(), None);
        }
    }
}
