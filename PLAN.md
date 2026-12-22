# keyide 总计划（2026-12-21 新版）

> **唯一有效规划入口**。本文件取代并已清理此前的 P1–P8、INF、UIF、UI 地基/硬化、UI 像素返工、设置逐页总账等全部旧版计划文档；旧文档从 `docs/` 删除（历史保留在 git 提交历史中），禁止再新建并行版本计划或把旧账数字/结论当作当前事实。
> 执行模式：按本文件切片顺序持续执行；每个切片完成「实现 → 真实验证（源码依据/实机截图/像素差异/测试）→ 全量门禁 → 更新本文件检查点 → 代码与文档分开提交」后才进入下一片；只有全部完成、真正阻塞（写入本文件并继续其他可做项）或上下文上限才结束回合。

**当前检查点（2026-12-23 首个 generic 兜底页实现完成，分支 `refactor/settings-redesign`，代码提交 `283200d`，备份标签 `backup/pre-generic-pages-implementation-2026-12-23`）**：`editor.code.completion.inline` 从 `generic.page` 兜底转为独立无状态 `SettingsPageModule`（信息图标/说明文本/`JetBrains AI Assistant` 插件链接；点击导航 `plugins` 页；无持久化键、无校验、恒不脏），产品 i18n 注入文案；移出 `FALLBACK_GENERIC_PAGES`（16→15）；新增根包集成测试验证专用页、无通用兜底/无重置按钮、链接导航和零脏态。全量门禁 **1276 passed / 5 ignored / 0 failed**（组合根 469、`keyide-ui` 232、其余计数不变）。下一步：继续实现剩余 15 个冻结兜底核心页（优先有 `.scratch/specs` 依据的页面）。

**历史检查点（2026-12-23 generic 页面规格清理完成，分支 `refactor/settings-redesign`，代码提交 `70c6fa7`，备份标签 `backup/pre-generic-settings-cleanup-2026-12-23`）**：删除 `spec.rs` 中与 `fixture_specs.rs` 完全重叠的 29 页重复 `match` 及 12 条死规格，7 个测试夹具页规格迁出生产核心到 app 测试夹具；`generic.page` 未知页不再即时编造选项，兜底规格冻结为 16 页 `FALLBACK_GENERIC_PAGES` 白名单并加守卫测试；12 个无后端 bundled-plugin 页面明确为非目标（生产目录缺席断言，仅测试夹具保留用于通用页/层级测试）；净减约 914 行。全量门禁 **1275 passed / 5 ignored / 0 failed**（组合根 468、`keyide-ui` 232、`keyide-platform` 370+5 ignored、其余计数不变）。下一步：为 16 个冻结兜底核心页逐页实现真实规格/页面，并继续其余 UI 收尾项。

**历史检查点（2026-12-23 核心设置页模块化完成，分支 `refactor/settings-redesign`，代码提交 `1dcba9a`，备份标签 `backup/pre-settings-modules-2026-12-23`）**：`SettingsPageModule<Host>` 契约扩展 `host` 上下文、`node` 渲染参数与 `owns_key`/`after_apply` 钩子；32 个核心页经 `ui/core/src/settings/pages/core_modules.rs` 统一模块注册，`SettingsPagesHost` 删除逐页 `render_factory_page`/校验/Apply/discard/inputs/dirty 大分支；`FormPageModule` 与 VCS 插件页同步适配；`plugins/terminal` 以 `GenericPageModule` 工厂懒实例化 `tools.terminal`（保持既有 UI/持久化键/测试）；提取 `page_settings` 公共 helper 并内联 28 个 init 包装，页面生命周期样板净减约 85 行；新增核心 factory 全覆盖门禁。全量门禁 **1274 passed / 5 ignored / 0 failed**（组合根 468、`keyide-ui` 231、`keyide-platform` 370+5 ignored、其余计数不变）。下一步：清理 `generic.page` 兜底规格与 12 个 bundled-plugin 页面的生产归属/非目标决策。

