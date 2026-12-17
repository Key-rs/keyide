//! 产品运行运行时（P5）：加载工程级 `RunConfigurationList`，启动/停止真实进程并维护控制台。
//!
//! 控制台日志与状态都在 `RunRuntime` Entity 上；Run 面板 observe 它渲染。进程 IO 由平台
//! `execution::spawn_process` 跑在 GPUI dedicated 任务；事件经 `ProcessEventStream` 回到前台。

use std::path::{Path, PathBuf};

use gpui_kit::{Context, Task};
use keyide_platform::application::Project;
use keyide_platform::execution::{
    ConsoleBuffer, OutputStream, ProcessEvent, ProcessEventStream, ProcessHandle, RunConfiguration,
    RunConfigurationList, spawn_process,
};

pub const RUN_CONFIGURATIONS_KEY: &str = "run.configurations";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RunStatus {
    #[default]
    Idle,
    Running {
        config_name: String,
        pid: u32,
    },
    Exited {
        config_name: String,
        code: Option<i32>,
    },
    Stopped {
        config_name: String,
    },
    Failed {
        config_name: Option<String>,
        message: String,
    },
}

pub struct RunRuntime {
    root: Option<PathBuf>,
    configurations: RunConfigurationList,
    status: RunStatus,
    console: ConsoleBuffer,
    handle: Option<ProcessHandle>,
    stop_requested: bool,
    _events_task: Option<Task<()>>,
}

