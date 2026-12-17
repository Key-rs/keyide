//! VCS 产品运行时（P5）：按工程检测版本控制提供者，后台刷新状态与选中文件差异。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::Context;
use keyide_platform::application::Project;
use keyide_platform::diff::UnifiedDiff;
use keyide_platform::tasks::{TaskError, TaskHandle, TaskOutcome};
use keyide_platform::vcs::{self, VcsChange, VcsChangeList, VcsError, VcsProvider};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum VcsStatus {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed(String),
}

pub struct VcsRuntime {
    root: Option<PathBuf>,
    project: Option<Project>,
    provider: Option<Arc<dyn VcsProvider>>,
    status: VcsStatus,
    branch: Option<String>,
    changes: Vec<VcsChange>,
    selected: Option<PathBuf>,
    diff: UnifiedDiff,
    diff_text: String,
    diff_error: Option<String>,
    generation: u64,
    _status_task: Option<TaskHandle<VcsChangeList>>,
    _diff_task: Option<TaskHandle<String>>,
}

impl VcsRuntime {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            root: None,
            project: None,
            provider: None,
            status: VcsStatus::Idle,
            branch: None,
            changes: Vec::new(),
            selected: None,
            diff: UnifiedDiff::default(),
            diff_text: String::new(),
            diff_error: None,
            generation: 0,
            _status_task: None,
            _diff_task: None,
        }
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn provider_name(&self) -> Option<&'static str> {
        self.provider
            .as_ref()
            .map(|provider| provider.display_name())
    }

    pub fn status(&self) -> &VcsStatus {
        &self.status
    }

    pub fn branch(&self) -> Option<&str> {
        self.branch.as_deref()
    }

    pub fn changes(&self) -> &[VcsChange] {
        &self.changes
    }

    pub fn selected(&self) -> Option<&Path> {
        self.selected.as_deref()
    }

    pub fn diff(&self) -> &UnifiedDiff {
        &self.diff
    }

    #[allow(dead_code)]
    pub fn diff_text(&self) -> &str {
        &self.diff_text
    }

    pub fn diff_error(&self) -> Option<&str> {
        self.diff_error.as_deref()
    }

    /// 打开/切换工程：检测 VCS 提供者并在后台刷新状态。
    pub fn open_project(
        &mut self,
        root: Option<PathBuf>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        self.generation = self.generation.wrapping_add(1);
        self._status_task = None;
        self._diff_task = None;
        self.project = Some(project.clone());
        self.root = root.clone();
        self.branch = None;
        self.changes.clear();
        self.selected = None;
        self.diff = UnifiedDiff::default();
        self.diff_text.clear();
        self.diff_error = None;
        let Some(root) = root else {
            self.provider = None;
            self.status = VcsStatus::Idle;
            cx.notify();
            return;
        };
        self.provider = vcs::detect(project.application(), &root);
        if self.provider.is_none() {
            self.status = VcsStatus::Idle;
            cx.notify();
            return;
        }
        self.status = VcsStatus::Loading;
        self.spawn_status(root, cx);
        cx.notify();
    }

    /// 手动刷新状态入口：保存后/刷新按钮触发；保留选中文件并重读其 unified diff。
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if self.provider.is_none() {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        self._status_task = None;
        self._diff_task = None;
        self.status = VcsStatus::Loading;
        self.spawn_status(root, cx);
        cx.notify();
    }

    fn spawn_status(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        let (Some(project), Some(provider)) = (self.project.clone(), self.provider.clone()) else {
            return;
        };
        let generation = self.generation;
        let tasks = project.application().tasks();
        let weak = cx.weak_entity();
        let handle = tasks.spawn_with_completion(
            cx,
            "读取版本控制状态",
            move |cancel, progress| async move {
                progress.set_stage("读取版本控制状态");
                provider
                    .status(&root, &cancel)
                    .map_err(|error| match error {
                        VcsError::Cancelled => TaskError::Cancelled,
                        VcsError::Failed(message) => TaskError::Failed(message),
                    })
            },
            move |app, result, outcome| {
                let result = result.cloned();
                let failure = match outcome {
                    TaskOutcome::Failed(message) => Some(message.clone()),
                    _ => None,
                };
                let _ = weak.update(app, |runtime, cx| {
                    if runtime.generation != generation {
                        return;
                    }
                    match result {
                        Some(list) => {
                            runtime.branch = list.branch;
                            runtime.changes = list.changes;
                            runtime.status = VcsStatus::Ready;
                            let selected = runtime.selected.clone();
                            let selected_still_changed =
                                selected.as_ref().is_some_and(|selected| {
                                    runtime
                                        .changes
                                        .iter()
                                        .any(|change| &change.path == selected)
                                });
                            if !selected_still_changed {
                                runtime.selected = None;
                                runtime.diff = UnifiedDiff::default();
                                runtime.diff_text.clear();
                                runtime.diff_error = None;
                            } else if let Some(selected) = selected {
                                runtime.select_file(&selected, cx);
                            }
                        }
                        None => {
                            runtime.status = match failure {
                                Some(message) => VcsStatus::Failed(message),
                                None => VcsStatus::Idle,
                            };
                        }
                    }
                    cx.notify();
                });
            },
        );
        self._status_task = Some(handle);
    }

    /// 选中变更文件并在后台读取 unified diff；Diff 面板 observe 本实体。
    pub fn select_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.selected = Some(path.to_path_buf());
        self.diff = UnifiedDiff::default();
        self.diff_text.clear();
        self.diff_error = None;
        cx.notify();
        let (Some(project), Some(provider), Some(root)) = (
            self.project.clone(),
            self.provider.clone(),
            self.root.clone(),
        ) else {
            return;
        };
        let generation = self.generation;
        let selected_path = path.to_path_buf();
        let requested = selected_path.clone();
        let tasks = project.application().tasks();
        let weak = cx.weak_entity();
        let handle = tasks.spawn_with_completion(
            cx,
            "读取文件差异",
            move |cancel, progress| {
                let requested = requested.clone();
                async move {
                    progress.set_stage("读取文件差异");
                    provider
                        .diff(&root, &requested, &cancel)
                        .map_err(|error| match error {
                            VcsError::Cancelled => TaskError::Cancelled,
                            VcsError::Failed(message) => TaskError::Failed(message),
                        })
                }
            },
            move |app, result, outcome| {
                let text = result.cloned();
                let failure = match outcome {
                    TaskOutcome::Failed(message) => Some(message.clone()),
                    _ => None,
                };
                let _ = weak.update(app, |runtime, cx| {
                    if runtime.generation != generation
                        || runtime.selected.as_deref() != Some(selected_path.as_path())
                    {
                        return;
                    }
                    match text {
                        Some(text) => {
                            runtime.diff = UnifiedDiff::parse(&text);
                            runtime.diff_text = text;
                            runtime.diff_error = None;
                        }
                        None => {
                            runtime.diff = UnifiedDiff::default();
                            runtime.diff_text.clear();
                            runtime.diff_error = failure;
                        }
                    }
                    cx.notify();
                });
            },
        );
        self._diff_task = Some(handle);
    }
}

/// 供面板显示：把绝对路径相对工程根缩短。
pub(crate) fn relative_display(root: Option<&Path>, path: &Path) -> String {
    let Some(root) = root else {
        return path.display().to_string();
    };
    let Ok(relative) = path.strip_prefix(root) else {
        return path.display().to_string();
    };
    relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests;
