//! `DapClient` 的中性调试请求方法：把 initialize/launch/断点/栈帧/变量翻成 DAP 消息。

use std::path::Path;
use std::sync::atomic::Ordering;

use serde_json::{Map, Value, json};

use super::super::types::{
    Breakpoint, DebugAttachConfig, DebugError, DebugFuture, DebugLaunchConfig, EvaluateResult,
    Scope, SourceBreakpoint, StackFrame, ThreadInfo, Variable,
};
use super::{DapClient, parse_breakpoint, string_field};

impl DapClient {
    pub fn initialize(&self) -> DebugFuture<()> {
        let info = self.client_info();
        let arguments = json!({
            "clientID": info.id,
            "clientName": info.name,
            "adapterID": info.adapter_id,
            "locale": info.locale,
            "linesStartAt1": true,
            "columnsStartAt1": true,
            "pathFormat": "path",
            "supportsVariableType": true,
            "supportsRunInTerminalRequest": false,
        });
        let future = self.request("initialize", arguments);
        Box::pin(async move {
            future.await?;
            Ok(())
        })
    }

    pub fn launch(&self, config: &DebugLaunchConfig) -> DebugFuture<()> {
        let mut arguments = Map::new();
        arguments.insert("program".into(), json!(config.program));
        arguments.insert("args".into(), json!(config.args));
        arguments.insert("stopOnEntry".into(), json!(config.stop_on_entry));
        if let Some(cwd) = &config.working_directory {
            arguments.insert("cwd".into(), json!(cwd.to_string_lossy()));
        }
        if !config.env.is_empty() {
            arguments.insert(
                "environment".into(),
                Value::Array(
                    config
                        .env
                        .iter()
                        .map(|(name, value)| json!({"name": name, "value": value}))
                        .collect(),
                ),
            );
        }
        let future = self.request("launch", Value::Object(arguments));
        Box::pin(async move {
            future.await?;
            Ok(())
        })
    }

    /// 附加到已运行进程或指定程序；发送 DAP `attach` 请求。
    pub fn attach(&self, config: &DebugAttachConfig) -> DebugFuture<()> {
        let mut arguments = Map::new();
        if let Some(process_id) = config.process_id {
            arguments.insert("processId".into(), json!(process_id));
        }
        if let Some(program) = &config.program {
            arguments.insert("program".into(), json!(program));
        }
        if !config.args.is_empty() {
            arguments.insert("args".into(), json!(config.args));
        }
        if let Some(cwd) = &config.working_directory {
            arguments.insert("cwd".into(), json!(cwd.to_string_lossy()));
        }
        if !config.env.is_empty() {
            arguments.insert(
                "environment".into(),
                Value::Array(
                    config
                        .env
                        .iter()
                        .map(|(name, value)| json!({"name": name, "value": value}))
                        .collect(),
                ),
            );
        }
        arguments.insert("stopOnEntry".into(), json!(config.stop_on_entry));
        let future = self.request("attach", Value::Object(arguments));
        Box::pin(async move {
            future.await?;
            Ok(())
        })
    }

