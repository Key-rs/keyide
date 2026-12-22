use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use futures::executor::block_on;
use serde_json::{Value, json};

use super::client::DapClient;
use super::server::DapServer;
use super::types::{
    DebugAdapterConfig, DebugAttachConfig, DebugError, DebugEvent, DebugLaunchConfig,
    SourceBreakpoint,
};

fn harness() -> (DapClient, Receiver<Value>, super::client::DebugEventStream) {
    let (sender, receiver) = channel();
    let (client, events) = DapClient::new(sender);
    (client, receiver, events)
}

fn respond(client: &DapClient, request: &Value, body: Value) {
    client.handle_incoming(json!({
        "type": "response",
        "request_seq": request["seq"],
        "command": request["command"],
        "success": true,
        "body": body,
    }));
}

#[test]
fn initialize_launch_and_breakpoints_convert_requests_and_responses() {
    let (client, outgoing, _events) = harness();
    assert_eq!(client.client_info().id, "debug-client");
    assert_eq!(client.client_info().adapter_id, "debug-adapter");

    let initialize = client.initialize();
    let request = outgoing.recv().expect("initialize 请求");
    assert_eq!(request["command"], "initialize");
    assert_eq!(request["arguments"]["clientID"], "debug-client");
    assert_eq!(request["arguments"]["clientName"], "Debug Client");
    assert_eq!(request["arguments"]["adapterID"], "debug-adapter");
    assert_eq!(request["arguments"]["linesStartAt1"], true);
    respond(
        &client,
        &request,
        json!({"supportsConfigurationDoneRequest": true}),
    );
    block_on(initialize).expect("initialize 成功");

    let launch = client.launch(&DebugLaunchConfig {
        program: "demo.exe".into(),
        args: vec!["--flag".into()],
        working_directory: Some(PathBuf::from("D:/demo")),
        env: vec![("KEY".into(), "VALUE".into())],
        stop_on_entry: false,
    });
    let request = outgoing.recv().expect("launch 请求");
    assert_eq!(request["command"], "launch");
    assert_eq!(request["arguments"]["program"], "demo.exe");
    assert_eq!(request["arguments"]["args"], json!(["--flag"]));
    assert_eq!(request["arguments"]["cwd"], "D:/demo");
    assert_eq!(request["arguments"]["stopOnEntry"], false);
    assert_eq!(request["arguments"]["environment"][0]["name"], "KEY");
    respond(&client, &request, json!(null));
    block_on(launch).expect("launch 成功");

    let path = PathBuf::from("D:/demo/main.py");
    let breakpoints = client.set_breakpoints(
        &path,
        &[SourceBreakpoint::line(5)
            .with_condition("x > 1")
            .with_log_message("x={x}")
            .with_hit_condition(">= 2")],
    );
    let request = outgoing.recv().expect("setBreakpoints 请求");
    assert_eq!(request["command"], "setBreakpoints");
    assert_eq!(request["arguments"]["source"]["path"], "D:/demo/main.py");
    assert_eq!(request["arguments"]["breakpoints"][0]["line"], 5);
    assert_eq!(request["arguments"]["breakpoints"][0]["condition"], "x > 1");
    assert_eq!(
        request["arguments"]["breakpoints"][0]["logMessage"],
        "x={x}"
    );
    assert_eq!(
        request["arguments"]["breakpoints"][0]["hitCondition"],
        ">= 2"
    );
    respond(
        &client,
        &request,
        json!({"breakpoints": [{"id": 7, "verified": true, "line": 5}]}),
    );
    let breakpoints = block_on(breakpoints).expect("setBreakpoints 成功");
    assert_eq!(breakpoints.len(), 1);
    assert_eq!(breakpoints[0].id, Some(7));
    assert!(breakpoints[0].verified);
    assert_eq!(breakpoints[0].line, 5);
    assert_eq!(breakpoints[0].path.as_deref(), Some(path.as_path()));

    let configuration_done = client.configuration_done();
    let request = outgoing.recv().expect("configurationDone 请求");
    assert_eq!(request["command"], "configurationDone");
    respond(&client, &request, json!(null));
    block_on(configuration_done).expect("configurationDone 成功");
}

