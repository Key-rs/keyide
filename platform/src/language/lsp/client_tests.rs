use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use futures::executor::block_on;
use serde_json::{Value, json};

use crate::language::lsp::path_to_file_uri;

use crate::language::lsp::client::LspClient;
use crate::language::lsp::service::LspLanguageService;
use crate::language::types::{
    CompletionContext, CompletionItem, CompletionKind, DocumentHighlightKind, DocumentSnapshot,
    InlayHintKind, LanguageClientInfo, LanguageError, LanguageEvent, LanguageEventStream,
    LanguageService, LanguageState, LineColumn, OutlineKind, TextRange, WorkspaceFolder,
};

struct Harness {
    client: LspClient,
    outgoing: Receiver<Value>,
    events: LanguageEventStream,
    service: LspLanguageService,
}

fn harness(language: &str, root: Option<PathBuf>) -> Harness {
    let folders = root.into_iter().map(WorkspaceFolder::new).collect();
    harness_with_folders(language, folders)
}

fn harness_with_folders(language: &str, folders: Vec<WorkspaceFolder>) -> Harness {
    let (tx, rx) = channel();
    let (client, events) = LspClient::new_with_folders(
        language,
        folders,
        tx,
        LanguageClientInfo::new("test-client").with_version("1.2.3"),
    );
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
        "workspace": {
            "workspaceFolders": {"supported": true, "changeNotifications": true},
        },
        "hoverProvider": true,
        "completionProvider": {"resolveProvider": true},
        "definitionProvider": true,
        "referencesProvider": true,
        "documentSymbolProvider": true,
        "workspaceSymbolProvider": true,
        "documentHighlightProvider": true,
        "documentFormattingProvider": true,
        "codeActionProvider": true,
        "renameProvider": {"prepareProvider": true},
        "signatureHelpProvider": {"triggerCharacters": ["("]},
        "inlayHintProvider": true,
        "semanticTokensProvider": {
            "legend": {
                "tokenTypes": ["keyword", "variable"],
                "tokenModifiers": ["declaration"],
            },
            "full": true,
            "range": true,
        },
        "diagnosticProvider": {
            "interFileDependencies": false,
            "workspaceDiagnostics": false,
        },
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
    h.client.change_document(DocumentSnapshot::new(
        path.clone(),
        "rust",
        3,
        "fn latest() {}\n",
    ));
    h.client.open_document(DocumentSnapshot::new(
        path.clone(),
        "rust",
        2,
        "fn outdated() {}\n",
    ));
    assert_eq!(h.client.state(), LanguageState::Starting);
    assert!(!h.service.capabilities().hover);

    h.client.start_initialize();
    let init = next_outgoing(&h.outgoing);
    assert_eq!(init["method"], "initialize");
    let params = &init["params"];
    let root_uri = path_to_file_uri(&root).unwrap();
    assert_eq!(params["rootUri"], root_uri);
    assert_eq!(params["clientInfo"]["name"], "test-client");
    assert_eq!(params["clientInfo"]["version"], "1.2.3");
    assert_eq!(
        params["capabilities"]["textDocument"]["hover"]["contentFormat"][0],
        "markdown"
    );
    assert!(params["capabilities"]["textDocument"]["rename"]["prepareSupport"] == true);
    assert_eq!(
        params["capabilities"]["textDocument"]["semanticTokens"]["requests"]["full"],
        true
    );
    assert!(params["capabilities"]["textDocument"]["diagnostic"].is_object());
    assert!(params["capabilities"]["textDocument"]["inlayHint"].is_object());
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
    assert!(caps.completion_resolve && caps.rename_prepare);
    assert!(caps.document_highlights && caps.signature_help);
    assert!(caps.inlay_hints && caps.semantic_tokens && caps.pull_diagnostics);
    assert!(caps.workspace_folders);
    let legend = h.service.semantic_tokens_legend().expect("语义 token 图例");
    assert_eq!(legend.token_types, ["keyword", "variable"]);
    assert_eq!(legend.token_modifiers, ["declaration"]);

    let after = drain(&h.outgoing);
    let methods: Vec<&str> = after
        .iter()
        .filter_map(|msg| msg["method"].as_str())
        .collect();
    assert_eq!(methods, ["initialized", "textDocument/didOpen"]);
    let did_open = &after[1]["params"]["textDocument"];
    assert_eq!(did_open["uri"], path_to_file_uri(&path).unwrap());
    assert_eq!(did_open["languageId"], "rust");
    assert_eq!(did_open["version"], 3);
    assert_eq!(did_open["text"], "fn latest() {}\n");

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
        Some(LanguageEvent::Diagnostics { version: Some(2), ref diagnostics, .. })
            if diagnostics.len() == 1
    ));

    for version in [1, 3] {
        h.client.handle_incoming(json!({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": {
                "uri": path_to_file_uri(&path).unwrap(),
                "version": version,
                "diagnostics": [],
            },
        }));
        assert_eq!(h.service.diagnostic_snapshot(&path)[0].message, "unused");
    }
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
fn document_versions_only_advance_until_close_and_reopen() {
    let path = std::env::temp_dir().join("keyide-lsp-version.rs");
    let h = harness("rust", None);
    h.client.start_initialize();
    initialize(&h, all_caps());
    drain(&h.outgoing);

    let snapshot = |version, text| DocumentSnapshot::new(&path, "rust", version, text);
    h.service.open_document(snapshot(10, "let a = 1;"));
    assert_eq!(
        next_outgoing(&h.outgoing)["params"]["textDocument"]["version"],
        10
    );
    h.service.change_document(snapshot(10, "let a = 1;"));
    h.service.open_document(snapshot(10, "let a = 1;"));
    h.service.change_document(snapshot(9, "let a = 0;"));
    assert!(drain(&h.outgoing).is_empty());

    // Edits can advance the platform version without a change in the final text.
    h.service.change_document(snapshot(12, "let a = 1;"));
    let change = next_outgoing(&h.outgoing);
    assert_eq!(change["method"], "textDocument/didChange");
    assert_eq!(change["params"]["textDocument"]["version"], 12);

    h.service.close_document(&path);
    assert_eq!(
        next_outgoing(&h.outgoing)["method"],
        "textDocument/didClose"
    );
    h.service
        .change_document(snapshot(13, "late edit to the closed document"));
    assert!(drain(&h.outgoing).is_empty());
    h.service.open_document(snapshot(1, "reopened"));
    let reopened = next_outgoing(&h.outgoing);
    assert_eq!(reopened["method"], "textDocument/didOpen");
    assert_eq!(reopened["params"]["textDocument"]["version"], 1);
    assert_eq!(reopened["params"]["textDocument"]["text"], "reopened");
}

