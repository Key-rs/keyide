# keyide 总计划（2026-12-23 重写版）

> **唯一有效规划入口**。本文件取代此前的设置页迁移计划与旧版总计划，旧结论只在 git 历史中保留。
> 执行模式：按 SET-8 切片顺序持续推进；每个切片完成「实现 → 真实验证（IDEA 依据/实拍/diff/测试）→ 全量门禁 → 更新本文件检查点 → 代码与文档分开提交、建备份标签」后才进入下一片。

**当前检查点：SET-9 后续差异完成；第三方插件开放生态 Phase 2 及 P2.3.1/P3/P4/P5/P6（独立工作进程、周期更新、审计/持久化日志/清理、旧清单迁移向导、官方插件市场与 CI、Secrets API、发布命令、审计查看/刷新间隔/诊断快照、Windows AppContainer `sandboxed_process` 与宿主能力代理等）完成（2026-12-30）。** SET-9 代码提交 `6082b21383`，Windows 全量 **1386 passed / 5 ignored / 0 failed**，占位扫描 `0 unreviewed / 4 reviewed`，详见测量表 §77。SET-8 设置页收口（MCP 两页按用户 2026-12-25 决定暂缓）与 SET-8E 的统一 `ConfigurableEP` / `schema.form` 保持有效。Grazi 多语言/提交消息/域级规则、原生文件选择器等仍登记为后续差异。

- 第三方插件开放生态 Phase 0（2026-12-29，契约冻结，未提交发布）：新增公开契约 crate `foundation/plugin-api`（`keyide-plugin-api`，仅依赖 `serde`/`serde_json`）、`tools/keyide-plugin-cli`（`keyide-plugin`）CLI、`docs/plugins/`（总览、ADR-001 运行模型与信任边界、清单 v1 规范、安全模型、API 版本策略、Phase 1 验收标准与三个示例清单）及机器可读 JSON Schema。契约冻结声明式/Wasm/受信任进程三类运行模型、权限约束（危险能力必须带约束；宿主启动的 server/debug adapter 必须匹配 `process` 权限）、反向域名 id、SemVer 2.0 与清单/API 版本协商；旧 `config/extensions/*.json` 与 JSON-RPC 协议继续作为内部迁移输入，不在本阶段接入安装/执行。定向验证：`keyide-plugin-api` 18、`keyide-plugin-cli` 8（CLI 集成）、平台 `contract_tests` 2 与 crate 依赖边界 1 通过；schema 与 Rust 校验器对三个示例一致。下一入口：Phase 1（见 `docs/plugins/phase-1-acceptance.md`）。

- 第三方插件开放生态 Phase 1 第一阶段（2026-12-29，未提交发布）：`keyide-plugin-api` 增加 `.keyplugin` 包内容契约（`validate_package_entries`：条目上限 2048、总解压 64 MiB、单文件 32 MiB、清单 256 KiB、路径 255 字节；拒绝绝对/穿越/反斜杠/盘符/重复大小写/符号链接/文件-目录冲突，并校验 wasm component、relative trusted program、relative language server/debug adapter 资源存在）；`tools/keyide-plugin-cli` 统一 CLI 实现 `validate`（清单/目录/`.keyplugin`）、`pack`（递归收集、忽略 `.git`/`node_modules`/`target`、打包前重新校验、临时文件原子落盘）与 `scaffold`（声明式/Wasm 清单与 README），并更新 `docs/plugins/package-format.md`、清单/安全/README/验收文档与 `CONVENTIONS.md`（新增 `foundation/plugin-api` crate 分层与依赖白名单）。定向验证：`keyide-plugin-api`（含包契约测试）、`keyide-plugin-cli` 集成测试与 `keyide-platform` 契约/schema/边界测试通过；下一入口仍为 Phase 1 P1-4（安装/卸载/权限授权）及规范清单适配。

- 第三方插件开放生态 Phase 1（2026-12-29，未提交发布）：新增规范插件管理器 `platform/src/extension_host/canonical/`（`CanonicalPluginManager`：目录/`.keyplugin` staging 安装、`prepare_install`→`install_confirmed` 两阶段权限确认、升级备份/失败回滚、卸载保留 data/设置、`state.json` 持久化并重验清单/授权、依赖经统一 `PluginCatalog` 诊断与自动恢复、贡献经 `ContributionPipeline` 投影命令/设置/语言/文件类型/调试适配器）；新增 Wasmtime 48 组件宿主 `wasm_host.rs` + `platform/wit/plugin.wit`（`host.log`/`host.read-file`/`host.http-get`，fuel 1,500,000、内存 64 MiB、实例 8、读取 1 MiB、HTTP 5s/512 KiB/禁重定向、日志 4 KiB/环形 120 条；已编译组件按内容哈希缓存，循环 trap 实测毫秒级）；受信任进程 `trusted.rs` 负责启动/停止/日志/退出原因；插件页增加安装栏、权限确认/升级差异/trusted 警告卡、规范插件卡（状态、权限、存储目录、错误、日志、启停/重启/停止/卸载）与依赖诊断；`app/src/app.rs` 启动时 `load_installed`；`ExtensionHostRuntime` 启停/重启/切换启用分支到规范管理器；`plugin-api` 校验 trusted_process 必须匹配 `process` 权限；新增 `platform/tests/fixtures/plugin.wasm` 与 `docs/plugins/examples/wasm-analyzer-guest` 源码。验证：平台 canonical 7 + wasm_host 1、`canonical_plugin_tests` 3（UI 安装/升级权限差异/拒绝/禁用/卸载、Wasm UI 安装执行、trusted 警告与持续标示）、p2_2b/p2_2c/p2_2d 回归、`keyide-plugin-api`/`keyide-plugin-cli` 测试、严格 clippy/fmt 定向通过；文档 `docs/plugins/{README,security-model,package-format,phase-1-acceptance}.md` 同步。


- 第三方插件开放生态 Phase 2（2026-12-29，未提交发布）：运行时加固（`state.json` v2 逐文件 SHA-256 完整性锁定 + v1 迁移、加载/贡献/执行/进程启动前重验、后台 Wasm 工作线程 + epoch 取消、插件页取消按钮、受信任进程环境清理与 `taskkill /T /F` 进程树清理）；官方 SDK `foundation/plugin-sdk`（`keyide-plugin-sdk`：WIT、`Plugin` trait、`export_plugin!`、日志/文件/HTTP 包装），Wasm 示例 guest 改用 SDK 并重建 fixture，`scaffold --wasm` 生成随附 SDK 的可构建 guest；语言服务器/调试适配器 `./` 入口在安装包目录解析为绝对路径；新增 `foundation/plugin-signing`（Ed25519/SHA-256、`PackageSignature`、`RepositoryIndex`），CLI 增加 `keygen`/`sign`/`verify`/`repo`，管理器增加受信任发布者、签名包校验、仓库索引验证、更新检查与 `prepare_repository_install`，插件页显示已验证签名；`ExtensionHostService::unified_catalog` 合并规范插件并移除插件页手工拼接；新增 `docs/plugins/{sdk,migration,phase-2-acceptance}.md` 并更新 README/安全模型/包格式/PLAN/CONVENTIONS。


- 第三方插件生态 Phase 2 跟进优化（2026-12-29，未提交发布）：插件页新增「签名与仓库」折叠面板（受信任发布者添加/移除、本地/HTTP(S) 仓库索引检查更新、升级转权限确认）；仓库索引/包支持远程 HTTP(S) 拉取（15s 超时、最多 3 次重定向、1 MiB/64 KiB/64 MiB 限制，SHA-256/签名/清单元数据校验）；`trusted_process` Windows 改用 Job Object（KILL_ON_JOB_CLOSE + TerminateJobObject，回退 taskkill）清理进程树；Wasm 全局并发上限 4；`keyide-plugin migrate <legacy.json> -o <dir>` 自动转换旧静态 Extension Host 清单并生成迁移说明/资产副本；测试补充远程仓库 HTTP 服务、UI 签名/仓库面板、旧清单迁移、全局并发限制。