**历史检查点（2026-12-22 设置页架构重设计完成，分支 `refactor/settings-redesign`，代码提交 `1a35cf2`，备份标签 `backup/pre-settings-redesign-2026-12-22`）**：按 IDEA Community 四层模型收口设置架构——① 平台中性契约（`ConfigurableEP`/扩展点/`SettingsSnapshot` 装配算法）与 `keyide_ui::api::settings::catalog::{build_snapshot,build_tree}` 唯一目录入口；② 通用设置壳/页面框架/公共页面（`SettingsView`、`SettingsPagesHost`、`SettingsPageModule<Host>`、`form/widgets/raw_keys`）位于 `ui/core/src/settings/`；③ 平台核心描述符迁入 `ui/core/src/settings/builtin`，核心页迁入 `ui/core/src/settings/pages`，插件页归位：新 `plugins/vcs` 承担 VCS hub + 8 个 children provider 子页与工厂，`plugins/git` 承担 `vcs.git`，`plugins/vcs-github` 承担 `vcs.github`/`vcs.gitlab`，`plugins/terminal` 承担 `tools.terminal` 的 generic 表单规格；④ 产品包瘦身为品牌/资产/菜单/产品设置数据（`products/idea/src/settings_data.rs`）与 i18n，不再持有描述符/页面实现/树构建器。插件页工厂按 factory key 首次渲染懒实例化并缓存；availability provider/children provider/禁用插件/legacy `SETTINGS_PAGE_EP` 兼容（`plugin:` + `plugin.schema`）均由统一目录处理；新增产品包设置归属边界 guard。测试恢复并迁移 7 条目录测试 + 1 条 minimal 共享目录测试 + 4 条 keymap_data 测试，新增 provider/children、懒加载、产品归属 guard 3 条测试；全量门禁 **1273 passed / 5 ignored / 0 failed**（组合根 468、`keyide-base` 45、`keyide-tasks` 19、`keyide-settings` 18、`keyide-platform` 370 + 5 ignored、`keyide-language-pack-core` 13、`keyide-language-pack-ui` 8、`keyide-ui-model` 12、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-plugin-git` 1、`keyide-plugin-vcs` 8、`keyide-plugin-vcs-github` 1、`keyide-product-idea` 65、`keyide-product-minimal` 5、`keyide-ui` 230）。文档同步提交记录见本节；下一入口为继续 `PLAN.md` 剩余 IDE 自有设置页与并行 UI 收尾项。

> 历史迁移说明：下方 SET-1..SET-7 / VCS 交付条目保留当时提交记录；2026-12-22 设置页架构重设计后，`settings_builtin` → `ui/core/src/settings/builtin`，`settings_pages` → `ui/core/src/settings/pages`（VCS/Git/GitHub 页 → `plugins/{vcs,git,vcs-github}/src/settings`），`settings_catalog` → `ui/core/src/settings/catalog.rs`，`products/idea` 不再持有设置页实现/描述符/树构建器。

**历史检查点（2026-12-22，架构解耦 Phase 0/1/2/3 与 Phase 4a/4b-lang 完成：`Project` 领域服务收敛到 `ServiceContainer` 单一真源，`Application`/`Project` 服务构造/释放拆到各模块 installer；`WorkspaceSession` 13 个硬编码实体字段收敛为 `WindowServices`（复用 `ServiceContainer`）+ `WindowService` 自动工程切换分发 + 面板服务自动接线；`keyide_ui::api` 成为唯一公开门面（产品/插件/根包 236 源文件迁移；`keyide-ui` 内部顶层模块与 `kit` 别名全部收为 `pub(crate)`，公开面 guard 防回流）；Phase 4a 新增统一 `PANEL_FACTORY_EP`：Git/CMake/GitHub 插件与 IDEA 产品占位面板经扩展点贡献面板工厂，删除组合根硬编码工厂分支与 `ProductHooks.register_panel_factories`；Phase 4b-lang 迁出 `keyide-language-pack-ui`：核心语言包只依赖平台层与语法包，UI/LSP provider 适配独立为只走 `keyide_ui::api` 的 crate；Phase 4b-settings 公开设置页模块契约 `SettingsPageModule<Host>`/`PageInitContext` 到 `keyide_ui::api::settings::ui::page_module`，产品页宿主按 `IdeaSettingsPages` 参数化；Phase 4b-manager 打通 `ExtensionHostService::unified_catalog`：插件设置页同时展示内置与运行时插件（状态/版本/依赖/启用切换），必需插件页与混合解析共用同一目录；Phase 4b-core 新增 `CorePlugin` 实现标准 `Plugin` trait：核心编辑区经统一通道贡献（descriptor `core`），bootstrap 对所有产品先装载 CorePlugin，移除 app.rs 绕过 Plugin 的手工注册；Phase 5a 拆出 `keyide-ui-model`（data/context/i18n/status_bar/welcome 模型层，只依赖 keyide-platform；keyide-ui 重导出并保持 api 路径，新增模型层边界与公开面 guard）；Phase 5b 拆出 `keyide-base`（runtime/version/paths/disposer/services/bus/json_transport/regex_support/credentials 基础契约，仅依赖 serde/serde_json/regex；keyide-platform 重导出保持原路径，新增基础层边界 guard）；Phase 5c 拆出 `keyide-tasks`（tasks 后台任务执行层，仅依赖 keyide-base::runtime + futures；platform 重导出 tasks 模块与类型，保持路径不变，新增任务层边界 guard）；Phase 5d 拆出 `keyide-settings`（设置 Store/typed schema/迁移/校验/事务/导入导出，仅依赖 keyide-base + serde/serde_json；platform 保留 settings_contribution 桥接并重导出保持路径，新增设置核心边界 guard）；Phase 5e 固化 workspace crate 分层依赖门禁（逐 crate 校验 keyide-* 依赖白名单，只允许 base/tasks/settings → platform → ui-model/ui → 产品/插件 → 组合根 单向依赖）；代码提交 `90dbc04`（Phase 1）、`c40a9e2`（Phase 2）、`7c2d6d2`（Phase 3a）、`7ec1cb0`（Phase 3b）、`1a68d29`（Phase 4a）、`621b6af`（Phase 4b-lang）、`d7730e5`（Phase 4b-settings）、`e3a7705`（Phase 4b-manager）、`6f1f440`（Phase 4b-core）、`0d3e902`（Phase 5a）、`68020cd`（Phase 5b）、`c91c790`（Phase 5c）、`1f1c09e`（Phase 5d）、`4b8ba06`（Phase 5e）；门禁 1269 passed / 5 ignored / 0 failed（根 463、base 45、tasks 19、settings 18、platform 368+5 ignored、language-pack-core 13、language-pack-ui 8、ui-model 12、真实进程 3、cmake 7、product-idea 94、product-minimal 5、ui 214）；Phase 5 物理拆分与 API 边界收口完成（后续如继续细拆业务域 monolith 另行立项）。2026-12-22 分层目录重组（`refactor/layered-layout`，保持 16 个 crate 不合并）：Batch 1 `65ac54e` 非平台 crate 归入 `foundation/`、`ui/`、`language-packs/`、`plugins/`、`products/`；Batch 2 `34f8397` 将 `platform` 与 `app` 迁至 `platform/` 与 `app/src/`、根 `Cargo.toml` 改虚拟 workspace（运行 `cargo run -p keyide`）；Batch 3 `1f6b3cf` 将 `platform/src` 按 `contracts/core/workspace/language/indexing/execution/vcs/extension_host` 分桶并用根重导出保持全部 `keyide_platform::*` 路径不变；Batch 4 `1d38f3b` 修正 UI 消费方扫描覆盖 `app/src` 并统一 boundary tests 向上查找 workspace 根；Batch 5 `1d182dd` 新增顶层布局/领域桶/旧路径 guard 并修正 `tools` 图标脚本路径；文档同步 `CONVENTIONS.md`/`PLAN.md`/`THIRD_PARTY_NOTICES.md`/测量表路径。全量门禁 **1270 passed / 5 ignored / 0 failed**（根 463、base 45、tasks 19、settings 18、platform 369+5 ignored、language-pack-core 13、language-pack-ui 8、ui-model 12、真实进程 3、cmake 7、product-idea 94、product-minimal 5、ui 214）。VCS 目标页面全部完成、公共地基加固完成，剩余 IDE 自有非 VCS 页与并行非设置 UI 收尾项）**

- 基线提交：`eede672 feat(settings): SET-7 #6-#8 path-variables / presentation-assistant / keymap 逐页像素对齐`；本片代码提交：`5f6f4d8 feat(settings): 新页面公共框架 + reader-mode 示范页 + 待提交页接线`。；VCS 首片代码提交 `4ebc193 feat(vcs): VCS hub 与 changelist / issue-navigation 逐页像素对齐`（门禁 1215 passed / 5 ignored）；`vcs.confirmation` 代码提交 `6c8ef23 feat(vcs): vcs.confirmation 确认页逐页像素对齐`（门禁 1221 passed / 5 ignored）；`vcs.log` 代码提交 `321cfec feat(vcs): vcs.log 日志页逐页像素对齐`（门禁 1226 passed / 5 ignored）；公共地基加固 + 两页回改代码提交 `6e27f0e refactor(settings): 加固公共表单地基并回改 confirmation/log 页面`（行数净减约 968 行，门禁 1226 passed / 5 ignored）；地基第二批代码提交 `52e8d31 feat(settings): 补齐弹层/列表选择/路径校验公共能力`（门禁 1227 passed / 5 ignored）；`vcs.mapping` 代码提交 `fc9dfa9 feat(vcs): vcs.mapping 目录映射页与弹层逐页像素对齐`（门禁 1236 passed / 5 ignored）；`vcs.commit` 代码提交 `361adb3 feat(vcs): vcs.commit 提交页与检查面板逐页像素对齐`（门禁 1240 passed / 5 ignored）；`vcs.file-status-colors` 代码提交 `099a797 feat(vcs): vcs.file-status-colors 文件状态颜色页逐页像素对齐`（门禁 1243 passed / 5 ignored）；`vcs.git` 代码提交 `611a152 feat(vcs): vcs.git 页面与横向滚动/额外输入回填地基`（门禁 1247 passed / 5 ignored）；`vcs.github`/`vcs.gitlab` 代码提交 `4e23f6f feat(vcs): vcs.github 与 vcs.gitlab 账户页逐页像素对齐`（门禁 1251 passed / 5 ignored）。
- 已完成：阶段 A 地基迁移 F-0..F-10、框架硬化 G-1..G-6、顶部菜单/标题栏 R2、设置窗口外壳 R3-01、分类树与外壳行为 R3-02；设置逐页完成 **42 页**：`look-feel`、`accessibility`、`menus-toolbars`、`system-settings.updates`、`system-settings.privacy`、`system-settings.date-format`、`system-settings.language-region`、`system-settings.certificates`、`system-settings.http-proxy`、`system-settings.passwords`、`file-colors`、`scopes`、`notifications`（SET-7 #1）、`data-editors`（SET-7 #2）、`quick-lists`（SET-7 #3）、`required-plugins`（SET-7 #4）、`trusted-locations`（SET-7 #5）、`path-variables`（SET-7 #6）、`presentation-assistant`（SET-7 #7）、`keymap`（SET-7 #8）、`backup-sync`（#9）、`editor.general.breadcrumbs`（#10）、`editor.general.console`（#11）、`editor.general.sticky-lines`（#12）、`editor.code.folding`（#13）、`editor.general.import`（#14）、`editor.live-templates`（#15）、`tools.actions-on-save`（#16）、`editor.console-font`（#17）、`tools.external-tools`（#18）、`editor.reader-mode`（#19，新框架示范页）、`vcs.changelist`（#35）、`vcs.issue-navigation`（#36）、`vcs.confirmation`（#37）、`vcs.log`（#38）、`vcs.shelf`（#39）、`vcs.mapping`（#40）、`vcs.commit`（#41）、`vcs.file-status-colors`（#42）、`vcs.git`（#43）、`vcs.github`（#44）、`vcs.gitlab`（#45）；**SET-0..SET-6** 已完成（SET-1 `16fb7f1`、SET-2 `68d0384`、SET-3 `94b4845`、SET-4 `3a419dd`、SET-5 `e505a34`、SET-6 `96c44f4`）。
- 设置目录核对结论（本机 IDEA Community OSS 全量 jar 重扫，146 条 page-like 行）：`applicationConfigurable` 56、`projectConfigurable` 43 distinct、`groupConfigurable` 10、嵌套 `<configurable>` 13、`editorOptionsProvider` 7、`editorSmartKeysConfigurable` 6、`codeCompletionConfigurable` 4（非树面板）、`editorCompletionConfigurable` 2、其他非树面板 4；真实 Community 根顺序权重：外观与行为 70 → 按键映射 65 → 编辑器 60 → 插件 55 → 版本控制 45 → 构建/执行/部署 30 → 语言和框架 20 → AI 15 → 工具 10 → Backup and Sync 5 → 高级设置 0 → 其他设置 -10。
- SET-1 交付（提交 `16fb7f1`）：
  - 平台 `keyide_platform::ui::settings`：`ConfigurablePageKind::{Group, Schema, Custom { factory_key }}`、`slot`/`children_provider`/`children_ep_name`、`SettingsOwner::{Ide, Plugin}`、`SettingsPlacement::{Root, Group, Page, Slot}`、`SettingsProviders`、`SettingsDiagnostic*`、不可变 `SettingsSnapshot`、可观察 `SettingsDirectory` 与统一装配算法；旧 `SETTINGS_PAGE_EP` 经 `project_legacy_page` 投影到统一 `ConfigurableEP`。
  - 目录装配支持权重降序→标题→id 排序、`parent_id` 优先于 `group_id`、slot 与 `children_ep_name` 匹配诊断、嵌套 `children` 与 `children_provider` 展开、禁用插件/`non_default_project`/provider 过滤、重复/孤儿/循环/缺工厂/缺内容诊断；UI `SettingsCatalog` 由 `SettingsDirectory` 驱动并暴露快照/诊断/订阅通知（平台 439 passed / 5 ignored，UI 218 passed）。
- SET-2 交付（提交 `68d0384`）：
  - 新增 `keyide-product-idea::settings_builtin` 真实 Community 内置描述符表（`descriptors.rs`：id/source_id/key/bundle/标题/keywords/scope/placement/slot/weight/owner/factory key；含 Editor General 与 `editorOptionsProvider` 子页、Editor Tabs/Gutter Icons/Smart Keys 4 语言子页/Code Completion Popup+Inline、Inlay Hints、Natural Languages、Schemas and DTDs 4 子页、Version Control hub 12 子页含 Ignored Files、Debugger、External Diff Tools、Live Preview、Default Exclusions、Template Data Languages、MCP 两页等真实页面；Java 生态插件页与 Ultimate/promo 页按边界排除）；12 完成页、keymap/plugins/advanced-settings 绑定现有实现工厂 key。
  - 删除 `settings_catalog/catalog_*.rs` 手写树；新 `settings_catalog` 由平台 `assemble_settings_snapshot` 装配并投影 `TreeNode`，运行期 `SETTINGS_PAGE_EP` 插件页继续归入父分组/其他设置。
  - 从设置树与 `IdeaSettingsPages` 路由/状态移除 7 个 keyide 自有页（`run`/`debug`/`test`/`build.debugger.{dap,server,profiles}`/`language.servers`），删除 `drafts.rs`/`language_servers.rs` 与对应表单，默认页改为 `look-feel`；底层 run/debug/test/language schema 与运行时保留。清理 `spec.rs`/`fixture_specs.rs` 中幻影/自有/未分类/Java 生态/已完成页死臂共 57+30 臂。
  - 更新旧树测试并新增 5 条真实目录金标准测试（根/子页顺序与权重、作用域/owner/placement、关键词搜索、无重复/无缺失、无诊断）；删除 2 条过时自有页集成测试（根 361→359，product-idea 65→70）。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1122 passed / 5 ignored / 0 failed**（根 359、语言包 21、平台 439+5 ignored、真实进程集成 3、cmake 7、product-idea 70、product-minimal 5、ui 218）；可见占位扫描 `TOTAL 5`（可见 0）。
- SET-3 交付（提交 `94b4845`）：
  - `keyide-ui::settings::ui::tree::NodeKind` 收敛为 `{Group, Page}`；`TreeNode` 只携带 `factory_key`/`scope`/`owner`（及可选 schema 描述）；新增 `settings::ui::factory`（`GroupOverview` 工厂、`SchemaForm`/`Custom(factory_key)` 分发分类、`SettingsPageFactory` trait、`SettingsPageFactoryRegistry` 与全局 `install_settings_page_factory` 钩子）；`content.rs` 页面工厂缺失改为程序错误 panic，不再显示缺失占位卡片。
  - 新增通用 `SchemaForm` 实现（`schema_form.rs`）：复用 `SettingsOptionsModel`，支持字段/选项渲染、整数校验、重置、Apply 持久化、搜索、外部事件刷新与离开确认放弃草稿；`SettingsView` 汇总其脏态/应用/校验/丢弃。
  - `keyide-product-idea` 目录投影写入 `factory_key/owner/scope/fields/options`（旧 `SETTINGS_PAGE_EP` 插件页用 `plugin.schema`），`IdeaSettingsPages` 按 `factory_key` 分发 12 完成页/keymap/plugins/advanced-settings/generic.page/plugin.schema；`generic.rs` 改按 `generic.page` 选叶页；minimal 同步为 Page + `schema.form`。
  - 测试：UI 工厂分类/注册表单测 +1（UI 219），根包工厂渲染 + SchemaForm 校验/持久化/重置/搜索集成测试 +3（根 362）；旧 12 页像素/几何/BHV 全绿。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1126 passed / 5 ignored / 0 failed**；可见占位扫描 `TOTAL 5`（可见 0）。
