# P3 语法层 + 语言服务接口 + LSP · 切片计划

日期：2026-12-17
状态：已完成（2026-12-17；PLAN §1.4 P3 的详细切片；范围/验收以 PLAN §1 为准）

## 1. 目标与验收

在不破坏 P2 真实文件闭环与既有外观的前提下，把编辑器从「纯文本」升级为：

1. **无服务器也有本地语法能力**：Rust / C / C++ 文件打开后由平台 Tree-sitter 语法层提供增量高亮、折叠与大纲（Structure 面板）；编辑器仍可正常编辑/保存。
2. **平台自有 `LanguageService` 契约**：平台定义语言无关的 `LanguageService` trait 与中性数据类型（诊断、补全、hover、定义、引用、文档符号、格式化、code action、capability 协商、文档快照）；**`lsp_types` 等协议类型不出现在平台公开 API、UI 与插件 API**。
3. **LSP 适配器与进程生命周期**：进程内建 LSP 客户端（JSON-RPC framing、initialize/capabilities、didOpen/didChange/didClose、publishDiagnostics、请求/通知、取消、stderr 日志环形缓存、崩溃检测、shutdown/exit）；默认配置 `rust` → `rust-analyzer`，`c`/`cpp` → `clangd`，命令可经扩展点/设置覆盖；服务器缺失/崩溃只降级为「仅语法层」，不拖垮 UI。
4. **产品接线**：打开文件按 `FileType` → 语言 → 语法/服务器配置；编辑器接 LSP 诊断、补全、hover、转到定义（F12，支持跨文件 `window/showDocument`）；语言服务器启动/初始化计入工程 `Readiness`（`Indexing → Ready`）；真实 Rust/C++ 文件验证无服务器高亮/折叠/大纲 + 配置 rust-analyzer/clangd 后诊断/补全/跳转。

