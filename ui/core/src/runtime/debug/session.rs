//! `DebugRuntime` 会话驱动：启动/驱动 DAP 适配器、消费事件、刷新栈与变量、单步动作。

use std::path::Path;

use gpui_kit::{Context, Task};
use keyide_platform::debugger::{
    Breakpoint, DapClient, DapServer, DebugAttachConfig, DebugEvent, DebugEventStream, DebugFuture,
    DebugLaunchConfig, SourceBreakpoint,
};
use keyide_platform::execution::{OutputStream, RunConfiguration};

use super::{DebugPresentation, DebugRuntime, DebugStatus};

impl DebugRuntime {
    /// 以活动运行配置启动调试会话（Debug 按钮 / Shift+F9）。
    pub fn start_debug(
        &mut self,
        config: &RunConfiguration,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(message) = self.restricted_error() {
            return Err(message.to_string());
        }
        if self.active() {
            return Err("已有调试会话在进行".to_string());
        }
        self.reset_session();
        self.output.clear();
        self.config_name = Some(config.name.clone());
        self.status = DebugStatus::Starting {
            config_name: config.name.clone(),
        };
        let launch = DebugLaunchConfig {
            program: config.program.clone(),
            args: config.args.clone(),
            working_directory: config
                .working_directory
                .clone()
                .or_else(|| self.root.clone()),
            env: config.env.clone(),
            stop_on_entry: false,
        };
        self.pending_launch = Some(launch);
        self.spawn_session(format!("启动调试 {}：{}", config.name, config.program), cx)
    }

    /// 启动调试会话并发送 DAP `attach` 请求（附加到已运行进程或指定程序）。
    #[allow(dead_code)] // 附加调试/测试入口
    pub fn start_attach(
        &mut self,
        attach: DebugAttachConfig,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(message) = self.restricted_error() {
            return Err(message.to_string());
        }
        if self.active() {
            return Err("已有调试会话在进行".to_string());
        }
        self.reset_session();
        self.output.clear();
        let label = "附加调试".to_string();
        self.config_name = Some(label.clone());
        self.status = DebugStatus::Starting { config_name: label };
        let description = attach
            .process_id
            .map(|pid| format!("PID {pid}"))
            .or_else(|| attach.program.clone())
            .unwrap_or_else(|| "目标进程".to_string());
        self.pending_attach = Some(attach);
        self.spawn_session(format!("附加调试：{description}"), cx)
    }

    fn spawn_session(&mut self, description: String, cx: &mut Context<Self>) -> Result<(), String> {
        let adapter = self.adapter.clone();
        let root = self.root.clone();
        match DapServer::spawn(
            &crate::runtime::dedicated_runtime(cx.background_executor()),
            &adapter,
            root,
        ) {
            Ok((server, client, events)) => {
                client.set_client_info(
                    keyide_platform::debugger::DebugClientInfo::new(
                        env!("CARGO_PKG_NAME"),
                        env!("CARGO_PKG_NAME"),
                    )
                    .with_adapter_id(env!("CARGO_PKG_NAME"))
                    .with_locale("zh-CN"),
                );
                self.output.push_line(OutputStream::System, description);
                self.client = Some(client);
                self.server = Some(server);
                self.tasks.push(spawn_event_task(events, cx));
                let driver_client = self.client.clone().expect("客户端刚建立");
                self.tasks.push(cx.spawn(async move |weak, cx| {
                    if let Err(error) = driver_client.initialize().await {
                        let message = error.to_string();
                        let _ = weak.update(cx, |runtime, cx| runtime.fail_session(message, cx));
                        return;
                    }
                    let _ = weak.update(cx, |runtime, cx| runtime.on_initialize_done(cx));
                }));
                cx.notify();
                Ok(())
            }
            Err(error) => {
                let message = error.to_string();
                self.status = DebugStatus::Failed {
                    message: message.clone(),
                };
                self.output.push_line(OutputStream::System, message.clone());
                cx.notify();
                Err(message)
            }
        }
    }