- 第三方插件生态 Phase 2 跟进优化 2（2026-12-29，未提交发布）：仓库检查/升级包下载移出 UI 线程（`RepositoryClient` 可发送快照 + 后台线程 + GPUI 定时轮询、busy/错误状态）；新增 `repositories.json` 持久化已配置仓库、启动时后台检查、`updates.json` 缓存更新摘要，插件页打开显示缓存更新并支持移除仓库；远程仓库测试覆盖配置刷新/缓存/移除，UI 异步检查测试通过；文档同步。

- 第三方插件生态 Phase 2 跟进优化 3（P2.3，2026-12-29，未提交发布）：Wasm 组件执行迁入独立 `keyide-plugin-worker` 子进程（每插件复用工作进程，回环令牌协议，宿主文件/网络/日志代理回父进程按清单裁决；取消回收子进程后重新拉起，崩溃只标记插件 Failed；停止/禁用/卸载/升级回收）；调试构建缺 worker 保留进程内回退并记录警告，发布构建 fail closed；Windows 打包脚本/NSIS 携带 worker；仓库移除同步修剪 `updates.json` 更新/错误并递增版本、插件页监听版本刷新、显示缓存检查错误；仓库包缓存 128 MiB 上限与安装/卸载清理；新增真实 worker 集成测试。
- 第三方插件生态 P2.3.1（2026-12-30）：Wasm worker 空闲 60s 回收（可配）、最多 8 个空闲 worker；取消感知 HTTP 代理；worker 侧日志限流 512；外部杀进程恢复与空闲回收集成测试；Windows 打包脚本保持携带 worker。仓库移除修剪缓存更新/错误与版本刷新、缓存 128 MiB/安装卸载清理、缓存错误显示。
- 第三方插件生态 P3（2026-12-30）：周期仓库调度（默认 15 分钟可配、互斥、全部失败指数退避、退出停止）；更新徽标与后台刷新；审计日志 `audit.log`（JSONL 4 MiB 轮转，安装/升级/卸载、启停、发布者/仓库、worker/权限拒绝、受信任进程、清理）与插件持久化日志 `logs/<id>.log`（1 MiB 轮转）/导出/清理数据/清理存储；受信任发布者 v2 多公钥、轮换/吊销；官方插件市场 GitHub 仓库 `Key-rs/keyide-plugin-marketplace`（公开，签名索引 + 示例包，固定信任根公钥，插件页一键添加 + 目录浏览/安装）；旧 Extension Host 弃用窗口 2027-06-30、设置页清单状态与迁移向导（共享 `keyide-plugin-migrate` crate 与 CLI 共用）、动态 API 人工改写提示。
- 第三方插件生态 P4（2026-12-30）：`secrets` 权限（多键白名单）+ WIT/SDK/宿主/worker 代理 `get-secret`/`set-secret`/`delete-secret`，凭据库存储（service `keyide.plugin.secret.<id>`，16 KiB 上限）、管理面板密钥保存/轮换/删除与审计；新增共享迁移 crate 已在 P3；官方市场仓库新增第二插件与 0.2.0 升级、`.github/workflows/validate.yml` + Node `scripts/verify-index.mjs` 校验、CLI `publish` 命令；插件页仓库目录搜索/多版本安装升级、审计日志筛选查看、自动检查间隔持久化配置（0 关闭）、持久化日志展示、诊断包 `canonical_plugins` 快照、旧插件卡弃用提示；新增 `adr-002-trusted-process-sandbox.md`（Phase 5 沙箱化方案）。全仓测试发现 9 条既有 app 失败（与本轮插件改动无关，见验收记录）。
- 第三方插件生态 Phase 5（2026-12-30）：新增 `sandboxed_process` 运行模型（清单/schema/包资产/校验：包内 `./` 相对程序、匹配 `process` 权限、拒绝 `filesystem`/`network`/`secrets`；示例 `examples/sandboxed-process.json`）；Windows `platform/src/extension_host/canonical/sandboxed.rs` 使用 AppContainer 零能力令牌启动，包目录递归只读/执行 ACL、零网络、Job Object `ActiveProcessLimit=1` 禁止子进程、最小环境白名单 + 清单 `env`、管道句柄列表，非 Windows 明确拒绝且启动失败写审计；管理器接入启停/退出日志与审计，插件页显示沙箱提示；真实集成测试验证包外读写与包内写入/子进程拒绝、env 可见、父变量不泄漏与审计记录。定向验证：`keyide-plugin-api` 20、`keyide-plugin-signing` 3、`keyide-plugin-sdk` 1、`keyide-plugin-cli` 13；`keyide-platform` lib `extension_host::` 74、`boundary_tests` 16、集成 `sandboxed_process` 1、`extension_host_process` 3；组合根 consent UI 2；`cargo fmt --all -- --check`、严格 Clippy（`-D warnings`）、`i18n_check.py`（overlay 285 keys）与占位扫描（0 unreviewed / 4 reviewed）通过；release 构建 `keyide`/`keyide-updater`/`keyide-plugin-worker` 通过。
- 第三方插件生态 Phase 6（2026-12-30）：为 Windows AppContainer `sandboxed_process` 增加宿主能力代理 v1（`keyide-plugin-api::native_broker` + `canonical/sandbox_broker.rs`）：继承双匿名管道、长度前缀 JSON 帧，按清单逐请求裁决只读工作区 `filesystem`、HTTPS `network` GET 与白名单 `secrets`；`filesystem.write = true`、保留 broker 环境变量覆盖在校验阶段拒绝； 代理限定 1 MiB 文件/512 KiB HTTP/16 KiB secret、禁重定向、审计不记明文，`sandbox_file_read`/`sandbox_http_get`/`sandbox_secret_*`/`sandbox_permission_denied`/`sandbox_invalid_request` 写入审计；管理器传递可信项目根、项目根变化重启、信任撤销回收进程与代理线程；示例 `examples/sandboxed-process-capabilities.json` 与协议文档 `native-broker-v1.md` 同步。验证：`keyide-plugin-api` 21、`keyide-plugin-cli` 13、`keyide-platform` `extension_host::` 76 + 集成 `sandboxed_process` 3（真实 AppContainer 能力代理与根撤销回收）、组合根 sandbox consent UI 1；`cargo fmt --all -- --check`、严格 Clippy（受影响 crate all-targets）、i18n（overlay 285）与占位扫描通过。
- 平台 i18n 与语言包插件（2026-12-26）：英文基础 bundle + 官方 `localization-zh.jar`（`platform/i18n/plugins/localization-zh`）+ `platform/i18n/keyide/zh-CN` 小 overlay；`platform/src/contracts/i18n` 提供 `.properties`/MessageFormat、语言包发现与纯数据安装、`options/ide.general.xml` 持久化、首次启动读取一次系统语言、切换语言仅标记重启并在 `language_region_page` 确认后重启；`PluginOrigin::LanguagePack` 接入插件页「语言包」分区并可启停；迁移 Home、项目切换菜单、主菜单、Language and Region、插件页首批文案，删除 `products/idea` 旧 i18n 资源/API。全工作区 `cargo test --workspace -j 2` 通过（组合根 558、平台 400 + 5 ignored、UI 239、UI model 12）；`cargo clippy --workspace --all-targets -- -D warnings`、`tools/i18n_check.py`、`tools/settings_placeholder_scan.py` 与 Windows 原生中英文验收通过。详见 `docs/2026-12-26-platform-i18n-language-packs.md`。
- D2 定向门禁 79 项通过，见 §70–71；SET-8D 未重跑全工作区，8E 已完成最终全量验收。
- 已完成：恢复 `language.external-resources` 分组与 `language.default-xml-schemas` / `language.json-schema` / `language.json-schema.remote` / `language.xml.catalog` 四页，接入自持状态模块并从 `fixture_pages.rs` 移除对应夹具；四页均与本机实时 IDEA Community 页面逐页截图对比（内容区归一化 diff 2.88% / 0.35% / 6.81% / 1.58%），详情见测量表 §60。
- 已完成 B2：恢复 `group.editor.proofread` + `editor.spelling` + `editor.grazi`；实时 IDEA 内容区对比 diff 3.40% / 3.88%；测试见测量表 §61。
- 已完成 B3：恢复 `editor.code.smart-keys.{html-css,json,markdown,yaml}` 四页；实时 IDEA 对比 diff 0.80% / 6.40% / 8.23% / 5.37%；测试见测量表 §62。
- 已移除 Backup and Sync（`backup-sync`）：用户 2026-12-23 决定开源软件不做 IDEA 自带同步功能；已删除页面实现、描述符、设置入口菜单项、产品菜单项/i18n 与对应测试，目录加入永久缺席守卫。
- B4 单列（用户 2026-12-23 决定）：`language.mermaid` 与 `ai.mcp-server` / `ai.mcp-server.tools` 不纳入 8E。B4 阶段 1 已恢复 `language.mermaid`；MCP 两页按用户 2026-12-25 决定暂缓，不加入生产树（规格保留，见 `.scratch/specs/ai-mcp-server*.md`）。8E 真机复核见到 Mermaid 插件仍禁用；MCP 父子页已可见，但服务器开关关闭。未修改 IDEA 配置。
- SET-8C C0：`accessibility` 的草稿、Apply / Discard 生命周期已迁入独立模块，复用 `RawKeySet`。WSLg 实拍已与 IDEA Community 对照；WSL 全量门禁为 **1285 passed / 5 ignored / 0 failed**（`keyide-base` 在 Linux 上为 43 条，Windows 基线维持不变），见测量表 §63。
- SET-8C C1：外观与系统设置 12 页已迁为自持状态，12 页已实拍并与 IDEA 参考逐页测量，见测量表 §64。
- SET-8C C2/C3：剩余 18 页已自持状态；31 个核心页迁移完毕，`CorePage` 和宿主逐页草稿已移除。插件页使用真实目录，启用/禁用在 Apply 时生效。高级设置用真实选项替换运维卡片，已接入最近文件上限与工具窗口标题拖动。18 页 Windows 实拍及差异见测量表 §65。
- SET-8C 验收完成：代码提交 `ef606c9479`；Windows 全仓 `fmt`、严格 Clippy、check 与测试通过，**1295 passed / 5 ignored / 0 failed**。已登记退役的 `CorePage` 适配器测试；插件与高级设置的 IDEA 差异见 §65，未引入没有数据或运行时消费者的控件。
- SET-8D D0：`editor.code.completion.popup` 改为真实设置页并移出冻结兜底。LSP 已消费键入弹出和字母排序；设置值、联动、校验与 Windows 实拍见 §66。
- SET-9 第二阶段：JSON Schema 改用 `jsonschema`（Draft 4/6/7/2019-09/2020-12、format、本地/远程 `$ref`），增加受设置门控的 `http(s)` 下载与缓存；Grazi 接入 `harper-core` 离线英文校对，消费 checking_context/suppressed/rule_changes，设置页展示真实规则并提供例外添加/删除，编辑器提供替换与“添加到例外”快速修复。详见测量表 §76。
- SET-9 后续差异（SchemaStore）：`platform/src/language/schema_store.rs` 解析/缓存 `schemastore.org/api/json/catalog.json`（2026-12-26 实时目录 1698 项；Java glob 风格 `fileMatch`），产品内置 45 条 `implicitSchemas.json`；运行时按用户映射 > 隐式 Schema > SchemaStore 目录匹配，四个 `language.json-schema.remote.*` 开关全部生效；映射页新增「远程架构 URL」筛选弹层（已注册架构 + SchemaStore 目录）；修复 ureq 3 native-tls provider 配置，远程下载改为共享连接池/并发预热 `$ref`/失败分支降级，pull diagnostics 移出 UI 线程。详见测量表 §77。
- 后续修复（代码 `e2610f9a41`）：打开 Markdown 时编辑器 `schedule_pull_diagnostics` 在 UI 线程同步调用整篇 Grazi 校对（`whole_document`），debug 构建下导致打开/编辑明显卡顿；已将 pull 调用整体移入后台执行器，Grazi `pull_diagnostics` 改为惰性计算并预计算字符偏移与行起点，消除每个 lint 重建整篇字符表和全文扫描。验证：`cargo test -p keyide` 549 passed、`cargo test -p keyide-platform` 395 passed / 5 ignored、`cargo clippy -p keyide-platform -p keyide-ui -p keyide --all-targets -- -D warnings` 与 `cargo fmt --all -- --check` 通过。详见测量表 §77。
 - 后续补齐：拼写检查使用项目级和应用级接受词、自定义纯文本词表以及 Hunspell `.dic`/`.aff`；设置应用后刷新打开文档。`.yaml` / `.yml` 共用 JSON Schema 映射、隐式规则和 SchemaStore，并在编辑器显示带定位的校验诊断。