**验收**：
- 打开真实 Rust 与 C++ 文件：无服务器时仍有 Tree-sitter 高亮（关键字/类型/函数/字符串/注释/数字等）、可折叠、Structure 面板显示符号大纲。
- 配置 rust-analyzer（本机 PATH 已有）与 clangd（本机 CLion 自带，放 PATH 或设置覆盖）后：initialize 成功、`publishDiagnostics` 显示诊断、补全菜单出现候选、F12/点击跳转定义可用（跨文件打开目标文件并定位）。
- 移除/改坏服务器命令：状态为 Failed/Unavailable，编辑器与语法高亮照常，通知提示一次，不 panic。
- 模型层单测 + 无头用例 + 实机抓图；`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿。

**P3 不做**：原生 PSI/自研语言前端、全量符号索引/工作区符号搜索、内置语言服务器二进制、CMake/compile_commands 工程导入（P4）、深度重构/重命名 UI、语义 token/inlay hints、LSP 增量文本同步（先用 full 同步，协议层可扩展）、多工作区/远程开发。

## 2. 技术裁定

- **Tree-sitter 归属平台**：`crates/keyide-platform/src/language/syntax.rs` 直接依赖 `tree-sitter = 0.27.2`、`tree-sitter-rust = 0.24`、`tree-sitter-c = 0.24`、`tree-sitter-cpp = 0.23`（均 MIT/Apache，且与 gpui-kit 锁文件版本同源，避免重复编译）；平台产出中性 `SyntaxSnapshot { highlights, folds, outline, has_error }`。产品侧 `src/language/highlighter.rs` 实现 gpui-kit 的 `InputHighlighter` seam（`styles` / `fold_ranges`），**不启用 gpui-kit 内置 tree-sitter highlighter**（避免双解析，且平台持有语法层）。
- **语法捕获名**沿用 Tree-sitter 生态名（`keyword` / `function` / `type` / `string` / `comment` 等），样式由 gpui-kit `HighlightStyleResolver`（当前主题 `highlight_theme`）解析；大纲来自语法包 `TAGS_QUERY` 的 `@definition.*` 捕获，按字节区间嵌套成树。
- **平台语言模型**：`LanguageRegistry` 作为 Application 服务（`ServiceContainer`）；内置 rust/c/cpp/json/toml/markdown/text/shell 描述符；`LANGUAGE_EP: ExtensionPoint<LanguageDescriptor>` 供插件贡献/覆盖语言→文件类型→语法/服务器配置。`LanguageService` trait 采用 `Pin<Box<dyn Future<...> + Send>>` 中性异步返回，不依赖 LSP 类型。
- **LSP 客户端**：`crates/keyide-platform/src/language/lsp/`；`lsp-types = 0.97.0` 仅作私有实现依赖（与 gpui-kit 同版本），转换层负责 `lsp_types` ↔ 中性类型；JSON-RPC framing 自实现（Content-Length + `\r\n\r\n`）；stdin/stdout/stderr 阻塞 IO 全部跑在 GPUI `BackgroundExecutor::dedicated()` 上（遵守 D-P3，不建线程池/不引 tokio/rayon）；标准输出 reader 把消息投递给 `LspClient` 状态机并唤醒 `futures::channel::oneshot` 等待者，事件（诊断/状态/日志）经 `futures::channel::mpsc::unbounded` 暴露为 `LanguageEventStream`；请求 Future 被 drop 时回发 `$/cancelRequest`。
- **生命周期**：每个（工程，语言）一个服务器会话；启动即 `initialize`（`ReadinessKind::Indexing` guard 到初始化完成/失败）；`initialized` 后补发已缓存文档的 `didOpen`；文档变更发 full `didChange`；服务器缺失（spawn 失败）或崩溃（stdout EOF/exit）→ `LanguageState::Failed(reason)`，保留诊断缓存/日志，挂起请求失败但 UI 不 panic；下一次需要该语言时允许重启。`shutdown()` 发 `shutdown` + `exit` 并等待/terminate；Drop 取消 dedicated 任务并 kill 子进程。
- **产品接线**：`src/language/`：`LanguageRuntime`（GPUI Global/Entity，持有 `LanguageRegistry`、每语言 `LspSession`、事件消费任务、失败记忆）；`highlighter.rs`（平台快照→`InputHighlighter`）；`providers.rs`（Jupyter 无关：gpui-kit `CompletionProvider`/`HoverProvider`/`DefinitionProvider`/`CodeActionProvider` 适配中性服务，UTF-16 ↔ byte 偏移换算）；`dock/structure.rs`（Structure 面板读活动标签大纲，点击跳到对应字节）；`EditorSession` 为每个标签配置语言/高亮/折叠/LSP provider + show_document 跨文件跳转，诊断事件写回 `EditorState::diagnostics_mut()`；`keymap` 增 `F12` → `GoToDefinition`；语言服务器启动失败用 `Notification::warning` 提示一次。
- **验证**：平台单测（语言注册表/EP、语法高亮/折叠/大纲、LSP framing、JSON-RPC 路由与生命周期、lsp_types↔中性转换、fake `LanguageService`）；产品无头测试（高亮器探针、大纲面板、LSP 事件写诊断/降级、跨文件跳转）；实机用 rust-analyzer 与 CLion 自带 clangd 验证诊断/补全/跳转并抓图。

## 3. 子切片

1. **P3.0**：本计划文档 + PLAN §1.4 P3 状态更新。
2. **P3.1 平台语言模型与注册表**：`language/types.rs`、`language/registry.rs`、`language/mod.rs`；Application 服务注册；`LANGUAGE_EP`；单测（FileType→语言、内置描述符、EP 贡献覆盖、capability 默认值）。
3. **P3.2 平台 Tree-sitter 语法层**：`language/syntax.rs`（Rust/C/C++ 高亮 capture → 非重叠 span、折叠范围、outline 树、错误标记、空/纯文本降级）；单测 + 真实源码样例。
4. **P3.3 产品语法/大纲接线**：`src/language/highlighter.rs`、`dock/structure.rs`、`EditorSession` 配置高亮/折叠/大纲、`panels` 注册 Structure 工厂、F12 键位；无头测试 + 实机无服务器验证。
5. **P3.4 平台 LSP 客户端**：`language/lsp/{protocol,convert,client,server}.rs`；`LspLanguageService` 实现 `LanguageService`；fake transport 单测（initialize/capabilities、request/response、diagnostics 事件、server request 回复、cancel、崩溃、shutdown、日志）；`#[ignore]` 或环境变量门控的真实 rust-analyzer 集成测试。
6. **P3.5 产品 LSP 接线与验证**：`src/language/runtime.rs`、`providers.rs`、EditorSession/EditorPanel 接线、Readiness、通知降级、跨文件跳转；无头测试；实机 rust-analyzer + clangd 诊断/补全/F12 跳转/服务器缺失降级；同步 PLAN §5 / CONVENTIONS / 本文件完成记录。

## 4. 风险与取舍

- Tree-sitter 绑定在测试/实机首次编译需编译 C 语法库（`cc`），构建时间增加但运行时零额外依赖。
- rust-analyzer 启动/索引较慢（数秒）；Readiness 期间 UI 必须照常显示语法高亮与编辑，LSP 请求错误不得覆盖诊断或崩溃。
- clangd 在无 `compile_commands.json` 时只能做单文件 fallback 分析（完整 CMake 导入归 P4）；P3 用单文件/同目录 C++ 头文件验证诊断、补全与跳转。
- 一个文件同一时刻只装一个 highlighter/LSP 会话；多语言注入（HTML/JS 等）不在 P3。
- LSP full 文本同步在大文件上带宽大；P3 先正确优先，增量同步留给后续。
- 语法解析与高亮适配在 GPUI 主线程 render/update 周期内同步执行（小文件 µs~ms 级）；超大文件的后台节流解析列入后续，不在 P3 阻塞验收。

