use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use futures::executor::block_on;
use serde_json::{Value, json};

use crate::language::lsp::path_to_file_uri;

use crate::language::lsp::client::LspClient;
use crate::language::lsp::service::LspLanguageService;
use crate::language::types::{
    CompletionContext, DocumentSnapshot, LanguageError, LanguageEvent, LanguageEventStream,
    LanguageService, LanguageState, LineColumn, OutlineKind,
};

struct Harness {
    client: LspClient,
    outgoing: Receiver<Value>,
    events: LanguageEventStream,
    service: LspLanguageService,
}

fn harness(language: &str, root: Option<PathBuf>) -> Harness {
    let (tx, rx) = channel();
    let (client, events) = LspClient::new(language, root, tx);
    let service = LspLanguageService::new(client.clone());
    Harness {
        client,
        outgoing: rx,
        events,
        service,
    }
}

fn next_outgoing(rx: &Receiver<Value>) -> Value {
    rx.recv_timeout(Duration::from_secs(1))
        .expect("应有消息写出")
}

fn drain(rx: &Receiver<Value>) -> Vec<Value> {
    let mut out = Vec::new();
    while let Ok(value) = rx.try_recv() {
        out.push(value);
    }
    out
}

fn all_caps() -> Value {
    json!({
        "hoverProvider": true,
        "completionProvider": {},
        "definitionProvider": true,
        "referencesProvider": true,
        "documentSymbolProvider": true,
        "workspaceSymbolProvider": true,
        "documentFormattingProvider": true,
        "codeActionProvider": true,
        "renameProvider": true,
    })
}

fn initialize(h: &Harness, capabilities: Value) {
    let init = next_outgoing(&h.outgoing);
    assert_eq!(init["method"], "initialize");
    let id = init["id"].as_i64().expect("initialize id");
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {"capabilities": capabilities},
    }));
}

#[test]
fn initialize_negotiates_capabilities_and_flushes_buffered_documents() {
    let root = std::env::temp_dir().join("keyide-lsp-root");
    let path = root.join("src/main.rs");
    let mut h = harness("rust", Some(root.clone()));
    h.client.open_document(DocumentSnapshot::new(
        path.clone(),
        "rust",
        1,
        "fn main() {}\n",
    ));
    assert_eq!(h.client.state(), LanguageState::Starting);
    assert!(!h.service.capabilities().hover);

    h.client.start_initialize();
    let init = next_outgoing(&h.outgoing);
    assert_eq!(init["method"], "initialize");
    let params = &init["params"];
    let root_uri = path_to_file_uri(&root).unwrap();
    assert_eq!(params["rootUri"], root_uri);
    assert_eq!(
        params["capabilities"]["textDocument"]["hover"]["contentFormat"][0],
        "markdown"
    );
    assert!(
        drain(&h.outgoing).is_empty(),
        "initialize 后未响应前不应发 didOpen"
    );

    let id = init["id"].as_i64().unwrap();
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {"capabilities": all_caps()},
    }));

    assert_eq!(h.client.state(), LanguageState::Running);
    let caps = h.service.capabilities();
    assert!(caps.hover && caps.completion && caps.definition && caps.references);
    assert!(caps.document_symbols && caps.workspace_symbols && caps.formatting);
    assert!(caps.code_actions && caps.rename && caps.diagnostics);

    let after = drain(&h.outgoing);
    let methods: Vec<&str> = after
        .iter()
        .filter_map(|msg| msg["method"].as_str())
        .collect();
    assert_eq!(methods, ["initialized", "textDocument/didOpen"]);
    let did_open = &after[1]["params"]["textDocument"];
    assert_eq!(did_open["uri"], path_to_file_uri(&path).unwrap());
    assert_eq!(did_open["languageId"], "rust");
    assert_eq!(did_open["version"], 1);
    assert_eq!(did_open["text"], "fn main() {}\n");

    assert_eq!(
        block_on(h.events.next()),
        Some(LanguageEvent::StateChanged(LanguageState::Running))
    );
}

