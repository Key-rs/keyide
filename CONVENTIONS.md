# keyide 项目要求与编码规范

> **唯一规划入口**：`PLAN.md`（2026-12-21 新版总计划）。本文件是 keyide 的项目要求、工程契约与协作规范；新增模块/改动前必读。旧版计划、旧账、旧设计与自动生成的假规格已清理，历史只在 git 提交中保留，不得恢复使用。

## 1. 项目定位与目标

1. **平台定位**：keyide 是一套用 Rust + gpui-kit 实现的 IntelliJ Platform 式通用 IDE 基础设施，不是只给单一产品用的外壳；平台层通过扩展点、服务、插件作用域、设置/持久化、VFS/文档、工程模型、语言服务、运行/调试/测试、VCS/Diff、UI 框架等能力支撑多个产品。
2. **参考产品**：IDEA Community 是第一个参考产品/产品包（`products/idea`）；`minimal` 是第二产品复用验证（`products/minimal`）。
3. **可见 UI 要求**：所有用户可见页面（包括设置树/设置页、窗口外壳、工具窗、编辑器外框、状态栏、对话框、弹层、通知等）向本机 **IDEA Community**（`D:\Program Files\JetBrains\IntelliJ IDEA OSS`，当前 IC-271.SNAPSHOT）像素级对齐。
4. **设置页要求**：
   - **IDE 自有页（语言中立平台/产品内置页）**：全部实现并像素级对齐；
   - **插件注册页**：由 bundled plugin / 运行期 Extension Host 插件通过配置页扩展点注册，插件禁用/卸载/崩溃时撤回，页面随插件生命周期动态出现/消失；
   - **扩展子页**：通过 `parent_id`、扩展槽或复合页子页 provider 挂到已有父页/分组（System Settings 子页、Editor > General 子页、Smart Keys 语言子页、Natural Languages、Schemas and DTDs、Version Control hub 等）；
   - **唯一目录口径（用户 2026-12-23 确认）**：IDEA Community OSS 真实注册的设置页面全部保留并实现（用户明确排除的 IDEA 自带同步功能除外）；IDEA Community OSS 没有的 keyide 自造页面全部删除。设置树中不得再有 keyide 自造页面、幻影页面或占位页；已删除的 7 个 keyide 自造页（运行配置/调试适配器/测试命令/DAP 调试器/调试服务器/调试配置文件/语言服务器）永久禁止回升，也不得新造任何无 IDEA 来源的设置页。
5. **非目标 / 不做**：
   - **Backup and Sync（`backup-sync`）永久不做**：用户 2026-12-23 明确为 IDEA 自带同步功能，开源软件不做；不得恢复页面、描述符、设置入口菜单、产品菜单、i18n 或测试。
   - Java 生态页（Java/Kotlin/Groovy/Maven/Gradle/编译器/远程 Jar 仓库等 15 页）标“不做（非目标：Java 生态）”；
   - 深耦合内部机制不重写（编辑器文本内核、LSP/PSI 内部、DAP 协议栈、Diff 算法、VCS 后端、CMake/构建/索引、Extension Host 协议与语言运行时），但外层 UI 必须展示真实控件/状态/持久化，不允许占位或假按钮；
   - 不使用 Ultimate/闭源插件页面与资产。

## 2. 质量与真实性要求（专业第一，不允许偷工减料）

1. **像素级对齐的验收条件**（设置页每页必须全部满足）：
   - 有 IDEA Community 参考依据：本机实机截图 + 本地源码/描述符/语言包/资源中的布局、控件、文案、颜色、字体、图标、状态与联动规则；
   - 有 keyide 真实运行截图 + 自动 diff/测量记录（`tools/ui_regression.py` / `settings_page_diff.py` 等）+ 像素差异表；
   - 有真实控件/默认值/启用禁用/校验/联动/Apply/Reset/Cancel/持久化测试（不是只写自证几何常量）；
   - 测量/差异/测试结果更新到 `docs/2026-12-21-ui-pixel-parity-measurements.md`（或后续经 PLAN 登记的测量证据文件）与 PLAN 检查点；
   - 代码/测试与文档分开提交，提交 hash 记录到 PLAN 检查点。