- Rust 工程识别闭环（阶段 0/1，2026-12-27）：平台新增 `PROJECT_FACET_EP`、工程级 `ProjectFacets` 服务与变更事件流，支持识别器标记文件和 VFS 变更刷新；`LanguageServerConfig.required_facets` 在语言运行时启动/重试前门控服务器，标记移除时通过事件流停止服务器。新增内置 `keyide-language-pack-rust`，承接 Rust 文件类型/语言描述（`rust-analyzer` 要求 `rust` Facet）以及 `Cargo.toml` / `rust-project.json` / `rust-analyzer.toml` 识别（含受限嵌套目录扫描）；产品外壳移除写死的 Cargo Check 状态项、Rust 占位工具窗与 Rust 运行图标。定向验证：语言包 4、平台 `project_model` 6、UI 边界 14、`keyide-product-idea` 66、根包受影响引擎/界面回归（语言运行时 16、编辑器 22、状态栏 6、工具窗/面板 12、语言包 4、产品 7、插件 4）通过；严格 Clippy 通过。Windows 原生实测：仅含 `.rs` 的普通工程无 `rust-analyzer` 子进程，Cargo 工程打开 `main.rs` 后 `rust-analyzer` 正常启动并返回 Code Vision 用法结果。
- Rust 阶段 2（Cargo 外部系统导入，2026-12-27）：内置 `keyide-language-pack-rust` 新增 `CargoSystem` 并注册到 `EXTERNAL_SYSTEM_EP`（order 100，CMake 优先），执行真实 `cargo metadata --format-version 1 --no-deps --manifest-path` 并把 workspace 包映射为中性的 `ProjectModelSnapshot`：包模块（可执行/库）、包根内容根、`src`/`tests`/`benches`/`examples` 源码根、workspace 模块依赖与外部 Crate `Library`、`target_directory` 排除目录；支持嵌套 `Cargo.toml`、`KEYIDE_CARGO` 覆盖、取消、缺工具与解析失败诊断。`CargoSystem::build_script_filter` 只响应 `Cargo.toml`/`Cargo.lock`/`rust-toolchain*`（忽略 `target`），`ProjectImportState` 订阅 Rust Facet 变化，普通文件夹新建 `Cargo.toml` 后自动启动 Cargo 导入。定向验证：语言包 12（含真实 `cargo metadata`、注入 runner、缺失工具、取消、损坏 JSON、嵌套 manifest、过滤）、`keyide` 项目导入 10（成功导入、损坏 manifest 诊断、新建 manifest 自动导入及所有既有导入用例）、平台 `project_model` 6、UI 边界 14、`keyide-product-idea` 66、`keyide-plugin-cmake` 7、根包语言运行时 16 / 语言 7 / 语言包 4 / 插件 4 通过；`cargo fmt --all -- --check` 与受影响 crate 严格 Clippy 通过。Windows 原生实测：双包 workspace 自动导入后 Project 树显示 `app`/`core` 模块，目标面板显示 `Cargo`、排除目录 `target`、`app 可执行 → cargo:core` 与 `core 库`；打开 `app/src/main.rs` 后 `rust-analyzer` 及其 proc-macro 子进程正常启动，Code Vision 显示结果。构建/运行/测试/调试与 SDK 映射留待下一阶段。
- Rust 阶段 3 前半（Cargo 构建与运行，2026-12-27）：`CargoSystem` 实现 `supports_build`/`build_command`：Build 执行 `cargo build`、Clean 执行 `cargo clean`、Rebuild 先 `cargo clean` 再 `cargo build`（平台 `BuildCommand.pre_commands` 顺序执行、失败即停并合并输出）；选中目标 `cargo:<package>` 映射 `-p <package>`，工作目录工程根、透传导入环境并默认 `CARGO_TERM_COLOR=never`。`ExternalProjectSystem` 新增中性 `suggested_run_configurations`；Cargo 导入时为每个 bin target 生成 `cargo run --manifest-path ... -p <package> --bin <bin>` 运行配置（多 bin 以 `pkg (bin)` 区分），`ProjectImportState` 在导入成功后仅当工程尚无运行配置时经 `RunManager` 写入并激活首个配置，`RunWidget` 经设置变更订阅自动刷新标题栏运行配置与运行按钮。定向验证：语言包 14（含 build/clean/rebuild 命令、目标映射、多 bin 运行配置、真实 cargo metadata）、`keyide` 项目导入 11（含真实 Cargo Build/Rebuild/Run/Clean 全链路与自动运行配置）、平台 `execution::` 42、UI 边界 14、`keyide-product-idea` 66、`keyide-plugin-cmake` 7、根包构建运行时 2 / 运行 5 / 标题栏 14 / 语言运行时 16 通过；`cargo fmt --all -- --check` 与 `keyide-platform`/`keyide-language-pack-rust`/`keyide-ui`/`keyide` 严格 Clippy 通过。Windows 原生实测：单包工程自动显示运行配置 `cargo_native`；点击构建后 Build 面板显示 `cargo build --manifest-path ...`、`Compiling`、`Finished`、退出码 0；点击运行后 Run 面板显示 `cargo run ... -p cargo_native --bin cargo_native`、程序输出 `hello from cargo native run` 与退出码 0，运行/构建进程无残留。测试/调试、运行配置参数/环境编辑与 SDK/toolchain 映射留待下一阶段。
- 后续登记项：SchemaStore 匹配仍直接用于校验，尚无编辑器建议横幅；TOML 未接入 Schema，YAML 暂无基于 Schema 的补全或文档提示；仍无原生文件选择器。Grazi 多语言、提交消息检查与域级规则继续单列。
- SET-9 第一阶段：`language.json-schema` 接入平台内置 `JsonSchemaLanguageService`（本地映射校验、语法诊断、编辑器 pull diagnostics 与设置 Apply 后重载）；JSON 架构映射页加入冲突告警/详情弹层与应用内 Schema/映射路径浏览弹层。真实验证修复了自动改名时跨 `cx.update_window` 持有 `RefCell` 读取导致的崩溃；详见测量表 §75。