#[test]
fn document_change_and_close_send_full_sync_and_clear_diagnostics() {
    let root = std::env::temp_dir().join("keyide-lsp-sync");
    let path = root.join("lib.rs");
    let mut h = harness("rust", None);
    h.client.start_initialize();
    initialize(&h, all_caps());
    drain(&h.outgoing);
    // 清掉事件流里的 Running。
    let _ = block_on(h.events.next());

    h.service
        .open_document(DocumentSnapshot::new(path.clone(), "rust", 1, "let a = 1;"));
    let open = next_outgoing(&h.outgoing);
    assert_eq!(open["method"], "textDocument/didOpen");

    h.service
        .change_document(DocumentSnapshot::new(path.clone(), "rust", 2, "let a = 2;"));
    let change = next_outgoing(&h.outgoing);
    assert_eq!(change["method"], "textDocument/didChange");
    assert_eq!(change["params"]["textDocument"]["version"], 2);
    assert_eq!(change["params"]["contentChanges"][0]["text"], "let a = 2;");

    // 发布诊断后再关闭：快照清空并推空诊断事件。
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {
            "uri": path_to_file_uri(&path).unwrap(),
            "version": 2,
            "diagnostics": [{
                "range": {"start": {"line": 0, "character": 4}, "end": {"line": 0, "character": 5}},
                "severity": 1,
                "message": "unused",
            }],
        },
    }));
    assert_eq!(h.service.diagnostic_snapshot(&path).len(), 1);
    assert!(matches!(
        block_on(h.events.next()),
        Some(LanguageEvent::Diagnostics { ref diagnostics, .. }) if diagnostics.len() == 1
    ));

    h.service.close_document(&path);
    let close = next_outgoing(&h.outgoing);
    assert_eq!(close["method"], "textDocument/didClose");
    assert!(h.service.diagnostic_snapshot(&path).is_empty());
    assert_eq!(
        block_on(h.events.next()),
        Some(LanguageEvent::Diagnostics {
            path,
            version: None,
            diagnostics: vec![],
        })
    );
}

#[test]
fn requests_round_trip_hover_completion_and_definition_into_neutral_types() {
    let root = std::env::temp_dir().join("keyide-lsp-requests");
    let path = root.join("main.rs");
    let target = root.join("lib.rs");
    let h = harness("rust", Some(root.clone()));
    h.client.start_initialize();
    initialize(&h, all_caps());
    drain(&h.outgoing);

    // hover
    let hover_future = h.service.hover(&path, LineColumn::new(3, 8));
    let hover_msg = next_outgoing(&h.outgoing);
    assert_eq!(hover_msg["method"], "textDocument/hover");
    assert_eq!(hover_msg["params"]["position"]["line"], 3);
    assert_eq!(hover_msg["params"]["position"]["character"], 8);
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": hover_msg["id"],
        "result": {
            "contents": {"kind": "markdown", "value": "```rust\nfn main()\n```"},
            "range": {"start": {"line": 3, "character": 8}, "end": {"line": 3, "character": 12}},
        },
    }));
    let hover = block_on(hover_future)
        .expect("hover 成功")
        .expect("有 hover");
    assert!(hover.contents.contains("fn main()"));
    assert_eq!(hover.range.expect("范围").start, LineColumn::new(3, 8));

    // completion
    let completion_future =
        h.service
            .completion(&path, LineColumn::new(1, 2), CompletionContext::default());
    let completion_msg = next_outgoing(&h.outgoing);
    assert_eq!(completion_msg["method"], "textDocument/completion");
    assert_eq!(completion_msg["params"]["context"]["triggerKind"], 1);
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": completion_msg["id"],
        "result": [{
            "label": "println!",
            "kind": 3,
            "detail": "macro",
            "insertText": "println!",
        }],
    }));
    let items = block_on(completion_future).expect("completion 成功");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, "println!");
    assert_eq!(items[0].insert_text, "println!");

    // definition (LocationLink → 中性 Location)
    let definition_future = h.service.definition(&path, LineColumn::new(3, 10));
    let def_msg = next_outgoing(&h.outgoing);
    assert_eq!(def_msg["method"], "textDocument/definition");
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": def_msg["id"],
        "result": [{
            "targetUri": path_to_file_uri(&target).unwrap(),
            "targetRange": {"start": {"line": 0, "character": 0}, "end": {"line": 1, "character": 0}},
            "targetSelectionRange": {"start": {"line": 0, "character": 3}, "end": {"line": 0, "character": 7}},
        }],
    }));
    let locations = block_on(definition_future).expect("definition 成功");
    assert_eq!(locations.len(), 1);
    assert_eq!(locations[0].path, target);
    assert_eq!(locations[0].range.start, LineColumn::new(0, 3));
}