2. **禁止事项**：
   - 禁止可见占位文案、占位页、空壳页、假按钮、假完成；占位扫描用户可见命中必须为 0（内部日志/测试断言单独登记白名单）。
   - 禁止用自写几何断言或只跑单测代替真实截图/diff 证据；没有真实参考证据不能标完成。
   - 禁止批量预采集未开始页面的参考图；严格按 IDEA 设置树深度优先顺序逐页做：源码/规格 → 实现 → IDEA 参考 + keyide 实拍 → diff/测量 → 修最大差异复测 → 页面测试 → 更新 PLAN/测量表 → 代码/文档分开提交 → 下一页。
   - 禁止把旧账/旧测试中的“完成”或旧数字（如 124/144/213 节点、105 通用页、314 选项、99/90 fixture 页）当作当前事实或写入新测试；以 PLAN §4 调查结论和实际 Community 描述符为准。
3. **页面/切片完成定义（DoD）**：
   - 需求/源码依据明确；
   - 实现遵守分层与边界（见 §3）；
   - 新增/修改测试覆盖真实行为；测试基线不得下降（除明确删除的过时测试，需记录前后数量）；
   - 全量门禁全绿（见 §6）；
   - 文档/测量/PLAN 检查点同步；
   - 提交完成且工作区干净（或明确记录的进行中切片）。

### 2.4 地基先行门禁（2026-12-22 用户硬规则）

- 任何新页面/应用层功能开工前，必须先审计公共地基（`form.rs`/`widgets.rs`/`raw_keys.rs`/`registry.rs`/测试底座）能否承载所需控件、绑定、条件联动、持久化、校验与测试模式。
- 地基能力不足时，先扩展并验证公共层、补齐框架测试，必要时回改已有页面；**禁止绕过公共层逐页手写状态机/handler/render/几何/测试样板**，也禁止在地基没打牢时继续堆应用页面。
- 页面实现只保留页面专属数据、布局/文案和必要的真实业务回调；新增/修改公共层与页面代码按切片汇报行数变化与复用证据。
- 每个提交前自查：是否复用了公共层？是否出现本应下沉到框架的重复代码？地基缺口是否已记录并优先修复？

## 3. 架构分层与边界

### 3.1 目录分层、crate 与依赖方向

- **目录分层（2026-12-22 布局重组 + 设置页架构重设计）**：保持既有 crate 边界不合并，2026-12-29 新增 `foundation/plugin-api`（第三方插件公开契约），按层级归档；仓库根只允许 `app/`、`foundation/`、`platform/`、`ui/`、`language-packs/`、`plugins/`、`products/`、`docs/`、`tools/`，禁止重新出现 `crates/` 或根 `src/`（`platform/src/boundary_tests.rs` 顶层布局 guard 判红）：

```text
keyide/
├── app/                         # 组合根 package keyide（src/main.rs、app.rs、product.rs、plugins/、tests/）
├── foundation/
│   ├── base/                    # keyide-base
│   ├── tasks/                   # keyide-tasks
│   ├── settings/                # keyide-settings
│   ├── plugin-api/              # keyide-plugin-api（第三方插件公开契约，Phase 0）
│   ├── plugin-sdk/              # keyide-plugin-sdk（Wasm guest 官方 SDK，Phase 2）
│   └── plugin-signing/          # keyide-plugin-signing（Ed25519 包签名/仓库索引，Phase 2）
├── platform/                    # keyide-platform 单一 crate；src/ 下按领域分桶
│   └── src/{contracts,core,workspace,language,indexing,execution,vcs,extension_host}/
├── ui/
│   ├── core/                    # 原 keyide-ui
│   └── model/                   # 原 keyide-ui-model
├── language-packs/
│   ├── core/                    # keyide-language-pack-core（只依赖 platform）
│   └── ui/                      # keyide-language-pack-ui（platform + ui api）
├── plugins/
│   └── {platform,vcs,git,cmake,terminal,vcs-github}/
├── products/
│   ├── idea/                    # keyide-product-idea
│   └── minimal/                 # keyide-product-minimal
├── docs/
└── tools/
```