#[test]
fn events_convert_to_neutral_events_and_reverse_requests_get_error_reply() {
    let (client, outgoing, mut events) = harness();
    client.handle_incoming(json!({"type": "event", "event": "initialized"}));
    client.handle_incoming(json!({
        "type": "event",
        "event": "stopped",
        "body": {"reason": "breakpoint", "threadId": 3, "allThreadsStopped": true, "text": "hit"},
    }));
    client.handle_incoming(json!({
        "type": "event",
        "event": "output",
        "body": {"category": "stdout", "output": "hello\n"},
    }));
    assert_eq!(block_on(events.next()), Some(DebugEvent::Initialized));
    assert_eq!(
        block_on(events.next()),
        Some(DebugEvent::Stopped(super::types::StoppedEvent {
            reason: "breakpoint".into(),
            thread_id: Some(3),
            all_threads_stopped: true,
            description: None,
            text: Some("hit".into()),
        }))
    );
    assert_eq!(
        block_on(events.next()),
        Some(DebugEvent::Output {
            category: "stdout".into(),
            text: "hello\n".into(),
        })
    );

    client.handle_incoming(json!({
        "type": "request",
        "seq": 42,
        "command": "runInTerminal",
        "arguments": {},
    }));
    let reply = outgoing.recv().expect("反向请求回复");
    assert_eq!(reply["type"], "response");
    assert_eq!(reply["request_seq"], 42);
    assert_eq!(reply["success"], false);
    assert_eq!(reply["command"], "runInTerminal");
}

#[test]
fn threads_stack_scopes_variables_and_errors_use_neutral_types() {
    let (client, outgoing, _events) = harness();

    let threads = client.threads();
    let request = outgoing.recv().expect("threads 请求");
    assert_eq!(request["command"], "threads");
    respond(
        &client,
        &request,
        json!({"threads": [{"id": 1, "name": "MainThread"}]}),
    );
    let threads = block_on(threads).expect("threads 成功");
    assert_eq!(threads[0].id, 1);
    assert_eq!(threads[0].name, "MainThread");

    let trace = client.stack_trace(1);
    let request = outgoing.recv().expect("stackTrace 请求");
    assert_eq!(request["arguments"]["threadId"], 1);
    respond(
        &client,
        &request,
        json!({"stackFrames": [{"id": 11, "name": "main", "source": {"path": "D:/demo/main.py"}, "line": 7, "column": 2}]}),
    );
    let frames = block_on(trace).expect("stackTrace 成功");
    assert_eq!(frames[0].id, 11);
    assert_eq!(frames[0].name, "main");
    assert_eq!(frames[0].line, 7);
    assert_eq!(frames[0].path, Some(PathBuf::from("D:/demo/main.py")));

    let scopes = client.scopes(11);
    let request = outgoing.recv().expect("scopes 请求");
    assert_eq!(request["arguments"]["frameId"], 11);
    respond(
        &client,
        &request,
        json!({"scopes": [{"name": "Locals", "variablesReference": 100, "expensive": false}]}),
    );
    let scopes = block_on(scopes).expect("scopes 成功");
    assert_eq!(scopes[0].name, "Locals");
    assert_eq!(scopes[0].variables_reference, 100);

    let variables = client.variables(100);
    let request = outgoing.recv().expect("variables 请求");
    assert_eq!(request["arguments"]["variablesReference"], 100);
    respond(
        &client,
        &request,
        json!({"variables": [{"name": "x", "value": "42", "type": "int", "variablesReference": 0}]}),
    );
    let variables = block_on(variables).expect("variables 成功");
    assert_eq!(variables[0].name, "x");
    assert_eq!(variables[0].value, "42");
    assert_eq!(variables[0].type_name.as_deref(), Some("int"));

    let failing = client.next(1);
    let request = outgoing.recv().expect("next 请求");
    assert_eq!(request["command"], "next");
    client.handle_incoming(json!({
        "type": "response",
        "request_seq": request["seq"],
        "command": "next",
        "success": false,
        "message": "no thread",
    }));
    assert_eq!(
        block_on(failing),
        Err(DebugError::Protocol("next 失败: no thread".into()))
    );
}