#[test]
fn server_requests_receive_minimal_responses() {
    let root = std::env::temp_dir().join("keyide-lsp-server-requests");
    let h = harness("rust", Some(root.clone()));
    h.client.start_initialize();
    initialize(&h, all_caps());
    drain(&h.outgoing);

    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": 900,
        "method": "workspace/configuration",
        "params": {"items": [{"section": "rust-analyzer"}, {"section": "cargo"}]},
    }));
    let response = next_outgoing(&h.outgoing);
    assert_eq!(response["id"], 900);
    assert_eq!(response["result"], json!([null, null]));

    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": "folders-1",
        "method": "workspace/workspaceFolders",
    }));
    let response = next_outgoing(&h.outgoing);
    assert_eq!(response["id"], "folders-1");
    assert_eq!(
        response["result"][0]["uri"],
        path_to_file_uri(&root).unwrap()
    );
    assert_eq!(response["result"][0]["name"], "keyide-lsp-server-requests");

    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": 901,
        "method": "client/registerCapability",
        "params": {},
    }));
    assert_eq!(next_outgoing(&h.outgoing)["result"], Value::Null);

    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": 902,
        "method": "unknown/serverRequest",
    }));
    let error = next_outgoing(&h.outgoing);
    assert_eq!(error["id"], 902);
    assert!(
        error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("unknown/serverRequest")
    );
}

#[test]
fn dropping_a_request_future_sends_cancel_and_error_responses_fail_the_request() {
    let path = std::env::temp_dir().join("cancel.rs");
    let h = harness("rust", None);
    h.client.start_initialize();
    initialize(&h, all_caps());
    drain(&h.outgoing);

    let future = h.service.hover(&path, LineColumn::new(0, 0));
    let request = next_outgoing(&h.outgoing);
    let id = request["id"].as_i64().unwrap();
    drop(future);
    let cancel = next_outgoing(&h.outgoing);
    assert_eq!(cancel["method"], "$/cancelRequest");
    assert_eq!(cancel["params"]["id"], id);

    let future = h.service.hover(&path, LineColumn::new(0, 1));
    let request = next_outgoing(&h.outgoing);
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": request["id"],
        "error": {"code": -32602, "message": "bad params"},
    }));
    match block_on(future) {
        Err(LanguageError::Protocol(message)) => assert!(message.contains("bad params")),
        other => panic!("应返回协议错误，实际 {other:?}"),
    }

    // 能力未协商：直接 Unsupported，不发请求。
    let limited = harness("rust", None);
    limited.client.start_initialize();
    initialize(&limited, json!({}));
    drain(&limited.outgoing);
    match block_on(limited.service.hover(&path, LineColumn::new(0, 0))) {
        Err(LanguageError::Unsupported { feature: "hover" }) => {}
        other => panic!("缺 hover capability 应 Unsupported，实际 {other:?}"),
    }
    assert!(drain(&limited.outgoing).is_empty());
}