- **`platform/src` 领域桶**（crate 根 `lib.rs` 通过 `pub use <bucket>::{...}` 保留全部 `keyide_platform::*` 旧路径）：`contracts`（稳定契约/trait/DTO/EP/UI 平台模型）、`core`（Application/Project/日志诊断/遥测/更新/扫描策略）、`workspace`（VFS/Document/工程模型/本地历史/窗口会话）、`language`（语言服务/PSI/LSP/语法）、`indexing`（index/search）、`execution`（execution/debugger/test_runner/external_system）、`vcs`（vcs/diff）、`extension_host`（extensions/plugin/contribution/extension_host）。新增模块必须归入对应桶，不往 `platform/src` 顶层散放。
- **`foundation/base`**：基础契约层（Phase 5b 物理拆分）：runtime/version/paths/disposer/services/bus/json_transport/regex_support/credentials 等零业务原语；只依赖 `serde`/`serde_json`/`regex`，不得依赖平台/UI/产品/gpui；`keyide-platform` 重导出全部模块与类型以保持 `keyide_platform::*` 路径不变。
- **`foundation/tasks`**：后台任务执行层（Phase 5c 物理拆分）：`tasks` 模块的 TaskService/任务分组/取消/进度模型；只依赖 `keyide-base` + `futures`（单测夹具可用 gpui-kit test-support），不得依赖平台业务模块/UI/产品包；`keyide-platform` 重导出保持 `keyide_platform::tasks::*` 路径不变。
- **`foundation/settings`**：设置核心层（Phase 5d 物理拆分）：`SettingScope`/`SettingsStore`/`SettingsService`/typed key/迁移/校验/事务/导入导出；只依赖 `keyide-base` + `serde`/`serde_json`；`keyide-platform` 重导出保持 `keyide_platform::settings::*` 路径，声明式 settings contribution sink 留在平台桥接层。
- **`foundation/plugin-api`**：第三方插件公开契约（Phase 0，Phase 1 运行时消费）：只含 `keyide-plugin.json` v1 清单、权限/约束、SemVer、贡献、包内容校验及 JSON Schema；只依赖 `serde`/`serde_json`，不得依赖 `keyide-base`/平台/UI/产品；`keyide-platform` 以 `keyide_platform::plugin_api` 重导出。该 crate 是外部插件作者唯一应依赖的 KeyIDE crate，内部扩展点与 Extension Host 协议不属于公开 SDK。
- **规范插件与遗留 Extension Host**：`platform/src/extension_host/canonical/`（`CanonicalPluginManager`）负责 `.keyplugin`/目录安装、升级/卸载、权限确认、`state.json`（v2 完整性基线）、受信任发布者/签名包/本地仓库更新计划、依赖诊断与 `ContributionPipeline` 适配；`wasm_host.rs` + `wasm_worker.rs` + `platform/src/bin/keyide-plugin-worker.rs` + `platform/wit/plugin.wit` 是 Wasm component 沙箱（独立工作进程、父进程权限代理、fuel/内存/实例上限、子进程取消/回收与崩溃隔离）；`trusted.rs` 管理非沙箱受信任进程（最小环境 + Windows Job Object 进程树隔离/回退 taskkill）；`sandboxed.rs` 管理 Windows AppContainer 零能力沙箱进程（包目录只读执行、零网络、Job Object 禁止子进程、最小环境、非 Windows 拒绝启动）；仓库索引支持本地与 HTTP(S) 源（受信任发布者 v2 多公钥/轮换/吊销校验，Secrets API 走应用 CredentialStore），已配置仓库/更新缓存分别持久化到 `repositories.json`/`updates.json`，周期调度/审计日志/持久化插件日志/存储清理/旧 Extension Host 迁移向导与官方插件市场（`Key-rs/keyide-plugin-marketplace`）已接入插件页，网络与校验在后台线程执行。`unified_catalog` 合并规范插件与旧 `config/extensions/*.json` 描述符（同 id 规范优先），旧 `ExtensionHostService` 保持兼容，两者不混用协议。安装/升级必须先 `prepare_install` 展示确认再由 `install_confirmed` 落盘；卸载删除包与 cache、保留 data/设置。`foundation/plugin-sdk` 是 guest 唯一官方 SDK；`foundation/plugin-signing` 是包/仓库签名共享实现。
- **层级依赖门禁（Phase 5e + 布局重组）**：crate 间 `keyide-*` 依赖按白名单单向：`base/tasks/settings/plugin-api → platform → ui-model/ui → 产品/插件 → 组合根`；目录映射与依赖白名单在 `platform/src/boundary_tests.rs::workspace_crate_dependency_layers_stay_one_way` 校验，新增跨层依赖必须同步更新白名单并说明理由。
- **`platform/`**（lib `keyide_platform`）：通用 IDE 平台内核与中性契约（Application/Project、服务容器、Disposer、MessageBus、ExtensionPoint/插件作用域、Settings/持久化、VFS/Document、工程模型、语言/PSI 契约、运行/调试/测试、VCS/Diff、扩展宿主等）。
  - **禁止依赖 `gpui-kit`/`gpui`**（`gpui-kit` 仅 dev-dependency 用于测试）；禁止出现具体产品/品牌/生态硬编码。