- SET-4 交付（提交 `3a419dd`）：
  - 平台 `SettingsSink` 改为把声明式 schema 投影为统一 `ConfigurableEP`（`factory_key=schema.form`、`group.other` 放置、scope/keywords、静态+动态字段合并单页、owner=插件；撤回注销统一 EP 并清理旧页兼容）；平台新增 `SCHEMA_FORM_FACTORY_KEY`/`GROUP_OVERVIEW_FACTORY_KEY` 常量，UI 复用。
  - `keyide-plugin-git`/`keyide-plugin-terminal`/`keyide-plugin-vcs-github` 在 `contribute()` 通过统一配置页 EP 贡献 `vcs.git`/`tools.terminal`/`vcs.github`；其余 bundled plugin 静态页迁出 IDE builtin 表到 `settings_builtin/plugin_pages.rs`（按 Community plugin id 归属，随 owner 禁用过滤）；产品目录 `settings_catalog` 合并应用统一 EP 与静态 bundled 表，按 `disabled_plugins` 过滤。
  - 平台/EH 测试迁移为统一页断言；root p2_2 测试更新为 runtime.* id；新增 SET-4 根集成测试 3 条（插件 crate owner/禁用/卸载 scope/重载恢复/设置值保留、Extension Host SchemaForm 渲染/Apply/撤回/值保留、minimal 隔离）与 product-idea 插件目录/过滤/SchemaForm 测试 +1。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1130 passed / 5 ignored / 0 failed**（根 365、product-idea 71、ui 219）；可见占位扫描 `TOTAL 5`（可见 0）。
- SET-5 交付（提交 `e505a34`）：
  - VCS hub 的 8 个代码组装子页（Changelists/Commit/Confirmation/Directory Mappings/File Status Colors/Ignored Files/Issue Navigation/Shelf）移入 `settings_builtin/vcs_children.rs`，由 `children_provider=vcs.hub.children` 动态挂载并继承 hub owner（权重 0 顺序与之前一致）；其余真实扩展子页（System Settings 7、Editor General 11 含 editorOptionsProvider 槽、Smart Keys 4 语言子页、Code Completion Popup/Inline、Natural Languages 2、Schemas and DTDs 4、Font Console Font、Diff&XML/Live Preview/MCP 等）通过 parent_id/slot/group 层级与 GroupOverview 总览链接导航。
  - 平台新增 children_provider 动态撤回/恢复、父页 provider 不可用时子页隐藏与修订号通知测试；product-idea 新增真实父子层级/槽位/顺序/VCS provider 子页金标准测试；根集成测试 +2（嵌套总览链接导航与无扁平化层级、插件子页挂入父页/禁用撤回/恢复）。12 页既有像素/几何/BHV 测试保持全绿，VCS 子页顺序未变无需新增像素记录。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1134 passed / 5 ignored / 0 failed**（根 367、platform 440+5 ignored、product-idea 72、ui 219）；可见占位扫描 `TOTAL 5`（可见 0）。
- SET-6 交付（提交 `96c44f4`）：
  - 平台 `ExtensionRegistry` 增加修订号（声明/贡献/撤回递增）并暴露 `Application/Project::extensions_revision`；`SettingsView` 在渲染前按目录脏标记/扩展修订号重建树快照，`plugins.disabled` 设置事件与 Extension Host `publish` 实时触发刷新。
  - 目录刷新保持选择/展开/搜索/历史：选中页消失时优先回退父页，否则旧树最近可见相邻页→默认页→首个可见页；历史前进/后退跳过已撤回页；脏页离开确认跨无关刷新保持，页面撤回时清理确认与草稿；页面工厂缺失仍为程序错误。
  - `SchemaFormRegistry` 支持动态同步：撤回页移除、新页创建、字段变化页面重建并保留同 id 字段草稿（输入文本/布尔/选项值）；产品 `IdeaSettingsPages` 同步通用叶页与旧插件页草稿，后加载/卸载插件页不触发 panic。
  - 测试 +7：根 SET-6 集成测试 4 条（插件树刷新/导航状态/回退、脏页确认、SchemaForm 字段增删与草稿、后加载通用插件页）；真实进程 v2 夹具测试 1 条（激活/崩溃/重启/停止/禁用/启用时设置页实时装配与磁盘值保留）；平台修订号测试 +1、UI 回退测试 +1。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1141 passed / 5 ignored / 0 failed**（根 372、platform 441+5 ignored、product-idea 72、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。