#[test]
fn server_exit_fails_pending_requests_and_marks_failed_then_shutdown_is_stopped() {
    let path = std::env::temp_dir().join("crash.rs");
    let mut h = harness("rust", None);
    h.client.start_initialize();
    initialize(&h, all_caps());
    drain(&h.outgoing);
    let _ = block_on(h.events.next());

    let pending = h.service.hover(&path, LineColumn::new(0, 0));
    let _request = next_outgoing(&h.outgoing);
    h.client.push_log("stderr line");
    h.client.mark_exited("boom");
    assert_eq!(
        h.client.state(),
        LanguageState::Failed("语言服务器已退出：boom".into())
    );
    match block_on(pending) {
        Err(LanguageError::Unavailable { reason, .. }) => assert!(reason.contains("boom")),
        other => panic!("崩溃后挂起请求应 Unavailable，实际 {other:?}"),
    }
    assert!(
        h.client
            .logs()
            .iter()
            .any(|line| line.contains("stderr line"))
    );
    assert!(matches!(
        block_on(h.events.next()),
        Some(LanguageEvent::StateChanged(LanguageState::Failed(_)))
    ));

    // 已 Failed 的客户端直接报 Unavailable，不再写请求。
    let future = h.service.hover(&path, LineColumn::new(0, 0));
    assert!(matches!(
        block_on(future),
        Err(LanguageError::Unavailable { .. })
    ));

    h.client.begin_shutdown();
    assert_eq!(h.client.state(), LanguageState::Stopped);
    assert!(matches!(
        block_on(h.events.next()),
        Some(LanguageEvent::StateChanged(LanguageState::Stopped))
    ));
}

#[test]
fn workspace_symbols_round_trip_into_neutral_locations() {
    let root = std::env::temp_dir().join("keyide-lsp-workspace-symbols");
    let path = root.join("src/lib.rs");
    let mut h = harness("rust", Some(root.clone()));
    h.client.start_initialize();
    initialize(&h, all_caps());
    drain(&h.outgoing);
    let _ = block_on(h.events.next());

    let future = h.service.workspace_symbols("Demo");
    let request = next_outgoing(&h.outgoing);
    assert_eq!(request["method"], "workspace/symbol");
    assert_eq!(request["params"]["query"], "Demo");
    let uri = path_to_file_uri(&path).expect("file URI");
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": request["id"],
        "result": [{
            "name": "DemoSymbol",
            "kind": 12,
            "containerName": "demo::module",
            "location": {
                "uri": uri,
                "range": {
                    "start": {"line": 2, "character": 4},
                    "end": {"line": 2, "character": 14},
                },
            },
        }],
    }));
    let symbols = block_on(future).expect("workspace/symbol 成功");
    assert_eq!(symbols.len(), 1);
    assert_eq!(symbols[0].name, "DemoSymbol");
    assert_eq!(symbols[0].detail.as_deref(), Some("demo::module"));
    assert_eq!(symbols[0].kind, OutlineKind::Function);
    assert_eq!(symbols[0].location.path, path);
    assert_eq!(symbols[0].location.range.start, LineColumn::new(2, 4));

    // 未声明能力时直接 Unsupported，不发请求。
    let plain = harness("text", None);
    assert_eq!(
        block_on(plain.service.workspace_symbols("x")),
        Err(LanguageError::Unsupported {
            feature: "workspace_symbols"
        })
    );
    assert!(drain(&plain.outgoing).is_empty());
    assert!(drain(&h.outgoing).is_empty());
}

#[test]
fn incremental_sync_sends_range_change_when_server_negotiates_it() {
    let path = std::env::temp_dir()
        .join("keyide-lsp-incremental")
        .join("lib.rs");
    let mut h = harness("rust", None);
    h.client.start_initialize();
    initialize(
        &h,
        json!({
            "hoverProvider": true,
            "textDocumentSync": 2,
        }),
    );
    drain(&h.outgoing);
    let _ = block_on(h.events.next());
    assert_eq!(
        h.service.capabilities().sync_kind,
        crate::language::types::TextDocumentSyncKind::Incremental
    );

    h.service
        .open_document(DocumentSnapshot::new(path.clone(), "rust", 1, "let a = 1;"));
    let open = next_outgoing(&h.outgoing);
    assert_eq!(open["method"], "textDocument/didOpen");

    h.service
        .change_document(DocumentSnapshot::new(path.clone(), "rust", 2, "let a = 2;"));
    let change = next_outgoing(&h.outgoing);
    assert_eq!(change["method"], "textDocument/didChange");
    assert_eq!(change["params"]["textDocument"]["version"], 2);
    let content = &change["params"]["contentChanges"][0];
    assert_eq!(content["range"]["start"]["line"], 0);
    assert_eq!(content["range"]["start"]["character"], 8);
    assert_eq!(content["range"]["end"]["line"], 0);
    assert_eq!(content["range"]["end"]["character"], 9);
    assert_eq!(content["text"], "2");
}