---

## 1. 目标与固定口径

### 1.1 总目标

1. 继续建设 Rust + gpui-kit 的 IntelliJ Platform 式通用 IDE 基础设施；平台层保持中性，不把 IDEA 产品细节焊进通用层。
2. 参考产品为 **本机 IDEA Community OSS**（`D:\Program Files\JetBrains\IntelliJ IDEA OSS`，`build.txt` = `IC-271.SNAPSHOT`）；设置树、页面布局、控件、文案、颜色、字体、图标、状态与交互逐项对齐。
3. 设置页架构保持四层：
   - 平台中性契约/扩展点/目录装配：`platform/src/contracts/ui/settings.rs`、`keyide_platform::ui::settings::assemble_settings_snapshot`；
   - 通用设置壳与页面框架：`ui/core/src/settings/`（`SettingsView`、`SettingsPagesHost`、`SettingsPageModule<Host>`、`form.rs`/`widgets.rs`/`raw_keys.rs`）；
   - 核心描述符与页面：`ui/core/src/settings/builtin`、`ui/core/src/settings/pages`，以及 `plugins/*` 自有页面；
   - 瘦产品包：`products/idea` / `products/minimal` 只保留品牌/资产/菜单/产品数据/i18n。

### 1.2 设置页唯一分类口径（用户 2026-12-23 确认）

> **IDEA Community OSS 里真实注册的设置页面，全部保留并实现（用户明确排除的 IDEA 自带同步功能除外）；IDEA Community OSS 没有的 keyide 自造页面，全部删除，不得回到设置树。**

执行细则：

1. **判定依据**：本机 IDEA Community OSS 的 jar `META-INF/plugin.xml` / `*.xml` configurable 注册，以及 `.scratch/idea-settings-inventory.json`、`.scratch/idea-settings-scan.json`、`.scratch/specs/*.md`；不以“暂时没后端/没接运行时/旧表没列/已在测试夹具里”为由删除或排除 IDEA 页面。
2. **必须保留/恢复的核验结果（2026-12-23）**：

| 类别 | 数量 | 当前状态 | 计划处理 |
|---|---:|---|---|
| 核心设置页（SET-8C） | 31 | 31 页已迁为自持状态模块，全仓验收通过 | 保持设置生命周期回归 |
| 通用设置页（SET-8D） | 25 | 23 页迁移，2 个幻影项移除；无核心 `generic.page` | SET-8E 已清理剩余兼容层并完成全量验收 |
| 此前误删的 bundled-plugin 页 + 纯分组 | 13 页 + 2 分组 | 已恢复 11 页 + 2 分组；MCP 2 页用户决定暂缓，不在生产树 | SET-8B B1–B3 + B4 阶段 1（Mermaid）完成；SET-8 设置页收口 |
| keyide 自造页 | 7 | 已从设置树/路由删除 | 永久保持删除，SET-8A 加守卫 |
| 已迁入插件模块/独立模块的页面 | 现有专用页 | VCS/Git/GitHub/GitLab/终端/reader-mode/inline 等 | 保持回归，不回退 |

3. **13 个必须恢复的 bundled-plugin 页面**（均已在本机 IDEA OSS 核验）：

   - Smart Keys 4 子页：`editor.code.smart-keys.html-css`（`editor.preferences.webOptions`/`WebSmartKeysConfigurable`）、`editor.code.smart-keys.json`（`editor.preferences.jsonOptions`/`JsonSmartKeysConfigurable`）、`editor.code.smart-keys.markdown`（`Settings.Markdown.SmartKeys`/`MarkdownSmartKeysConfigurable`）、`editor.code.smart-keys.yaml`（`editor.preferences.yamlOptions`/`YAMLSmartOptionsProvider`）。
   - Proofread 2 页：`editor.spelling`（`reference.settings.ide.settings.spelling`/`SpellCheckerConfigurable`）、`editor.grazi`（`reference.settingsdialog.project.grazie`/`GrazieConfigurable`）；恢复分组 `group.editor.proofread`（`proofread`/`ProofreadConfigurable`）。
   - Schemas and DTDs 4 页：`language.default-xml-schemas`（`xml.defaultSchemas`/`DefaultSchemasConfigurable`）、`language.xml.catalog`（`xml.catalog`/`XMLCatalogConfigurable`）、`language.json-schema`（`settings.json.schema`/`JsonSchemaMappingsConfigurable`）、`language.json-schema.remote`（`settings.json.schema.catalog`/`JsonSchemaCatalogConfigurable`）；恢复分组 `language.external-resources`（`preferences.externalResources`/`ExternalResourceConfigurable`）。
   - `language.mermaid`（`Settings.Mermaid`/`MermaidSettingsConfigurable`）——B4 阶段 1 已完成（§74）；8E 真机复核插件禁用。
   - `ai.mcp-server`（`com.intellij.mcpserver.settings`/`McpServerSettingsConfigurable`）、`ai.mcp-server.tools`（`com.intellij.mcpserver.settings.filter`/`McpToolFilterConfigurable`）——用户 2026-12-25 决定暂缓，不加入生产树；规格保留，8E 真机复核父子入口可见，服务器未开启。