    pub(crate) fn restrict(&mut self, cx: &mut Context<Self>) {
        if self.server.is_none() {
            return;
        }
        let config_name = self.config_name.take().unwrap_or_default();
        self.process_terminated(cx);
        self.reset_session();
        self.status = DebugStatus::Terminated { config_name };
        let message =
            if self.project.as_ref().is_some_and(|project| {
                project.application().i18n().active_locale().language() == "zh"
            }) {
                "工作区信任已撤销，调试会话已停止。"
            } else {
                "Debugging stopped because workspace trust was revoked."
            };
        self.output.push_line(OutputStream::System, message);
        cx.emit(DebugPresentation::ClearExecutionPoint);
        cx.notify();
    }

    fn on_initialize_done(&mut self, cx: &mut Context<Self>) {
        if self.restricted_error().is_some() {
            self.restrict(cx);
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        let future: DebugFuture<()> = if let Some(attach) = self.pending_attach.take() {
            client.attach(&attach)
        } else if let Some(launch) = self.pending_launch.take() {
            client.launch(&launch)
        } else {
            return;
        };
        self.launch_sent = true;
        self.tasks.push(cx.spawn(async move |weak, cx| {
            if let Err(error) = future.await {
                let message = error.to_string();
                let _ = weak.update(cx, |runtime, cx| runtime.fail_session(message, cx));
            }
        }));
        self.maybe_start_configuration(cx);
    }

    fn on_initialized_event(&mut self, cx: &mut Context<Self>) {
        self.initialized_received = true;
        self.maybe_start_configuration(cx);
    }

    fn maybe_start_configuration(&mut self, cx: &mut Context<Self>) {
        if self.restricted_error().is_some() {
            self.restrict(cx);
            return;
        }
        if !self.initialized_received || !self.launch_sent || self.configuration_started {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        self.configuration_started = true;
        let requests: Vec<_> = self
            .breakpoints
            .all()
            .into_iter()
            .map(|(path, requested)| {
                let request = client.set_breakpoints(&path, &requested);
                (path, request)
            })
            .collect();
        let exception_filters = self.breakpoints.exception_filters();
        self.tasks.push(cx.spawn(async move |weak, cx| {
            for (path, request) in requests {
                match request.await {
                    Ok(breakpoints) => {
                        let _ = weak.update(cx, |runtime, cx| {
                            runtime.record_breakpoints(&path, &breakpoints, cx);
                        });
                    }
                    Err(error) => {
                        let message = error.to_string();
                        let _ = weak.update(cx, |runtime, cx| runtime.fail_session(message, cx));
                        return;
                    }
                }
            }
            if !exception_filters.is_empty()
                && let Err(error) = client.set_exception_breakpoints(&exception_filters).await
            {
                let message = error.to_string();
                let _ = weak.update(cx, |runtime, cx| runtime.fail_session(message, cx));
                return;
            }
            if let Err(error) = client.configuration_done().await {
                let message = error.to_string();
                let _ = weak.update(cx, |runtime, cx| runtime.fail_session(message, cx));
                return;
            }
            let _ = weak.update(cx, |runtime, cx| runtime.on_configuration_done(cx));
        }));
    }

    /// 在暂停帧上求值表达式；结果写入调试输出。
    #[allow(dead_code)] // Watch/REPL UI 接入前的调试运行时入口
    pub fn evaluate_expression(
        &mut self,
        expression: impl Into<String>,
        frame_id: Option<i64>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.restricted_error().is_some() {
            self.restrict(cx);
            return false;
        }
        let Some(client) = self.client.clone() else {
            return false;
        };
        let expression = expression.into();
        let frame_id = frame_id.or_else(|| self.frames.first().map(|frame| frame.id));
        self.tasks.push(cx.spawn(async move |weak, cx| {
            let output = match client.evaluate(&expression, frame_id, Some("watch")).await {
                Ok(result) => match result.type_name {
                    Some(type_name) => {
                        format!("{expression} = {} ({type_name})", result.result)
                    }
                    None => format!("{expression} = {}", result.result),
                },
                Err(error) => format!("求值失败：{error}"),
            };
            let _ = weak.update(cx, |runtime, cx| {
                runtime.output.push_line(OutputStream::System, output);
                cx.notify();
            });
        }));
        true
    }

    fn record_breakpoints(
        &mut self,
        path: &Path,
        breakpoints: &[Breakpoint],
        cx: &mut Context<Self>,
    ) {
        for breakpoint in breakpoints {
            if !breakpoint.verified && breakpoint.message.is_some() {
                self.output.push_line(
                    OutputStream::System,
                    format!(
                        "断点 {}:{} 未生效：{}",
                        path.display(),
                        breakpoint.line,
                        breakpoint.message.clone().unwrap_or_default()
                    ),
                );
            }
        }
        cx.notify();
    }

    fn requested_breakpoints(&self, path: &Path) -> Vec<SourceBreakpoint> {
        let mut requested = self.breakpoints.breakpoints_for(path);
        if let Some((target_path, target_line)) = &self.temporary_breakpoint
            && target_path == path
        {
            let temporary = SourceBreakpoint::line(*target_line);
            match requested.binary_search_by_key(target_line, |breakpoint| breakpoint.line) {
                Ok(index) => requested[index] = temporary,
                Err(index) => requested.insert(index, temporary),
            }
        }
        requested
    }

    pub(super) fn sync_breakpoints(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.restricted_error().is_some() || !self.configuration_started || self.process_exited {
            return;
        }
        let Some(client) = &self.client else { return };
        let request = client.set_breakpoints(path, &self.requested_breakpoints(path));
        let path = path.to_path_buf();
        self.tasks.push(cx.spawn(async move |weak, cx| {
            let result = request.await;
            let _ = weak.update(cx, |runtime, cx| match result {
                Ok(breakpoints) => runtime.record_breakpoints(&path, &breakpoints, cx),
                Err(error) => {
                    runtime.output.push_line(
                        OutputStream::System,
                        format!("无法更新断点 {}：{error}", path.display()),
                    );
                    cx.notify();
                }
            });
        }));
    }

    fn clear_temporary_breakpoint(&mut self, cx: &mut Context<Self>) {
        if let Some((path, _)) = self.temporary_breakpoint.take() {
            self.sync_breakpoints(&path, cx);
        }
    }

    pub(crate) fn can_run_to_cursor(
        &self,
        prefs: &super::preferences::DebuggerPreferences,
    ) -> bool {
        prefs.run_to_cursor_gesture
            && self.configuration_started
            && self.is_current_stop(self.stop_sequence)
            && self.client.is_some()
            && self.current_thread_id.is_some()
            && self.temporary_breakpoint.is_none()
    }

    pub(crate) fn run_to_cursor(&mut self, path: &Path, line: u32, cx: &mut Context<Self>) -> bool {
        if !self.can_run_to_cursor(&self.preferences()) || line == 0 {
            return false;
        }
        let (Some(thread_id), Some(client)) = (self.current_thread_id, self.client.clone()) else {
            return false;
        };

        let sequence = self.stop_sequence;
        self.temporary_breakpoint = Some((path.to_path_buf(), line));
        let request = client.set_breakpoints(path, &self.requested_breakpoints(path));
        self.tasks.push(cx.spawn(async move |weak, cx| {
            let result = request.await;
            let continuation = weak
                .update(cx, |runtime, cx| {
                    if !runtime.is_current_stop(sequence) || runtime.temporary_breakpoint.is_none()
                    {
                        return None;
                    }
                    let message = match result {
                        Ok(breakpoints)
                            if breakpoints.iter().any(|bp| bp.line == line && bp.verified) =>
                        {
                            return Some(client.resume(Some(thread_id)));
                        }
                        Ok(_) => "调试适配器无法在目标行设置断点".to_string(),
                        Err(error) => error.to_string(),
                    };
                    runtime.run_to_cursor_error(message, cx);
                    None
                })
                .ok()
                .flatten();
            if let Some(continuation) = continuation {
                let result = continuation.await;
                let _ = weak.update(cx, |runtime, cx| {
                    if runtime.is_current_stop(sequence) {
                        match result {
                            Ok(()) => runtime.mark_running(cx),
                            Err(error) => runtime.run_to_cursor_error(error.to_string(), cx),
                        }
                    }
                });
            }
        }));
        true
    }

    fn run_to_cursor_error(&mut self, message: String, cx: &mut Context<Self>) {
        self.clear_temporary_breakpoint(cx);
        self.output
            .push_line(OutputStream::System, format!("无法运行到光标处：{message}"));
        cx.notify();
    }

    fn is_current_stop(&self, sequence: u64) -> bool {
        !self.process_exited
            && self.restricted_error().is_none()
            && self.stop_sequence == sequence
            && matches!(self.status, DebugStatus::Stopped { .. })
    }

    fn mark_running(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.status, DebugStatus::Stopped { .. }) {
            return;
        }
        let config_name = self.config_name.clone().unwrap_or_default();
        self.status = DebugStatus::Running { config_name };
        self.frames.clear();
        self.scopes.clear();
        self.variables.clear();
        cx.emit(DebugPresentation::ClearExecutionPoint);
        cx.notify();
    }

    fn process_terminated(&mut self, cx: &mut Context<Self>) {
        if !self.process_exited {
            self.process_exited = true;
            self.temporary_breakpoint = None;
            cx.emit(DebugPresentation::ProcessTerminated);
        }
    }

    fn on_configuration_done(&mut self, cx: &mut Context<Self>) {
        if !matches!(
            self.status,
            DebugStatus::Stopped { .. }
                | DebugStatus::Terminated { .. }
                | DebugStatus::Failed { .. }
        ) {
            let config_name = self.config_name.clone().unwrap_or_default();
            self.status = DebugStatus::Running { config_name };
        }
        self.output
            .push_line(OutputStream::System, "调试配置完成，程序开始运行");
        cx.notify();
    }

    #[doc(hidden)]
    pub fn test_dispatch_dap_event(&mut self, event: DebugEvent, cx: &mut Context<Self>) {
        self.on_event(event, cx);
    }

    fn on_event(&mut self, event: DebugEvent, cx: &mut Context<Self>) {
        if self.restricted_error().is_some() {
            self.restrict(cx);
            return;
        }
        match event {
            DebugEvent::Initialized => {
                self.output
                    .push_line(OutputStream::System, "调试适配器已初始化");
                self.on_initialized_event(cx);
            }
            DebugEvent::Stopped(stopped) => {
                self.stop_sequence += 1;
                self.clear_temporary_breakpoint(cx);
                self.frames.clear();
                self.scopes.clear();
                self.variables.clear();
                cx.emit(DebugPresentation::ClearExecutionPoint);
                if matches!(
                    stopped.reason.as_str(),
                    "breakpoint"
                        | "function breakpoint"
                        | "data breakpoint"
                        | "instruction breakpoint"
                ) {
                    cx.emit(DebugPresentation::Breakpoint);
                }
                let config_name = self.config_name.clone().unwrap_or_default();
                let detail = stopped
                    .text
                    .clone()
                    .or_else(|| stopped.description.clone())
                    .unwrap_or_default();
                self.output.push_line(
                    OutputStream::System,
                    format!(
                        "已暂停：{}{}",
                        stopped.reason,
                        if detail.is_empty() {
                            String::new()
                        } else {
                            format!("（{detail}）")
                        }
                    ),
                );
                self.status = DebugStatus::Stopped {
                    config_name,
                    reason: stopped.reason,
                    thread_id: stopped.thread_id,
                };
                self.current_thread_id = stopped.thread_id;
                self.refresh_thread(stopped.thread_id, cx);
                cx.notify();
            }
            DebugEvent::Continued { thread_id, .. } => {
                if let Some(thread_id) = thread_id {
                    self.current_thread_id = Some(thread_id);
                }
                self.mark_running(cx);
            }
            DebugEvent::Output { category, text } => {
                let stream = if category == "stderr" {
                    OutputStream::Stderr
                } else {
                    OutputStream::Stdout
                };
                self.output.push_chunk(stream, &text);
                cx.notify();
            }
            DebugEvent::Exited { exit_code } => {
                self.process_terminated(cx);
                if let Some(code) = exit_code {
                    self.output.push_line(
                        OutputStream::System,
                        format!("被调试程序退出，退出码 {code}"),
                    );
                }
                cx.notify();
            }
            DebugEvent::Terminated => {
                self.process_terminated(cx);
                let config_name = self.config_name.clone().unwrap_or_default();
                self.status = DebugStatus::Terminated { config_name };
                self.output
                    .push_line(OutputStream::System, "调试会话已结束");
                self.client = None;
                self.server = None;
                cx.notify();
            }
            DebugEvent::ConnectionClosed { reason } => {
                if self.client.is_some() {
                    self.fail_session(format!("调试适配器断开：{reason}"), cx);
                }
            }
            DebugEvent::Thread { .. } | DebugEvent::BreakpointChanged { .. } => {
                cx.notify();
            }
        }
    }

    fn refresh_thread(&mut self, thread_id: Option<i64>, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let sequence = self.stop_sequence;
        self.tasks.push(cx.spawn(async move |weak, cx| {
            let threads = client.threads().await.unwrap_or_default();
            let Some(thread_id) = thread_id.or_else(|| threads.first().map(|thread| thread.id))
            else {
                return;
            };
            let frames = match client.stack_trace(thread_id).await {
                Ok(frames) => frames,
                Err(error) => {
                    let _ = weak.update(cx, |runtime, cx| {
                        if runtime.is_current_stop(sequence) {
                            runtime.output.push_line(
                                OutputStream::System,
                                format!("无法加载调用栈：{error}"),
                            );
                            cx.notify();
                        }
                    });
                    return;
                }
            };
            let frame_id = frames.first().map(|frame| frame.id);
            if !weak
                .update(cx, |runtime, cx| {
                    if !runtime.is_current_stop(sequence) {
                        return false;
                    }
                    if let Some(frame) = frames.first()
                        && let Some(path) = &frame.path
                    {
                        cx.emit(DebugPresentation::ExecutionPoint {
                            path: path.clone(),
                            line: frame.line,
                            column: frame.column,
                        });
                    }
                    runtime.current_thread_id = Some(thread_id);
                    runtime.threads = threads;
                    runtime.frames = frames;
                    cx.notify();
                    true
                })
                .unwrap_or(false)
            {
                return;
            }
            let mut scopes = Vec::new();
            let mut variables = Vec::new();
            if let Some(frame_id) = frame_id
                && let Ok(fetched) = client.scopes(frame_id).await
            {
                if let Some(scope) = fetched.iter().find(|scope| scope.variables_reference > 0)
                    && let Ok(fetched_variables) = client.variables(scope.variables_reference).await
                {
                    variables = fetched_variables;
                }
                scopes = fetched;
            }
            let _ = weak.update(cx, |runtime, cx| {
                if runtime.is_current_stop(sequence) {
                    runtime.scopes = scopes;
                    runtime.variables = variables;
                    cx.notify();
                }
            });
        }));
    }

    /// 继续运行（F5）。
    pub fn resume(&mut self, cx: &mut Context<Self>) {
        self.run_thread_command(cx, |client, thread_id| client.resume(Some(thread_id)));
    }

    /// 单步跳过（F8）。
    pub fn step_over(&mut self, cx: &mut Context<Self>) {
        self.run_thread_command(cx, |client, thread_id| client.next(thread_id));
    }

    /// 单步进入（F7）。
    pub fn step_in(&mut self, cx: &mut Context<Self>) {
        self.run_thread_command(cx, |client, thread_id| client.step_in(thread_id));
    }

    /// 单步跳出（Shift+F8）。
    pub fn step_out(&mut self, cx: &mut Context<Self>) {
        self.run_thread_command(cx, |client, thread_id| client.step_out(thread_id));
    }

    fn run_thread_command<F>(&mut self, cx: &mut Context<Self>, command: F)
    where
        F: FnOnce(&DapClient, i64) -> DebugFuture<()> + 'static,
    {
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(thread_id) = self.current_thread_id else {
            return;
        };
        let sequence = self.stop_sequence;
        if !self.is_current_stop(sequence) || self.temporary_breakpoint.is_some() {
            return;
        }
        let request = command(&client, thread_id);
        self.tasks.push(cx.spawn(async move |weak, cx| {
            let result = request.await;
            let _ = weak.update(cx, |runtime, cx| {
                if runtime.is_current_stop(sequence) {
                    match result {
                        Ok(()) => runtime.mark_running(cx),
                        Err(error) => runtime.fail_session(error.to_string(), cx),
                    }
                }
            });
        }));
    }

    fn fail_session(&mut self, message: String, cx: &mut Context<Self>) {
        self.status = DebugStatus::Failed {
            message: message.clone(),
        };
        self.output.push_line(OutputStream::System, message);
        self.client = None;
        self.server = None;
        self.temporary_breakpoint = None;
        cx.emit(DebugPresentation::ClearExecutionPoint);
        cx.notify();
    }

    pub(super) fn reset_session(&mut self) {
        self.tasks.clear();
        self.client = None;
        self.server = None;
        self.status = DebugStatus::Idle;
        self.config_name = None;
        self.pending_launch = None;
        self.pending_attach = None;
        self.initialized_received = false;
        self.launch_sent = false;
        self.configuration_started = false;
        self.current_thread_id = None;
        self.temporary_breakpoint = None;
        self.process_exited = false;
        self.threads.clear();
        self.frames.clear();
        self.scopes.clear();
        self.variables.clear();
    }
}

fn spawn_event_task(mut events: DebugEventStream, cx: &mut Context<DebugRuntime>) -> Task<()> {
    cx.spawn(async move |weak, cx| {
        while let Some(event) = events.next().await {
            if weak
                .update(cx, |runtime, cx| runtime.on_event(event, cx))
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

    #[gpui_kit::test]
    fn run_to_cursor_restores_conditional_and_logging_breakpoint_options(cx: &mut TestAppContext) {
        let path = Path::new("source.txt");
        let other = Path::new("other.txt");
        cx.update(|cx| {
            let debug = cx.new(DebugRuntime::new);
            debug.update(cx, |debug, cx| {
                debug.set_breakpoint_options(path, 3, Some("x > 0"), Some("{x}"), None, cx);
                debug.toggle_breakpoint(path, 7, cx);
                debug.toggle_breakpoint(other, 3, cx);
                debug.temporary_breakpoint = Some((path.into(), 3));

                assert_eq!(
                    debug.requested_breakpoints(path),
                    [SourceBreakpoint::line(3), SourceBreakpoint::line(7)]
                );
                assert_eq!(
                    debug.requested_breakpoints(other),
                    [SourceBreakpoint::line(3)]
                );
                debug.clear_temporary_breakpoint(cx);

                assert_eq!(
                    debug.requested_breakpoints(path),
                    [
                        SourceBreakpoint::line(3)
                            .with_condition("x > 0")
                            .with_log_message("{x}"),
                        SourceBreakpoint::line(7),
                    ]
                );
            });
        });
    }
}
