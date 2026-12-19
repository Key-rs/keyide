//! 测试用扩展宿主夹具进程（INF-P2.2a）：通过 stdin/stdout 说 `Content-Length` framed JSON-RPC 2.0。
//!
//! 仅由平台集成测试与手动冒烟使用；支持 initialize 握手、贡献命令/设置/语言/调试适配器、
//! 接收 command/execute 与配置变更通知并回写日志通知，以及 `fixture/crash` / `--crash-on-initialize`
//! 模拟宿主崩溃退出。

use std::io::{BufReader, Write as _};

use keyide_platform::extension_host::protocol::{
    JsonRpcMessage, METHOD_COMMAND_EXECUTE, METHOD_DID_CHANGE_CONFIGURATION,
    METHOD_HOST_REQUEST_PERMISSION, METHOD_INITIALIZE, METHOD_LOG, METHOD_SHUTDOWN,
};
use keyide_platform::json_transport::{read_message, write_message};
use serde_json::{Value, json};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let crash_on_initialize = args.iter().any(|arg| arg == "--crash-on-initialize");
    let mut input = BufReader::new(std::io::stdin());
    let mut output = std::io::stdout();
    let mut pending_permission: Option<Value> = None;
    loop {
        let message = match read_message(&mut input) {
            Ok(Some(message)) => message,
            _ => break,
        };
        let Ok(parsed) = JsonRpcMessage::parse(&message) else {
            continue;
        };
        match parsed {
            JsonRpcMessage::Request { id, method, params } => {
                if handle(&mut output, &method, &params, crash_on_initialize) {
                    let _ = write_message(
                        &mut output,
                        &json!({"jsonrpc":"2.0","id": id.to_value(),"result": Value::Null}),
                    );
                    break;
                }
                if method == "fixture/checkPermission" {
                    // 向客户端发反向能力请求；收到响应后在 Success/Failure 分支回复原请求。
                    pending_permission = Some(id.to_value());
                    let _ = write_message(
                        &mut output,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": "perm-1",
                            "method": METHOD_HOST_REQUEST_PERMISSION,
                            "params": params,
                        }),
                    );
                    let _ = output.flush();
                    continue;
                }
                if method == METHOD_INITIALIZE {
                    let result = initialize_result();
                    let _ = write_message(
                        &mut output,
                        &json!({"jsonrpc":"2.0","id": id.to_value(),"result": result}),
                    );
                } else if method == "fixture/crash" {
                    std::process::exit(23);
                } else {
                    let _ = write_message(
                        &mut output,
                        &json!({
                            "jsonrpc":"2.0",
                            "id": id.to_value(),
                            "error": {"code": -32601, "message": format!("未知方法: {method}")},
                        }),
                    );
                }
            }
            JsonRpcMessage::Notification { method, params } => {
                if handle(&mut output, &method, &params, crash_on_initialize) {
                    break;
                }
            }
            JsonRpcMessage::Success { id, result } => {
                if id.to_value() == json!("perm-1")
                    && let Some(original) = pending_permission.take()
                {
                    let _ = write_message(
                        &mut output,
                        &json!({"jsonrpc":"2.0","id": original,"result": result}),
                    );
                    let _ = output.flush();
                }
            }
            JsonRpcMessage::Failure { id, error } => {
                if id
                    .as_ref()
                    .is_some_and(|id| id.to_value() == json!("perm-1"))
                    && let Some(original) = pending_permission.take()
                {
                    let _ = write_message(
                        &mut output,
                        &json!({"jsonrpc":"2.0","id": original,"error": error}),
                    );
                    let _ = output.flush();
                }
            }
        }
    }
}

/// 处理协议方法；返回 true 表示应结束进程。
fn handle(
    output: &mut std::io::Stdout,
    method: &str,
    params: &Value,
    crash_on_initialize: bool,
) -> bool {
    match method {
        METHOD_INITIALIZE if crash_on_initialize => std::process::exit(17),
        METHOD_SHUTDOWN => return true,
        METHOD_COMMAND_EXECUTE => {
            let command = params
                .get("command")
                .and_then(Value::as_str)
                .unwrap_or_default();
            match command {
                "fixture.hello" => send_log(output, "info", "executed fixture.hello"),
                "fixture.crash" => std::process::exit(23),
                other => send_log(output, "warn", &format!("unknown command {other}")),
            }
        }
        METHOD_DID_CHANGE_CONFIGURATION => {
            let greeting = params
                .pointer("/settings/fixture.greeting")
                .and_then(Value::as_str)
                .unwrap_or("<unset>");
            send_log(
                output,
                "info",
                &format!("config:fixture.greeting={greeting}"),
            );
        }
        _ => {}
    }
    false
}

fn send_log(output: &mut std::io::Stdout, level: &str, message: &str) {
    let _ = write_message(
        output,
        &json!({
            "jsonrpc":"2.0",
            "method": METHOD_LOG,
            "params": {"level": level, "message": message},
        }),
    );
    let _ = output.flush();
}

fn initialize_result() -> Value {
    json!({
        "host_name": "keyide-fixture-host",
        "host_version": "0.1.0",
        "api_version": 1,
        "contributions": {
            "commands": [
                {
                    "id": "fixture.hello",
                    "text": "Fixture Hello",
                    "icon": "hello",
                    "places": ["actionSearch", "mainMenu"],
                    "toggle": "checkbox"
                }
            ],
            "settings": [
                {
                    "key": "fixture.greeting",
                    "title": "问候语",
                    "description": "夹具宿主问候语",
                    "kind": {"type": "string"},
                    "default": "hello"
                },
                {
                    "key": "fixture.mode",
                    "title": "模式",
                    "kind": {"type": "choice", "values": ["fast", "safe"]},
                    "default": "safe"
                }
            ],
            "languages": [
                {
                    "id": "fixture-lang",
                    "name": "Fixture Lang",
                    "file_types": ["text"],
                    "file_type_ids": ["fixture.file"],
                    "syntax_language": "fixture",
                    "server": {
                        "id": "fixture-server",
                        "command": "fixture-lsp",
                        "args": ["--stdio"],
                        "env": {"FIXTURE": "1"}
                    }
                }
            ],
            "debug_adapters": [
                {
                    "id": "fixture-debug",
                    "display_name": "Fixture Debug",
                    "command": "fixture-dap",
                    "args": ["--dap"]
                }
            ]
        }
    })
}