4. **7 个永久删除的 keyide 自造页面**：`run`、`debug`、`test`、`build.debugger.dap`、`build.debugger.server`、`build.debugger.profiles`、`language.servers`。底层 run/debug/test/language 运行时能力保留，但不得再以设置页面形式出现；对应旧描述符、路由、测试与残留规格必须清干净。任何新的无 IDEA Community 来源页面同样禁止加入设置目录。
5. **明确不做（用户 2026-12-23 决定）**：`Backup and Sync` / `backup-sync`（IDEA 自带同步功能；开源软件不做）。已从描述符、设置页实现、设置入口菜单、产品菜单、i18n 与测试移除，并加入目录永久缺席守卫，不得恢复。
6. **范围边界**：Java 生态（Java/Kotlin/Groovy/Maven/Gradle 等）与 Ultimate/闭源页面不纳入本轮迁移清单（沿用既有范围边界）；深耦合内部机制（编辑器文本内核、LSP/PSI、DAP、Diff 算法、VCS/构建后端、Extension Host 协议）不重写，但设置页外层必须是真实控件/状态/持久化，禁止占位或假选项。

---

## 2. 工作原则（必须遵守）

1. **不允许偷工减料 / 不伪造页面**：
   - 每页必须有 IDEA Community 真实来源（本机 jar 描述符/源码/语言包/参考截图）与对应 `.scratch/specs` 规格；没有规格先补调研，禁止凭印象造选项。
   - 现有 `fixture_specs.rs`（即使叫“显式规格”）和 `FALLBACK_GENERIC_PAGES` 的旧生成选项不是事实来源；涉及页面一律按 IDEA 源码/规格重做，不得直接包装成完成页。
   - 每页必须有 keyide 真实运行截图 + 自动 diff/测量记录 + 行为/持久化/校验测试；不接受只写自证几何测试。
2. **地基先行（用户 2026-12-22 硬规则）**：
   - 新页面开工前先审计 `form.rs`/`widgets.rs`/`raw_keys.rs`/`registry.rs` 与 `SettingsHarness` 能否承载所需控件/联动/校验/持久化/测试。
   - 缺口先补公共层并回改已有页面；页面只保留专属数据、布局/文案与真实业务回调；禁止绕过公共层重复手写状态机/handler/render 样板。
3. **迁移即减码**：迁移 `CorePage`/generic 页时优先复用 `FormPageModule`、`raw_keys`、`widgets`、`SettingsHarness`，每个切片报告页面文件行数变化与复用证据，避免把 host 旧代码原样搬成新文件。
4. **保持行为与基线**：已完成页面（不含已移除的 Backup and Sync）+ `editor.code.completion.inline` 的 UI/像素/持久化行为不得回退；测试数量不得低于当前基线（除非明确登记过时测试删除）；每片全量门禁绿。
5. **备份与提交**：改动前/后各建备份标签；代码/测试与文档分开提交；提交后同步本文件检查点；不得提交 `.scratch/` 临时证据；`_ref/intellij-community` 与本机 IDEA 配置只读。

---

## 3. 当前基础与已完成状态

### 3.1 已有页面框架与页面

- `SettingsPageModule<Host>` 已支持 `host` 上下文、`node` 渲染、`owns_key`、`after_apply`、`input_entities`、`debug_*` 测试观察口；插件页按 factory key 首次渲染懒实例化。
- 以下专用页已是新框架模块或已稳定：`editor.reader-mode`（独立模块）、`editor.code.completion.inline`（无状态信息页，点击链接导航 plugins）、VCS hub + 11 个 VCS/Git/GitHub/GitLab 页面（`plugins/vcs`、`plugins/git`、`plugins/vcs-github`，`FormPageModule`）、`tools.terminal`（`GenericPageModule` 懒工厂）。
- **31 个核心页**（SET-8C）：全部由页面模块持有草稿与生命周期；`SettingsPagesHost` 统一装配模块、处理导航及事务，不保存逐页状态。独立的 `editor.code.completion.inline` 不计入这 31 页。实拍与行为证据见测量表 §63–65。
- **24 个仍用 generic 的核心页**（SET-8D）：10 页显式旧规格（`build.run-targets`、`editor.code-style`、`editor.code.postfix`、`editor.encoding`、`editor.file-types`、`editor.inspections`、`editor.intentions`、`editor.language-injection`、`editor.templates`、`tools.startup-tasks`）+ 14 页 `FALLBACK_GENERIC_PAGES` 冻结兜底（`build.clouds`、`build.debugger`、`build.run-widget`、`build.tools`、`editor.code-editing`、`editor.font`、`editor.general.appearance`、`editor.general.gutter-icons`、`editor.general.tabs`、`editor.inlay-hints`、`language.default-exclusions`、`language.template-data-languages`、`tools.external-diff-tools`、`tools.web-browsers.live-preview`）。D0 `editor.code.completion.popup` 已从兜底迁出。
- **13 个 bundled-plugin 页面 + 2 个分组**：B1～B3 已恢复 10 页和 2 个分组；B4 阶段 1 已恢复 Mermaid（累计 11 页）；MCP 2 页按用户 2026-12-25 决定暂缓，不在生产树，见顶部检查点。

### 3.2 证据与工具入口

| 用途 | 路径 |
|---|---|
| IDEA 设置页描述符/扫描/规格 | `.scratch/idea-settings-inventory.json`、`.scratch/idea-settings-scan.json`、`.scratch/specs/*.md` |
| IDEA 参考截图 | `.scratch/idea-ref/settings/*.png` |
| 像素/测量证据表 | `docs/2026-12-21-ui-pixel-parity-measurements.md` |
| 公共页面框架 | `ui/core/src/settings/pages/{form.rs,widgets.rs,raw_keys.rs,registry.rs,generic.rs}` |
| 核心页装配与自持状态模块 | `ui/core/src/settings/pages/{mod.rs,owned_page.rs}` |
| 通用规格/冻结兜底（待逐步清空） | `ui/core/src/settings/pages/{fixture_specs.rs,spec.rs}` |
| 测试底座 | `app/src/tests/settings/support.rs`、`app/src/tests/settings/` |
| 参考仓库（只读） | `D:\Users\ASUS\ZCodeProject\_ref\intellij-community` |

---

## 4. 实施切片：SET-8 设置页收口

### SET-8A 规则固化、规格补齐与守卫

目标：让“IDEA 有则保留/无则删除”成为代码与文档可验证规则，不进入页面实现前先把口径钉死。

1. **文档对齐**：本文件与 `CONVENTIONS.md` 删除“13 个 bundled-plugin 页面为非目标/12 个无后端页面”等旧表述；统一记录 13 页 + 2 分组恢复清单和 7 自造页永久删除清单。
2. **自造页清扫与守卫**：
   - 全仓复查 7 个自造页面 ID 在描述符、路由、i18n、spec、测试夹具、文档中的残留；如有残留一并删除（不删底层运行时能力）。
   - 在 `ui/core/src/settings/catalog.rs` 增加守卫：7 个自造 ID 永不出现在生产树；新增生产页必须有真实 IDEA 来源字段/登记。
   - 移除 `catalog.rs` 中针对 13 个 bundled 页面/2 分组的“生产缺席断言”，改为“恢复后存在断言”。
3. **补齐缺失规格**（已有 `.scratch/specs` 的 7 页：`editor-spelling`、`editor-grazi`、`language-default-xml-schemas`、`language-xml-catalog`、`language-json-schema`、`language-json-schema-remote`、`language-mermaid`；待补 6 页）：
   - Smart Keys 4 页：`editor.code.smart-keys.{html-css,json,markdown,yaml}`；
   - MCP 2 页：`ai.mcp-server`、`ai.mcp-server.tools`。
   规格必须包含：IDEA 注册来源、真实控件/默认值/作用域/key、启用/禁用与联动、持久化键、页面几何/文案；无真实运行时后端的开关/按钮须按 IDEA 语义只实现真实可用部分，不得伪造行为。
4. **恢复方案确认**：13 页的 owner 使用 `BuiltinOwner::Plugin("<IDEA plugin id>")`（真实 plugin id 见 §1.2），描述符进 `ui/core/src/settings/builtin/descriptors.rs`（可拆分为 `plugin_descriptors.rs`）；页面工厂在 `ui/core/src/settings/pages/` 或对应插件 crate 注册，保证目录装配无缺工厂诊断。
5. **验收**：文档一致；守卫测试红→绿；无代码行为回退；全量门禁仍为 ≥1276 passed / 5 ignored / 0 failed（仅新增守卫测试计数可增加）。

