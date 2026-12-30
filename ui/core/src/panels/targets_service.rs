//! 目标面板数据投影服务（UIF-7 阶段 3l）：把根包构建导入/构建运行时投影为
//! `keyide_ui::panels::TargetsPanelService` 中性 DTO，供 CMake 插件目标面板消费。

use crate::panels::{
    PanelDataSignal, PanelName, TargetRowView, TargetsPanelService, TargetsPanelSnapshot,
    register_panel_service,
};
use crate::workbench::ide_frame::Workspace;
use gpui_kit::{App, AppContext as _, Entity, Window};
use keyide_platform::external_system::{
    BuildAction, BuildStatus, SyncDiagnostic, SyncDiagnosticSeverity, TestCaseLaunch,
};

use crate::runtime::build::BuildRuntime;
use crate::runtime::project_import::{ImportStatus, ProjectImportState};
use crate::runtime::workspace::WorkspaceSession;

pub fn install(cx: &mut App, session: &WorkspaceSession) {
    let build = session.build();
    let import = session.import();
    let signal = cx.new(|cx| {
        let mut signal = PanelDataSignal::new();
        let import_subscription = cx.observe(&import, |signal: &mut PanelDataSignal, _, cx| {
            signal.notify(cx)
        });
        let build_subscription = cx.observe(&build, |signal: &mut PanelDataSignal, _, cx| {
            signal.notify(cx)
        });
        signal.hold(import_subscription);
        signal.hold(build_subscription);
        signal
    });
    let import_for_snapshot = import.clone();
    let build_for_snapshot = build.clone();
    let build_for_select = build.clone();
    let build_for_cases = build.clone();
    let run = session.run();
    let debug = session.debug();
    register_panel_service(
        cx,
        TargetsPanelService::new(
            move |cx| snapshot(cx, &import_for_snapshot, &build_for_snapshot),
            move |cx, target| {
                build_for_select.update(cx, |runtime, cx| {
                    let Some(project) = runtime.project().cloned() else {
                        return;
                    };
                    let current = runtime.selected_target();
                    let next = if current.as_deref() == target {
                        None
                    } else {
                        target
                    };
                    let _ = runtime.select_target(&project, next, cx);
                });
            },
            move |window, cx| {
                let result = build.update(cx, |runtime, cx| {
                    let Some(project) = runtime.project().cloned() else {
                        return Ok(());
                    };
                    runtime.run_action(&project, BuildAction::Test, cx)
                });
                if let Err(error) = result {
                    crate::notifications::warning(
                        window,
                        cx,
                        keyide_platform::notifications::BUILD_GROUP,
                        error,
                    );
                } else {
                    reveal(PanelName("build"), window, cx);
                }
            },
            move |action, window, cx| {
                let selected = build_for_cases.read(cx).selected_target();
                let target_root = selected
                    .and_then(|id| import.read(cx).model().module(&id))
                    .and_then(|module| module.content_roots.first())
                    .map(|root| root.path.clone());
                let handle = window.window_handle();
                let run = run.clone();
                let debug = debug.clone();
                let result = build_for_cases.update(cx, |build, cx| {
                    build.target_test_action(
                        action,
                        target_root,
                        move |mode, config, cx| {
                            let (panel, result) = match mode {
                                TestCaseLaunch::Run => (
                                    PanelName("run"),
                                    run.update(cx, |run, cx| run.start_test_case(config, cx)),
                                ),
                                TestCaseLaunch::Debug => (
                                    PanelName("debug"),
                                    debug.update(cx, |debug, cx| debug.start_debug(config, cx)),
                                ),
                            };
                            // A missing debugger is diagnosed by the normal Debug runtime and console.
                            let _ = handle.update(cx, |_, window, cx| reveal(panel, window, cx));
                            result
                        },
                        cx,
                    )
                });
                if let Err(error) = result {
                    crate::notifications::warning(
                        window,
                        cx,
                        keyide_platform::notifications::TEST_GROUP,
                        error,
                    );
                }
            },
            signal,
        ),
    );
}

fn reveal(panel: PanelName, window: &mut Window, cx: &mut App) {
    let Some(frame) = window
        .root::<gpui_kit::base::Root>()
        .flatten()
        .and_then(|root| root.read(cx).view().clone().downcast::<Workspace>().ok())
    else {
        return;
    };
    frame.update(cx, |frame, cx| frame.reveal_tool_window(panel, window, cx));
}

fn plain_row(label: impl Into<String>, detail: Option<String>) -> TargetRowView {
    TargetRowView {
        label: label.into(),
        detail,
        target: None,
    }
}

fn build_status_row(cx: &App, build: &Entity<BuildRuntime>) -> Option<TargetRowView> {
    let snapshot = build.read(cx).snapshot();
    let action = snapshot.action.map(BuildAction::label).unwrap_or("构建");
    let target = snapshot.target.as_deref().unwrap_or("全部目标");
    let detail = match snapshot.status {
        BuildStatus::Idle => return None,
        BuildStatus::Running => format!("正在{action} {target}"),
        BuildStatus::Cancelling => format!("正在取消{action} {target}"),
        BuildStatus::Succeeded => format!("{action}完成"),
        BuildStatus::Failed => snapshot
            .error
            .clone()
            .unwrap_or_else(|| format!("{action}失败")),
        BuildStatus::Cancelled => format!("{action}已取消"),
    };
    Some(plain_row("构建状态", Some(detail)))
}