- **`ui/model`**：通用 UI 模型层（Phase 5a 物理拆分）：`data`/`context`/`i18n`/`status_bar`/`welcome` 等无渲染依赖模型；只允许依赖 `keyide-platform`，不得依赖 gpui/gpui-kit/keyide-ui/产品包或内嵌资产；由 `keyide-ui` 重导出并保持 `keyide_ui::api::*` 路径。
- **`ui/core`**（lib `keyide_ui`）：IntelliJ 式通用 UI 框架与实现（设计令牌/主题/图标、组件/UI DSL、动作/菜单/键位/命令面板、对话框/弹层/通知、工具窗/Dock/Chrome/Workbench、编辑器外壳/会话/面板、设置窗口通用壳/目录/选项模型/页面工厂 trait、运行时适配、Host Services）。
  - 默认只通过 `gpui_kit` 公开 API 实现；**禁止直接依赖/使用 `gpui`**，确需直接 `gpui` 只能放入 `ui/core/src/gpui_ext/` 并登记到 `boundary_tests.rs::REGISTERED_GPUI_EXT_FILES`。
  - **禁止出现产品名/品牌名/具体生态词**；禁止 `std::fs` 直接读写、禁止 `include_bytes!`/资产内嵌（边界测试扫描生产源码）。
- **`products/idea`**：IDEA 产品包——IDEA 品牌/主题 JSON/图标/内置语言包/默认布局/菜单动作/快捷键/产品设置数据（`settings_data.rs`：主题显示名、字体族、预览文本、默认模板）/产品 i18n 与产品约定等；**不得持有设置页实现、设置目录描述符或树构建器**（平台边界 guard 判红）。
  - 只可依赖 `keyide-ui` + `keyide-platform`，不得直接依赖 `gpui-kit`/`gpui` 或自行暴露 UI 接口。
- **`products/minimal`**：第二产品，独立配置/面板/主题/最小插件表，验证核心框架复用且不泄漏 IDEA 资产；依赖方向同上。
- **`language-packs/core`**：语言包核心（Rust/C/C++ Tree-sitter 语法/PSI provider、Markdown 注入等），通过平台贡献流水线注入；只依赖 `keyide-platform` + 语法树依赖，不得依赖 `keyide-ui`/gpui/产品包，资产仅限语言查询文件并走边界门禁。
- **`language-packs/ui`**：核心语言包的 UI editor provider 适配层（平台 `LanguageService`/PSI → gpui-kit 编辑器 provider）；依赖 `keyide-platform` + `keyide-ui`（仅 `keyide_ui::api` 门面）+ `lsp-types`/`anyhow`，不得直接依赖 gpui/gpui-kit 生产依赖或产品包。
- **`plugins/{platform,vcs,git,cmake,terminal,vcs-github}`**：编译期插件 crate；通过 `Plugin::contribute` + 平台扩展点贡献 ToolWindow/VCS/Diff/CMake/命令/测试 runner/调试适配器/设置页等；只依赖 `keyide-platform`（需要 UI 时用 `keyide-ui` 的 `api` 公开门面），产品包只通过 `PLUGIN_IDS` 决定装载哪些插件。VCS 设置页实现归 `plugins/vcs`（hub + 8 个 children），Git 归 `plugins/git`，GitHub/GitLab 归 `plugins/vcs-github`，终端表单规格归 `plugins/terminal`。
- **组合根 crate `keyide`（位于 `app/`）**：仅组合根/启动；根 `Cargo.toml` 是虚拟 workspace，运行使用 `cargo run -p keyide`。`app/src/` 顶层只允许 `main.rs`、`app.rs`、`product.rs`、`plugins/`、`tests/`（`tests/` 仅 `#[cfg(test)]` 引用），不得重新塞入 UI/渲染/领域运行时实现；模块回流会被边界测试判红。

### 3.2 分层职责规则