- SET-7 进度（进行中，#1–#8 已完成）：
  - #1 `notifications`（提交 `c919783`）：源码真值专用页（2 全局复选、位置下拉 4 项+图标、真实通知分组列表+弹出类型/工具窗/播放声音联动、不再询问列表、声音预览）；持久化 `idea.settings.notifications.*` 并同步分组显示类型到通知服务；测试 +3；实拍 diff content 4.95%（16786/339160），几何断言 15 处 0 偏移；详见测量表 §27。门禁全绿，`cargo test --workspace -j 2` **1144 passed / 5 ignored / 0 failed**。
  - #2 `data-editors`（提交 `d224f00`）：源码真值专用页（使用自定义字体复选联动字体族/字号/行高禁用与脏态、交替行颜色切换条纹并隐藏水平线、布尔值 Text/Checkboxes 下拉、20 行真实 CSV 示例预览表实时反映字体/字号/行高/条纹/布尔模式；独立 692px 内容宽触发真实横向滚动条；菜单根部覆盖层绘制）；持久化 `idea.settings.data-editors.*` 6 键（Application 作用域），字号 4–40/行高 0.6–3.0 非法回退与夹取，取消自定义字体恢复全局默认且不写字体覆盖；删除旧 3 选项通用规格，plugin_pages 改 `factory("data-editors")` 保留 owner/顺序与 `messages.IdeBundle`；测试 +3；实拍 diff content 22.03% → 7.61%（25794/339160），页面绝对原点 (272,85) 与 11 处控件/预览坐标 0 偏移；详见测量表 §28。门禁全绿，`cargo test --workspace -j 2` **1147 passed / 5 ignored / 0 failed**。
  - #3 `quick-lists`（提交 `93577e4`）：源码真值 Master-Details 专用页（177×540 左侧列表面板 + 24px 工具栏 +/−、空态「没有快速列表」上 1/3 位置、右侧空态说明卡片；选中条目显示「显示名称:/描述:」输入框 + 412×454 动作盒与添加/添加分隔符/移除/上移/下移工具栏；添加操作弹层基于真实 `ActionRegistry` 分组/动作实现搜索/展开折叠/多选，追加去重、分隔符可重复；名称实时回显左侧列表；Apply 按 IDEA `ensureNonEmptyNames` 语义 trim、报「快速列表应具有非空名称」、静默丢弃空条目）；持久化 `idea.settings.quick-lists.lists`（Application 作用域，JSON 数组 `{name,description,actions}`）；删除旧 3 个臆造通用选项，descriptors 改 `factory("quick-lists")`；测试 +3；实拍 diff content 8.54% → 2.38%（8063/339160），页面/面板/表单/动作盒/弹层共 27 项几何断言 0 偏移，残差仅中英文文案字形/行数；详见测量表 §29。门禁全绿，`cargo test --workspace -j 2` **1150 passed / 5 ignored / 0 failed**。
  - #4 `required-plugins`（提交 `20b68ba`）：源码真值 Master-Details 专用页（两行说明 + 596×497 列表盒 + 24px 工具栏 +/移除/编辑铅笔 + 空态「没有要显示的内容」上 1/3 位置 + 高 24 列表行：通用插件 Logo、粗体真实插件名、四种版本约束后缀；「必需插件」嵌入弹层：真实插件目录（内置 `plugin_catalog` + 运行时 `extension_hosts` 描述符，按名称忽略大小写排序、去重、编辑补入未知 id）、插件下拉、最低/最高版本 `<any>`、trim/空转 null、同 plugin_id 替换追加并选中、双击/编辑预填、移除、遮罩关闭）；持久化 `idea.settings.required-plugins.dependencies` 于 **Project 作用域**（JSON 数组，按 plugin_id/min/max 排序），schema 校验；删除旧 3 个臆造通用选项，descriptors 改 `factory("required-plugins")` 并修正 provider；测试 +3；实拍 diff content 6.10% → 1.89%（6418/339160），结构/控件 0 偏移，残差仅中英文文案字形；详见测量表 §30。门禁全绿，`cargo test --workspace -j 2` **1153 passed / 5 ignored / 0 failed**。
  - #5 `trusted-locations`（提交 `599ff5d`）：源码真值专用页（单行说明「位于这些本地目录下的项目和文件将被视为受信任」+ 596×511 列表盒 + 24px 四按钮工具栏 +/−/↑/↓ + 空态「没有要显示的内容」上 1/3 + 高 24 列表行选中 #2A4371；「新建受信任的位置」嵌入弹层：路径输入、`~` 展开主目录、按源码「有选中插到选中索引前，否则 max(len-1,0)」落位、选中右移；− 删除、↑↓ 交换移动；双存储模拟 `TrustedPathsSettings`/`TrustedPaths`：`trusted_paths` 有序列表 + `explicit_trusted_paths` 排序去重，合并展示并按 `applyMergedTrustedPaths` 归位写回）；删除旧 3 个臆造通用选项，descriptors 改 `factory("trusted-locations")`；测试 +3；实拍 diff content 6.02% → 1.36%（4627/339160），结构/控件 0 偏移，残差仅中英文文案与 ↑↓ 1px/AA；详见测量表 §31。门禁全绿，`cargo test --workspace -j 2` **1156 passed / 5 ignored / 0 failed**。
  - #6 `path-variables`（提交 `eede672`）：源码真值专用页（596×479 表格盒+工具栏/表头/行高 24、忽略变量 482×28 输入与说明、添加/编辑弹层与名称校验/系统宏错误、Application 作用域 `user_macros`/`ignored_variables` 双键与 `/` 归一化、空白值行跳过/去重、6 条测试）；外观组顺序权重修正（quick-lists/required-plugins/trusted-locations 3/2/1）；实拍 content diff 6.28%→1.57%（重启读回验证），详见测量表 §32。
  - #7 `presentation-assistant`（提交 `eede672`）：源码真值专用页（9 键 Application 持久化与 schema、Additional 联动禁用、Main/Additional 自动回填 Label、下拉菜单按实时 IDEA 顺序修正、整数秒校验/溢出保护、只写变化字段）；中文标签列自适应避免重叠；3 条测试；实拍 content diff 8.25%→3.13%，实时 IDEA 参考确认内容 0 像素差，详见 §33。
  - #8 `keymap`（提交 `eede672`）：按源码重做（方案下拉/帮助/齿轮/链接/工具栏/搜索/按快捷键查找/真实 12 组动作树/键帽/编辑与冲突弹层/方案复制重命名删除重置/草稿 Apply Reset/dirty 接线）；平台 `KeymapService::sync_user_schemes`+每方案覆盖、`KeymapSettings.user_schemes`、`apply_saved_keymap_settings`；`keymap_data` 12 组真实数据模块（6 组有真实动作、6 组空组未接线）；3 条行为/几何测试替换旧 1 条立即写盘测试；实时 IDEA 活动态参考 content diff 3.65%，详见 §34。
  - #9–#18（提交 `5f6f4d8`）：`backup-sync`、`editor.general.breadcrumbs`、`editor.general.console`、`editor.general.sticky-lines`、`editor.code.folding`、`editor.general.import`、`editor.live-templates`、`tools.actions-on-save`、`editor.console-font`、`tools.external-tools` 十个 IDE 自有非 VCS 页完成接线、真实控件/持久化/校验/几何测试（各 2–3 条）与实拍 diff 记录；详见测量表 §35–§44；目录修正（`editor.console-font` 改挂 `editor.colors`、`editor.font` 叶子化、`editor.general.import` 目录投影 `project_scoped=false`）同步更新金标准断言。
  - **新页面公共框架 + 示范页 #19 `editor.reader-mode`（提交 `5f6f4d8`）**：新增 `widgets.rs`（759 行公共组件/令牌层）、`raw_keys.rs`（279 行声明式 raw 键/schema/稀疏更新）、`form.rs`（1351 行声明式表单与 draft/baseline/is_dirty/validate/apply diff/mark_saved/reset 绑定器）、`registry.rs`（57 行 `SettingsPageModule` 注册表；`IdeaSettingsPages` 遍历分发 inputs/is_dirty/validate/apply/discard/render/events/content_width，旧页保留原分支）、`src/tests/settings/support.rs`（416 行 `SettingsHarness` 测试底座）；示范页 `editor.reader-mode` 使用四层框架实现（224 行页面 + 412 行 2 条高信号测试；9 个 Project raw key、真实默认/联动/菜单/Apply/discard/重开；对照 `tools.actions-on-save` 2915 行实现+测试减少 78.2%）；实拍 content diff 5.74%，详见测量表 §45。补充测试提交 `420b96f`（reader-mode schema 拒绝断言 + appearance 测试并行目录隔离）；门禁全绿，根 430 + product-idea 81 + platform 442+5 ignored + 其他 = **1209 passed / 5 ignored / 0 failed**。
  - **VCS 工作流（2026-12-22 用户解禁，参考 IDEA Community 开源 VCS 机制；其他插件注入页仍延后）**：
    - 补采真实 IDEA VCS 参考图：`vcs.png`（hub）、`vcs.changelist.png`、`vcs.commit.png`、`vcs.mapping.png`、`vcs.file-status-colors.png`、`vcs.shelf.png`、`vcs.log.png`、`vcs.github.png`；旧错页备份于 `.scratch/idea-ref/settings/_vcs_old/`；`vcs.confirmation.png`/`vcs.issue-navigation.png`/`vcs.git.png`/`vcs.gitlab.png` 已核对正确保留。
    - VCS hub：共享 `GroupOverview` 按实测修正（说明 16px 行高、间距 12、链接缩进 24、行高 16 + 5 间距）；VCS 子页按 IDEA 顺序固定权重；`vcs.ignored-files` 按 IDEA Registry 默认 false 暂不挂入默认树（保留描述符）；`vcs.log` provider 修正；新增 `vcs_hub_tests`。
    - `vcs.changelist`（#35）：新框架专用页（`vcs_changelist_page.rs`，3 条测试：默认/联动/下拉/Apply 后 can_track 重算、ignored Clear/Apply/schema、12 项几何断言）；参考图 content diff **5.23%**；Application/Project 7 键真实持久化；旧 generic 假选项清除。
    - `vcs.issue-navigation`（#36）：新框架专用页（`vcs_issue_navigation_page.rs`，2 条测试：添加/编辑/正则与捕获组校验/YouTrack+JIRA/删除/Apply/重开/discard/schema、几何断言）；参考图 content diff **2.92%**；Project `links` 键持久化；真实 `regex` 经平台中性封装 `keyide_platform::regex_support` 使用（产品包依赖边界保持 platform+ui）；含 `SettingsPageModule::debug_input`/`IdeaSettingsPages::form_input` 测试观察口。
    - 平台 VCS：`VcsSettingsSupport` + `VcsProvider::settings_support()`，Git 插件声明 `Update` 支持；其余 VCS 页规格/参考图已就绪，继续按同框架推进。
    - `vcs.confirmation`（#37，代码提交 `6c8ef23`）：新框架专用页（`vcs_confirmation_page.rs`，18 个 Project/Application raw key，schema/稀疏 Apply/双作用域隔离；自绘 28px 下拉与 spinner，5/1/10 步进与边界；真实 provider 选项仅 Update、Git 插件启停显隐 drop commits；中文长标签 Update 复选框右移 rel208）；4 条根测试 + 2 条 product-idea 单测；实拍/滚动底部证据 `after.png`/`after_bottom.png`/`compare.png`/`diff.json`，content diff 9.44%（残差主要为中英文长文案字形）；详见测量表 §50。
    - `vcs.log`（#38，代码提交 `321cfec`）：新框架专用页（`vcs_log_page.rs`，18 个 Application/Project raw key；View Options/Indexing/File History 三组 + 两套独立可见列 4 项（含 GPG 签名）与列 order/visibility 语义 + 66×28 延迟输入/毫秒 + 位置单选联动；真实 `.git` 能力显示后两组、无 VCS 根隐藏；非法延迟中文错误阻止 Apply）；3 条根测试 + 2 条 product-idea 单测；实拍/底部证据 `after.png`/`after_bottom.png`/`compare.png`/`diff.json`，content diff 6.79%；详见测量表 §51。
    - **公共地基加固与回改（2026-12-22，代码提交 `6e27f0e`）**：`form.rs` 扩展精确 compact 下拉、可编辑 spinner、MapOptions（provider 动态选项/仅 false 项持久化）、ColumnSet（order+visibility 的 IDEA add/remove 语义）、Label/Separator/CommentBlock 行、动态可见行与动态高度、通用 `debug_input`；`widgets.rs` 提升精确下拉/注释块/spinner 公共控件；`support.rs` 增加 field/label/exists/click/set_page_input/input_text/dirty/apply/discard/render 统一测试动作。`vcs.confirmation_page.rs` 1410→445 行、测试 986→475；`vcs_log_page.rs` 899→428 行、测试 797→463；文件净减约 968 行；实拍复核 content diff 分别 9.44%/6.79% 不回退；详见测量表 §52。
    - **公共地基第二批（2026-12-22，代码提交 `52e8d31`）**：`widgets::primary_button_at`/`DialogButtonSpec`/`dialog_footer`（标准弹层按钮条与错误行）；`FormState` 瞬态 selection + `FormView::selected` + `RowKind::SelectionList`（列表选择/空态/左右列）；`path_support.rs` 目录访问检查与递归创建；门禁 1227 passed / 5 ignored；详见测量表 §52。
    - `vcs.shelf`（#39，代码提交 `7d5f0a4`）：声明式 `FormPageSpec` 页面（5 个 Project raw key；2 复选 + 500K 注释 + 搁置位置动态标签 + 更改位置按钮 + 嵌入位置弹层）；弹层复用 `dialog_shell`/`dialog_footer`/`path_support`，Custom/Cancel/遮罩语义、目录创建与读/写/非目录校验、位置键立即事务持久化（不进入页面 dirty），主页面复选稀疏 Apply/discard/reopen；3 条根测试 + 2 条页面单元测试；实拍 content diff 3.36%；详见测量表 §53。
    - `vcs.mapping`（#40，代码提交 `fc9dfa9`）：声明式 `FormPageSpec` + `FormPageHooks`（自定义表格/工具栏/弹层接入统一 dirty/updates/mark_saved/reset）；2 个 Project raw key（`directory_mappings` JSON 数组、`detect_automatically`），真实 provider 下拉（active/Git/其他/<无>，未知 id 显示 `<未知 VCS>`）、添加/编辑/移除、目录/项目单选、归一化（`\`→`/`、折叠斜杠、同目录后写覆盖、按 directory 排序、保留尾斜杠）、空态「没有要显示的内容」、弹层遮罩/菜单；3 条根测试 + 2 条页面单元测试；实拍 content diff 4.11%（13953/339160，空态 vs 参考两条映射行与中英文差异）；详见测量表 §54。
    - `vcs.commit`（#41，代码提交 `361adb3`）：声明式 `FormPageSpec` + `FormPageHooks`（整页 Custom 区块）；2 个 Project raw key（`configuration` JSON 对象因平台未挂载 Workspace store 以 Project 承载、`inspection-profile` Project JSON，对应 `$WORKSPACE_FILE$`/vcs.xml）；提交消息检查 3 行树（右侧启用复选框、单选聚焦/未聚焦背景、详情严重性组合/右边距 spinner/Show/Wrap 复选、禁用联动、内部纵向滚动与 7px 滚动条）；提交检查组 12 项（Reformat/Rearrange/Optimize/Cleanup+profile/Update copyright/Analyze+profile/Check TODO/Configure/Run Configuration/Choose configuration/separator/Run advanced checks+comment）；真实 RunManager 配置列表与真实空态 profile/TODO 弹层；Git 提交面板按 `clear_initial_commit_message` 决定提交后清空/保留消息（默认 false 保留）；3 条根测试 + 1 条页面单元测试；实拍 after/compare 与归一化坐标探针（树框 x272..559 y157..276、组线 y312/506/613）；详见测量表 §55。
    - `vcs.file-status-colors`（#42，代码提交 `099a797`）：声明式 `FormPageSpec` + `FormPageHooks`（整页 Custom 表格/右侧面板/hex 颜色弹层）；Application `colors` JSON 对象 raw key（缺省=主题默认/null=显式取消/`#RRGGBB` 大写覆盖），真实 6 个 `FileStatus` 状态按中文名排序 + 当前主题 `active.vcs` 默认色；初始无选中隐藏右面板、选中后复选框/90×28 ColorPanel（对比文字色）/132×28 还原默认值按钮；点击色块打开 420×190「选择颜色」弹层（#RRGGBB 校验/错误/取消/遮罩）；`* 自定义` 底部注释；2 条根测试 + 1 条页面单测；真实补采参考帧 content diff 4.22%（14301/339160，差异为 IDEA 20 状态 vs keyide 真实 6 状态及中英文文案）；详见测量表 §56。
    - `vcs.git`（#43，代码提交 `611a152`）：声明式 `FormPageSpec` + 单 Custom 覆盖区块/`FormPageHooks`；24 个 Project/Application raw key（路径 null/string、复选、数字/枚举/受保护分支数组 schema）；静态复选/spinner(1..=100000/MB)/Fetch tags 下拉走声明式行，路径行（真实自动检测占位、全局/项目覆盖输入、真实 `git --version` 测试与内联成功/失败）、GPG 禁用与无根状态、受保护分支（`;` 拆分丢空段不 trim、Rust regex 校验与内联错误、清除后回填）、Update 方法/清理策略单选、incoming 策略复选（auto fetch 勾选后 check remote 勾选禁用）、sync branches/Stash 比较单选；`FormPageSpec::content_width(636)` 触发真实横向滚动、`FormPageHooks::extra_text` 在 discard 回填 extra 输入框；3 条根测试 + 1 条页面单测；真实参考图 content diff 13.59%（46075/339160，中文界面 vs 英文参考与横向/纵向滚动状态）；详见测量表 §57。
    - `vcs.github` 与 `vcs.gitlab`（#44/#45，代码提交 `4e23f6f`）：共享 `vcs_account_pages.rs`（声明式 `FormPageSpec` + Custom 账户表格空态区块）；真实补采 `vcs.github.png`/`vcs.gitlab.png` 参考帧（596×413 表格盒、25px 工具栏 +/−/✓、空态「未添加任何账户」+「添加帐户… (Alt+Insert)」、底部集成复选/超时/自定义服务器行）；GitHub 4 个 Application raw key（clone_using_ssh/mark_opened_files_as_viewed/unread_markers_on_pull_requests/connection_timeout 1..=3600）、GitLab 2 个（mark_opened_files_as_viewed/clone_using_ssh），schema 校验/稀疏 Apply/discard/重开读回；插件 factory key 改为 `vcs.github`，GitLab 描述符改 `factory("vcs.gitlab")`，旧 generic 3 选项删除；3 条根测试 + 1 条页面单测；实拍 content diff GitHub 3.12%、GitLab 3.45%；详见测量表 §58。
  - 下一入口：VCS 目标页面（changelist/issue-navigation/confirmation/log/shelf/mapping/commit/file-status-colors/git/github/gitlab，ignored-files 按 Registry 默认隐藏）**全部完成**；后续回到其余 IDE 自有非 VCS 页与并行非设置 UI 收尾项；非 VCS 插件注入页按用户口径延后。

