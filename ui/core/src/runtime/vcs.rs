//! VCS 产品运行时（INF-P1.4a）：按工程 VCS 根映射检测提供者，后台刷新状态/差异，
//! 维护本地变更列表与包含状态，并执行提交/暂存/取消暂存/回滚操作。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::kit::Context;
use crate::runtime::TaskServiceGpuiExt as _;
use keyide_platform::application::Project;
use keyide_platform::diff::external::{
    ExternalDiffSession, ExternalDiffSettings, ExternalToolKind,
};
use keyide_platform::diff::{
    DiffContentRequest, DiffError, DiffRequest, DiffResult, TextDiffOptions,
};
use keyide_platform::file_types::FileTypeRegistry;
use keyide_platform::tasks::{TaskError, TaskHandle, TaskOutcome};
use keyide_platform::vcs::{
    self, ChangeListManager, CommitRequest, CommitResult, FileStatus, LocalChangeList,
    VcsCapabilities, VcsChange, VcsChangeList, VcsError, VcsProvider, VcsRootMap,
};

use super::run::{ProjectExecutionTasks, restricted_execution};

const DEFAULT_CHANGE_LIST_NAME: &str = "更改";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum VcsStatus {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VcsOperation {
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CommitOutcome {
    commit: CommitResult,
    push_error: Option<String>,
}

#[derive(Clone)]
struct DiffFetch {
    unified: String,
    structured: Option<DiffResult>,
}

pub struct VcsRuntime {
    root: Option<PathBuf>,
    project: Option<Project>,
    tasks: Option<ProjectExecutionTasks>,
    binding_generation: u64,
    provider: Option<Arc<dyn VcsProvider>>,
    root_map: Option<VcsRootMap>,
    status: VcsStatus,
    change_lists: ChangeListManager,
    selected: Option<PathBuf>,
    diff: keyide_platform::diff::UnifiedDiff,
    diff_result: Option<DiffResult>,
    diff_text: String,
    diff_error: Option<String>,
    generation: u64,
    amend: bool,
    operation: Option<VcsOperation>,
    operation_error: Option<String>,
    last_commit: Option<CommitResult>,
    commit_serial: u64,
    _status_task: Option<TaskHandle<VcsChangeList>>,
    _diff_task: Option<TaskHandle<DiffFetch>>,
    external_diff_tasks: Vec<TaskHandle<()>>,
    _commit_task: Option<TaskHandle<CommitOutcome>>,
    _unit_task: Option<TaskHandle<()>>,
}

impl VcsRuntime {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            root: None,
            project: None,
            tasks: None,
            binding_generation: 0,
            provider: None,
            root_map: None,
            status: VcsStatus::Idle,
            change_lists: ChangeListManager::new(PathBuf::new(), DEFAULT_CHANGE_LIST_NAME),
            selected: None,
            diff: keyide_platform::diff::UnifiedDiff::default(),
            diff_result: None,
            diff_text: String::new(),
            diff_error: None,
            generation: 0,
            amend: false,
            operation: None,
            operation_error: None,
            last_commit: None,
            commit_serial: 0,
            _status_task: None,
            _diff_task: None,
            external_diff_tasks: Vec::new(),
            _commit_task: None,
            _unit_task: None,
        }
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// 当前工程的设置服务（供提交面板读取真实设置项，如提交后是否清空消息）。
    pub fn settings(&self) -> Option<&keyide_platform::settings::SettingsService> {
        self.project.as_ref().map(Project::settings_service)
    }

    pub fn provider_name(&self) -> Option<&'static str> {
        self.provider
            .as_ref()
            .map(|provider| provider.display_name())
    }

    pub fn capabilities(&self) -> VcsCapabilities {
        self.provider
            .as_ref()
            .map(|provider| provider.capabilities())
            .unwrap_or_default()
    }

    #[allow(dead_code)] // INF-P1.4b/c 根映射查询与契约测试入口
    pub fn root_map(&self) -> Option<&VcsRootMap> {
        self.root_map.as_ref()
    }

    pub fn status(&self) -> &VcsStatus {
        &self.status
    }

    pub fn branch(&self) -> Option<&str> {
        self.change_lists.branch()
    }

    pub fn changes(&self) -> &[VcsChange] {
        self.change_lists.changes()
    }

    #[allow(dead_code)] // 跨变更列表聚合查询供 P1.4b/c 与测试使用
    pub fn all_changes(&self) -> Vec<VcsChange> {
        self.change_lists.all_changes()
    }

    #[allow(dead_code)] // 多变更列表模型查询供 P1.4b/c 与测试使用
    pub fn change_lists(&self) -> &ChangeListManager {
        &self.change_lists
    }

    pub fn lists(&self) -> &[LocalChangeList] {
        self.change_lists.lists()
    }

    #[allow(dead_code)] // 活动变更列表查询供 P1.4b/c 与测试使用
    pub fn active_list_id(&self) -> &str {
        self.change_lists.active_list_id()
    }

    #[allow(dead_code)] // 包含状态查询供面板/测试使用（UI 主要走 included_paths）
    pub fn is_included(&self, path: &Path) -> bool {
        self.change_lists.is_included(path)
    }

    pub fn included_paths(&self) -> Vec<PathBuf> {
        self.change_lists.included_paths()
    }

    pub fn included_changes(&self) -> Vec<VcsChange> {
        self.change_lists.included_changes()
    }

    pub fn selected(&self) -> Option<&Path> {
        self.selected.as_deref()
    }

    pub fn diff(&self) -> &keyide_platform::diff::UnifiedDiff {
        &self.diff
    }

    /// 平台 DiffService 产出的结构化并排差异（左侧修订 + 右侧工作区）。
    pub fn diff_result(&self) -> Option<&DiffResult> {
        self.diff_result.as_ref()
    }

    #[allow(dead_code)]
    pub fn diff_text(&self) -> &str {
        &self.diff_text
    }

    pub fn diff_error(&self) -> Option<&str> {
        self.diff_error.as_deref()
    }

    pub fn amend(&self) -> bool {
        self.amend
    }

    pub fn set_amend(&mut self, amend: bool, cx: &mut Context<Self>) {
        if self.amend != amend {
            self.amend = amend;
            cx.notify();
        }
    }

    pub fn operation(&self) -> Option<&VcsOperation> {
        self.operation.as_ref()
    }

    pub fn is_busy(&self) -> bool {
        self.operation.is_some()
    }

    pub fn operation_error(&self) -> Option<&str> {
        self.operation_error.as_deref()
    }

    pub fn last_commit(&self) -> Option<&CommitResult> {
        self.last_commit.as_ref()
    }

    pub fn commit_serial(&self) -> u64 {
        self.commit_serial
    }

    pub fn clear_operation_error(&mut self, cx: &mut Context<Self>) {
        if self.operation_error.take().is_some() {
            cx.notify();
        }
    }

    /// 打开/切换工程：按根映射检测 VCS 提供者并在后台刷新状态。
    pub fn open_project(
        &mut self,
        root: Option<PathBuf>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        self.binding_generation = self.binding_generation.wrapping_add(1);
        self.generation = self.generation.wrapping_add(1);
        self._status_task = None;
        self._diff_task = None;
        self.external_diff_tasks.clear();
        self._commit_task = None;
        self._unit_task = None;
        if self.project.as_ref().map(Project::id) != Some(project.id()) {
            self.tasks = project
                .is_folder()
                .then(|| ProjectExecutionTasks::new(project, "版本控制"));
        }
        self.project = Some(project.clone());
        let root = root.and_then(|_| project.root().map(Path::to_path_buf));
        self.root = root.clone();
        self.change_lists =
            ChangeListManager::new(root.clone().unwrap_or_default(), DEFAULT_CHANGE_LIST_NAME);
        self.selected = None;
        self.diff = keyide_platform::diff::UnifiedDiff::default();
        self.diff_result = None;
        self.diff_text.clear();
        self.diff_error = None;
        self.amend = false;
        self.operation = None;
        self.operation_error = None;
        self.last_commit = None;
        self.root_map = None;
        self.provider = None;
        if let Some(message) = restricted_execution(project) {
            self.status = VcsStatus::Failed(message.to_string());
            cx.notify();
            return;
        }
        let Some(root) = root else {
            self.status = VcsStatus::Idle;
            cx.notify();
            return;
        };
        let content_roots: Vec<PathBuf> = project
            .model()
            .workspace()
            .snapshot
            .modules
            .iter()
            .flat_map(|module| {
                module
                    .content_roots
                    .iter()
                    .map(|content_root| content_root.path.clone())
            })
            .collect();
        let map = VcsRootMap::detect_for_roots(project.application(), &root, &content_roots);
        let provider = map.provider_for(&root).and_then(|provider_id| {
            vcs::providers(project.application())
                .into_iter()
                .find(|provider| provider.id() == provider_id)
        });
        self.root_map = Some(map);
        self.provider = provider;
        if self.provider.is_none() {
            self.status = VcsStatus::Idle;
            cx.notify();
            return;
        }
        self.status = VcsStatus::Loading;
        self.spawn_status(root, cx);
        cx.notify();
    }

    pub(crate) fn trust_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(project) = self.project.clone() {
            self.open_project(self.root.clone(), &project, cx);
        }
    }

    fn restricted_error(&self) -> Option<&'static str> {
        self.project.as_ref().and_then(restricted_execution)
    }

    fn deny_restricted_operation(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(message) = self.restricted_error() else {
            return false;
        };
        self.operation_error = Some(message.to_string());
        cx.notify();
        true
    }

    /// 手动刷新状态入口：保存后/刷新按钮触发；保留选中文件并重读其 unified diff。
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(message) = self.restricted_error() {
            if !matches!(&self.status, VcsStatus::Failed(current) if current == message) {
                self.status = VcsStatus::Failed(message.to_string());
                cx.notify();
            }
            return;
        }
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
        let (Some(tasks), Some(provider)) = (self.tasks.as_ref(), self.provider.clone()) else {
            return;
        };
        let tasks = tasks.service();
        let generation = self.generation;
        let weak = cx.weak_entity();
        let handle = tasks.spawn_with_completion_gpui(
            cx,
            "读取版本控制状态",
            move |cancel, progress| async move {
                cancel.check()?;
                progress.set_stage("读取版本控制状态");
                provider.status(&root, &cancel).map_err(vcs_task_error)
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
                            runtime.change_lists.apply_status(list);
                            runtime.status = VcsStatus::Ready;
                            let selected = runtime.selected.clone();
                            let selected_still_changed =
                                selected.as_ref().is_some_and(|selected| {
                                    runtime
                                        .changes()
                                        .iter()
                                        .any(|change| &change.path == selected)
                                });
                            if !selected_still_changed {
                                runtime.selected = None;
                                runtime.diff = keyide_platform::diff::UnifiedDiff::default();
                                runtime.diff_result = None;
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

    /// 切换某个变更是否包含在本次提交中（IDEA 变更树复选框）。
    #[allow(dead_code)] // 交互式切换入口，Commit 面板当前用 set_included；测试覆盖两者
    pub fn toggle_included(&mut self, path: &Path, cx: &mut Context<Self>) -> Option<bool> {
        let next = self.change_lists.toggle_included(path)?;
        cx.notify();
        Some(next)
    }

    pub fn set_included(&mut self, path: &Path, included: bool, cx: &mut Context<Self>) -> bool {
        let changed = self.change_lists.set_included(path, included);
        if changed {
            cx.notify();
        }
        changed
    }

    #[allow(dead_code)] // 全局批量包含入口，IDEA 当前按变更列表根复选框逐列表切换；测试覆盖
    pub fn set_all_included(&mut self, included: bool, cx: &mut Context<Self>) -> usize {
        let changed = self.change_lists.set_all_included(included);
        if changed > 0 {
            cx.notify();
        }
        changed
    }

    /// Intercepts an explicit Show Diff invocation, never a background status refresh.
    /// `false` preserves the caller's normal preview path; errors fall back asynchronously.
    pub(crate) fn try_external_diff(
        &mut self,
        cx: &mut Context<Self>,
        on_failure: impl FnOnce(&mut crate::kit::App, &str) + 'static,
    ) -> bool {
        if let Some(message) = self.restricted_error() {
            cx.defer(move |cx| on_failure(cx, message));
            return true;
        }
        let (Some(project), Some(root), Some(path), Some(_), Some(tasks)) = (
            self.project.as_ref(),
            self.root.as_deref(),
            self.selected.as_deref(),
            self.provider.as_ref(),
            self.tasks.as_ref(),
        ) else {
            return false;
        };
        let settings = ExternalDiffSettings::load(project.settings_service());
        if !settings.enabled {
            return false;
        }
        let application = project.application();
        let Some(file_types) = application.services().get::<FileTypeRegistry>() else {
            return false;
        };
        let Some(tool) = settings
            .tool_for(ExternalToolKind::Diff, path, &file_types)
            .cloned()
        else {
            return false;
        };
        let Some(session) = application.services().get::<ExternalDiffSession>() else {
            return false;
        };
        let request = self.request_for(root, path);
        let diff = project.diff();
        let session = session.as_ref().clone();
        let path = path.to_path_buf();
        let generation = self.generation;
        let weak = cx.weak_entity();
        self.external_diff_tasks.retain(|task| !task.is_finished());
        self.external_diff_tasks
            .push(tasks.service().spawn_with_completion_gpui(
                cx,
                "打开外部差异工具",
                move |cancel, _| async move {
                    cancel.check()?;
                    session
                        .prepare_diff(&tool, &diff, &request, None, &cancel)
                        .and_then(|invocation| invocation.launch(&cancel))
                        .map_err(|error| match error {
                            DiffError::Cancelled => TaskError::Cancelled,
                            error => TaskError::Failed(error.to_string()),
                        })
                },
                move |app, _, outcome| {
                    if let TaskOutcome::Failed(message) = outcome
                        && weak
                            .update(app, |runtime, _| {
                                runtime.generation == generation
                                    && runtime.selected.as_deref() == Some(path.as_path())
                            })
                            .unwrap_or(false)
                    {
                        on_failure(app, message);
                    }
                },
            ));
        true
    }

    fn request_for(&self, root: &Path, path: &Path) -> DiffRequest {
        let status = self
            .change_lists
            .lists()
            .iter()
            .flat_map(|list| &list.changes)
            .find(|change| change.path == path)
            .map(|change| change.status)
            .unwrap_or(FileStatus::Modified);
        diff_request_for(root, path, status)
    }

    /// 选中变更文件并在后台读取 unified diff（兼容旧契约）与结构化并排差异；
    /// Diff 面板 observe 本实体。
    pub fn select_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        self._diff_task = None;
        self.selected = Some(path.to_path_buf());
        self.diff = keyide_platform::diff::UnifiedDiff::default();
        self.diff_result = None;
        self.diff_text.clear();
        self.diff_error = self.restricted_error().map(str::to_string);
        cx.notify();
        if self.diff_error.is_some() {
            return;
        }
        let (Some(project), Some(provider), Some(root), Some(tasks)) = (
            self.project.as_ref(),
            self.provider.clone(),
            self.root.clone(),
            self.tasks.as_ref(),
        ) else {
            return;
        };
        let diff_service = project.diff();
        let request = self.request_for(&root, path);
        let fallback_request = DiffRequest::new(
            DiffContentRequest::empty(&root, path),
            DiffContentRequest::workspace(&root, path),
        );
        let generation = self.generation;
        let selected_path = path.to_path_buf();
        let requested = selected_path.clone();
        let tasks = tasks.service();
        let weak = cx.weak_entity();
        let handle = tasks.spawn_with_completion_gpui(
            cx,
            "读取文件差异",
            move |cancel, progress| async move {
                cancel.check()?;
                progress.set_stage("读取文件差异");
                let unified = provider
                    .diff(&root, &requested, &cancel)
                    .map_err(vcs_task_error)?;
                cancel.check()?;
                let retry_with_workspace = request != fallback_request;
                let structured = match diff_service.compare(request, &cancel) {
                    Ok(result) => Some(result),
                    Err(_) if retry_with_workspace && !cancel.is_cancelled() => {
                        diff_service.compare(fallback_request, &cancel).ok()
                    }
                    Err(_) => None,
                };
                Ok(DiffFetch {
                    unified,
                    structured,
                })
            },
            move |app, result, outcome| {
                let fetched = result.cloned();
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
                    match fetched {
                        Some(fetch) => {
                            runtime.diff =
                                keyide_platform::diff::UnifiedDiff::parse(&fetch.unified);
                            runtime.diff_text = fetch.unified;
                            runtime.diff_result = fetch.structured;
                            runtime.diff_error = None;
                        }
                        None => {
                            runtime.diff = keyide_platform::diff::UnifiedDiff::default();
                            runtime.diff_result = None;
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

    /// 还原当前选中文件中的单个变更块（把左侧修订块复制到右侧工作区并写盘）。
    pub fn revert_change(&mut self, change_index: usize, cx: &mut Context<Self>) -> bool {
        self.revert_change_with_options(change_index, &TextDiffOptions::default(), cx)
    }

    /// 按当前比较选项（如忽略空格）定位并还原单个变更块，保证与 Diff 面板展示的块编号一致。
    pub fn revert_change_with_options(
        &mut self,
        change_index: usize,
        options: &TextDiffOptions,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(path) = self.selected.clone() else {
            return false;
        };
        let new_text = match self.diff_result.as_ref() {
            Some(result) => {
                let recomputed = options.ignore_whitespace.then(|| result.recompare(options));
                let diff = recomputed
                    .as_ref()
                    .map(|result| &result.diff)
                    .unwrap_or(&result.diff);
                diff.apply_change_to_right(change_index)
            }
            None => None,
        };
        let Some(new_text) = new_text else {
            self.operation_error = Some("无法还原该更改".to_string());
            cx.notify();
            return false;
        };
        let Some(project) = self.project.clone() else {
            return false;
        };
        let new_text = preserve_line_endings(
            self.diff_result
                .as_ref()
                .map(|result| result.right.text.as_str()),
            &new_text,
        );
        if let Err(error) = project.vfs().write_text(&path, &new_text) {
            self.operation_error = Some(format!("还原更改失败: {error}"));
            cx.notify();
            return false;
        }
        if project.documents().get(&path).is_some() {
            let _ = project.documents().reload(&path);
        }
        self.operation_error = None;
        self.refresh(cx);
        self.select_file(&path, cx);
        cx.notify();
        true
    }

    /// 提交已勾选的变更（`amend` 为修正上一次提交）。
    pub fn commit(&mut self, message: String, cx: &mut Context<Self>) -> bool {
        self.start_commit(message, false, cx)
    }

    /// 提交后立即推送（IDEA 提交面板的「提交并推送…」）。
    pub fn commit_and_push(&mut self, message: String, cx: &mut Context<Self>) -> bool {
        self.start_commit(message, true, cx)
    }

    fn start_commit(&mut self, message: String, push: bool, cx: &mut Context<Self>) -> bool {
        if self.deny_restricted_operation(cx) {
            return false;
        }
        let capabilities = self.capabilities();
        if !capabilities.commit || self.is_busy() {
            return false;
        }
        if push && !capabilities.push {
            self.operation_error = Some("当前版本控制不支持推送".to_string());
            cx.notify();
            return false;
        }
        let message = message.trim().to_string();
        if message.is_empty() {
            self.operation_error = Some("请填写提交消息".to_string());
            cx.notify();
            return false;
        }
        let paths = self.included_paths();
        if paths.is_empty() {
            self.operation_error = Some("请选择要提交的更改".to_string());
            cx.notify();
            return false;
        }
        let (Some(tasks), Some(provider), Some(root)) = (
            self.tasks.as_ref(),
            self.provider.clone(),
            self.root.clone(),
        ) else {
            return false;
        };
        let tasks = tasks.service();
        let binding_generation = self.binding_generation;
        if self.amend && !capabilities.amend {
            self.operation_error = Some("当前版本控制不支持修正提交".to_string());
            cx.notify();
            return false;
        }
        let request = CommitRequest::new(message, paths).amend(self.amend);
        let label = if request.amend {
            "修正提交"
        } else if push {
            "提交并推送"
        } else {
            "提交更改"
        };
        self.operation = Some(VcsOperation {
            label: label.to_string(),
        });
        self.operation_error = None;
        cx.notify();
        let weak = cx.weak_entity();
        let handle = tasks.spawn_with_completion_gpui(
            cx,
            label,
            move |cancel, progress| {
                progress.set_stage(label);
                async move {
                    cancel.check()?;
                    let commit = provider
                        .commit(&root, &request, &cancel)
                        .map_err(vcs_task_error)?;
                    let push_error = if push {
                        cancel.check()?;
                        match provider.push(&root, &cancel) {
                            Ok(_) => None,
                            Err(error) => Some(format!(
                                "提交 {} 已创建，但推送失败：{error}",
                                commit.revision
                            )),
                        }
                    } else {
                        None
                    };
                    Ok(CommitOutcome { commit, push_error })
                }
            },
            move |app, result, outcome| {
                let result = result.cloned();
                let failure = match outcome {
                    TaskOutcome::Failed(message) => Some(message.clone()),
                    _ => None,
                };
                let _ = weak.update(app, |runtime, cx| {
                    if runtime.binding_generation != binding_generation {
                        return;
                    }
                    runtime.operation = None;
                    runtime._commit_task = None;
                    match result {
                        Some(outcome) => {
                            runtime.last_commit = Some(outcome.commit.clone());
                            runtime.commit_serial = runtime.commit_serial.wrapping_add(1);
                            runtime.amend = false;
                            runtime.operation_error = outcome.push_error.clone();
                            runtime.refresh(cx);
                        }
                        None => {
                            runtime.operation_error =
                                failure.or_else(|| Some("提交失败".to_string()));
                        }
                    }
                    cx.notify();
                });
            },
        );
        self._commit_task = Some(handle);
        true
    }

    /// 回滚指定文件的本地更改（已跟踪恢复 HEAD，未跟踪/新增删除文件）。
    pub fn rollback(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) -> bool {
        if self.deny_restricted_operation(cx) {
            return false;
        }
        let capabilities = self.capabilities();
        if !capabilities.rollback || self.is_busy() || paths.is_empty() {
            return false;
        }
        let (Some(tasks), Some(provider), Some(root)) = (
            self.tasks.as_ref(),
            self.provider.clone(),
            self.root.clone(),
        ) else {
            return false;
        };
        let tasks = tasks.service();
        let binding_generation = self.binding_generation;
        let label = "回滚更改";
        self.operation = Some(VcsOperation {
            label: label.to_string(),
        });
        self.operation_error = None;
        cx.notify();
        let weak = cx.weak_entity();
        let handle = tasks.spawn_with_completion_gpui(
            cx,
            label,
            move |cancel, progress| {
                progress.set_stage(label);
                async move {
                    cancel.check()?;
                    provider
                        .rollback(&root, &paths, &cancel)
                        .map_err(vcs_task_error)
                }
            },
            move |app, result, outcome| {
                let failure = match outcome {
                    TaskOutcome::Failed(message) => Some(message.clone()),
                    _ => None,
                };
                let _ = weak.update(app, |runtime, cx| {
                    if runtime.binding_generation != binding_generation {
                        return;
                    }
                    runtime.operation = None;
                    runtime._unit_task = None;
                    match result {
                        Some(()) => {
                            runtime.operation_error = None;
                            runtime.refresh(cx);
                        }
                        None => {
                            runtime.operation_error =
                                failure.or_else(|| Some("回滚失败".to_string()));
                        }
                    }
                    cx.notify();
                });
            },
        );
        self._unit_task = Some(handle);
        true
    }

    /// 暂存指定文件（Git 暂存区能力）。
    #[allow(dead_code)] // 能力已接线并由运行时契约测试覆盖，暂存区 UI 留待 P1.4b/c
    pub fn stage(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) -> bool {
        if self.deny_restricted_operation(cx) {
            return false;
        }
        let capabilities = self.capabilities();
        if !capabilities.stage || self.is_busy() || paths.is_empty() {
            return false;
        }
        let (Some(tasks), Some(provider), Some(root)) = (
            self.tasks.as_ref(),
            self.provider.clone(),
            self.root.clone(),
        ) else {
            return false;
        };
        let tasks = tasks.service();
        let binding_generation = self.binding_generation;
        let label = "暂存更改";
        self.operation = Some(VcsOperation {
            label: label.to_string(),
        });
        self.operation_error = None;
        cx.notify();
        let weak = cx.weak_entity();
        let handle = tasks.spawn_with_completion_gpui(
            cx,
            label,
            move |cancel, progress| {
                progress.set_stage(label);
                async move {
                    cancel.check()?;
                    provider
                        .stage(&root, &paths, &cancel)
                        .map_err(vcs_task_error)
                }
            },
            move |app, result, outcome| {
                let failure = match outcome {
                    TaskOutcome::Failed(message) => Some(message.clone()),
                    _ => None,
                };
                let _ = weak.update(app, |runtime, cx| {
                    if runtime.binding_generation != binding_generation {
                        return;
                    }
                    runtime.operation = None;
                    runtime._unit_task = None;
                    match result {
                        Some(()) => {
                            runtime.operation_error = None;
                            runtime.refresh(cx);
                        }
                        None => {
                            runtime.operation_error =
                                failure.or_else(|| Some("暂存失败".to_string()));
                        }
                    }
                    cx.notify();
                });
            },
        );
        self._unit_task = Some(handle);
        true
    }

    /// 取消暂存指定文件（Git 暂存区能力）。
    #[allow(dead_code)] // 能力已接线并由运行时契约测试覆盖，暂存区 UI 留待 P1.4b/c
    pub fn unstage(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) -> bool {
        if self.deny_restricted_operation(cx) {
            return false;
        }
        let capabilities = self.capabilities();
        if !capabilities.unstage || self.is_busy() || paths.is_empty() {
            return false;
        }
        let (Some(tasks), Some(provider), Some(root)) = (
            self.tasks.as_ref(),
            self.provider.clone(),
            self.root.clone(),
        ) else {
            return false;
        };
        let tasks = tasks.service();
        let binding_generation = self.binding_generation;
        let label = "取消暂存";
        self.operation = Some(VcsOperation {
            label: label.to_string(),
        });
        self.operation_error = None;
        cx.notify();
        let weak = cx.weak_entity();
        let handle = tasks.spawn_with_completion_gpui(
            cx,
            label,
            move |cancel, progress| {
                progress.set_stage(label);
                async move {
                    cancel.check()?;
                    provider
                        .unstage(&root, &paths, &cancel)
                        .map_err(vcs_task_error)
                }
            },
            move |app, result, outcome| {
                let failure = match outcome {
                    TaskOutcome::Failed(message) => Some(message.clone()),
                    _ => None,
                };
                let _ = weak.update(app, |runtime, cx| {
                    if runtime.binding_generation != binding_generation {
                        return;
                    }
                    runtime.operation = None;
                    runtime._unit_task = None;
                    match result {
                        Some(()) => {
                            runtime.operation_error = None;
                            runtime.refresh(cx);
                        }
                        None => {
                            runtime.operation_error =
                                failure.or_else(|| Some("取消暂存失败".to_string()));
                        }
                    }
                    cx.notify();
                });
            },
        );
        self._unit_task = Some(handle);
        true
    }
}

fn vcs_task_error(error: VcsError) -> TaskError {
    match error {
        VcsError::Cancelled => TaskError::Cancelled,
        VcsError::Unsupported(message) | VcsError::Failed(message) => TaskError::Failed(message),
    }
}

pub fn diff_request_for(root: &Path, path: &Path, status: FileStatus) -> DiffRequest {
    let left = match status {
        FileStatus::Added | FileStatus::Untracked => DiffContentRequest::empty(root, path),
        _ => DiffContentRequest::vcs_revision(root, path, "HEAD"),
    };
    let right = match status {
        FileStatus::Deleted => DiffContentRequest::empty(root, path),
        _ => DiffContentRequest::workspace(root, path),
    };
    DiffRequest::new(left, right)
}

fn preserve_line_endings(original_right: Option<&str>, new_text: &str) -> String {
    let Some(original) = original_right else {
        return new_text.to_string();
    };
    if !original.contains("\r\n") {
        return new_text.to_string();
    }
    new_text.replace("\r\n", "\n").replace('\n', "\r\n")
}

/// 供面板显示：把绝对路径相对工程根缩短。
pub fn relative_display(root: Option<&Path>, path: &Path) -> String {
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

impl crate::runtime::window_services::WindowService for VcsRuntime {
    fn open_project(
        &mut self,
        root: Option<std::path::PathBuf>,
        project: &keyide_platform::application::Project,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        VcsRuntime::open_project(self, root, project, cx);
    }
}