- 平台层只提供机制、中性 DTO/trait/扩展点/服务，不放 UI 渲染/gpui 类型、不放产品页面名或品牌字符串。
- 通用 UI 层不写 IDEA 产品数据/品牌/菜单/设置目录；产品数据由产品包或插件经扩展点/Provider/Global 注入。
- 产品包/插件需要新的 UI 控件或宿主能力时，先在 `keyide-ui` 暴露通用契约/工厂，再由产品注入，不允许绕过通用层直连底层引擎。
- 不得修改 `gpui-base`/`gpui-kit`；新依赖须先证明现有依赖做不到。
- **插件目录唯一投影（Phase 4b）**：内置与运行时插件描述符统一经 `ExtensionHostService::unified_catalog` 合并；插件管理页、必需插件页、混合依赖解析必须共用该目录；插件启用状态统一走 `Application::set_plugin_enabled`（运行时同步生命周期，内置持久化下次装载生效）。
- **核心插件（Phase 4b）**：核心编辑区经 `keyide_ui::api::panels::editor::CorePlugin` 以标准 `Plugin` trait 装载（descriptor id `core`），与核心语言包共享同一核心描述符；bootstrap 先装载 CorePlugin、再装载产品插件表，禁止再绕过 Plugin 通道手工写核心扩展点注册。
- **服务唯一真源（架构解耦 Phase 0/1）**：领域服务只在 `ServiceContainer` 中持有；`Application`/`Project` 只保留内核字段与薄兼容 getter，服务构造与释放由所属模块 `install_application_services` / `install_project_services` 提供；禁止在核心结构体里重新加领域服务字段（平台/UI 架构 guard 测试会判红）。
- **窗口服务注册表（架构解耦 Phase 2）**：窗口运行时新增/替换服务统一走 `WindowServices`（内部复用平台 `ServiceContainer`）；需要工程切换重绑的实体实现 `WindowService` 并注册，面板服务随注册自动安装；禁止再往 `WorkspaceSession` 加实体字段或在 `bind_project`/`install_services` 里逐字段手写分支。
- **UI 门面（架构解耦 Phase 3）**：产品包、语言包、插件与根包统一通过 `keyide_ui::api::*` 使用 UI 层（`keyide_ui::api::kit` 为 gpui-kit 出口）；`keyide-ui` 内部顶层模块与 `kit` 别名保持 `pub(crate)`，只公开 `api`；禁止直接引用 `keyide_ui::<内部模块>`，消费方门面与公开面 guard 测试会判红；`gpui_ext` 不对外暴露。
- **内置语言服务注入**：不启动外部进程的平台语言服务经 `LanguageRuntimeOptions.builtin_language_service` 由产品按 `(language_id, &Project)` 构造并注入；槽位 id 为 `builtin:<language_id>`，编辑器对描述符统一请求 host 语言服务并在打开/节流同步后拉取 pull diagnostics；设置 Apply 后经 `SettingsHost::reload_language` 重装内置服务并刷新已打开文档。平台层只提供中性的校验/契约实现，产品层决定语言与设置键映射。
- **面板工厂扩展点（Phase 4a）**：插件/产品面板工厂统一经 `keyide_ui::api::panels::PANEL_FACTORY_EP` 贡献（插件在 `contribute` 调用 `contribute_panel_factory`，产品占位/专属工厂以扩展点贡献注册，由 `finish_install` 统一投影）；禁止在根组合根按 profile 硬编码 `register_panel_factories` 分支或恢复 `ProductHooks.register_panel_factories`。

### 3.3 设置架构专项要求（当前主线）

- 使用统一描述符模型 `ConfigurableEP` / `ConfigurableGroupDescriptor` 与扩展点：
  - `keyide.applicationConfigurable`、`keyide.projectConfigurable`、`keyide.settingsGroup`、`keyide.search.optionContributor`、`keyide.settingsEditor`；
  - 编译期插件和 Extension Host 共用统一目录，以贡献的稳定页面 ID 导航。声明式页走 `schema.form`；禁止恢复 `SETTINGS_PAGE_EP`、旧页 ID 前缀或第二套插件表单。