---

## 1. 目标与边界

1. **平台目标**：继续建设 Rust + gpui-kit 的 IntelliJ Platform 式通用 IDE 基础设施，不照搬 Java/Swing 实现，不把 IDEA 细节焊进平台/UI 通用层。
2. **参考产品目标**：以本机 **IDEA Community（`D:\Program Files\JetBrains\IntelliJ IDEA OSS`，IC-271.SNAPSHOT）** 为第一个参考产品；设置树、页面布局、控件、文案、颜色、字体、图标、状态与交互逐项向 Community **像素级对齐**。
3. **设置页范围（本次总计划核心）**：
   - **IDE 自有页（语言中立平台/产品内置页）全部实现并像素对齐**；
   - **插件注册页**由各自插件（bundled plugin / 运行期 Extension Host 插件）通过扩展点贡献，插件禁用/卸载/崩溃时从设置树消失；
   - **扩展子页**由 IDE 模块或插件通过 `parent_id`/扩展槽/复合页子页 provider 挂到已有父页/分组；
   - 设置树中**不再存在** keyide 自造页面、幻影页面或占位页。
4. **非目标 / 不做**：
   - Java 生态页（Java/Kotlin/Groovy/Maven/Gradle/编译器/远程 Jar 仓库等 15 页）沿用已有口径：**不做（非目标：Java 生态）**。
   - 深耦合内部机制维持 P2 不重写：编辑器文本内核、LSP/PSI 内部、DAP 协议栈、Diff 算法、VCS 后端、CMake/构建/索引、Extension Host 协议与语言运行时；但外层 UI 必须显示真实控件/真实状态/持久化，不得用占位文案/假按钮代替。
   - 不做 Ultimate/闭源插件页面与资产；不修改 `gpui-base`/`gpui-kit`；不直接绕过 `keyide-ui` 暴露自动接口。

## 2. 工作原则（专业性第一）

1. **不允许偷工减料**：
   - 每个页面必须有 IDEA Community 参考（本机实机截图 + 本地源码/描述符/语言包依据），对照实际控件、默认值、禁用/错误/选中/焦点态、布局几何、颜色、字体与动态联动；
   - 每个页面必须有 keyide 真实运行截屏 + 自动 diff/测量记录 + 像素差异表 + 行为/持久化测试；不接受只写自证几何断言或只看单测通过就宣称“对齐”；
   - 禁止可见占位文案、占位页、空壳页、假按钮、假完成；占位扫描必须保持用户可见命中 = 0（内部日志/测试断言单独白名单登记）。
2. **页面逐页推进**：设置页严格按 IDEA Community 设置树深度优先显示顺序逐页完成，不跳页，不批量预采集未开始页面的参考图；每完成一页更新台账/测量表。
3. **唯一事实来源**：架构与顺序以本 `PLAN.md` 为准；数值/像素证据以 `docs/2026-12-21-ui-pixel-parity-measurements.md` 为准；旧计划、旧总账、旧 fixture 数据不得再作为完成依据。
4. **协作与并行**：允许且鼓励派多个子智能体并行做互不重叠的调查/实现/测试（如索引资料、写独立测试、做单页组件、审计）；共享文件（`PLAN.md`、测量表、共享契约文件）必须单写者串行合并；子智能体产物由主会话复核、集成并跑全量门禁后才能提交；每个子任务给出清晰输入/产出/验证要求，禁止把未验证结果直接并入。
5. **证据与边界**：
   - 参考源：本机 IDEA Community 安装包 jar/资源 + `D:\Users\ASUS\ZCodeProject\_ref\intellij-community`（Apache-2.0，只读；禁止修改参考仓库/IDEA 配置/工程）；
   - derived 行为/布局参考须登记到 `THIRD_PARTY_NOTICES.md`；不复制 Ultimate/闭源资产；
   - 架构边界：`keyide-platform` 不放 gpui/gpui-kit 类型；通用 UI 组件/设置窗壳/渲染在 `keyide-ui`；IDEA 产品数据与内置页实现在 `keyide-product-idea`；根包 `src/` 只允许 `main.rs`/`app.rs`/`product.rs`/`plugins/` 与测试目录 `tests/`。
6. **内存/工具纪律**：全量测试用 `cargo test --workspace -j 2` 控制内存；不要重启从零开始或丢弃未提交工作；每个切片保持工作区可提交。

## 3. 当前基础（已完成，直接复用，不重复建设）

- **F-0..F-10 地基迁移**：Host Services/DTO、ActionHost/SettingsHost、Dock/ToolWindow/Chrome/Workspace、EditorSession/编辑器面板、领域运行时、语言基础设施、产品包分层与根包收口。
- **G-1..G-6 框架硬化**：
  - G-1 组件/UI DSL/Table-List-Tree 虚拟化/gallery/RgbaImage diff/`tools/ui_regression.py`；
  - G-2 Settings 选项级模型（Descriptor/Value/Control、`SettingsOptionsModel` 全生命周期/事务/搜索、`ConfigurableProviderRegistry` 懒创建/释放、Composite/Bound/Bean/Tabbed/SettingsEditorGroup）；
  - G-3 Action/Menu hidden/override/dynamic/动态组/相对锚点/工具栏溢出/快捷键冲突/搜索索引共用；
  - G-4 主题/颜色合成/对比度/DarculaUIUtil/DPI/SystemAppearanceProvider/令牌九态矩阵；
  - G-5 ModalityState/TransactionGuard/模态栈/DialogWrapper/PopupPlacement/PopupStack/ListPopup/BalloonStack/通知中心；
  - G-6 ToolWindowState/WindowFrameState 多显示器/FindReplaceBar/EditorPopupModel/RenameBubble/GutterMark/BannerStack/DiffEditorView/TabStrip/NlsString/ClientProperties/AccessibleTree。
- **通用设置模型已存在但尚未扶正**：`platform/src/contracts/ui/settings.rs` 的 `ConfigurableEP`/`ConfigurableGroupDescriptor`/`APPLICATION_CONFIGURABLE_EP`/`PROJECT_CONFIGURABLE_EP`/`SETTINGS_GROUP_EP`/`SEARCHABLE_OPTION_CONTRIBUTOR_EP`/`SETTINGS_EDITOR_EP`，`ui/core/src/settings/mod.rs` 的 `SettingsCatalog`；另有一条旧 `keyide_platform::settings_pages::SETTINGS_PAGE_EP` + `Configurable` 兼容路径。当前产品设置窗仍读手写 `settings_catalog` 静态树和 `NodeKind` 产品枚举——这是 SET-1..SET-3 要收口的重点。
- **插件/Extension Host/设置服务**：`PluginCatalog`/`PluginHost`/`PluginScope`、扩展点注册/owner 撤回、设置 schema 注册/事务/校验/持久化、Extension Host v2 贡献流水线都已可用。

## 4. 设置目录与页面分类（调查结论，作为重建依据）