#[test]
fn attach_evaluate_exception_breakpoints_and_reverse_handler_round_trip() {
    let (client, outgoing, _events) = harness();

    let attach = client.attach(
        &DebugAttachConfig::process(123)
            .with_args(["--flag"])
            .with_working_directory("D:/demo")
            .with_env([("KEY", "VALUE")])
            .with_stop_on_entry(true),
    );
    let request = outgoing.recv().expect("attach 请求");
    assert_eq!(request["command"], "attach");
    assert_eq!(request["arguments"]["processId"], 123);
    assert_eq!(request["arguments"]["args"], json!(["--flag"]));
    assert_eq!(request["arguments"]["cwd"], "D:/demo");
    assert_eq!(request["arguments"]["stopOnEntry"], true);
    assert_eq!(request["arguments"]["environment"][0]["name"], "KEY");
    respond(&client, &request, json!(null));
    block_on(attach).expect("attach 成功");

    let evaluate = client.evaluate("x + 1", Some(11), Some("watch"));
    let request = outgoing.recv().expect("evaluate 请求");
    assert_eq!(request["command"], "evaluate");
    assert_eq!(request["arguments"]["expression"], "x + 1");
    assert_eq!(request["arguments"]["frameId"], 11);
    assert_eq!(request["arguments"]["context"], "watch");
    respond(
        &client,
        &request,
        json!({
            "result": "42",
            "type": "int",
            "variablesReference": 5,
            "namedVariables": 2,
            "indexedVariables": 1
        }),
    );
    let result = block_on(evaluate).expect("evaluate 成功");
    assert_eq!(result.result, "42");
    assert_eq!(result.type_name.as_deref(), Some("int"));
    assert_eq!(result.variables_reference, 5);
    assert_eq!(result.named_variables, Some(2));
    assert_eq!(result.indexed_variables, Some(1));

    let exception = client.set_exception_breakpoints(&["raised".into(), "uncaught".into()]);
    let request = outgoing.recv().expect("setExceptionBreakpoints 请求");
    assert_eq!(request["command"], "setExceptionBreakpoints");
    assert_eq!(
        request["arguments"]["filters"],
        json!(["raised", "uncaught"])
    );
    respond(&client, &request, json!(null));
    block_on(exception).expect("异常断点配置成功");

    client.set_reverse_request_handler(|command, arguments| {
        if command == "runInTerminal" {
            Ok(json!({"processId": 99, "cwd": arguments.get("cwd")}))
        } else {
            Err("未知反向请求".into())
        }
    });
    client.handle_incoming(json!({
        "type": "request",
        "seq": 50,
        "command": "runInTerminal",
        "arguments": {"cwd": "D:/demo"},
    }));
    let reply = outgoing.recv().expect("反向请求成功回复");
    assert_eq!(reply["type"], "response");
    assert_eq!(reply["request_seq"], 50);
    assert_eq!(reply["success"], true);
    assert_eq!(reply["body"]["processId"], 99);
    assert_eq!(reply["body"]["cwd"], "D:/demo");

    client.handle_incoming(json!({
        "type": "request",
        "seq": 51,
        "command": "startDebugging",
        "arguments": {},
    }));
    let reply = outgoing.recv().expect("反向请求失败回复");
    assert_eq!(reply["request_seq"], 51);
    assert_eq!(reply["success"], false);
    assert_eq!(reply["message"], "未知反向请求");
}

#[test]
fn closing_transport_fails_pending_requests_and_emits_connection_closed() {
    let (client, outgoing, mut events) = harness();
    let pending = client.pause(1);
    let _request = outgoing.recv().expect("pause 请求");
    client.mark_closed("adapter exited");
    assert_eq!(
        block_on(pending),
        Err(DebugError::Unavailable("adapter exited".into()))
    );
    assert_eq!(
        block_on(events.next()),
        Some(DebugEvent::ConnectionClosed {
            reason: "adapter exited".into()
        })
    );
    assert_eq!(block_on(client.threads()), Err(DebugError::Disconnected));
}

#[gpui_kit::test]
fn spawning_a_missing_adapter_reports_which_command_failed(cx: &mut gpui_kit::TestAppContext) {
    let executor = cx.update(|cx| cx.background_executor().clone());
    let config = DebugAdapterConfig::new("test-dap").with_args(["--interpreter=dap"]);
    let missing = DebugAdapterConfig {
        command: "keyide-definitely-missing-debug-adapter".into(),
        ..config
    };
    match DapServer::spawn(
        &crate::test_support::gpui_runtime::dedicated_runtime(&executor),
        &missing,
        None,
    ) {
        Err(DebugError::Spawn { command, message }) => {
            assert_eq!(command, "keyide-definitely-missing-debug-adapter");
            assert!(!message.is_empty());
        }
        Err(other) => panic!("应报 Spawn: {other:?}"),
        Ok(_) => panic!("缺失适配器不该启动成功"),
    }
}