### SET-8B 恢复 13 个 bundled-plugin 页面 + 2 个分组

原则：**一页一实现、一页一证据**；不能重新加回 `generic.page` 假表单。每页恢复顺序按依赖/复杂度分 4 批，每批完成后跑全量门禁并提交，批次内页面共享公共控件时先补 `widgets.rs`/`form.rs`。

- **B1 — Schemas and DTDs（4 页 + 分组）**：
  - 分组 `language.external-resources`（`preferences.externalResources`/`ExternalResourceConfigurable`）；
  - `language.default-xml-schemas`（默认 HTML/XML schema 单选组）；
  - `language.xml.catalog`（XML Catalog 属性文件输入 + 浏览）；
  - `language.json-schema`（JSON Schema Mappings Master-Details 空态/映射/持久化）；
  - `language.json-schema.remote`（远程 JSON Schemas 复选框/链接/持久化）。
  - 详细依据已在 `.scratch/specs/language-{default-xml-schemas,xml-catalog,json-schema,json-schema-remote}.md`。
- **B2 — Proofread（2 页 + 分组）**：
  - 分组 `group.editor.proofread`（`proofread`/`ProofreadConfigurable`）；
  - `editor.spelling`（拼写页：真实选项/词典/自定义词典/作用域与持久化）；
  - `editor.grazi`（语法和风格页：Scope/Rules/Exceptions tab、File types、Check in、持久化）。
  - 详细依据在 `.scratch/specs/editor-spelling.md`、`editor-grazi.md`。
- **B3 — Smart Keys 语言子页（4 页）**：
  - `editor.code.smart-keys.html-css`（`editor.preferences.webOptions`）、`.json`（`editor.preferences.jsonOptions`）、`.markdown`（`Settings.Markdown.SmartKeys`）、`.yaml`（`editor.preferences.yamlOptions`），挂到现有 `editor.code.smart-keys` 分组/槽位，顺序/标题按 IDEA XML；
  - 先补 4 页真实规格（控件/默认值/键/作用域），再实现为独立模块或共享 `FormPageModule` 规格；不得复用旧 `fixture_pages` 里的臆造选项。
- **B4 — Mermaid + MCP（3 页）**：
  - `language.mermaid`（单 Theme 下拉 6 项：Follow IDE/Default/Neutral/Dark/Forest/Base，真实 `mermaid.settings.theme` 持久化）——**阶段 1 已完成**，见测量表 §74；
  - `ai.mcp-server`（MCP 服务器父页/设置；规格见 `.scratch/specs/ai-mcp-server.md`；用户 2026-12-25 决定暂缓）；
  - `ai.mcp-server.tools`（公开工具过滤子页；规格见 `.scratch/specs/ai-mcp-server-tools.md`；用户 2026-12-25 决定暂缓）。
- **每批 DoD**：
  - 描述符恢复（source_id/key/bundle/owner/parent/weight/scope）且目录装配测试更新；
  - 生产 `SettingsPageModule`/`FormPageModule` 实现 + 真实控件/持久化/校验/联动测试；
  - IDEA 参考截图 + keyide 实拍 + diff/测量表更新；
  - 对应旧测试夹具规格从 `fixture_pages.rs` 移除或改造成不再依赖生产页的独立通用夹具；
  - 全量门禁绿，测试数不下降。

### SET-8C 31 个核心页状态模块化（`CorePage` → 自持状态模块）

目标：把 `SettingsPagesHost` 中的页面专属状态、draft、updates/validate/discard/render 逻辑迁入自持状态的 `SettingsPageModule`；host 只保留公共宿主/服务与注册表，最终删除 `CorePage` 适配器与页面字段。

- **C0 — 试跑页（1 页）**：`accessibility`。验证自持状态模块模式：页面状态结构体所在文件、`FormPageModule`/`raw_keys` 复用、host 字段与 `CorePage` 条目删除、现有截图回归、测试保持。确定模板后进入批量迁移。
- **C1 — 外观与系统设置（12 页）**：
  `look-feel`、`menus-toolbars`、`file-colors`、`scopes`、`notifications`、`system-settings.updates`、`system-settings.privacy`、`system-settings.date-format`、`system-settings.certificates`、`system-settings.http-proxy`、`system-settings.passwords`、`system-settings.language-region`。
  重点：主题/语言/通知/代理等 `after_apply` 运行时副作用必须保持在模块 `after_apply` 中；`appearance_ui`/各系统页状态从 host 迁出。
- **C2 — 编辑器/工具/根页（12 页）**：
  `editor.general.breadcrumbs`、`editor.general.console`、`editor.general.sticky-lines`、`editor.code.folding`、`editor.general.import`、`editor.live-templates`、`editor.console-font`、`tools.actions-on-save`、`tools.external-tools`、`plugins`、`advanced-settings`、`keymap`。
  其中 `plugins`/`advanced-settings` 同步完成像素对齐（`plugins` 复用统一插件目录/运行期 Extension Host 列表；`advanced-settings` 按 IDEA 真实选项）；`editor.console-font`/`keymap` 的 `after_apply` 运行时副作用随模块迁移。
- **C3 — 数据/列表页（6 页）**：
  `data-editors`、`quick-lists`、`required-plugins`、`trusted-locations`、`path-variables`、`presentation-assistant`。
  重点：复杂表格/弹层/Master-Details 状态保留真实持久化键与全部现有测试；可抽公共表格/弹层控件到 `widgets.rs`。
- **每页 DoD**：
  - host 中该页字段、`*_page`/`*_updates`/`*_discard` 等页面专属方法删除，`core_modules.rs` 对应 `CorePage::new` 删除；
  - 模块自持状态与生命周期（dirty/inputs/validate/build_updates/mark_saved/discard/after_apply）；
  - 现有行为/几何/像素测试全部通过，必要时补模块级状态测试；
  - 代码行数变化记录（优先净减或至少不因搬迁膨胀）；
  - 全量门禁绿。
- **C 切片收口**：`core_modules.rs` 仅剩过渡壳直至清空；`SettingsPagesHost` 删除 31 页状态字段与专用类型引用；`SettingsPagesHost` 只负责目录/选择/导航/通用服务/模块注册。

### SET-8D 25 个 generic 页真实化（清空 `generic.page` 兜底）

目标：处理 25 个通用条目：真实可用项迁为基于 IDEA 来源的专用页或 `FormPageModule`，未满足官方 provider 条件的幻影项从内置目录移除；禁止把旧 `fixture_specs.rs`/`fallback_spec` 的臆造选项直接改成新模块。

- **D0 — 试跑页（1 页）**：`editor.code.completion.popup`（按 `.scratch/specs/editor-code-completion-popup.md` 实现真实选项/默认值/持久化，替代 generic）；确定「真实规格 → FormPageModule/专用模块 → 测试 → 移出 fallback」模板。
- **D1 — 编辑器页（其余 14 页，分两批）**：
  - D1a（7 页）：`editor.general.appearance`、`editor.general.tabs`、`editor.general.gutter-icons`、`editor.code.postfix`、`editor.code-editing`、`editor.font`、`editor.code-style`；
  - D1b（7 页）：`editor.inspections`、`editor.templates`、`editor.encoding`、`editor.file-types`、`editor.inlay-hints`、`editor.intentions`、`editor.language-injection`。
  - 重点：`editor.font`/`editor.console-font` 字体族/字号联动与默认值；`editor.code.postfix`/`editor.inspections`/`editor.intentions`/`editor.templates` 等列表/树/编辑器的真实交互按 `.scratch/specs/` 页面规格实现，不得用简单表单冒充。
- **D2 — 构建页（5 项）**：
  迁移 `build.tools`、`build.debugger`、`build.run-widget`；`build.debugger` 是 IDEA 调试器设置主页，不恢复已删 DAP 自造页。运行微件对应 KeyIDE 实际可用的运行标题栏；IDEA 参考页随旧版实验工具栏启用才出现。
  `build.run-targets` 依赖 Ultimate 模块，`build.clouds` 依赖纳入目录的真实云部署 provider；当前均不满足，撤掉无条件内置项与旧 `default_target/workdir/build_before_run` 假选项，保留通用插件贡献路径。