#[test]
fn progress_end_and_workspace_diagnostic_refresh_emit_refresh_events() {
    let mut h = harness("rust", None);
    // begin/report 不产生结束事件。
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "method": "$/progress",
        "params": {
            "token": "rustAnalyzer/Indexing",
            "value": {"kind": "begin", "title": "Indexing"},
        },
    }));
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "method": "$/progress",
        "params": {
            "token": "rustAnalyzer/Indexing",
            "value": {"kind": "report", "message": "crates"},
        },
    }));
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "method": "$/progress",
        "params": {
            "token": "rustAnalyzer/Indexing",
            "value": {"kind": "end"},
        },
    }));
    assert_eq!(
        block_on(h.events.next()),
        Some(LanguageEvent::ProgressEnd {
            token: "rustAnalyzer/Indexing".into(),
        })
    );

    // workspace/diagnostic/refresh 服务器请求必须被确认并通知前台重新拉取诊断。
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": 77,
        "method": "workspace/diagnostic/refresh",
        "params": null,
    }));
    let response = next_outgoing(&h.outgoing);
    assert_eq!(response["id"], 77);
    assert_eq!(response["result"], Value::Null);
    assert_eq!(
        block_on(h.events.next()),
        Some(LanguageEvent::WorkspaceDiagnosticsRefresh)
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
        "params": {"items": [{"section": "alpha-section"}, {"section": "beta-section"}]},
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
    assert_eq!(
        block_on(h.events.next()),
        Some(LanguageEvent::Log("stderr line".into()))
    );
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
    assert_eq!(
        block_on(h.events.next()),
        Some(LanguageEvent::Log("语言服务器已退出：boom".into()))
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
fn workspace_folders_initialize_and_change_dynamically_with_multiple_roots() {
    let root = std::env::temp_dir().join("keyide-lsp-multi-root");
    let second = std::env::temp_dir().join("keyide-lsp-second-root");
    let third = std::env::temp_dir().join("keyide-lsp-third-root");
    let h = harness_with_folders(
        "rust",
        vec![WorkspaceFolder::new(&root), WorkspaceFolder::new(&second)],
    );
    h.client.start_initialize();
    let init = next_outgoing(&h.outgoing);
    assert_eq!(init["method"], "initialize");
    let params = &init["params"];
    assert_eq!(params["rootUri"], path_to_file_uri(&root).unwrap());
    assert_eq!(params["workspaceFolders"].as_array().unwrap().len(), 2);
    assert_eq!(
        params["workspaceFolders"][0]["uri"],
        path_to_file_uri(&root).unwrap()
    );
    assert_eq!(
        params["workspaceFolders"][1]["uri"],
        path_to_file_uri(&second).unwrap()
    );
    assert_eq!(
        params["workspaceFolders"][1]["name"],
        "keyide-lsp-second-root"
    );
    assert_eq!(
        params["capabilities"]["workspace"]["workspaceFolders"],
        true
    );

    let id = init["id"].as_i64().unwrap();
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {"capabilities": all_caps()},
    }));
    drain(&h.outgoing);
    assert_eq!(
        h.service.workspace_folders(),
        vec![WorkspaceFolder::new(&root), WorkspaceFolder::new(&second)]
    );

    // 服务器请求 WorkspaceFolders 返回全部根。
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": "folders-multi",
        "method": "workspace/workspaceFolders",
    }));
    let response = next_outgoing(&h.outgoing);
    assert_eq!(response["result"].as_array().unwrap().len(), 2);
    assert_eq!(
        response["result"][1]["uri"],
        path_to_file_uri(&second).unwrap()
    );

    // 动态更新：added 第三根、removed 第一根。
    h.service
        .change_workspace_folders(&[WorkspaceFolder::new(&second), WorkspaceFolder::new(&third)]);
    let notification = next_outgoing(&h.outgoing);
    assert_eq!(
        notification["method"],
        "workspace/didChangeWorkspaceFolders"
    );
    let added = notification["params"]["event"]["added"].as_array().unwrap();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0]["uri"], path_to_file_uri(&third).unwrap());
    let removed = notification["params"]["event"]["removed"]
        .as_array()
        .unwrap();
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0]["uri"], path_to_file_uri(&root).unwrap());
    assert_eq!(h.service.workspace_folders().len(), 2);

    // 服务器请求 WorkspaceFolders 也返回更新后的集合。
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": "folders-after",
        "method": "workspace/workspaceFolders",
    }));
    let response = next_outgoing(&h.outgoing);
    assert_eq!(response["result"].as_array().unwrap().len(), 2);
    assert_eq!(
        response["result"][0]["uri"],
        path_to_file_uri(&second).unwrap()
    );
    assert_eq!(
        response["result"][1]["uri"],
        path_to_file_uri(&third).unwrap()
    );

    // 服务器未声明 workspaceFolders 能力时不发送动态通知，但本地集合仍更新。
    let limited = harness("rust", Some(root.clone()));
    limited.client.start_initialize();
    initialize(&limited, json!({}));
    drain(&limited.outgoing);
    limited
        .service
        .change_workspace_folders(&[WorkspaceFolder::new(&second)]);
    assert!(drain(&limited.outgoing).is_empty());
    assert_eq!(
        limited.service.workspace_folders(),
        vec![WorkspaceFolder::new(&second)]
    );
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
fn unversioned_rename_uses_open_target_versions_from_request_dispatch() {
    let root = std::env::temp_dir().join("keyide-lsp-rename-version");
    let source = root.join("source.rs");
    let target = root.join("open.rs");
    let closed = root.join("closed.rs");
    let h = harness("rust", None);
    h.client.start_initialize();
    initialize(&h, all_caps());
    h.service
        .open_document(DocumentSnapshot::new(&target, "rust", 4, "old"));
    drain(&h.outgoing);

    let rename = h.service.rename(&source, LineColumn::new(0, 0), "new");
    let request = next_outgoing(&h.outgoing);
    h.service
        .change_document(DocumentSnapshot::new(&target, "rust", 5, "newer text"));
    h.service
        .open_document(DocumentSnapshot::new(&closed, "rust", 1, "newly opened"));
    let edit = json!({
        "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3}},
        "newText": "new",
    });
    let open_uri = path_to_file_uri(&target).unwrap();
    let closed_uri = path_to_file_uri(&closed).unwrap();
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": request["id"],
        "result": {"changes": {open_uri: [edit], closed_uri: [edit]}},
    }));

    let edit = block_on(rename).unwrap();
    for (path, version) in [(&target, Some(4)), (&closed, None)] {
        let file = edit.changes.iter().find(|file| &file.path == path).unwrap();
        assert_eq!(file.version, version);
        assert!(!file.disk_base);
    }
}