对 `D:\Program Files\JetBrains\IntelliJ IDEA OSS` 全量 jar 扫描（88 个描述符 XML、聚合描述符 `<module><![CDATA[...]]>` 拆分去重）：
- 原始配置页声明：`applicationConfigurable` 110、`projectConfigurable` 83、`groupConfigurable` 20；
- 去重后 144 条配置相关 EP 声明：`applicationConfigurable` 56、`projectConfigurable` 43、`groupConfigurable` 10、嵌套 `<configurable>` 13、`editorOptionsProvider` 7、`editorSmartKeysConfigurable` 6、`codeCompletionConfigurable` 4、`editorCompletionConfigurable` 2、其他子页 EP 3；
- 来源：平台模块（`lib/intellij.platform.*.jar` 等，汇总在 `lib/intellij.idea.community.customization.jar!META-INF/IdeaPlugin.xml`）与 bundled plugins（`plugins/<name>/lib/*.jar!META-INF/plugin.xml`）。

### 4.1 三类注册来源（唯一分类口径）

| 类型 | 定义 | 例子 | 生命周期 |
|---|---|---|---|
| **IDE 自有** `Ide { module }` | 平台/产品内置模块编译进来的描述符（相当于 IDEA 平台模块描述符注册，不是 UI 硬编码树） | Appearance/Accessibility/Menus & Toolbars、System Settings 及子页、Keymap、Editor General 与其子页、Font/Console Font、Color Scheme、Code Style、Inspections、File and Code Templates、File Encodings、Live Templates、File Types、Intentions、Language Injections、Reader Mode、Plugins、Version Control hub 及其平台子页、Debugger、Run Targets、Web Browsers、Actions on Save、Startup Tasks、External Tools、Diff & Merge、Backup and Sync、Advanced Settings、Emmet/TODO 等平台内置模块页 | 应用启动即注册；受 scope/non-default project 约束 |
| **插件注册** `Plugin { plugin_id }` | bundled plugin 或运行期 Extension Host 插件通过配置页 EP 贡献的独立页面 | grid（Data Editor and Viewer、CSV Formats）、xml（Emmet、Default XML Schemas、XML Catalog）、json（JSON Schema Mappings、Remote JSON Schemas）、grazie（Spelling、Grammar and Style）、markdown、mermaid、terminal、textmate、copyright、platform-todo、platform-coverage、featuresTrainer、vcs-git/vcs-github/vcs-gitlab | 随插件装载注册；禁用/卸载/崩溃撤回；设置值留在 SettingsService |
| **扩展子页** `Extension { owner, parent }` | 挂到已有分组/父页面/扩展槽的子页或复合页子项；owner 可为 IDE 模块或插件 | System Settings 子页（Updates/Data Sharing/Date Formats/Language and Region/Server Certificates/HTTP Proxy/Passwords）、Editor > General 子页（Auto Import/Breadcrumbs/Console/Sticky Lines/Appearance/Code Completion/Code Folding/Editor Tabs/Gutter Icons/Postfix Completion/Smart Keys）、Smart Keys 语言子页（HTML/CSS/JSON/YAML/Markdown）、Natural Languages 子页、Schemas and DTDs 子页、Version Control hub 子页（Commit/Shelves/File Status Colors/Log/Changelist/Directory Mappings/Confirmation/Issue Navigation/Ignored Files/Git/GitHub/GitLab）、Font > Console Font | 跟随父页/owner；父页或 owner 撤回则隐藏/消失；复合页可由 provider 动态产出子页 |

### 4.2 原有 95 个未开始页面的核对处置

- **真实 IDEA Community 页 63 个（保留，按 Community 树顺序做）**
  - 平台模块 43：`notifications`、`quick-lists`、`required-plugins`、`trusted-locations`、`path-variables`、`presentation-assistant`、`keymap`、`editor.general.console`、`editor.general.import`、`editor.general.breadcrumbs`、`editor.general.sticky-lines`、`editor.code.smart-keys`、`editor.code.completion`、`editor.code.folding`、`editor.code.postfix`、`editor.console-font`、`editor.colors`、`editor.code-style`、`editor.inspections`、`editor.templates`、`editor.encoding`、`editor.live-templates`、`editor.file-types`、`editor.intentions`、`editor.language-injection`、`editor.reader-mode`、`plugins`、`vcs.commit`、`vcs.shelf`、`vcs.file-status-colors`、`vcs.log`、`vcs.changelist`、`vcs.mapping`、`vcs.confirmation`、`vcs.issue-navigation`、`build.run-targets`、`tools.web-browsers`、`tools.actions-on-save`、`tools.startup-tasks`、`tools.external-tools`、`tools.diff-merge`、`backup-sync`、`advanced-settings`
  - bundled plugins 20：`data-editors`、`tools.csv-formats`（grid）；`editor.emmet`、`language.default-xml-schemas`、`language.xml.catalog`（xml）；`language.json-schema`、`language.json-schema.remote`（json）；`editor.spelling`、`editor.grazi`（grazie）；`language.markdown`（markdown）；`language.mermaid`（mermaid）；`tools.terminal`（terminal）；`editor.textmate`（textmate）；`editor.copyright`（copyright）；`editor.todo`（platform-todo）；`build.coverage`（platform-coverage）；`tools.features-trainer`（featuresTrainer）；`vcs.git`、`vcs.github`、`vcs.gitlab`（vcs-git/vcs-github/vcs-gitlab）
  - 需按真实 Community 树校正路径/归属：`editor.code.smart-keys`/`completion`/`folding`/`postfix` 实际都在 Editor > General 下；`editor.console-font` 是 Font 子页；`editor.spelling`/`editor.grazi` 在 Editor > Natural Languages 下；VCS 11 页挂在 Version Control 父页下（58–65 为代码组装子页）；真实 Community 还有本账未列的父页/子页需补入。
- **7 个 keyide 自有页（从设置树移除，不再算 IDEA 对齐页）**
  - `run`（运行配置）、`debug`（调试适配器）、`test`（测试命令）：P5/P6/P7 的 keyide 运行/调试/测试配置页；IDEA Community 无对应设置页。从设置树/`settings_catalog`/`IdeaSettingsPages` 路由/台账移除；底层 `run.configurations`/`debug.adapter`/`test.command` 数据保留，编辑入口按 IDEA 归位到运行配置对话框/运行组件/相关功能界面（后续切片处理）。
  - `build.debugger.dap`、`build.debugger.server`、`build.debugger.profiles`:占位/其他产品（CLion 等）页面；全部删除。改为实现 Community 真实 **Build, Execution, Deployment > Debugger** 页（`project.propDebugger`，IDE 自有），DAP 适配器配置归运行配置/调试适配器插件。
  - `language.servers`（keyide LSP 覆盖管理页）：从设置树移除；LSP 覆盖/健康能力保留在平台语言服务，按需由语言插件或功能界面提供（不得混入 Community 设置树）。
- **25 个幻影/错误拆分页（不做，从目录/台账删除）**
  - 编辑器 9：`editor.general.tabs.appearance`/`closing`/`management`（真实仅一个 Editor Tabs 页 `editor.preferences.tabs`，前后两者是页内分组，无“标签页管理”页）；`editor.code.mouse`/`virtual-space`/`soft-wraps`/`scrolling`（Editor > General 主页面内分组）；`editor.inlay-hints.cpp`（C/C++ 非 Community 设置树节点，是 Inlay Hints 页内部树/其他 IDE 插件内容）；`editor.duplicates`（Community 无该 Configurable，仅其他产品插件有）。
  - 语言和框架 5：`language.html`、`language.xml`、`language.json`、`language.yaml`、`language.toml`（Community 无这些顶级语言设置页；真实相关页为 Editor > General > Smart Keys 下 HTML/CSS、JSON、YAML、Markdown 子页及 Schemas and DTDs 页面；TOML 无 Configurable 页）。
  - 工具 11：`tools.trusted-domains`、`tools.screen-forwarding`、`tools.ssh-agent-forwarding`、`tools.http-client`、`tools.rsync`、`tools.ssh-console`、`tools.ssh-config`、`tools.xpath`、`tools.feature-suggester`、`tools.diagrams`、`tools.remote-external-tools`（来自 IU/Ultimate/ThinClient/SSH/XPath 等插件或旧混合清单，本机 Community 无对应注册）。
- **15 个 Java 生态页**：不做（非目标：Java 生态），保持。
- **需补回总账的真实 Community 页面/父页**（重建目录时按真实描述符补入）：Editor General 本身、Appearance、Gutter Icons、Editor Tabs、Smart Keys（及其 HTML/CSS/JSON/YAML/Markdown 子页）、Code Completion（及 Popup/Inline 子页）、Code Folding、Postfix Completion、Inlay Hints、Code Editing、Natural Languages 父页、Schemas and DTDs 父页、Version Control hub、Ignored Files、Debugger、External Diff Tools、Live Preview and Built-in Server、Default Exclusions、Template Data Languages、MCP 相关页（如保留 Community 捆绑插件页）、Kotlin/JavaFX 等按 Java 生态口径判定。

## 5. 目标设置架构

### 5.1 统一描述符与注册表（平台层）

以现有 `keyide_platform::ui::settings::{ConfigurableEP, ConfigurableGroupDescriptor}` 为唯一描述符模型，不做第三套模型：

- **扩展点**（保留现有名字与兼容）：
  - `keyide.applicationConfigurable`（`APPLICATION_CONFIGURABLE_EP`）
  - `keyide.projectConfigurable`（`PROJECT_CONFIGURABLE_EP`）
  - `keyide.settingsGroup`（`SETTINGS_GROUP_EP`）
  - `keyide.search.optionContributor` / `keyide.settingsEditor` 继续用于选项搜索与自定义页编辑器。
- **统一兼容**：`SETTINGS_PAGE_EP`（旧 `Configurable`）保留为过渡投影，注册时转换为 `ConfigurableEP`（或由 Extension Host 贡献路径直接生成 `ConfigurableEP`）；新代码/插件/内置页只走统一模型，迁移完成后移除双轨。
- **描述符字段**（在现有字段上补齐，保持纯中性类型、不引入 gpui）：
  - 标识/显示：`id`、`display_name`（或 `key`+`bundle`）、`description`、`keywords`、`help_link`、`searchable_in_actions`；
  - 放置：`group_id` / `parent_id` / `group_weight` / 可选 `slot`（对应 IDEA `childrenEPName`、专用子页 EP/复合页子布局；如 `editor.general.children`、`smartkeys.children`、`vcs.children`、`schemas.children`）；
  - 作用域/可用性：`scope: SettingScope`、`non_default_project`、`dynamic`/provider 可用性判定（`ConfigurableProvider` 等价）；
  - 内容：`ConfigurablePageKind::{Group, Schema, Custom { factory_key }}`（`Group` 显示说明+子页链接；`Schema` 使用 `SettingsField`/`SettingsOptionDescriptor` 通用表单；`Custom` 由 factory key 解析真实页面组件）；`children_provider`（可选，供 Version Control 等代码组装子页的复合页返回子页描述符）；
  - 来源：由注册入口/扩展 owner 生成 `SettingsOwner::{Ide { module }, Plugin { plugin_id }}` 与 `SettingsPlacement::{Root, Group, Page, Slot}`（存储于目录节点，供测试/诊断/动态过滤；UI 不展示）。