- 描述符字段：id/标题 key/bundle/描述/keywords/help_link/scope、`groupId`/`parentId`/权重/可选 slot、`non_default_project`/动态可用性/provider、`kind`（Group/Schema/Custom factory_key）、`options`/`fields`、可选 `children_provider`/`lazy`；来源 owner 由注册入口/扩展 owner 决定（IDE 内置模块或插件 ID）。`schema.form` 的重置恢复已保存值，不立即写盘；输入中的文本和整数也计入草稿保护。
- 唯一目录入口为 `keyide_ui::api::settings::catalog::{build_snapshot,build_tree}`：内置核心描述符（`ui/core/src/settings/builtin`）+ 应用扩展点（插件/Extension Host）+ 注册的 availability provider / children provider / factory 集，统一经平台 `assemble_settings_snapshot` 装配后投影 `TreeNode`；插件禁用/非默认工程过滤、slot/父子解析、权重降序→标题→id 排序、重复/孤儿/循环/缺工厂诊断、不可变快照 + 变更通知。产品包不得再自行构建 `TreeNode` 或静态目录。
- 设置页宿主/页面框架与公共页面实现位于 `ui/core/src/settings/pages`（`SettingsPagesHost`），模块契约 `SettingsPageModule<Host>` 与 `PageInitContext` 位于 `keyide_ui::api::settings::ui::page_module`；trait 的读/写方法携带 `host` 上下文并提供 `owns_key`/`after_apply` 钩子。核心页模块持有各自的草稿、输入订阅与生命周期，宿主只装配模块、分发操作和协调事务。插件在 `Plugin::contribute` 注册页面工厂（`factory_registry::register_page_factory`），宿主按 factory key **首次渲染时懒实例化并缓存**，不在设置窗启动时预构造全部插件页。`SettingsPagesHost` 不得积累逐页状态或逐页 `render_factory_page`/校验/Apply 大 `match`。
- 通用设置页共享的宿主服务解析（`page_settings`）与页面初始化必须复用公共 helper，禁止在页面内重复复制工程/应用 SettingsService 解析链；页面生命周期样板优先下沉到公共契约。
- 核心页不能使用 `generic.page`，不再有显式旧规格或冻结兜底。只有插件显式注册的 `register_generic_page_spec` 可提供通用表单；测试用独立供应商命名的夹具验证动态贡献，不借用已恢复或待恢复的 IDEA 页面 ID。
- `editor.code.completion.inline` 是独立的无状态 `SettingsPageModule`：信息图标、说明和插件导航；无设置键/草稿，文案由产品 i18n 提供。
- 已恢复 11 个 bundled-plugin 页与 `group.editor.proofread`、`language.external-resources` 两个分组（B4 阶段 1 新增 `language.mermaid`）；`ai.mcp-server` / `ai.mcp-server.tools` 按用户 2026-12-25 决定暂缓，不加入生产树，规格保留在 `.scratch/specs/`。未启用对应能力时不放入空壳页或测试同名仿制页。
- 通用设置窗 `SettingsView` 只认识 Group/Page + factory_key + scope；禁止在产品外泄漏 `NodeKind` 产品枚举；页面内容通过通用 `GroupOverview` / `SchemaForm` / `Custom(factory_key)` 工厂装配。页面工厂解析失败必须是测试/程序错误，不能显示占位卡片。
- 核心描述符（`ui/core/src/settings/builtin/descriptors.rs`）相当于 IDEA 平台模块 plugin.xml：只存数据（id/标题/描述/keywords/scope/placement/weight/source module/owner/factory_key），不存树函数；真实目录以本机 Community OSS 描述符扫描结果为准（见 `PLAN.md` §1.2）。核心树本身仍不内置 VCS / Git / GitHub / 终端等已有插件 crate 的专属页；IDEA Community OSS 中缺失独立插件 crate 的 bundled-plugin 页按 `BuiltinOwner::Plugin("<IDEA plugin id>")` 登记并在 `PLAN.md` SET-8B 恢复。
- 插件页必须归属插件 owner（static 插件 `contribute()` 注册；Extension Host 插件经 ContributionPipeline 投影为同一描述符）；`plugins/vcs` 贡献 VCS hub、8 个 children provider 子页与对应页面工厂；`plugins/git`/`plugins/vcs-github` 贡献 `vcs.git`/`vcs.github`/`vcs.gitlab`；`plugins/terminal` 贡献 `tools.terminal` 的规格、`tools.terminal` factory key 与 `GenericPageModule` 懒工厂（复用 `GenericPagesDraft` 状态但进入统一模块契约）；插件禁用/卸载/崩溃自动撤回页面，设置值保留在 SettingsService。
- 动态刷新保持选中/展开/搜索/历史；选中页消失回退到父页/相邻可见页；脏页离开确认沿用既有规则。
- 产品包仅通过 `settings_data`（主题显示名/字体族/预览文本/默认模板）与 i18n bundle 注入产品数据；持久化 key 仍保持 `idea.settings.*` 兼容前缀（`foundation/settings` 的 `product_settings_key_prefix!`/`LEGACY_PRODUCT_SETTINGS_PREFIX`），UI 核心源码不得硬编码品牌/生态词。

## 4. 编码与持久化约定