## 5. 完成记录（2026-12-17）

- **平台语言模型与注册表（P3.1）**：`language/descriptor.rs`、`types.rs`、`registry.rs`、`mod.rs`；`Application::new` 注册 `LanguageRegistry::builtin()` 服务；产品 `app.rs` 声明并应用 `LANGUAGE_EP`。内置 8 个语言描述符，默认 `rust`→`rust-analyzer`、`c`/`cpp`→`clangd`；命令可用 `KEYIDE_LANGUAGE_SERVER_<LANGUAGE_ID大写>` 覆盖（如 `KEYIDE_LANGUAGE_SERVER_RUST`、`KEYIDE_LANGUAGE_SERVER_CPP`）。
- **平台语法层（P3.2）**：`language/syntax.rs` + `syntax/{queries,outline}.rs`；Rust/C/C++ 单测覆盖高亮非重叠与捕获名、折叠、嵌套大纲、UTF-16 中文列、空/残缺文件 `has_error`。
- **产品语法接线（P3.3）**：`src/language/highlighter.rs` 实现 gpui-kit `InputHighlighter` seam（均匀样式由 `HighlightStyleResolver` 解析）；`EditorSession` 打开文件按 `FileType`→语言配置高亮器/折叠并维护语法快照；`dock/structure.rs` 为真实 Structure 面板并注册工厂。
- **平台 LSP 客户端（P3.4）**：`language/lsp/{protocol,convert,capabilities,client,documents,incoming,service,server}.rs`。其中 `lsp/mod.rs` 之外不暴露 `lsp_types`；`LspLanguageService` 把 initialize 协商出的 capability 映射为中性 `LanguageCapabilities`，缺能力的请求返回 `Unsupported`。fake transport 单测覆盖 framing、initialize、didOpen 缓冲/didChange/didClose、publishDiagnostics、hover/completion/definition、服务器请求回复、`$/cancelRequest`、错误响应、崩溃与关闭、缺失命令 spawn 失败。
- **产品 LSP 接线（P3.5）**：`src/language/{runtime,providers}.rs` + `workspace_session.rs`/`editor_session.rs`/`workspace.rs`/`app.rs` 接线；`F12` 绑 `GoToDefinition`（`action/catalog.rs` 增 `shortcut_only` 行，静态表 26 条、装配后 35 条）。
- **与计划的偏差**：
  - registry `gpui 0.3.0` 没有本地克隆里的 `BackgroundExecutor::dedicated()`；`LspServer::spawn` 经 `executor.scheduler_executor().spawn_dedicated(move |_| ...)` 启动三条专用任务，仍遵守 D-P3（不建线程池、不引 tokio/rayon）。
  - `apply_diagnostics` 的 `lsp_types` 位置构造放在 `src/language/providers.rs`（gpui-kit seam 适配层），`editor_session.rs` 只消费转换后的 `EditorDiagnostic`，避免 UI 会话层直接碰协议类型。
  - 产品 `anyhow` 仅用于满足 gpui-kit `CompletionProvider`/`HoverProvider`/`DefinitionProvider` 的 `anyhow::Result` 返回类型。
- **验证**：`cargo test` 全绿 **346 passed**（平台 130 = 基线 101 + language 29；根包 216 = P2 基线 200 + P3 新增 16）；`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings` 全绿。无头用例覆盖：高亮器探针、Structure 面板大纲、诊断写回对应标签、LSP 事件写诊断、跨文件 `jump_to_location` 打开目标并选中符号、缺失服务器命令首次报错/后续静默降级、Readiness 从 Indexing 释放回 Ready。实机抓图 `.scratch/p3-*.png`：真实 Rust/C++ 文件在无服务器/隔离配置下高亮、折叠与 Structure 大纲；`rust-analyzer` 与 `clangd` 下诊断、补全候选与 `F12` 定义跳转；缺失服务器时仅一次通知且编辑器与语法高亮可用。
- **已知边界**：clangd 无 `compile_commands.json` 时按单文件/同目录头文件回退（CMake 导入归 P4）；LanguageRuntime 的重启入口 `restart_language` 已备但未绑定 UI；hover/references/formatting/code action 的 service 与 capability 已实现，产品 UI 只接 completion/hover/definition 与诊断；插件贡献动态更新注册表后不会热重启已启动会话。