- **D3 — 语言与工具页（5 页）**：
  `language.default-exclusions`、`language.template-data-languages`、`tools.external-diff-tools`、`tools.startup-tasks`、`tools.web-browsers.live-preview`。
  重点：`language.default-exclusions` 的 IDEA id 为 `analysis.ignore.defaults`；`tools.external-diff-tools` 为 `diff.external`；`tools.web-browsers.live-preview` 为 `reference.settings.ide.settings.web.browsers.live.preview`。
  已实现分析排除、模板语言解析、Git 外部差异及工程启动任务；模板解析依赖实际模板提供者，启动任务只接受本机私人配置。外部合并支持测试运行，实际冲突解决仍走内置流程。预览页具备独立的文档重载订阅策略；未提供预览渲染器或 HTTP 服务器，不显示无效端口/访问控制。
- **每页 DoD**：
  - `fixture_specs.rs` 对应旧规格臂或 `FALLBACK_GENERIC_PAGES` 条目删除；
  - 描述符工厂键从 `generic.page` 改为真实 factory key（或显式 `schema.form` 且字段来自 IDEA 真值）；缺少合格 provider 的条目从核心目录撤回，目录装配/DI 测试同步；
  - 真实控件/默认值/范围校验/持久化键/作用域/联动测试 + 参考截图/diff/测量表；参考提供者不启用时注明条件和本地源码依据，不用搜索匹配的其他页面冒充截图。
  - 全量门禁绿。
- **D 切片收口**：删除 `FALLBACK_GENERIC_PAGES`、`fallback_spec`、`fixture_specs.rs` 及其测试；核心描述符不再出现 `generic.page`；未知 generic 页返回空/诊断；只保留真正需要通用表单的插件注册规格（如 terminal）和 Extension Host `schema.form`。

### SET-8E 兼容层清理、全量验收与文档收尾

> 状态：已完成（代码 `7e7bc8b5ca`，Windows 全量门禁 **1354 passed / 5 ignored / 0 failed**，占位扫描 `0 unreviewed / 4 reviewed`；原生证据与差异见测量表 §73）。

1. 删除已无用的过渡代码（`CorePage` 适配器和 31 页的宿主草稿已在 SET-8C 移除）：
   - `app/src/tests/settings/fixture_pages.rs` 中已迁入生产的 bundled/自造测试页规格，仅保留真正需要动态插件测试的 EP 夹具；
   - 旧 `SETTINGS_PAGE_EP`/legacy `plugin.schema` 若已无消费者则清理（保留 Extension Host schema 路径），由测试守卫确认无回归。
2. 守卫与验收：
   - 生产设置树无 7 个自造 ID、无占位/假页面；每个生产页面有 IDEA 来源依据/真实实现/工厂；
   - 验证 31 个核心页、23 个已迁移通用页、至少 11 个恢复页（B4 阶段 1 后包含 Mermaid）、2 个恢复分组及 inline 的真实目录和工厂；2 个 provider 不满足的旧通用页及用户暂缓的 MCP 两页应缺席。
   - 现有已完成页面（不含已移除 Backup and Sync，另含 inline）的像素/行为/持久化测试保持全绿；
   - 全量门禁（fmt/clippy/check/test workspace）全绿，测试数 ≥ 迁移前基准；可见占位扫描用户可见命中=0；
   - 更新 `PLAN.md` 检查点、`CONVENTIONS.md`、测量证据表与必要的 `THIRD_PARTY_NOTICES.md` 注记；代码/文档分开提交，建完成备份标签。

### SET-9 设置值运行时消费补齐（已完成）

> 第一阶段完成（代码 `ecce648250`，Windows 全量 **1368 passed / 5 ignored / 0 failed**，详测量表 §75）；第二阶段完成（代码 `8b05241955` / `039eca2e8e`，Windows 全量 **1375 passed / 5 ignored / 0 failed**，占位扫描 `0 unreviewed / 4 reviewed`，详测量表 §76）；SchemaStore 后续差异完成（代码 `6082b21383`，Windows 全量 **1386 passed / 5 ignored / 0 failed**，占位扫描 `0 unreviewed / 4 reviewed`，详测量表 §77）。

目标：在不新增假页面、假控件的前提下，把已恢复设置页里的真实设置接到真实运行时。

- 已完成第一阶段（`language.json-schema`）：平台内置离线 JSON Schema 校验服务（File/Pattern/Directory 映射、文档诊断与语法错误、本地 `$ref` 与常用关键字子集）；产品注入内置服务工厂；编辑器在打开和节流文档同步后拉取诊断；设置 Apply 后经 `SettingsHost::reload_language` 重装服务并刷新打开文档；JSON 架构映射页冲突告警/详情弹层、应用内 Schema 与映射路径浏览弹层。
- 已完成第二阶段（B1/B2）：`platform/src/language/json_schema.rs` 用 `jsonschema` 替换手写子集校验器，支持 Draft 4/6/7/2019-09/2020-12、`format` 断言、跨文件本地 `$ref` 与远程 `$ref`；顶层 `http(s)` Schema 由 `ureq` 下载，限制协议/用户信息/超时/重定向/大小并缓存 5 分钟，受 `language.json-schema.remote.remote_activity_enabled` 门控。新增 `platform/src/language/grazi.rs`（`harper-core` 离线英文校对），产品配置语言文本提取器；真实消费 checking_context、suppressed、rule_changes；编辑器快速修复支持替换和“添加到例外”，设置页展示真实规则并可添加/删除例外；`editor.grazi` raw keys 在启动时注册，Apply 后重载语言运行时。
- 已完成 SchemaStore 后续差异：`platform/src/language/schema_store.rs` 负责 SchemaStore 目录解析、5 分钟进程缓存、4 MB 上限、受限 30 秒 HTTP 下载与 `fileMatch` 匹配；`products/idea/src/language.rs` 从四个 Project raw key 构造 `JsonSchemaRemoteSettings` 并注入内置 45 条隐式 Schema；`products/idea/resources/json_schema/implicit_schemas.json` 保存文件名→Schema URL 目录。运行时匹配顺序为用户映射 > 隐式 Schema > SchemaStore 目录，`remote_activity_enabled` 关闭时不发起任何远程请求；`prefer_remote_schemas` 在服务重装后强制刷新目录/远程 Schema，同一服务内仍复用 5 分钟缓存。远程下载使用共享 ureq Agent + native-tls provider，并发预热外部 `$ref`，失败 `$ref` 宽松降级以保留其它字段诊断；pull diagnostics 在后台线程执行避免阻塞 UI。
- 页面与状态接线：`language.json-schema.remote` 的 Apply 后经 `SettingsHost::reload_language` 重新装载服务；四个 raw key 在启动 schema 注册阶段注册。JSON 架构映射页 Schema 字段右侧新增地球按钮，打开「远程架构 URL」筛选弹层：分组列出「已注册的架构」（当前映射目标去重）与「SchemaStore.org 架构」（后台加载，遵守远程/目录开关），选中后写入路径并按 IDEA `force=true` 语义改名；列表上限 200 行并提示输入筛选条件。
- 已登记边界：SchemaStore 目录匹配当前直接用于诊断（KeyIDE 尚无 IDEA 式编辑器通知建议横幅）；Schema 校验覆盖 JSON 与 YAML，TOML 未接入；无原生文件选择器（以应用内路径弹层替代）；Grazi 语法与风格检查仍仅支持英文，提交消息检查、域级规则映射待后续。

---

## 5. 单页标准施工流程

每个页面/每批页面都按此顺序执行：