#[test]
fn rename_rejects_the_whole_edit_for_unsupported_resource_ops_or_target_uris() {
    let path = std::env::temp_dir().join("keyide-lsp-rename.rs");
    let uri = path_to_file_uri(&path).unwrap();
    let h = harness("rust", None);
    h.client.start_initialize();
    initialize(&h, all_caps());
    drain(&h.outgoing);

    let range = json!({
        "start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3},
    });
    for (unsupported, expected) in [
        (json!({"kind": "delete", "uri": uri}), "delete"),
        (
            json!({
                "textDocument": {"uri": "untitled:other", "version": 3},
                "edits": [{"range": range, "newText": "name"}],
            }),
            "untitled:other",
        ),
    ] {
        let result = h.service.rename(&path, LineColumn::new(0, 0), "name");
        let request = next_outgoing(&h.outgoing);
        h.client.handle_incoming(json!({
            "jsonrpc": "2.0",
            "id": request["id"],
            "result": {"documentChanges": [
                {
                    "textDocument": {"uri": uri, "version": 2},
                    "edits": [{"range": range, "newText": "name"}],
                },
                unsupported,
            ]},
        }));
        assert!(matches!(
            block_on(result),
            Err(LanguageError::WorkspaceEditRejected(reason)) if reason.contains(expected)
        ));
    }
}