- **注册与收集**：
  - IDE 内置页由 `keyide-product-idea` 的内置描述符表（相当于平台模块 plugin.xml）注册到统一目录；
  - 插件页由插件 `contribute()` 调用 `contribute_application_configurable` / `contribute_project_configurable` / `contribute_settings_group` 注册；owner 插件 ID 由扩展注册表自动带上；
  - Extension Host 运行时贡献由现有 `ContributionPipeline` 投影为同一 `ConfigurableEP`（schema 表单字段/校验/重置/placement/scope 等）。
- **目录/树装配**（`SettingsCatalog` 或平台 `SettingsRegistry`）：
  - 收集 groups + 内置描述符 + EP 条目 + 兼容投影页；
  - 过滤：禁用插件不进入、`nonDefaultProject` 逻辑、provider/dynamic 条件、当前 project/application 上下文；
  - 解析放置：`parent_id` 优先于 `group_id`；slot 子页挂到父页；嵌套 `children`/`children_provider` 展开；未知父页/孤儿进入诊断并归入“其他设置”（或测试失败，视来源）；
  - 排序：同级按权重降序 → 标题升序 → id 升序；根顺序按 Community 实际权重（Appearance 70、Keymap 65、Editor 60、Plugins 55、Version Control 45、Build 30、Language 20、AI/MCP 15、Tools 10、Other -10，最终以真实描述符为准）；
  - 校验：重复 id、循环父子、缺失内容工厂、缺父页必须有诊断；任何已注册页面缺内容工厂在测试中红，不允许静默占位；
  - 输出不可变快照（节点含 id/title/description/keywords/scope/owner/children/factory_key/placement）+ 变更通知；保留 G-2 选项模型搜索索引能力。

### 5.2 页面内容装配（UI 层）

- `keyide-ui::settings::ui` 通用壳只认识 `SettingsNode::{Group, Page}` + `scope` + `content_key/factory_key`；**移除产品专属 `NodeKind` 变体**（Run/Debug/Test/LanguageServers/Keymap/Appearance/Plugins/Operations/Plugin 等）。
- 页面工厂：
  - `GroupOverview`：通用父页/分组总览（标题/说明/子页链接）；
  - `SchemaForm`：通用选项表单（复用 `plugin_page.rs`/`SettingsOptionsModel`，支持字段/校验/重置/Apply/搜索）；
  - `Custom(factory_key)`：产品内置页工厂（现有 12 个专用页先在工厂内包一层现有实现，保持像素/行为不回退；后续逐页迁移到独立页面控制器）；编译期插件自定义 UI 通过 UI 层页面工厂注册钩子提供；运行期 Extension Host 插件走 `SchemaForm`。
- `IdeaSettingsPages` 逐步瘦身为组合根/页面宿主：按 `factory_key` 分发，不保留巨大 `match page_id` 产品页集合；`render_page` 失败视为程序错误（测试捕获），不能显示占位卡片。
- **动态刷新**：`SettingsView` 订阅插件启用/禁用、Extension Host 装载/崩溃/撤回、EP 变化；重建树快照时保留当前选择/展开/搜索/历史；选中页消失时回退到父页或最近可见页；脏页切换确认行为沿用 BHV 规则。

### 5.3 模块落点

| 模块 | 职责 |
|---|---|
| `platform/src/contracts/ui/settings.rs`（及必要的 `settings/` 子模块） | 中性描述符/分组/扩展点/注册辅助/目录树装配算法/校验/诊断/变更通知；禁止 gpui |
| `ui/core/src/settings/` | 通用目录/搜索/选项模型/`SettingsView` 设置壳/页面工厂 trait 与通用工厂；禁止 IDEA 产品名与生态词 |
| `products/idea/src/settings_builtin/`（新） | 真实 IDEA Community 内置描述符表：groups/pages/placement/weight/keywords/scope/factory_key/source module；取代手写 `settings_catalog/catalog_*.rs` 树函数 |
| `products/idea/src/settings_pages/` | 内置页工厂/页面状态/草稿/校验；现有 12 个完成页包装为工厂；删除幻影页与 7 个自有页 |
| 插件 crates (`keyide-plugin-git` 等) | 在 `Plugin::contribute()` 中贡献自己拥有的设置页描述符/工厂；不再让产品目录硬编码插件页 |
| `app/src/product.rs` / `app/src/tests/` | 组合根装配产品设置 provider/内置描述符注册；测试只做集成验证 |

## 6. 实施切片（SET 系列）

### SET-0 清理与基线（本轮已完成）
- 删除旧计划/返工/总账/设计文档与无效测试（见检查点），保留测量表证据附录；更新 `PLAN.md`、`CONVENTIONS.md` 入口提示与 `THIRD_PARTY_NOTICES.md` 被删文档引用。
- 验收：工作区干净；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets`、`cargo test --workspace -j 2` 全绿；清理后基线 1102 passed / 5 ignored；代码/测试与文档分开提交。

### SET-1 统一描述符/注册表/目录模型（已完成，`16fb7f1`）
- 扩展 `ConfigurableEP`/`ConfigurableGroupDescriptor`：补齐 slot/placement/owner 来源、factory key、children_provider/provider 可用性、权重排序；统一 `SETTINGS_PAGE_EP` 兼容投影；`SettingsCatalog` 支持 weight/slot/child EP 解析与非默认工程/禁用插件过滤；去重/孤儿/循环/缺工厂诊断；目录快照变更通知。
- 产出：平台/UI 单测（排序、放置槽、动态过滤、重复/孤儿诊断、兼容投影、树快照通知）；`bounded` 边界测试保持。
- 验收：旧设置窗行为不回退；全量门禁绿（1119 passed / 5 ignored）；代码/文档分开提交。

### SET-2 真实 Community 内置目录重建 + 页面分类落地（已完成，`68d0384`）
- 新增 `settings_builtin/` 真实 Community 内置描述符表；替换 `settings_catalog/catalog_*.rs`；删除 25 幻影页与 2 个未分类旧页、从设置树/路由移除 7 个 keyide 自有页，补回 Editor General/Editor Tabs/Gutter Icons/Smart Keys 子页/Code Completion 子页/Inlay Hints/Natural Languages/Schemas and DTDs/Version Control hub/Ignored Files/Debugger/External Diff Tools/Live Preview/Default Exclusions/Template Data Languages/MCP；Java 生态与 Ultimate promo 页排除；既有 12 完成页及 keymap/plugins/advanced-settings 绑定现有实现工厂。
- 产出：新目录模块 + 5 条真实目录金标准测试（顺序/权重/作用域/owner/placement/搜索/无诊断）；清理 `spec.rs`/`fixture_specs.rs` 幻影/自有/未分类/Java/已完成死臂；删除 2 条过时自有页集成测试（登记 359 根、product-idea 70）。
- 验收：目录树与 Community 描述符分类/顺序/作用域/关键词一一对应（同级同权重按标题 UTF-8 升序→id，符合 §5.1 规则）；全量门禁绿（1122 passed / 5 ignored）；既有 12 页像素/行为测试全绿。

### SET-3 页面工厂与通用设置壳去产品化（已完成，`94b4845`）
- `keyide-ui::settings::ui::tree` 移除产品 `NodeKind`（仅 Group/Page + factory_key/scope/owner）；实现 `GroupOverview`/`SchemaForm`/`Custom(factory_key)` 工厂分发与全局工厂注册钩子；通用 `SchemaForm` 复用 `SettingsOptionsModel` 支持校验/重置/Apply/搜索/事件刷新；`IdeaSettingsPages` 改为按 factory_key 分发的组合根/工厂宿主，12 完成页/keymap/plugins/advanced-settings/generic.page/plugin.schema 包装为工厂 key；页面工厂缺失为程序错误。
- 产出：UI 工厂分类/注册表单测 +1、根包 SettingsView 工厂渲染/SchemaForm 行为集成测试 +3；无占位卡片；全量门禁绿（1126 passed / 5 ignored）。

### SET-4 插件注册页面接入（已完成，`3a419dd`）
- 现有插件 crate（git/terminal/vcs-github）在 `contribute()` 接入统一配置页 EP；其余 bundled plugin 静态页按 Community plugin id 归属登记在 `settings_builtin/plugin_pages.rs`（随 owner 过滤，待拆到插件 crate）；Extension Host 设置贡献走统一描述符投影（`schema.form` + group.other placement + scope/keywords），静态+动态合并单页与 rollback 保留值。
- 产出：根集成测试 +3、product-idea 目录测试 +1；平台/EH/p2_2 测试同步统一模型；全量门禁绿（1130 passed / 5 ignored）。

### SET-5 扩展子页/复合页接入（已完成，`e505a34`）
- 落地 §4.1 全部真实扩展子页/复合层级（System Settings、Editor General/editorOptionsProvider、Smart Keys 语言子页、Code Completion 子页、Natural Languages、Schemas and DTDs、Font/Console Font、VCS hub children_provider 代码组装页、MCP/Diff/Web 子页等）；GroupOverview 总览+链接导航；子页权重/槽位排序；父页缺失/孤儿/槽不匹配诊断；provider 动态撤回与父页不可用隐藏。
- 产出：平台目录动态 provider 测试 +1、product-idea 层级/槽位/VCS provider 金标准测试 +1、根集成测试 +2；全量门禁绿（1134 passed / 5 ignored）。

### SET-6 动态生命周期与 Extension Host 树刷新（已完成，`96c44f4`）
- `SettingsView` 订阅插件启用状态、扩展注册表修订号与 Extension Host 生命周期变化，渲染前按需重建树快照，保持选择/展开/搜索/历史；选中页消失回退父页/最近可见页；确认对话框/脏页规则保持；`SchemaFormRegistry` 与产品通用页/旧插件页宿主动态同步字段与草稿。
- Extension Host v2 动态设置/撤回/崩溃/重启/禁用/启用实时反映在设置树与 SchemaForm（静态+动态设置重组装、磁盘值保留）；真实进程集成测试覆盖全生命周期。
- 产出：根集成测试 +4、真实进程测试 +1、平台测试 +1、UI 测试 +1；全量门禁绿（1141 passed / 5 ignored）。无 UI 几何/像素差异变化。

### SET-7 设置页逐页像素对齐 + 非设置 UI 收尾（进行中；#1–#8 `eede672` 前已完成；#9–#18 十个 IDE 页 + 新页面公共框架 + #19 `editor.reader-mode` `5f6f4d8` 已完成）
1. 设置页逐页完成（严格按 Community 树顺序，每次只做一页并落证据）：
   - 已完成 12 页保留/复验（按新目录结构回归） + 已完成真实页 `notifications`（`c919783`，见测量表 §27）、`data-editors`（`d224f00`，见测量表 §28）、`quick-lists`（`93577e4`，见测量表 §29）、`required-plugins`（`20b68ba`，见测量表 §30）、`trusted-locations`（`599ff5d`，见测量表 §31）、`path-variables`（`eede672`，见测量表 §32）、`presentation-assistant`（`eede672`，见测量表 §33）、`keymap`（`eede672`，见测量表 §34）、`backup-sync`/`editor.general.breadcrumbs`/`editor.general.console`/`editor.general.sticky-lines`/`editor.code.folding`/`editor.general.import`/`editor.live-templates`/`tools.actions-on-save`/`editor.console-font`/`tools.external-tools`（`5f6f4d8`，见测量表 §35–§44）、`editor.reader-mode`（`5f6f4d8`，新框架示范页，见测量表 §45）；
   - 下一真实待做页：`plugins`（IDE 自有页；多页完整规格已在 `.scratch/specs/` 并行预研）；**延后范围（用户 2026-12-21 决定）**：所有插件注入页面（`plugin_pages.rs` 中 owner=Plugin 的 25 个节点、插件 crate EP 的 `vcs.git`/`tools.terminal`/`vcs.github`、Extension Host 运行时页）以及 VCS/Git 相关页面（`vcs` hub 与全部 VCS 子页）本阶段不做，放到后面批次。
   - 依次完成剩余真实页（含补回的真实页/子页；插件页同步验证禁用/启用）；每页流程：IDEA 源码/规格 → 真实控件/状态/持久化 → IDEA 参考截图 + keyide 实拍 → diff/测量表 → 修差异复测 → 页面行为/几何/校验测试 → 更新测量表与本计划进度 → 代码/文档分开提交；
   - 不再做：Java 生态 15 页、25 幻影页、7 keyide 自有页（除按 IDEA 功能界面迁移外）。
2. 非设置 UI 收尾（原返工账保留的未完成项）：
   - R3-05：设置通用行为 BHV 桌面实拍复验（搜索/脏标记/校验/作用域/离开确认/取消/导航/暗亮主题）；
   - R2-04：Home 标题栏渐变桌面实拍复核；
   - R4-01：右竖条图标裁剪/顺序/溢出/禁用态实拍；
   - R4-02：工具窗标题/更多/隐藏/标签 + 面板真实空态替换与实拍；
   - R4-03：编辑器外框（标签/固定/预览/溢出/分屏/空态/通知横幅）实拍；
   - R4-04：状态栏左右项/交互/颜色实拍；
   - R4-05：通知气泡/通知中心/Alert/确认/右键/tooltip/命令面板实拍；
   - R4-06：Islands Light 亮色主题全区域实拍；
   - R5-01：最终截图审计索引、零可见占位扫描、全量门禁、checklist/PLAN/NOTICE 收尾。
3. 编辑器本体运行时收尾（2026-12-22 已完成，见测量表 §59）：
   - IDEA 风格查找/替换浮条（自定义 UI 驱动真实 gpui-kit search session，Ctrl+F/Ctrl+H、Cc/W、计数、上下步进、替换当前/全部、Esc、切换标签重绑、滚动条命中刻度）；gutter 令牌按同文件实时参考对齐（width 70 / gap 28）；LSP `$/progress` end 与 `workspace/diagnostic/refresh` 全会话/平台接线，索引完成后无需编辑自动刷新 inlay hints/语义 token/诊断；根 +2 测试、platform +1 测试。
4. 可选后续（按需）：语言层 PSI-5（编辑/重构/检查扩展点与规则）、其他 UI checklist 余项（若重新发现缺口）——不阻塞设置页/对齐主线。

## 7. 门禁、测试与提交规则

- 每片必跑（Windows，`-j 2` 控内存）：
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo check --workspace --all-targets`
  - `cargo test --workspace -j 2`
  - 可见占位扫描（`tools/ui_regression.py`/占位扫描口径）用户可见命中 = 0；像素差异由 `tools/ui_regression.py` + `settings_page_diff.py` 等工具记录。
