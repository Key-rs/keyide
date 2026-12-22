//! 测试用扩展宿主夹具进程（INF-P2.2a / PLG-2）：通过 stdin/stdout 说 `Content-Length` framed JSON-RPC 2.0。
//!
//! 仅由平台集成测试与手动冒烟使用；支持 initialize 握手、贡献命令/设置/语言/调试适配器、
//! 接收 command/execute 与配置变更通知并回写日志通知，以及 `fixture/crash` /
//! `--crash-on-initialize` 模拟宿主崩溃退出。
//!
//! v2 模式（`--v2`）：initialize 返回 `api_version=2` 并上报启动激活计数；默认不返回协议贡献
//! （静态命令/设置/语言由清单声明）；`--emit-dynamic` 额外返回动态命令/设置用于对账合并测试；
//! `fixture/info` / `fixture/env` 用于 cwd 与最小环境探针。

use std::io::{BufReader, Write as _};

use keyide_platform::extension_host::protocol::{
    JsonRpcMessage, METHOD_COMMAND_EXECUTE, METHOD_DID_CHANGE_CONFIGURATION,
    METHOD_HOST_REQUEST_PERMISSION, METHOD_INITIALIZE, METHOD_LOG, METHOD_SHUTDOWN,
};
use keyide_platform::json_transport::{read_message, write_message};
use serde_json::{Value, json};

#[derive(Clone, Copy)]
struct FixtureOptions {
    crash_on_initialize: bool,
    v2: bool,
    emit_dynamic: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = FixtureOptions {
        crash_on_initialize: args.iter().any(|arg| arg == "--crash-on-initialize"),
        v2: args
            .iter()
            .any(|arg| arg == "--v2" || arg == "--protocol-v2"),
        emit_dynamic: args.iter().any(|arg| arg == "--emit-dynamic"),
    };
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
                if handle(&mut output, &method, &params, options) {
                    send_result(&mut output, id.to_value(), Value::Null);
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
                match method.as_str() {
                    "fixture/info" => {
                        let result = json!({
                            "api_version": if options.v2 { 2 } else { 1 },
                            "v2": options.v2,
                            "cwd": std::env::current_dir()
                                .map(|path| path.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                            "pid": std::process::id(),
                        });
                        send_result(&mut output, id.to_value(), result);
                    }
                    "fixture/env" => {
                        let key = params
                            .get("key")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        let value = std::env::var(key).ok();
                        send_result(
                            &mut output,
                            id.to_value(),
                            json!({
                                "key": key,
                                "present": value.is_some(),
                                "value": value,
                            }),
                        );
                    }
                    METHOD_INITIALIZE => {
                        let result = initialize_result(options);
                        if options.v2 {
                            send_log(&mut output, "info", "v2 activation count=1");
                        }
                        send_result(&mut output, id.to_value(), result);
                    }
                    "fixture/crash" => std::process::exit(23),
                    _ => {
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
            }
            JsonRpcMessage::Notification { method, params } => {
                if handle(&mut output, &method, &params, options) {
                    break;
                }
            }
            JsonRpcMessage::Success { id, result } => {
                if id.to_value() == json!("perm-1")
                    && let Some(original) = pending_permission.take()
                {
                    send_result(&mut output, original, result);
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

fn send_result(output: &mut std::io::Stdout, id: Value, result: Value) {
    let _ = write_message(output, &json!({"jsonrpc":"2.0","id": id,"result": result}));
    let _ = output.flush();
}

/// 处理协议方法；返回 true 表示应结束进程。
fn handle(
    output: &mut std::io::Stdout,
    method: &str,
    params: &Value,
    options: FixtureOptions,
) -> bool {
    let _ = options;
    match method {
        METHOD_INITIALIZE if options.crash_on_initialize => std::process::exit(17),
        METHOD_SHUTDOWN => return true,
        METHOD_COMMAND_EXECUTE => {
            let command = params
                .get("command")
                .and_then(Value::as_str)
                .unwrap_or_default();
            match command {
                "fixture.hello" => send_log(output, "info", "executed fixture.hello"),
                "fixture.v2.hello" | "fixture.v2.dynamic" => {
                    send_log(output, "info", &format!("executed {command}"))
                }
                "fixture.crash" => std::process::exit(23),
                other => send_log(output, "warn", &format!("unknown command {other}")),
            }
        }
        METHOD_DID_CHANGE_CONFIGURATION => {
            let greeting = params
                .pointer("/settings/fixture.greeting")
                .and_then(Value::as_str)
                .or_else(|| {
                    params
                        .pointer("/settings/fixture.v2.greeting")
                        .and_then(Value::as_str)
                })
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

fn initialize_result(options: FixtureOptions) -> Value {
    if options.v2 {
        let mut contributions = json!({
            "commands": [],
            "settings": [],
            "languages": [],
            "debug_adapters": []
        });
        if options.emit_dynamic {
            contributions["commands"] = json!([{
                "id": "fixture.v2.dynamic",
                "text": "Fixture V2 Dynamic",
                "places": ["actionSearch"]
            }]);
            contributions["settings"] = json!([{
                "key": "fixture.v2.dynamicSetting",
                "title": "V2 动态设置",
                "description": "夹具 v2 动态握手贡献",
                "kind": {"type": "string"},
                "default": "dynamic"
            }]);
        }
        return json!({
            "host_name": "keyide-fixture-host-v2",
            "host_version": "0.2.0",
            "api_version": 2,
            "contributions": contributions
        });
    }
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