#[test]
fn extended_lsp_requests_round_trip_into_neutral_types() {
    let root = std::env::temp_dir().join("keyide-lsp-extended");
    let path = root.join("main.rs");
    let target = root.join("lib.rs");
    let mut h = harness("rust", Some(root.clone()));
    h.client.start_initialize();
    initialize(&h, all_caps());
    drain(&h.outgoing);
    let _ = block_on(h.events.next());

    // prepareRename / rename
    let prepare = h.service.prepare_rename(&path, LineColumn::new(1, 4));
    let request = next_outgoing(&h.outgoing);
    assert_eq!(request["method"], "textDocument/prepareRename");
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": request["id"],
        "result": {
            "range": {
                "start": {"line": 1, "character": 4},
                "end": {"line": 1, "character": 7},
            },
            "placeholder": "old",
        },
    }));
    assert_eq!(
        block_on(prepare).expect("prepareRename"),
        Some(TextRange::new(LineColumn::new(1, 4), LineColumn::new(1, 7)))
    );

    let rename = h
        .service
        .rename(&path, LineColumn::new(1, 4), "renamed_symbol");
    let request = next_outgoing(&h.outgoing);
    assert_eq!(request["method"], "textDocument/rename");
    assert_eq!(request["params"]["newName"], "renamed_symbol");
    let uri = path_to_file_uri(&path).expect("uri");
    let target_uri = path_to_file_uri(&target).expect("target uri");
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": request["id"],
       "result": {
           "documentChanges": [
               {
                   "textDocument": {"uri": uri, "version": 11},
                   "edits": [
                       {
                           "range": {
                               "start": {"line": 1, "character": 4},
                               "end": {"line": 1, "character": 7},
                           },
                           "newText": "renamed_symbol",
                       },
                       {
                           "range": {
                               "start": {"line": 2, "character": 0},
                               "end": {"line": 2, "character": 3},
                           },
                           "newText": "renamed_symbol",
                       },
                   ],
               },
               {
                   "textDocument": {"uri": target_uri, "version": 4},
                   "edits": [{
                       "range": {
                           "start": {"line": 0, "character": 0},
                           "end": {"line": 0, "character": 3},
                       },
                       "newText": "renamed_symbol",
                   }],
               },
           ],
       },
    }));
    let edit = block_on(rename).expect("rename");
    assert_eq!(edit.changes.len(), 2);
    assert_eq!(edit.edits_for(&path).len(), 2);
    assert_eq!(edit.edits_for(&target)[0].new_text, "renamed_symbol");
    for (path, version) in [(&path, 11), (&target, 4)] {
        let file = edit.changes.iter().find(|file| &file.path == path).unwrap();
        assert_eq!(file.version, Some(version));
    }

    // documentHighlight
    let highlights = h.service.document_highlights(&path, LineColumn::new(1, 4));
    let request = next_outgoing(&h.outgoing);
    assert_eq!(request["method"], "textDocument/documentHighlight");
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": request["id"],
        "result": [
            {
                "range": {
                    "start": {"line": 1, "character": 4},
                    "end": {"line": 1, "character": 7},
                },
                "kind": 3,
            },
            {
                "range": {
                    "start": {"line": 2, "character": 1},
                    "end": {"line": 2, "character": 4},
                },
                "kind": 2,
            },
        ],
    }));
    let highlights = block_on(highlights).expect("documentHighlight");
    assert_eq!(highlights.len(), 2);
    assert_eq!(highlights[0].kind, DocumentHighlightKind::Write);
    assert_eq!(highlights[1].kind, DocumentHighlightKind::Read);

    // signatureHelp
    let signature = h.service.signature_help(&path, LineColumn::new(3, 10));
    let request = next_outgoing(&h.outgoing);
    assert_eq!(request["method"], "textDocument/signatureHelp");
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": request["id"],
        "result": {
            "signatures": [{
                "label": "fn add(left: i32, right: i32) -> i32",
                "documentation": {"kind": "markdown", "value": "Adds numbers"},
                "parameters": [
                    {"label": "left: i32"},
                    {"label": "right: i32", "documentation": "second"},
                ],
            }],
            "activeSignature": 0,
            "activeParameter": 1,
        },
    }));
    let signature = block_on(signature).expect("signatureHelp").expect("有签名");
    assert_eq!(signature.active_parameter, Some(1));
    assert_eq!(signature.signatures[0].parameters.len(), 2);
    assert_eq!(
        signature.signatures[0].documentation.as_deref(),
        Some("Adds numbers")
    );

    // inlayHint
    let hints = h.service.inlay_hints(
        &path,
        TextRange::new(LineColumn::new(0, 0), LineColumn::new(4, 0)),
    );
    let request = next_outgoing(&h.outgoing);
    assert_eq!(request["method"], "textDocument/inlayHint");
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": request["id"],
        "result": [
            {
                "position": {"line": 1, "character": 9},
                "label": ": i32",
                "kind": 1,
                "paddingLeft": true,
                "paddingRight": false,
                "tooltip": {"kind": "markdown", "value": "inferred type"},
            },
            {
                "position": {"line": 1, "character": 12},
                "label": [{"value": "left"}, {"value": ":"}],
                "kind": 2,
            },
        ],
    }));
    let hints = block_on(hints).expect("inlayHint");
    assert_eq!(hints.len(), 2);
    assert_eq!(hints[0].label, ": i32");
    assert_eq!(hints[0].kind, Some(InlayHintKind::Type));
    assert!(hints[0].padding_left && !hints[0].padding_right);
    assert_eq!(hints[0].tooltip.as_deref(), Some("inferred type"));
    assert_eq!(hints[1].label, "left:");
    assert_eq!(hints[1].kind, Some(InlayHintKind::Parameter));

    // semanticTokens/full
    let tokens = h.service.semantic_tokens(&path);
    let request = next_outgoing(&h.outgoing);
    assert_eq!(request["method"], "textDocument/semanticTokens/full");
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": request["id"],
        "result": {"data": [0, 0, 3, 0, 0, 1, 4, 2, 1, 1]},
    }));
    let tokens = block_on(tokens).expect("semanticTokens");
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[0].token_type, "keyword");
    assert_eq!(tokens[0].range.end, LineColumn::new(0, 3));
    assert_eq!(tokens[1].token_type, "variable");
    assert_eq!(tokens[1].range.start, LineColumn::new(1, 4));
    assert_eq!(tokens[1].modifiers, vec!["declaration".to_string()]);

    // pull diagnostics (full + unchanged)
    let diagnostics = h.service.pull_diagnostics(&path);
    let request = next_outgoing(&h.outgoing);
    assert_eq!(request["method"], "textDocument/diagnostic");
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": request["id"],
        "result": {
            "kind": "full",
            "items": [{
                "range": {
                    "start": {"line": 1, "character": 4},
                    "end": {"line": 1, "character": 7},
                },
                "severity": 2,
                "message": "pulled warning",
            }],
        },
    }));
    let diagnostics = block_on(diagnostics).expect("pull diagnostics");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].message, "pulled warning");
    assert!(matches!(
        block_on(h.events.next()),
        Some(LanguageEvent::Diagnostics { ref diagnostics, .. }) if diagnostics.len() == 1
    ));
    assert_eq!(h.service.diagnostic_snapshot(&path).len(), 1);
    let unchanged = h.service.pull_diagnostics(&path);
    let request = next_outgoing(&h.outgoing);
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": request["id"],
        "result": {"kind": "unchanged", "resultId": "diag-1"},
    }));
    assert_eq!(block_on(unchanged).expect("unchanged diagnostics").len(), 1);

    // completionItem/resolve
    let item = CompletionItem {
        label: "foo".into(),
        detail: None,
        documentation: None,
        kind: CompletionKind::Function,
        insert_text: "foo()".into(),
        replace: None,
        sort_text: None,
        filter_text: None,
        data: Some("{\"resolve\":true}".into()),
    };
    let resolved = h.service.resolve_completion(item);
    let request = next_outgoing(&h.outgoing);
    assert_eq!(request["method"], "completionItem/resolve");
    assert_eq!(request["params"]["label"], "foo");
    assert_eq!(request["params"]["data"]["resolve"], true);
    h.client.handle_incoming(json!({
        "jsonrpc": "2.0",
        "id": request["id"],
        "result": {
            "label": "foo",
            "insertText": "foo()",
            "kind": 3,
            "detail": "fn foo()",
            "documentation": {"kind": "markdown", "value": "Resolved docs"},
            "data": {"resolve": true},
        },
    }));
    let resolved = block_on(resolved).expect("resolve completion");
    assert_eq!(resolved.detail.as_deref(), Some("fn foo()"));
    assert_eq!(resolved.documentation.as_deref(), Some("Resolved docs"));
    assert_eq!(resolved.data.as_deref(), Some("{\"resolve\":true}"));

    // 能力未协商时直接 Unsupported，不发请求。
    let limited = harness("text", None);
    assert_eq!(
        block_on(limited.service.rename(&path, LineColumn::new(0, 0), "x")),
        Err(LanguageError::Unsupported { feature: "rename" })
    );
    assert_eq!(
        block_on(limited.service.signature_help(&path, LineColumn::new(0, 0))),
        Err(LanguageError::Unsupported {
            feature: "signature_help"
        })
    );
    assert_eq!(
        block_on(limited.service.pull_diagnostics(&path)),
        Err(LanguageError::Unsupported {
            feature: "pull_diagnostics"
        })
    );
    assert!(drain(&limited.outgoing).is_empty());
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
