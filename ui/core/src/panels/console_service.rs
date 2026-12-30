//! 控制台面板数据投影服务（UIF-7 阶段 3p）：把根包 Run/Build 运行时投影为
//! `keyide_ui::panels::console::ConsolePanelService` 快照，供通用控制台面板渲染。

use crate::panels::console::{ConsolePanelService, ConsolePanelSnapshot};
use crate::panels::{PanelDataSignal, register_named_panel_service};
use gpui_kit::{App, AppContext as _, Entity};
use keyide_platform::external_system::{BuildAction, BuildStatus};

use crate::runtime::build::BuildRuntime;
use crate::runtime::run::{RunRuntime, RunStatus};

pub fn install(cx: &mut App, run: Entity<RunRuntime>, build: Entity<BuildRuntime>) {
    install_run(cx, run);
    install_build(cx, build);
}

fn install_run(cx: &mut App, run: Entity<RunRuntime>) {
    let signal = cx.new(|cx| {
        let mut signal = PanelDataSignal::new();
        let subscription = cx.observe(&run, |signal: &mut PanelDataSignal, _, cx| {
            signal.notify(cx)
        });
        signal.hold(subscription);
        signal
    });
    let run_for_snapshot = run.clone();
    register_named_panel_service(
        cx,
        "run",
        ConsolePanelService::new(
            move |cx| {
                let runtime = run_for_snapshot.read(cx);
                let (status, running) = match runtime.status() {
                    RunStatus::Idle => ("没有正在运行的配置".to_string(), false),
                    RunStatus::Running { config_name, pid } if *pid == 0 => {
                        (format!("正在运行 {config_name}"), true)
                    }
                    RunStatus::Running { config_name, pid } => {
                        (format!("正在运行 {config_name}（PID {pid}）"), true)
                    }
                    RunStatus::Exited { config_name, code } => {
                        let suffix = code
                            .map(|code| format!("退出码 {code}"))
                            .unwrap_or_else(|| "无退出码".to_string());
                        (format!("{config_name} 已结束 · {suffix}"), false)
                    }
                    RunStatus::Stopped { config_name } => (format!("{config_name} 已停止"), false),
                    RunStatus::Failed {
                        config_name,
                        message,
                    } => (
                        match config_name {
                            Some(name) => format!("{name} 运行失败：{message}"),
                            None => format!("运行失败：{message}"),
                        },
                        false,
                    ),
                };
                ConsolePanelSnapshot {
                    status,
                    running,
                    can_cancel: runtime.can_stop(),
                    lines: runtime.console().lines().iter().cloned().collect(),
                }
            },
            signal,
        )
        .with_cancel(move |cx| run.update(cx, |runtime, cx| runtime.stop(cx))),
    );
}

fn install_build(cx: &mut App, build: Entity<BuildRuntime>) {
    let signal = cx.new(|cx| {
        let mut signal = PanelDataSignal::new();
        let subscription = cx.observe(&build, |signal: &mut PanelDataSignal, _, cx| {
            signal.notify(cx)
        });
        signal.hold(subscription);
        signal
    });
    let build_for_snapshot = build.clone();
    register_named_panel_service(
        cx,
        "build",
        ConsolePanelService::new(
            move |cx| {
                let runtime = build_for_snapshot.read(cx);
                let snapshot = runtime.snapshot();
                let action = snapshot.action.map(BuildAction::label).unwrap_or("构建");
                let target = snapshot.target.as_deref().unwrap_or("全部目标");
                let (status, running) = match snapshot.status {
                    BuildStatus::Idle => ("没有正在进行的构建".to_string(), false),
                    BuildStatus::Running => (format!("正在{action} {target}"), true),
                    BuildStatus::Cancelling => (format!("正在取消{action} {target}"), true),
                    BuildStatus::Succeeded => {
                        let code = snapshot
                            .exit_code
                            .map(|code| format!("退出码 {code}"))
                            .unwrap_or_else(|| "完成".to_string());
                        (format!("{action}完成 · {code}"), false)
                    }
                    BuildStatus::Failed => (
                        snapshot
                            .error
                            .clone()
                            .unwrap_or_else(|| format!("{action}失败")),
                        false,
                    ),
                    BuildStatus::Cancelled => (format!("{action}已取消"), false),
                };
                ConsolePanelSnapshot {
                    status,
                    running,
                    can_cancel: snapshot.status == BuildStatus::Running,
                    lines: runtime.console().lines().iter().cloned().collect(),
                }
            },
            signal,
        )
        .with_cancel(move |cx| {
            build.update(cx, |runtime, cx| runtime.cancel(cx));
        }),
    );
}