impl RunRuntime {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            root: None,
            configurations: RunConfigurationList::default(),
            status: RunStatus::Idle,
            console: ConsoleBuffer::default(),
            handle: None,
            stop_requested: false,
            _events_task: None,
        }
    }

    #[allow(dead_code)]
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    #[allow(dead_code)]
    pub fn configurations(&self) -> &RunConfigurationList {
        &self.configurations
    }

    #[allow(dead_code)]
    pub fn active_configuration(&self) -> Option<&RunConfiguration> {
        self.configurations.active_configuration()
    }

    pub fn status(&self) -> &RunStatus {
        &self.status
    }

    pub fn console(&self) -> &ConsoleBuffer {
        &self.console
    }

    pub fn is_running(&self) -> bool {
        matches!(self.status, RunStatus::Running { .. })
    }

    /// 打开/切换工程：停止旧进程、清空控制台并读取工程级运行配置。
    pub fn open_project(
        &mut self,
        root: Option<PathBuf>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        self.handle = None;
        self._events_task = None;
        self.stop_requested = false;
        self.root = root;
        self.status = RunStatus::Idle;
        self.console.clear();
        self.configurations = match project
            .settings()
            .load_json::<RunConfigurationList>(RUN_CONFIGURATIONS_KEY)
        {
            Ok(Some(list)) => list,
            Ok(None) => RunConfigurationList::default(),
            Err(error) => {
                eprintln!("keyide: 读取运行配置失败，使用空列表: {error}");
                RunConfigurationList::default()
            }
        };
        cx.notify();
    }

    /// 保存运行配置列表到工程级设置。
    pub fn save_configurations(
        &mut self,
        project: &Project,
        list: RunConfigurationList,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        project
            .settings()
            .save_json(RUN_CONFIGURATIONS_KEY, &list)
            .map_err(|error| error.to_string())?;
        self.configurations = list;
        cx.notify();
        Ok(())
    }

    /// 切换活动运行配置并持久化。
    #[allow(dead_code)] // 配置切换 UI 入口（后续设置/下拉）
    pub fn activate_configuration(
        &mut self,
        project: &Project,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut next = self.configurations.clone();
        next.set_active(id);
        self.save_configurations(project, next, cx)
    }

    /// 启动当前活动配置的进程并消费其输出事件。
    pub fn start_active(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        if self.is_running() {
            return Err("已有运行中的配置，请先停止".to_string());
        }
        let Some(config) = self.configurations.active_configuration().cloned() else {
            let message = "当前工程没有运行配置".to_string();
            self.status = RunStatus::Failed {
                config_name: None,
                message: message.clone(),
            };
            self.console
                .push_line(OutputStream::System, message.clone());
            cx.notify();
            return Err(message);
        };
        let mut effective = config.clone();
        if effective.working_directory.is_none() {
            effective.working_directory = self.root.clone();
        }
        self.console.clear();
        let command = if effective.args.is_empty() {
            effective.program.clone()
        } else {
            format!("{} {}", effective.program, effective.args.join(" "))
        };
        self.console.push_line(
            OutputStream::System,
            format!("运行 {}：{command}", effective.name),
        );
        match spawn_process(cx.background_executor(), &effective) {
            Ok((handle, events)) => {
                self.status = RunStatus::Running {
                    config_name: config.name.clone(),
                    pid: handle.pid(),
                };
                self.stop_requested = false;
                self.handle = Some(handle);
                self._events_task = Some(spawn_event_task(events, cx));
                cx.notify();
                Ok(())
            }
            Err(error) => {
                let message = error.to_string();
                self.status = RunStatus::Failed {
                    config_name: Some(config.name.clone()),
                    message: message.clone(),
                };
                self.console
                    .push_line(OutputStream::System, message.clone());
                cx.notify();
                Err(message)
            }
        }
    }

    /// 结束当前运行的进程（等待任务收到退出事件后把状态置为 Stopped）。
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = &self.handle else {
            return;
        };
        self.stop_requested = true;
        handle.kill();
        self.console
            .push_line(OutputStream::System, "正在停止进程…");
        cx.notify();
    }

    fn on_process_event(&mut self, event: ProcessEvent, cx: &mut Context<Self>) {
        match event {
            ProcessEvent::Stdout(line) => {
                self.console.push_line(OutputStream::Stdout, line);
            }
            ProcessEvent::Stderr(line) => {
                self.console.push_line(OutputStream::Stderr, line);
            }
            ProcessEvent::Exited { code } => {
                let config_name = match &self.status {
                    RunStatus::Running { config_name, .. } => config_name.clone(),
                    _ => String::new(),
                };
                self.handle = None;
                if self.stop_requested {
                    self.status = RunStatus::Stopped { config_name };
                    self.console.push_line(OutputStream::System, "进程已停止");
                } else {
                    self.status = RunStatus::Exited { config_name, code };
                    let suffix = code
                        .map(|code| format!("进程结束 · 退出码 {code}"))
                        .unwrap_or_else(|| "进程结束".to_string());
                    self.console.push_line(OutputStream::System, suffix);
                }
                self.stop_requested = false;
            }
        }
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn test_begin_run(&mut self, config_name: &str, pid: u32, cx: &mut Context<Self>) {
        self.console.clear();
        self.console
            .push_line(OutputStream::System, format!("运行 {config_name}"));
        self.status = RunStatus::Running {
            config_name: config_name.to_string(),
            pid,
        };
        self.stop_requested = false;
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn test_process_event(&mut self, event: ProcessEvent, cx: &mut Context<Self>) {
        self.on_process_event(event, cx);
    }
}

fn spawn_event_task(mut events: ProcessEventStream, cx: &mut Context<RunRuntime>) -> Task<()> {
    cx.spawn(async move |weak, cx| {
        while let Some(event) = events.next().await {
            if weak
                .update(cx, |runtime, cx| runtime.on_process_event(event, cx))
                .is_err()
            {
                break;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{AppContext as _, TestAppContext};
    use keyide_platform::Application;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("keyide-run-{}-{tag}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).ok();
        }
        std::fs::create_dir_all(&root).expect("建测试目录");
        root
    }

    #[gpui_kit::test]
    fn configurations_persist_per_project_and_survive_reopen(cx: &mut TestAppContext) {
        let root = temp_root("persist");
        let config_dir = root.join("config");
        let app = Application::new(config_dir.clone());
        let project = app.open_folder(&root).expect("打开文件夹");
        let runtime = cx.update(|cx| cx.new(RunRuntime::new));
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.open_project(Some(root.clone()), &project, cx);
            });
        });
        let list = RunConfigurationList {
            configurations: vec![
                RunConfiguration::new("run", "运行 demo", "python")
                    .with_args(["-u", "main.py"])
                    .with_working_directory("work"),
            ],
            active: Some("run".into()),
        };
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime
                    .save_configurations(&project, list.clone(), cx)
                    .expect("保存配置");
            });
        });
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert_eq!(runtime.configurations(), &list);
            assert_eq!(runtime.active_configuration().unwrap().name, "运行 demo");
        });

        let reopened = Application::new(config_dir.clone())
            .open_folder(&root)
            .expect("重开工程");
        let runtime2 = cx.update(|cx| cx.new(RunRuntime::new));
        cx.update(|cx| {
            runtime2.update(cx, |runtime, cx| {
                runtime.open_project(Some(root.clone()), &reopened, cx);
            });
        });
        cx.read(|cx| assert_eq!(runtime2.read(cx).configurations(), &list));
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn process_events_update_console_status_and_stop_state(cx: &mut TestAppContext) {
        let runtime = cx.update(|cx| cx.new(RunRuntime::new));
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.test_begin_run("demo", 42, cx);
                runtime.test_process_event(ProcessEvent::Stdout("hello".into()), cx);
                runtime.test_process_event(ProcessEvent::Stderr("warn".into()), cx);
                assert!(runtime.is_running());
            });
        });
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert_eq!(
                runtime.status(),
                &RunStatus::Running {
                    config_name: "demo".into(),
                    pid: 42
                }
            );
            assert_eq!(runtime.console().len(), 3);
            assert_eq!(runtime.console().lines()[1].text, "hello");
            assert_eq!(runtime.console().lines()[2].text, "warn");
        });

        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.test_process_event(ProcessEvent::Exited { code: Some(0) }, cx);
            });
        });
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert_eq!(
                runtime.status(),
                &RunStatus::Exited {
                    config_name: "demo".into(),
                    code: Some(0)
                }
            );
            assert!(runtime.console().text().contains("退出码 0"));
        });

        // 停止请求后收到退出事件 -> Stopped。
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.test_begin_run("demo", 43, cx);
                runtime.stop_requested = true;
                runtime.test_process_event(ProcessEvent::Exited { code: None }, cx);
            });
        });
        cx.read(|cx| {
            assert_eq!(
                runtime.read(cx).status(),
                &RunStatus::Stopped {
                    config_name: "demo".into()
                }
            );
        });
    }

    #[gpui_kit::test]
    fn missing_configuration_reports_visible_failure(cx: &mut TestAppContext) {
        let runtime = cx.update(|cx| cx.new(RunRuntime::new));
        let result = cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.start_active(cx)));
        assert_eq!(result, Err("当前工程没有运行配置".into()));
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert!(matches!(runtime.status(), RunStatus::Failed { .. }));
            assert!(runtime.console().text().contains("没有运行配置"));
        });
    }
}