- 测试数量：除明确删除的过时测试外不得减少；新增/修改测试须真实覆盖行为而非自证常量。当前基线 **1269 passed / 5 ignored / 0 failed**（架构解耦 Phase 5 完成后；根 463、base 45、tasks 19、settings 18、platform 368+5 ignored、language-pack-core 13、language-pack-ui 8、ui-model 12、真实进程 3、cmake 7、product-idea 94、product-minimal 5、ui 214）；后续每页逐步增加。
- 提交：每个切片代码/测试与文档分开提交；提交信息中文/英文均可但需说明切片 ID、范围与验证结果；提交前更新本文件检查点与进度、测量表（涉及像素时）、`THIRD_PARTY_NOTICES.md`（如新增参考素材）。
- 文档：只维护本 `PLAN.md` + 测量证据表 `docs/2026-12-21-ui-pixel-parity-measurements.md`（+ 必要的独立 ledger 如后续由 SET-2 生成，须在本文件登记）；不再创建旧式多版本计划。

## 8. 当前检查点 / 下一入口

- 已完成：SET-0 清理与基线；SET-1（`16fb7f1`）；SET-2（`68d0384`）；SET-3（`94b4845`）；SET-4（`3a419dd`）；SET-5 扩展子页/复合页接入（`e505a34`）；SET-6 动态生命周期与 Extension Host 树刷新（`96c44f4`）；SET-7 #1 `notifications` 通知页（`c919783`）；SET-7 #2 `data-editors` 数据编辑器和查看器页（`d224f00`）；SET-7 #3 `quick-lists` 快速列表页（`93577e4`）；SET-7 #4 `required-plugins` 必需插件页（`20b68ba`）；SET-7 #5 `trusted-locations` 受信任的位置页（`599ff5d`）；SET-7 #6 `path-variables` / #7 `presentation-assistant` / #8 `keymap`（`eede672`）；SET-7 #9–#18 十个 IDE 页 + 新页面公共框架 + #19 示范页 `editor.reader-mode`（`5f6f4d8`）；VCS 目标页与编辑器本体运行时收尾（测量表 §46–§59：查找/替换浮条、gutter 对齐、LSP 索引完成刷新）；架构解耦 Phase 0/1（`90dbc04`：Application/Project 服务容器单一真源 + 按模块 installer + 边界/覆盖测试，门禁 1256 passed / 5 ignored）；架构解耦 Phase 2（`c40a9e2`：`WorkspaceSession` → `WindowServices` 容器 + `WindowService` 自动工程切换/面板安装分发 + 覆盖清理与 guard/行为测试，门禁 1258 passed / 5 ignored）；架构解耦 Phase 3a（`7c2d6d2`：新增 `keyide_ui::api` 公开门面，产品包/语言包/插件/根包 236 个源文件统一迁移，消费方门面边界测试与反向自测，门禁 1259 passed / 5 ignored）；架构解耦 Phase 3b（`7ec1cb0`：keyide-ui 内部顶层模块与 kit 别名收为 `pub(crate)`，api 显式模块门面且不暴露 gpui_ext，公开面 guard 防回流，门禁 1260 passed / 5 ignored）；Phase 4a 面板工厂扩展点统一（`1a68d29`：`PANEL_FACTORY_EP` 投影插件/产品工厂贡献，删除组合根硬编码分支与 `ProductHooks.register_panel_factories`，门禁 1261 passed / 5 ignored）；Phase 4b-lang 语言包 UI 适配迁出（`621b6af`：新增 `keyide-language-pack-ui`，核心只依赖平台层与语法包，边界测试收紧，门禁 1262 passed / 5 ignored）；Phase 4b-settings 设置页模块契约公开（`d7730e5`：`SettingsPageModule<Host>`/`PageInitContext` 落入 `keyide_ui::api::settings::ui::page_module`，产品页宿主按 `IdeaSettingsPages` 参数化，门禁 1263 passed / 5 ignored）；Phase 4b-manager 插件管理统一目录（`e3a7705`：`ExtensionHostService::unified_catalog` 投影内置+运行时描述符，插件页/必需插件页/混合解析共用，内置插件支持持久化启用切换，门禁 1263 passed / 5 ignored）；Phase 4b-core 核心编辑区 Plugin 化（`6f1f440`：`CorePlugin` 标准 Plugin trait 贡献编辑区，bootstrap 全产品装载，移除 app.rs 手工注册，门禁 1264 passed / 5 ignored）；Phase 5a UI 模型层独立 crate（`0d3e902`：`keyide-ui-model` 承载 data/context/i18n/status_bar/welcome，仅依赖平台层；api 路径不变并新增依赖/公开面 guard，门禁 1265 passed / 5 ignored）；Phase 5b 基础契约层独立 crate（`68020cd`：`keyide-base` 承载 runtime/version/paths/disposer/services/bus/json_transport/regex_support/credentials；platform 重导出保持路径，门禁 1266 passed / 5 ignored）；Phase 5c 任务执行层独立 crate（`c91c790`：`keyide-tasks` 承载 TaskService 与取消/进度模型，只依赖 base + futures；platform 重导出保持路径，门禁 1267 passed / 5 ignored）；Phase 5d 设置核心层独立 crate（`1f1c09e`：`keyide-settings` 承载 Store/typed schema，platform 保留 settings_contribution 桥接并重导出保持路径，门禁 1268 passed / 5 ignored）；Phase 5e workspace 层级依赖门禁（`4b8ba06`：逐 crate keyide-* 依赖白名单校验单向层级，门禁 1269 passed / 5 ignored）。
- 下一入口：架构解耦 Phase 0–5 已收口。主线回到 IDE 自有设置页 `plugins` 的逐页像素对齐（功能已统一内置+运行时列表）与非设置 UI 收尾项（R3-05/R2-04/R4-01..06/R5-01）；VCS 目标页面全部完成（含 `vcs.ignored-files` 按 Registry 默认隐藏）；非 VCS 插件注入页按用户口径延后。
- 当前工作区：见 `git status`；旧计划已删除，只保留测量表证据；禁止恢复旧计划或旧 124/213 目录测试。