1. **工具链与运行**：`rust-toolchain.toml` 钉死 `1.100.0`，不得改回 `stable`；不得新增不必要依赖（能用标准库则用标准库；`serde` 为既有例外）。根 `Cargo.toml` 是虚拟 workspace，组合根位于 `app/`，启动使用 `cargo run -p keyide`；下方全量门禁命令均从仓库根执行。
2. **命名/模块**：文件名/类型/函数表达职责，避免含糊的大而全模块；设置页/插件/契约按领域拆分；注释解释“为什么/依据（IDEA 来源/测量节号）”，不写空话。
3. **错误处理**：库层返回明确错误类型/字符串（沿用各 crate 风格），不得吞错或用 `unwrap/expect` 处理用户输入；UI 错误需可见且保持窗口/草稿不丢。
4. **持久化**：
   - 键/值走平台 `SettingsService` typed schema/注册，不得在产品模块直接 `std::fs` 读写配置文件；
   - 写入必须原子（临时文件+rename/平台存储实现），支持版本/旧格式兼容；
   - 设置页草稿与持久值分离：dirty/page_dirty、Apply 事务、校验失败定位页并保留草稿、Reset 恢复已保存值、取消/Esc 丢弃、外部变更刷新 clean 草稿；
   - 插件/Extension Host 设置 schema/value 归属 owner； owner 撤回时按回执回滚注册并保留磁盘值；插件重装不重复注册冲突页。
5. **GPUI/UI 编码**：
   - 仅在 `keyide-ui` 内使用 `gpui_kit` 公开 API；后台任务用平台/UI runtime（`TaskService`/`Runtime`）的 dedicated/background 约定，不另起线程池/tokio/rayon；
   - 主题/颜色/尺寸/字体走设计令牌与主题 JSON（含来源注释 `_note`），不硬编码散落色值；
   - 图标/资源需登记来源，Apache-2.0 参考须记入 `THIRD_PARTY_NOTICES.md`；不引入 IdeaVim/Ultimate 等闭源或额外许可资产。
6. **测试**：
   - 新增/修改行为必须有对应测试；UI 页面同时有行为测试（控件/默认值/联动/校验/持久化/按键）与几何/像素测量；
   - 删除测试仅限确实过时/误导的旧测试，并在提交/PLAN 记录前后数量；不得通过删测试降低有效覆盖；
   - 测试清理临时目录/进程/订阅，避免资源泄漏；依赖真实进程的集成测试走 fixture/环境覆盖，不写死用户绝对路径。

## 5. 多子智能体协作要求

为了效率允许并鼓励使用多个子智能体并行工作，但**正确性与可验证性优先于速度**：

1. **何时使用**：
   - 适合并行：互不重叠的调研/审计（如参考源扫描、旧代码影响面）、独立切片实现、独立测试/夹具编写、文档/证据整理、只读代码审查；
   - 不适合并行：同一文件或强耦合共享契约（`PLAN.md`、`CONVENTIONS.md`、测量表、`Cargo.toml`/共享模块接口、同一插件/页面文件）的多写者改动；最终集成/门禁/提交仅由主会话执行。
2. **任务拆分与所有权**：
   - 每个子任务给出清晰边界：目标/切片 ID、必须遵守 `PLAN.md`/`CONVENTIONS.md`、允许修改的文件/目录（白名单）、不得触碰的文件、预期产出、需运行的验证；
   - 子智能体之间文件所有权必须互斥；共享文件由主会话统一整合；只读探索子智能体不得修改文件；
   - 子智能体不得执行 `git reset/checkout --` 丢弃主会话/用户改动，不得自行 commit（除非主会话明确要求）、不得修改 `_ref/intellij-community` 参考仓库或本机 IDEA 配置/工程。
3. **子任务提示词必须包含**：
   - 仓库路径与入口文档（先读 `PLAN.md` 与 `CONVENTIONS.md` 相关章节）；
   - 本片目标与非目标；要读取的源码/参考证据路径；
   - 交付物（代码/测试/文档/报告）与验收测试；允许/禁止修改范围；
   - 明确要求“不要凭猜测/占位/自证测试”；遇到歧义或阻塞停下报告，不擅自改设计。
4. **主会话职责（不可委托）**：
   - 审阅所有子智能体 diff，确认符合分层边界/许可/无占位/无越界修改；
   - 统一解决冲突并做最终集成；
   - 串行运行全量门禁（`fmt`/`clippy`/`check`/`test --workspace -j 2`），核对测试数量与基线；
   - 更新 PLAN 检查点与测量表，执行代码/文档分开提交；
   - 对子智能体结论做二次验证，禁止把未验证报告直接写入文档或作为完成证据。
5. **资源/内存纪律**：
   - 同一时间不要让多个子智能体并行跑重型 `cargo` 全量构建/测试；子智能体以读/编辑/轻量检查为主，重门禁由主会话串行执行；
   - 测试统一 `cargo test --workspace -j 2`；发现内存膨胀/僵尸进程及时清理；保持工作区可提交、可回滚边界。

## 6. 验证、门禁与提交