fn snapshot(
    cx: &App,
    import: &Entity<ProjectImportState>,
    build: &Entity<BuildRuntime>,
) -> TargetsPanelSnapshot {
    let state = import.read(cx);
    match state.status() {
        ImportStatus::Idle => TargetsPanelSnapshot {
            notice: Some("当前工程没有可导入的外部构建系统".to_string()),
            ..Default::default()
        },
        ImportStatus::Running { system } => {
            let progress = state.progress();
            let detail = progress.message.clone().or_else(|| progress.stage.clone());
            let mut rows = Vec::new();
            if let Some(detail) = detail {
                rows.push(plain_row("进度", Some(detail)));
            }
            TargetsPanelSnapshot {
                notice: Some(format!("正在导入 {system} 工程…")),
                rows,
                ..Default::default()
            }
        }
        ImportStatus::Failed { system, message } => {
            let mut rows = diagnostic_rows(state, state.root());
            if rows.is_empty() {
                rows.push(plain_row(message.clone(), None));
            }
            let notice = if state.can_retry() {
                format!("导入失败（{system}），可重试")
            } else {
                format!("导入失败（{system}）")
            };
            TargetsPanelSnapshot {
                notice: Some(notice),
                rows,
                ..Default::default()
            }
        }
        ImportStatus::Cancelled { system, message } => {
            let mut rows = diagnostic_rows(state, state.root());
            if rows.is_empty() {
                rows.push(plain_row(message.clone(), None));
            }
            let notice = if state.can_retry() {
                format!("导入已取消（{system}），可重试")
            } else {
                format!("导入已取消（{system}）")
            };
            TargetsPanelSnapshot {
                notice: Some(notice),
                rows,
                ..Default::default()
            }
        }
        ImportStatus::Ready { system, .. } => {
            let mut rows = Vec::new();
            let database = state
                .compile_commands()
                .map(|path| short_path(state.root(), path))
                .unwrap_or_else(|| "未生成（语言服务退回单文件分析）".to_string());
            rows.push(plain_row("构建系统", Some(system.clone())));
            rows.push(plain_row("编译数据库", Some(database)));
            if let Some(row) = build_status_row(cx, build) {
                rows.push(row);
            }
            rows.extend(diagnostic_rows(state, state.root()));
            for dir in state.generated_dirs() {
                rows.push(plain_row("生成目录", Some(short_path(state.root(), dir))));
            }
            for dir in state.excluded_dirs() {
                rows.push(plain_row("排除目录", Some(short_path(state.root(), dir))));
            }
            let selected_target = build.read(cx).selected_target();
            for module in &state.model().modules {
                let kind = match module.kind {
                    keyide_platform::project_model::ModuleKind::Executable => "可执行",
                    keyide_platform::project_model::ModuleKind::Library => "库",
                    keyide_platform::project_model::ModuleKind::Unknown => "模块",
                };
                let dependencies: Vec<&str> = module
                    .dependencies
                    .iter()
                    .filter_map(|entry| match entry {
                        keyide_platform::project_model::OrderEntry::Module { id, .. } => {
                            Some(id.as_str())
                        }
                        _ => None,
                    })
                    .collect();
                let is_selected = selected_target.as_deref() == Some(module.id.as_str());
                let mut detail = if dependencies.is_empty() {
                    kind.to_string()
                } else {
                    format!("{kind} → {}", dependencies.join(", "))
                };
                if is_selected {
                    detail = format!("当前目标 · {detail}");
                }
                rows.push(TargetRowView {
                    label: module.name.clone(),
                    detail: Some(detail),
                    target: Some(module.id.clone()),
                });
            }
            if state.model().modules.is_empty() {
                rows.push(plain_row("未解析到构建目标", None));
            }
            let runtime = build.read(cx);
            let service = runtime.service();
            let system = selected_target
                .as_ref()
                .and_then(|_| service?.selected_test_system());
            let test_cases = system
                .as_ref()
                .filter(|system| system.supports_test_cases())
                .zip(selected_target.as_deref())
                .map(|(_, target)| runtime.target_test_snapshot(target));
            let can_run_tests = system.is_some_and(|system| system.supports_test())
                && service.is_some_and(|service| !service.is_running())
                && test_cases.as_ref().is_none_or(|tests| !tests.busy);
            TargetsPanelSnapshot {
                notice: None,
                rows,
                can_run_tests,
                test_cases,
            }
        }
    }
}

fn diagnostic_rows(
    state: &ProjectImportState,
    root: Option<&std::path::Path>,
) -> Vec<TargetRowView> {
    state
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic_row(diagnostic, root))
        .collect()
}

fn diagnostic_row(diagnostic: &SyncDiagnostic, root: Option<&std::path::Path>) -> TargetRowView {
    let label = match diagnostic.severity {
        SyncDiagnosticSeverity::Error => "错误",
        SyncDiagnosticSeverity::Warning => "警告",
        SyncDiagnosticSeverity::Info => "信息",
    };
    let detail = match &diagnostic.path {
        Some(path) => format!("{}（{}）", diagnostic.message, short_path(root, path)),
        None => diagnostic.message.clone(),
    };
    plain_row(label, Some(detail))
}

fn short_path(root: Option<&std::path::Path>, path: &std::path::Path) -> String {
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