1. **读依据**：`.scratch/specs/<page>.md`（没有则先调研补规格） + 本机 IDEA OSS jar XML/语言包/源码 + `.scratch/idea-ref/settings/<page>.png`。
2. **审地基**：确认 `form.rs`/`widgets.rs`/`raw_keys.rs` 能承载控件/联动/校验/弹层；缺口先补公共层并加框架测试。
3. **实现/迁移**：页面模块自持状态（或 `FormPageModule` + raw keys），真实 IDEA 持久化键/作用域；同步更新描述符工厂键/目录测试，删除对应旧 `CorePage`/generic 规格/测试残留。
4. **验证**：
   - 行为/持久化/校验测试（真实控件与状态，不做自证几何常量）；
   - keyide 桌面实拍截图 + 自动 diff/测量记录（优先用 `tools/ui_regression.py`/`settings_page_diff.py`），更新 `docs/2026-12-21-ui-pixel-parity-measurements.md`；
   - 页面差异修到可接受/结构 0 偏移，残差说明中英文文案/截断等合理差异；
   - 全量门禁：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -j 2 -- -D warnings`、`cargo check --workspace --all-targets -j 2`、`cargo test --workspace -j 2`；
   - 可见占位扫描用户可见 = 0。
5. **提交与备份**：代码/测试提交（如 `feat(settings): ...`），文档更新单独提交（`docs(plan): ...`）；改前/改后打备份标签；工作区保持干净。

---

## 6. 门禁、基线与协作规则

- **基线**：`1386 passed / 5 ignored / 0 failed`（SET-9 SchemaStore 后续完成后，2026-12-26）。分解：组合根 548、`keyide-base` 45、`keyide-tasks` 19、`keyide-settings` 18、`keyide-platform` 392 + 5 ignored、`keyide-language-pack-core` 13、`keyide-language-pack-ui` 9、`keyide-ui-model` 12、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-plugin-git` 1、`keyide-plugin-vcs` 8、`keyide-plugin-vcs-github` 1、`keyide-product-idea` 70、`keyide-product-minimal` 5、`keyide-ui` 235。本阶段新增平台 `language::schema_store` 3 条、`language::json_schema` 4 条、`keyide-product-idea` 1 条、组合根 3 条；其余除非明确登记，测试数量不得低于该基线。
- **每片必跑**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -j 2 -- -D warnings`、`cargo check --workspace --all-targets -j 2`、`cargo test --workspace -j 2`；页面切片加实拍/diff/测量表更新；全量测试统一 `-j 2` 控内存。
- **模块/边界**：遵守 `CONVENTIONS.md` 的 17 crate 分层与依赖白名单、UI 公开门面 `keyide_ui::api`、产品包不得持有设置页实现/描述符；核心页状态迁入 `SettingsPageModule` 后不得回流宿主字段。
- **多子智能体**：可并行做只读调研、独立页面实现、测试/证据整理；共享文件（`PLAN.md`、`CONVENTIONS.md`、测量表、`core_modules.rs`/`mod.rs`/`spec.rs`/`Cargo.toml`、同一批页面共享文件）单写者串行；子智能体不得 commit/改参考仓库；主会话复核、串行跑门禁并提交。
- **参考源与许可**：本机 IDEA OSS 安装包与 `_ref/intellij-community` 只读；派生内容登记 `THIRD_PARTY_NOTICES.md`；只使用 Apache-2.0 Community 资产，不使用 Ultimate/闭源资产。
- **安全**：`HANDOFF-SECRETS.md` 永不提交；不修改 `C:\ProgramData\douyin-guard` 相关配置/状态/任务；不执行破坏性 git 操作。

---

## 7. 当前入口

- 已完成：SET-0..SET-8 设置架构重设计与此前 42 页 / `editor.code.completion.inline` 实现；2026-12-23 设置目录核验与计划重写；SET-8B B1–B3、SET-8C、SET-8D 与 SET-8E（代码 `7e7bc8b5ca`，全量 **1354 passed / 5 ignored / 0 failed**，详测量表 §73）；**B4 阶段 1**（`language.mermaid`，代码 `0f9e5173e5`，全量 **1357 passed / 5 ignored / 0 failed**，详测量表 §74）；**SET-9 第一阶段**（`language.json-schema`，代码 `ecce648250`，全量 **1368 passed / 5 ignored / 0 failed**，详测量表 §75）；**SET-9 第二阶段**（JSON Schema `jsonschema` + Grazi `harper-core`，代码 `8b05241955` / `039eca2e8e`，全量 **1375 passed / 5 ignored / 0 failed**，详测量表 §76）；**SET-9 SchemaStore 后续差异**（目录/隐式 Schema/远程 URL 弹层/四开关，代码 `6082b21383`，全量 **1386 passed / 5 ignored / 0 failed**，详测量表 §77）。
- 工作区 UI 像素对齐（2026-12-26，代码 `8e927dd7e6`）：按 CLion 2026.3 1872×1080 实测移除面板静止分隔线，外沿改为保留命中带/悬停指示的无分隔线拖拽手柄；统一 5px 面板与分栏缝、左 284 / 中 978 / 右 519 / 底 383、右竖条 40px、停靠区 3px 顶边。`cargo fmt --all -- --check`、占位扫描（`0 unreviewed, 4 reviewed`）、`cargo test -p keyide`（550 passed）、`cargo test -p keyide-ui -p keyide-product-idea`（306 passed）、定向 Clippy 与 `cargo build -p keyide --bin keyide -j 2` 通过；几何/拖拽回归用例与原生最终抓帧核对通过，未重跑全工作区聚合测试；详测量表 §78。
- 当前切片：**SET-9 设置值运行时消费补齐（含 SchemaStore 后续差异已完成）**。JSON Schema 已具备完整 Draft/format、本地/远程 `$ref`、SchemaStore 目录与隐式文件名匹配、远程 URL 选择弹层及四个远程开关；Grazi 已具备离线英文校对、规则/例外消费、设置页规则/例外与快速修复。SET-8 设置页收口完成（MCP 暂缓，`language.mermaid` 已接入生产树，MCP 两页不加入生产树）。
- B4 单列（用户 2026-12-23 决定）：`language.mermaid` 与 `ai.mcp-server` / `ai.mcp-server.tools` 不纳入 8E。B4 阶段 1 已恢复 `language.mermaid`；MCP 两页按用户 2026-12-25 决定暂缓，不加入生产树（规格保留，见 `.scratch/specs/ai-mcp-server*.md`）。8E 真机复核见到 Mermaid 插件仍禁用；MCP 父子页已可见，但服务器开关关闭。未修改 IDEA 配置。
- Rust 阶段 3 后半（包级测试）：在「目标」面板选择 Cargo workspace 包后运行 `cargo test -p <package>`；没有选择时不能从面板启动原生命令，构建面板展示输出和成功、失败或取消状态。此入口不替代工程自定义测试命令。
- Rust 阶段 3 后半（单用例）：从「目标」选择 Cargo 包，再「发现用例」，按目标和完整名称选择并运行或调试一个用例。运行使用 Cargo 的标准测试环境；调试使用项目配置的原生 DAP 适配器，直接启动重建后的测试程序。当前覆盖本机 Rust libtest 单元/集成测试，不包含 doctest 或自定义 harness。
- Rust 阶段 3 后半（运行配置与工具链）：桌面「运行配置」编辑窗口（标题栏运行配置下拉「编辑配置…」/「编辑配置(M)…」）支持新建、编辑、删除和设为当前配置；程序型可编辑程序、参数（每行一个，保留空格）、环境变量（每行 `KEY=VALUE`）与工作目录；Cargo 型可从导入的 workspace 包/二进制目标列表选择，并以 `cargo.*` 配置属性持久化，参数作为程序参数追加在 `--` 之后。目标面板切换包时只跟随仍带 `keyide.auto` 的自动生成配置，用户创建、编辑或明确选择的配置不被覆盖。项目级 Rust 工具链保存到 `ImportOptions.env` 的 `RUSTUP_TOOLCHAIN`，由 `toolchain` 解析为同一 rustup 工具链的 cargo/rustc 路径和 SDK，导入、构建、测试和 Cargo 运行配置共用；`rust-toolchain.toml`/`rust-toolchain` 在没有显式选择时生效。
- 下一具体动作：补齐 Rust 编辑器与重构体验；其余按已登记差异继续选择（Grazi 多语言 / 提交消息 / 域级规则、原生文件选择器、SchemaStore 建议横幅等）；保持 SET-9 SchemaStore 后续差异与 Mermaid/8E 全量基线不回退。
- 测量证据：`docs/2026-12-21-ui-pixel-parity-measurements.md`；旧版计划/旧数字不得再作为当前事实。