1. **每片必跑门禁**（改动完成、提交前）：
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo check --workspace --all-targets`
   - `cargo test --workspace -j 2`（全部通过；记录 passed / ignored / failed 与各 crate 计数）
   - `python tools/settings_placeholder_scan.py` 扫描设置页生产可见文案候选；人工复核候选及实际交互，用户可见占位必须为 0；
   - 设置页/UI 切片另需 IDEA 参考 + keyide 实拍 + `diff`/测量表更新。
2. **当前基线**（SET-9 SchemaStore 后续完成后，2026-12-26）：**1386 passed / 5 ignored / 0 failed**（组合根 548、`keyide-base` 45、`keyide-tasks` 19、`keyide-settings` 18、`keyide-platform` 392 + 5 ignored、`keyide-language-pack-core` 13、`keyide-language-pack-ui` 9、`keyide-ui-model` 12、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-plugin-git` 1、`keyide-plugin-vcs` 8、`keyide-plugin-vcs-github` 1、`keyide-product-idea` 70、`keyide-product-minimal` 5、`keyide-ui` 235）。本阶段新增平台 `language::schema_store` 3 条、`language::json_schema` 4 条、`keyide-product-idea` 1 条、组合根 3 条；其余除非明确删除并登记过时测试，测试数量不得低于此基线。
3. **提交规则**：
   - 代码/测试与文档分开提交；
   - 提交信息说明切片/页面 ID、改动范围、验证结果（如 `feat(settings): ...` / `docs(plan): ...`）；
   - 每个提交前工作树可构建、门禁通过；禁止提交 `.scratch/` 临时证据/截图/脚本；
   - 提交后更新 `PLAN.md` 顶部检查点（HEAD/测试基线/下一入口/阻塞）并保持工作区干净。

## 7. 参考源、许可与安全边界

- 本机 IDEA Community 安装包与 `D:\Users\ASUS\ZCodeProject\_ref\intellij-community`（Apache-2.0）为只读参考源：允许读取、截图、采样、核对源码；**禁止修改**参考仓库/IDEA 配置/用户工程/设置。
- 参考/派生内容（行为、布局、文案标签、图标路径、主题值等）按既有规则在 `THIRD_PARTY_NOTICES.md` 登记；仅参考 Apache-2.0 Community 内容，不使用 Ultimate/闭源资产。
- 不执行破坏性操作（重置用户改动、删除未提交工作、杀死非本任务进程）；运行真实进程/测试后清理临时目录与子进程。
- 关键既定决策：平台内核/UI 分层与根包收口、插件模型/Extension Host、设置三类页面架构与 Community 对齐口径、Java 生态不做、深耦合内部 P2 不重写；如需变更必须先在 PLAN 中说明原因并取得用户确认。

## 8. 当前入口

- 总计划与检查点：`PLAN.md`（唯一规划入口）。
- 数值/像素证据附录：`docs/2026-12-21-ui-pixel-parity-measurements.md`；原先页面的测量沿用已验收证据，新增差异记录到对应切片。
- SET-8E 已完成收口（代码 `7e7bc8b5ca`，全量 `1354 passed / 5 ignored / 0 failed`，占位扫描 `0 unreviewed / 4 reviewed`）。**B4 阶段 1** 已完成 `language.mermaid`（代码 `0f9e5173e5`，全量 **1357 passed / 5 ignored / 0 failed**）；SET-8 设置页收口完成（MCP 两页按用户 2026-12-25 决定暂缓，规格保留）。**SET-9 第一阶段** 已完成 `language.json-schema` 本地校验/冲突告警/应用内路径浏览（代码 `ecce648250`，全量 **1368 passed / 5 ignored / 0 failed**，占位扫描 `0 unreviewed / 4 reviewed`）；**SET-9 第二阶段** 已完成 JSON Schema `jsonschema` 完整校验/远程下载与 Grazi `harper-core` 运行时（代码 `8b05241955` / `039eca2e8e`，全量 **1375 passed / 5 ignored / 0 failed**，占位扫描 `0 unreviewed / 4 reviewed`）；**SET-9 SchemaStore 后续差异** 已完成目录/隐式 Schema/远程架构 URL 弹层与四个远程开关（代码 `6082b21383`，全量 **1386 passed / 5 ignored / 0 failed**，占位扫描 `0 unreviewed / 4 reviewed`）。Grazi 多语言/提交消息/域级规则/拼写页词典合并、原生文件选择器等仍按 `PLAN.md` 后续推进；7 个自造页与用户排除的 Backup and Sync 永久不回到设置树。