    pub fn set_breakpoints(
        &self,
        path: &Path,
        breakpoints: &[SourceBreakpoint],
    ) -> DebugFuture<Vec<Breakpoint>> {
        let source_path = path.to_string_lossy().into_owned();
        let source_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| source_path.clone());
        let requested: Vec<Value> = breakpoints
            .iter()
            .map(|breakpoint| {
                let mut entry = Map::new();
                entry.insert("line".into(), json!(breakpoint.line));
                if let Some(condition) = &breakpoint.condition {
                    entry.insert("condition".into(), json!(condition));
                }
                if let Some(log_message) = &breakpoint.log_message {
                    entry.insert("logMessage".into(), json!(log_message));
                }
                if let Some(hit_condition) = &breakpoint.hit_condition {
                    entry.insert("hitCondition".into(), json!(hit_condition));
                }
                Value::Object(entry)
            })
            .collect();
        let arguments = json!({
            "source": {"path": source_path, "name": source_name},
            "breakpoints": requested,
            "sourceModified": false,
        });
        let future = self.request("setBreakpoints", arguments);
        let path = path.to_path_buf();
        let breakpoints = breakpoints.to_vec();
        Box::pin(async move {
            let body = future.await?;
            let entries = body
                .get("breakpoints")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut out = Vec::new();
            for (index, entry) in entries.iter().enumerate() {
                let requested_line = breakpoints
                    .get(index)
                    .map(|breakpoint| breakpoint.line)
                    .unwrap_or(0);
                let mut parsed = parse_breakpoint(entry).unwrap_or(Breakpoint {
                    id: entry.get("id").and_then(Value::as_i64),
                    verified: entry
                        .get("verified")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    path: Some(path.clone()),
                    line: requested_line,
                    message: string_field(entry, "message"),
                });
                if parsed.line == 0 {
                    parsed.line = requested_line;
                }
                if parsed.path.is_none() {
                    parsed.path = Some(path.clone());
                }
                out.push(parsed);
            }
            Ok(out)
        })
    }

    /// 配置异常断点过滤器（DAP `setExceptionBreakpoints`）。
    pub fn set_exception_breakpoints(&self, filters: &[String]) -> DebugFuture<()> {
        let future = self.request("setExceptionBreakpoints", json!({"filters": filters}));
        Box::pin(async move {
            future.await?;
            Ok(())
        })
    }

    pub fn configuration_done(&self) -> DebugFuture<()> {
        let future = self.request("configurationDone", json!({}));
        Box::pin(async move {
            future.await?;
            Ok(())
        })
    }

    pub fn resume(&self, thread_id: Option<i64>) -> DebugFuture<()> {
        let arguments = match thread_id {
            Some(thread_id) => json!({"threadId": thread_id}),
            None => json!({}),
        };
        self.thread_command("continue", arguments)
    }

    pub fn next(&self, thread_id: i64) -> DebugFuture<()> {
        self.thread_command("next", json!({"threadId": thread_id}))
    }

    pub fn step_in(&self, thread_id: i64) -> DebugFuture<()> {
        self.thread_command("stepIn", json!({"threadId": thread_id}))
    }

    pub fn step_out(&self, thread_id: i64) -> DebugFuture<()> {
        self.thread_command("stepOut", json!({"threadId": thread_id}))
    }

    pub fn pause(&self, thread_id: i64) -> DebugFuture<()> {
        self.thread_command("pause", json!({"threadId": thread_id}))
    }

    pub fn disconnect(&self) -> DebugFuture<()> {
        if self.inner.closed.load(Ordering::SeqCst) {
            return Box::pin(async { Ok(()) });
        }
        let future = self.request("disconnect", json!({"terminateDebuggee": true}));
        Box::pin(async move {
            match future.await {
                Ok(_) | Err(DebugError::Disconnected) | Err(DebugError::Unavailable(_)) => Ok(()),
                Err(error) => Err(error),
            }
        })
    }

    fn thread_command(&self, command: &str, arguments: Value) -> DebugFuture<()> {
        let future = self.request(command, arguments);
        Box::pin(async move {
            future.await?;
            Ok(())
        })
    }

    pub fn threads(&self) -> DebugFuture<Vec<ThreadInfo>> {
        let future = self.request("threads", json!({}));
        Box::pin(async move {
            let body = future.await?;
            Ok(body
                .get("threads")
                .and_then(Value::as_array)
                .map(|entries| {
                    entries
                        .iter()
                        .filter_map(|entry| {
                            Some(ThreadInfo {
                                id: entry.get("id").and_then(Value::as_i64)?,
                                name: string_field(entry, "name").unwrap_or_default(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default())
        })
    }

    pub fn stack_trace(&self, thread_id: i64) -> DebugFuture<Vec<StackFrame>> {
        let arguments = json!({"threadId": thread_id, "startFrame": 0, "levels": 20});
        let future = self.request("stackTrace", arguments);
        Box::pin(async move {
            let body = future.await?;
            Ok(body
                .get("stackFrames")
                .and_then(Value::as_array)
                .map(|entries| {
                    entries
                        .iter()
                        .filter_map(|entry| {
                            let source = entry.get("source");
                            Some(StackFrame {
                                id: entry.get("id").and_then(Value::as_i64)?,
                                name: string_field(entry, "name").unwrap_or_default(),
                                path: source
                                    .and_then(|source| source.get("path"))
                                    .and_then(Value::as_str)
                                    .map(Path::new)
                                    .map(Path::to_path_buf),
                                line: entry.get("line").and_then(Value::as_u64).unwrap_or(0) as u32,
                                column: entry.get("column").and_then(Value::as_u64).unwrap_or(0)
                                    as u32,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default())
        })
    }

    pub fn scopes(&self, frame_id: i64) -> DebugFuture<Vec<Scope>> {
        let future = self.request("scopes", json!({"frameId": frame_id}));
        Box::pin(async move {
            let body = future.await?;
            Ok(body
                .get("scopes")
                .and_then(Value::as_array)
                .map(|entries| {
                    entries
                        .iter()
                        .filter_map(|entry| {
                            Some(Scope {
                                name: string_field(entry, "name")?,
                                variables_reference: entry
                                    .get("variablesReference")
                                    .and_then(Value::as_i64)
                                    .unwrap_or(0),
                                expensive: entry
                                    .get("expensive")
                                    .and_then(Value::as_bool)
                                    .unwrap_or(false),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default())
        })
    }

    /// 求值表达式（DAP `evaluate`），可指定栈帧与上下文（如 `watch` / `repl`）。
    pub fn evaluate(
        &self,
        expression: &str,
        frame_id: Option<i64>,
        context: Option<&str>,
    ) -> DebugFuture<EvaluateResult> {
        let mut arguments = Map::new();
        arguments.insert("expression".into(), json!(expression));
        if let Some(frame_id) = frame_id {
            arguments.insert("frameId".into(), json!(frame_id));
        }
        if let Some(context) = context {
            arguments.insert("context".into(), json!(context));
        }
        let future = self.request("evaluate", Value::Object(arguments));
        Box::pin(async move {
            let body = future.await?;
            Ok(EvaluateResult {
                result: string_field(&body, "result").unwrap_or_default(),
                type_name: string_field(&body, "type"),
                variables_reference: body
                    .get("variablesReference")
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
                named_variables: body.get("namedVariables").and_then(Value::as_i64),
                indexed_variables: body.get("indexedVariables").and_then(Value::as_i64),
            })
        })
    }

    pub fn variables(&self, variables_reference: i64) -> DebugFuture<Vec<Variable>> {
        let future = self.request(
            "variables",
            json!({"variablesReference": variables_reference}),
        );
        Box::pin(async move {
            let body = future.await?;
            Ok(body
                .get("variables")
                .and_then(Value::as_array)
                .map(|entries| {
                    entries
                        .iter()
                        .filter_map(|entry| {
                            Some(Variable {
                                name: string_field(entry, "name")?,
                                value: string_field(entry, "value").unwrap_or_default(),
                                type_name: string_field(entry, "type"),
                                variables_reference: entry
                                    .get("variablesReference")
                                    .and_then(Value::as_i64)
                                    .unwrap_or(0),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default())
        })
    }
}
