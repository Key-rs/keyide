# IDEA Community 可见 UI 1:1 对齐总账（2026-12-20）

> **检查点（2026-12-20）**：`HEAD=40fddad`（代码；文档同步提交随后）｜已完成=F-8.1(`3de077d`)、F-8.2(`f254d3c`)、F-9(`4ee58a7`)、F-10.1(`a3d1f24`)、F-10.2 根包最终收口(`6f7af1e`)、阶段 B `IDEA-THM-04`(`8b2715b`)、`IDEA-SHELL-01`(`04b119a`+`28abeb3`)、`IDEA-SHELL-02`/`IDEA-SHELL-03`(`ace2cda`)、`IDEA-SHELL-04`(`bfcd4d0`)、`IDEA-SHELL-05`(`8618172`)、`IDEA-SHELL-06`/`IDEA-SHELL-07`(`40fddad`)、`IDEA-SHELL-09`(`df5c404`+`375d9e7`)、`IDEA-SHELL-10`(`99a7cc0`)｜进行中=无（下一片开工前）｜下一入口=**阶段 B `IDEA-SHELL-08` 编辑器区外框**｜未完成/阻塞=阶段 A 无剩余未完成项；阶段 B 其余条目维持基线状态。测试基线 1007 passed / 5 ignored / 0 failed（根包 329、keyide-language-pack-core 21、平台 423 + 5 ignored、进程集成 3、keyide-plugin-cmake 7、keyide-product-idea 64、keyide-product-minimal 5、keyide-ui 155）。
>
> 阶段 A 说明：F-10.2 已把根 `src/` 顶层收口为 `main.rs`/`app.rs`/`product.rs`/`plugins/` + 仅测试目录 `tests/`，产品适配迁 `keyide-product-idea`（`appearance`/`i18n`/`language`/`runtime_options`/`settings_schema`/`workspace_policy`/`local_history::open`/`tree_panel::file_color_for_path`/`theme::health_check`），通用宿主实现与启动装配迁 `keyide-ui`（`host::{ProductHooks,root}`、`runtime::workspace`、`setup`），最终白名单/禁回流/声明扫描/实现禁止边界门禁已升级。阶段 B 总账条目状态待随施工逐项更新，从第一条 P0 项（`IDEA-THM-04` → `IDEA-SHELL-01`）开始。

> 基线：IntelliJ IDEA Community 2026.3 / Islands 外观（仓库既定参考产品基线）。  
> 原则：仅做**可见外观 + 基础交互**对齐；不改编辑器文本渲染内核、补全/重命名内部、LSP/PSI/调试器/DAP/Diff 算法、VCS/Git/CMake/构建逻辑、索引/搜索后端、Extension Host/进程协议、各语言/领域运行时内部。P2 深耦合项仅做外层适配/空态/禁用态并在本账登记。  
> 参考源：`D:\Users\ASUS\ZCodeProject\_ref\intellij-community`（Apache-2.0，仅参考/登记，不复制闭源/Ultimate 资产）；`D:\Users\ASUS\ZCodeProject\gpui-kit`（Apache-2.0）。  
> 状态：`未开始` / `进行中` / `完成` / `阻塞` / `不做`。本账在阶段 A（F-6/F-7 已完成，F-8 进行中）施工期间先落盘基线；阶段 B 从第一条“未开始/进行中”的 P0 项继续，顺序执行并在每项完成后补证据、门禁、提交和本账更新。  
> 验收证据：单测/集成/几何断言/截图路径；阶段 A 已保留既有 IDEA 外观/几何/像素/交互测试（见 `docs/2026-12-20-ui-foundation-plan.md`）。截图目录约定：`.scratch/ui-parity/<ID>/`（截图仅作本机证据，不入库；几何断言/单测入库）。

## 0. 总览统计（2026-12-20 基线）

- P0 壳层/工具窗/编辑区/状态栏/弹层视觉与基础交互：全部条目 `进行中`（既有 IDEA 基线已迁入通用层但阶段 B 尚未逐项补齐截图/新状态）。
- 设置窗口：213 节点目录与 5 个已接通内置页 + 插件动态页；已接通页 `进行中`（字段/Apply/Reset/Cancel 已有测试，仍是基线表单，需按 IDEA 逐页补齐分组/控件/校验/关键词/联动/截图）；其余占位页 `未开始`（P0 要求逐页对齐形态/空态/禁用态，不重写对应领域后端）。
- P1 交互：全部 `未开始`（基线已有动作/菜单/设置/工具窗交互，待逐项按 IDEA 触发入口验收）。
- P2 深耦合：`不做`（只做外层适配/占位；任何改动需改 gpui-base/gpui-kit/平台协议/扩展宿主/语言运行时内部的项目均在总账备注）。

## 1. 外观/主题/基础状态矩阵（全局）

| ID | 区域/状态 | IDEA 依据 | 目标层级/文件 | 优先级 | 当前状态 | 验收证据 |
| --- | --- | --- | --- | --- | --- | --- |
| IDEA-THM-01 | 暗色主题 Islands Dark 全部令牌 | IDEA 2026.3 Islands Dark 主题 JSON/截图 | `keyide-product-idea/assets/themes/idea-islands-dark.json`；`keyide_ui::design` 快照 | P0 | 进行中 | 主题解析/令牌覆盖测试（基线保持）；待逐区截图 |
| IDEA-THM-02 | 亮色主题 Islands Light 全部令牌 | IDEA 2026.3 Islands Light | `idea-islands-light.json`；`keyide_ui::design` | P0 | 进行中 | 主题切换测试；待亮色逐区截图 |
| IDEA-THM-03 | 图标主题 dark/light + 产品图标覆盖 | expui SVG 资产表 | `keyide-product-idea::icons/icon_table`；`keyide_ui::design::current_icon` | P0 | 进行中 | 图标主题/切换测试（基线保持） |
| IDEA-THM-04 | 组件状态矩阵：default / hover / active / focus / disabled / selected / loading / empty / error | IDEA UI 组件状态与 Islands 配色 | `keyide_ui::components`、`design`、各面板/设置控件 | P0 | 完成 | `8b2715b`：`UiState` 九态 + `UiComponentStyle::resolve_state`/`resolve_component_state` 只用现有令牌解析背景/前景/描边/不透明度/交互/进度语义；UiButton/UiCheckBox/UiRadio/UiIconButton/UiList/UiEmptyState/UiProgress 接入 hover/active/disabled/selected/loading/empty/error。单测：`state_matrix_maps_all_nine_states_to_component_tokens`、`component_state_builders_cover_all_states_headless`；暗/亮主题断言：`component_state_matrix_tokens_change_with_dark_and_light_themes`。本机证据：`.scratch/ui-parity/IDEA-THM-04/evidence.md`（令牌/几何断言；桌面截图未采集，不虚报） |
| IDEA-THM-05 | 字体/字号/行高（UI 微软雅黑 12px、编辑器 JetBrains Mono 13px 等） | IDEA 2026.3 实机/主题 | `keyide_ui::design::UiFonts/current_ui_font/current_mono_font` | P0 | 进行中 | 既有字号/几何断言保持；待逐区截图 |

## 2. P0 主窗口可见壳层

| ID | UI 区域/状态 | IDEA 依据 | 目标层级/文件 | 优先级 | 当前状态 | 验收证据 |
| --- | --- | --- | --- | --- | --- | --- |
| IDEA-SHELL-01 | 标题栏 汉堡态：logo/☰/工程头像+名/分支/运行配置/构建/运行/调试/停止/⋮/新建会话分裂/搜索/设置/窗口三键；hover/active/禁用 | IDEA 2026.3 主窗标题栏截图 + `TitleBar`/`MainToolbar` 令牌 | `keyide_ui::chrome::title_bar` + widgets + dropdown；`keyide_ui::design::content::TitleBarContent` | P0 | 完成 | `04b119a`+`28abeb3`：真实动作接线（搜索/构建/更多）+ `TitleBarControlState` 五态令牌；新增 `TitleBarFocus`（15 控件 per-control `FocusHandle`/Tab 顺序）+ `focus_visible` 焦点环 + Enter/Space 键盘激活；`TitleBarDisabled` 真实禁用位集（RootFrameHost 无运行配置禁用运行/调试，阻断鼠标/键盘/Tab 并 `a11y_disabled`）；`TitleBarDropdown` 锚定弹层（y=42/宽 260/项高 24/`Settings` 菜单令牌、勾选/禁用占位/快捷键、Up/Down/Enter/Space/Esc、外点关闭、焦点恢复）接入 RootFrameHost 真实运行配置列表与持久化切换；测试 `title_bar_controls_are_tab_focusable_and_keyboard_activated`、`title_bar_dropdown_renders_items_keyboard_selection_and_dismiss`、`workspace_title_bar_disables_run_without_configuration_and_uses_real_run_configs` 及既有三态几何/动作/令牌测试。本机证据 `.scratch/ui-parity/IDEA-SHELL-01/evidence.md`（桌面截图未采集，不虚报） |
| IDEA-SHELL-02 | 标题栏 合并态（12 菜单标题） | 同左 `TOOLBAR_WITH_MENU` | `chrome::title_bar` + `actions::carriers::menu_bar` | P0 | 完成 | `ace2cda`：`merged_mode_renders_twelve_menu_titles_and_keeps_right_cluster_at_edge`（GlobalState 12 顶层菜单/首项文件/菜单栏高 40/菜单栏不越右簇/无汉堡与左工程控件/右簇与关闭键 47×40 贴 1384 右缘）；菜单文案与 Live/Stub 由 `actions::carrier` 既有测试守护；三态几何测试保持；本机证据 `.scratch/ui-parity/IDEA-SHELL-02/evidence.md`（几何/菜单断言，未采集桌面截图） |
| IDEA-SHELL-03 | 标题栏 Home 态（无工程：logo/☰/房子+Home 标题/搜索/设置/窗口键） | 同左 Home 截图 | `chrome::title_bar` + `ProductBrand.home_title` | P0 | 完成 | `ace2cda`：`home_mode_shows_brand_hamburger_and_only_global_controls`（Home 态 8 个可见控件、10 个工程控件隐藏、汉堡→Home→搜索→设置→窗口三键顺序、设置右缘扣 controls_gap、标题栏高 40）与既有 `home_title_and_logo_follow_the_installed_product_profile`（minimal 品牌/logo）；搜索→GotoAction、设置→入口菜单、Home 组合框→占位通知复用汉堡态接线；本机证据 `.scratch/ui-parity/IDEA-SHELL-03/evidence.md`（几何/品牌断言，未采集桌面截图） |
| IDEA-SHELL-04 | 标题栏汉堡展开菜单（☰ 点击、悬停切组、外点/Esc 关闭、右簇遮罩） | IDEA ExpandableMenu 截图 | `actions::expanded_menu::ExpandedMenu` + `ide_frame` | P0 | 完成 | 新增 `expanded_menu_overlay_geometry_and_escape_close_restores_toolbar`（遮罩 x=44/宽 1340/高 40、菜单条 x=44、右簇与窗口键遮罩下保留、Esc 收起并恢复汉堡）；既有 `clicking_the_hamburger_expands_the_menu_and_opens_file`（展开首项/悬停切组/外点关闭）保持；本机证据 `.scratch/ui-parity/IDEA-SHELL-04/evidence.md`（几何/交互断言，未采集桌面截图） |
| IDEA-SHELL-05 | 左/右/底竖条：按钮顺序、分组、分隔线、选中/聚焦/hover/禁用；更多菜单 | IDEA 2026.3 竖条实测（左 project/commit/PR | structure；底 build/terminal/problems；右 notifications/database/python/rust/targets） | `keyide_ui::chrome::rail`（`mod.rs`/`more.rs`）；`tool_windows::dock::layout_state` | P0 | 完成 | `8618172`：新增 `layout_slots` 溢出模型与 `RailMoreMenu` 锚定弹层（预留一格“更多”按钮、溢出列表勾选/禁用原因、Up/Down/Enter/Space/Esc/外点关闭、选择派发 `FocusToolWindow`）；新增 `RailAvailability` 禁用态（`Button.disabled` + 0.4 弱化 + 不注册拖拽 + `a11y_disabled`，Workspace 传入 `RailMoreMenu`）；测试 `rail_overflow_moves_tail_panels_into_more_menu_and_selection_reveals_panel`、`disabled_rail_panel_is_inert_and_exposed_as_disabled` 与既有 8 项顺序/宽度/分隔线/拖拽占位测试。本机证据 `.scratch/ui-parity/IDEA-SHELL-05/evidence.md`（桌面截图未采集，不虚报） |
| IDEA-SHELL-06 | 工具窗：Project/Structure/Commit/Pull Requests/Build/Run/Debug/Terminal/Problems/Notifications/Targets/Database/Python/Rust/Search/Welcome/Editor 内容外框 | IDEA 各工具窗截图（框架壳） | `keyide_ui::tool_windows::dock::skin`；`keyide_ui::panels::*`；插件面板（git/cmake/vcs-github） | P0 | 完成 | 皮肤 `KeyideDock` 外框（间隙 4/圆角 10/面板头 41/底部跨侧）与全部面板工厂内容外框由既有 `dock::skin::chrome::tests` 9 项 + `dock::panels`/`dock::*`/插件面板测试覆盖；`40fddad` 补面板头更多/隐藏真实动作断言。各领域内部深度耦合维持 P2（外层适配/占位）。本机证据 `.scratch/ui-parity/IDEA-SHELL-06/evidence.md`（桌面截图未采集） |
| IDEA-SHELL-07 | 工具窗标题/标签/隐藏/关闭/更多/激活非激活态 | ToolWindowHeader/IslandsTabPainter | `tool_windows::dock::skin::chrome::header` | P0 | 完成 | 既有面板头几何/底线/无下划线 chip/主题令牌测试 + `40fddad`：`tool_window_header_tabs_hide_and_more_dispatch_real_actions`（更多/隐藏 aria 标签、双标签切换激活后 `OpenToolwindowMenu(commit)`/`HideToolWindow(commit)` 真实派发）。本机证据 `.scratch/ui-parity/IDEA-SHELL-07/evidence.md`（桌面截图未采集） |
| IDEA-SHELL-08 | 编辑器区外框：标签条、激活/非激活标签、脏点、关闭/固定/预览、溢出菜单、分屏标签组、行号槽/当前行/折叠/面包屑/空态通知横幅 | IDEA 编辑器标签/外框截图；不重写文本内核 | `keyide_ui::editor::{tabs,models}`；`panels::editor` | P0 | 进行中 | `dock/editor/tests.rs`、`breakpoint_tests.rs` 标签/分屏/空态/断点 gutter；待固定/预览/溢出/面包屑/亮色 |
| IDEA-SHELL-09 | 状态栏左侧面包屑（工程 > 路径；无文件分支/回退）；右侧行:列/LF/UTF-8/缩进/构建状态/产品项/任务区/取消；hover/click | IDEA 2026.3 状态栏截图 | `keyide_ui::chrome::status_bar` + `StatusBarHost`；`EditorSession::_cursor_subscription` | P0 | 完成 | `df5c404`+本片：`editor_info`/`build_info` 真实取值与右侧顺序；`EditorTab::_cursor_subscription` 使光标移动实时刷新行:列；左面包屑/构建态/编辑器信息/产品项 hover（`settings.row_hover_bg`）与点击——面包屑→`FocusToolWindow(project)`、构建态→`FocusToolWindow(build)`、行:列/换行/编码/缩进/产品项/分支左项→占位通知；测试 `status_bar_cursor_move_refreshes_position_live`、`status_bar_items_dispatch_toolwindow_and_placeholder_actions` 及既有 5 项状态栏测试。本机证据 `.scratch/ui-parity/IDEA-SHELL-09/evidence.md`（桌面截图未采集，不虚报） |
| IDEA-SHELL-10 | 窗口控制按钮三态（−/□/×、最大化切 restore、Windows 命中） | IDEA 2026.3 窗口按钮截图 | `chrome::title_bar::widgets` | P0 | 完成 | 窗口按钮新增可访问标签（最小化/最大化/还原/关闭），最大化态切 restore 图标与“还原”标签；新增 `window_controls_expose_accessible_labels_and_restore_state`（普通/最大化标签与 47×40 几何）；既有三键 47×40 贴右缘/无间隙测试保持；本机证据 `.scratch/ui-parity/IDEA-SHELL-10/evidence.md`（未采集桌面截图） |
| IDEA-SHELL-11 | 对话框/确认框（标题、内容、危险按钮、确认/取消、Esc/外点、校验错误） | IDEA DialogWrapper | `keyide_ui::dialogs::{DialogRuntime,Messages,DialogWrapper,DialogPanel}` | P0 | 进行中 | 既有 Alert/DialogRuntime/确认关闭测试；待全量尺寸/按钮/错误态 |
| IDEA-SHELL-12 | 气泡通知/通知中心：标题/摘要/动作/关闭/分组静音/历史/空态 | IDEA Balloon/Notifications | `keyide_ui::notifications::{center,balloon,group_manager}`；`panels::notifications` | P0 | 进行中 | 通知分组/显示类型/静音/历史/动作测试（基线保持）；待逐像素截图 |
| IDEA-SHELL-13 | 右键菜单/上下文菜单（编辑器/树/工具窗标签） | IDEA 弹出菜单样式 | `keyide_ui::actions::carriers::popup`；`editor::popups`；`popups` | P0 | 进行中 | 菜单/右键/编辑器 provider 基线测试；待禁用/勾选/图标/分组截图 |
| IDEA-SHELL-14 | 命令面板 / Search Everywhere（分类、结果、高亮、空态、快捷键、动作触发） | IDEA Search Everywhere/Command Palette | `keyide_ui::actions::palette` + `search_everywhere` 宿主/贡献者 | P0 | 进行中 | 既有命令面板/Search Everywhere 测试；待截图/分类图标/空态 |
| IDEA-SHELL-15 | 设置窗口外观：模态独立窗、深色标题栏、左分类树、侧栏搜索、总览、后退/前进、pin、帮助、页脚 确定/取消/应用(A) | IDEA Settings 2026.3 截图（1040×700，min 900×700） | `keyide_ui::settings::ui`（`SettingsView` + render/sidebar/chrome/content） | P0 | 进行中 | `settings/ui/tests.rs` + 根设置集成测试；待逐像素/搜索/空态截图 |

## 3. P1 基础交互（可见控件必须真实生效或按 IDEA 禁用/空态/占位）

| ID | 交互区域 | IDEA 行为 | 目标层级/文件 | 优先级 | 当前状态 | 验收证据 |
| --- | --- | --- | --- | --- | --- | --- |
| IDEA-INT-01 | 标题栏/菜单栏动作触发 | 菜单/工具栏项调用真实动作/服务；未实现项按禁用/占位说明 | `keyide_ui::actions::kernel/carrier`；根 `RootActionHost` | P1 | 未开始 | 待逐动作表补交互测试（基线动作表测试已有） |
| IDEA-INT-02 | 竖条点击显示/隐藏/切换工具窗、拖拽换组 | 同 IDEA Stripe 交互 | `keyide_ui::chrome::rail`；`tool_windows::dock::{dnd,locator,layout}` | P1 | 进行中 | 根 workspace 拖拽/移动/聚焦/重置测试（基线保持）；待更多菜单交互 |
| IDEA-INT-03 | 编辑器标签切换/关闭/分屏/预览 | 标签点击切换、脏关闭确认、分屏拖拽 | `keyide_ui::editor::{tabs,manager}`；`panels::editor` | P1 | 进行中 | 既有标签/分屏/关闭确认测试；待预览/固定/溢出菜单交互 |
| IDEA-INT-04 | 设置窗口打开/搜索/切页/编辑/校验/Apply/Reset/Cancel/持久化 | 字段修改→脏标记→应用/重置/取消；校验错误阻止应用；作用域切换 | `keyide_ui::settings::ui` + 产品页 provider | P1 | 进行中 | 根设置页/Apply/Reset/键位/外观/语言服务器/插件测试；待逐页交互补全 |
| IDEA-INT-05 | 通知关闭/动作点击/状态栏入口点击 | 通知关闭、动作执行、状态栏项点击打开相应面板/弹层 | `keyide_ui::notifications`；`chrome::status_bar` | P1 | 未开始 | 待补状态栏项点击/通知关闭按钮测试 |
| IDEA-INT-06 | 默认布局与用户布局持久化、重启恢复 | 拖拽/开关工具窗后 500ms 落盘，重启恢复，旧版本提示 | `tool_windows::dock::persistence/layout_state`；`ide_frame` | P1 | 进行中 | 布局往返/旧版/损坏/多窗口恢复测试（基线保持）；阶段 B 验证 UI 触发落盘 |

## 4. 设置页逐页/逐项总账

> 下表包含 IDEA 目录静态节点（分类组 33、已接通页 5、占位叶页 171）以及 4 个内置入口页（`keymap`/`plugins`/`backup-sync`/`advanced-settings`）和动态 `plugin:<id>` 页；合计 213 静态节点 + 动态插件页。占位页仅做 IDEA 形态/空态/禁用态与关键词，不改领域内部；字段列为该页当前已接通字段与待对齐项。

| ID | 目录路径/页面 | 类型 | 字段/控件（逐项） | 目标层级/文件 | 优先级 | 当前状态 | 验收证据 |
| --- | --- | --- | --- | --- | --- | --- | --- |

| IDEA-SET-group.build | 构建、执行、部署 (`group.build`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-run | 运行配置 (`run`) | 已接通 | 名称（文本，必填/配置名显示）；程序（文本，可执行文件/命令）；参数（文本，空格分隔支持引号）；工作目录（文本，留空=工程根）；不存在时创建 id=run 新配置提示 | keyide-product-idea::settings_pages::forms/drafts | P0 | 进行中 | 根设置页/搜索/Apply/Reset 集成测试（基线保持）；待逐项控件状态/校验/截图 |
| IDEA-SET-debug | 调试适配器 (`debug`) | 已接通 | 命令（文本，默认调试适配器命令）；参数（文本，如 --interpreter=dap）；环境变量（文本，KEY=VALUE; 分号分隔）；DAP 会话说明；保存后重置调试会话 | keyide-product-idea::settings_pages::forms/drafts | P0 | 进行中 | 根设置页/搜索/Apply/Reset 集成测试（基线保持）；待逐项控件状态/校验/截图 |
| IDEA-SET-test | 测试命令 (`test`) | 已接通 | 名称（文本）；程序（文本）；参数（文本，空格分隔）；工作目录（文本，留空=工程根）；未配置时命令 runner 不启用提示 | keyide-product-idea::settings_pages::forms/drafts | P0 | 进行中 | 根设置页/搜索/Apply/Reset 集成测试（基线保持）；待逐项控件状态/校验/截图 |
| IDEA-SET-build.toolchains | 工具链 (`build.toolchains`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-build.custom-compiler | 自定义编译器 (`build.custom-compiler`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.cmake | CMake (`build.cmake`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-build.cmake.python | Python 集成 (`build.cmake.python`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.meson | Meson (`build.meson`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.compiledb | 编译数据库 (`build.compiledb`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.makefile | Makefile (`build.makefile`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.custom-targets | 自定义构建目标 (`build.custom-targets`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.python-interpreter | Python 解释器 (`build.python-interpreter`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.docker | Docker (`build.docker`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-build.docker.registry | Docker 注册表 (`build.docker.registry`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.docker.console | 控制台 (`build.docker.console`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.docker.compose | Docker Compose (`build.docker.compose`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.python-console | Python 控制台 (`build.python-console`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.cloud | 云 (`build.cloud`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.dynamic-analysis | 动态分析工具 (`build.dynamic-analysis`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-build.dynamic-analysis.valgrind | Valgrind (`build.dynamic-analysis.valgrind`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.dynamic-analysis.sanitizers | Sanitizers (`build.dynamic-analysis.sanitizers`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.dynamic-analysis.profiler | 分析器 (`build.dynamic-analysis.profiler`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.embedded | 嵌入式开发 (`build.embedded`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-build.embedded.rtos | RTOS 集成 (`build.embedded.rtos`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.embedded.qnx | QNX OS (`build.embedded.qnx`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.embedded.stm32 | STM32 (`build.embedded.stm32`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.embedded.west | West (`build.embedded.west`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.tools | 构建工具 (`build.tools`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-build.tools.cargo | Cargo (`build.tools.cargo`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.tools.make | Make (`build.tools.make`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.env-dashboard | 环境仪表板 (`build.env-dashboard`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.coverage | 覆盖率 (`build.coverage`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.debugger | 调试器 (`build.debugger`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-build.debugger.dap | DAP 调试器 (`build.debugger.dap`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.debugger.server | 调试服务器 (`build.debugger.server`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.debugger.profiles | 调试配置文件 (`build.debugger.profiles`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.debugger.python | Python 调试器 (`build.debugger.python`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-build.debugger.python.renderers | Python 类型呈现器 (`build.debugger.python.renderers`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.debugger.python.console | 控制台 (`build.debugger.python.console`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.run-targets | 运行目标 (`build.run-targets`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-build.deploy | 部署 (`build.deploy`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-group.appearance | 外观与行为 (`group.appearance`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-look-feel | 外观 (`look-feel`) | 已接通 | 主题（Dark/Light 列表单选，立即生效写 appearance.settings）；语法配色（跟随主题/Dark/Light 列表单选）；图标主题（跟随/主题列表单选）；界面语言（zh-CN/en-US 单选）；当前生效状态；错误/缺失应用内核提示 | keyide-product-idea::settings_pages::appearance；keyide_ui::settings::ui | P0 | 进行中 | 根设置页/搜索/Apply/Reset 集成测试（基线保持）；待逐项控件状态/校验/截图 |
| IDEA-SET-accessibility | 可访问性 (`accessibility`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-menus-toolbars | 菜单与工具栏 (`menus-toolbars`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-system-settings | 系统设置 (`system-settings`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-system-settings.updates | 更新 (`system-settings.updates`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-system-settings.privacy | 数据共享 (`system-settings.privacy`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-system-settings.date-format | 日期格式 (`system-settings.date-format`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-system-settings.language-region | 语言和区域 (`system-settings.language-region`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-system-settings.certificates | 服务器证书 (`system-settings.certificates`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-system-settings.http-proxy | HTTP 代理 (`system-settings.http-proxy`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-system-settings.passwords | 密码 (`system-settings.passwords`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-system-settings.elevation | 进程提升 (`system-settings.elevation`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-system-settings.trusted-hosts | 可信主机 (`system-settings.trusted-hosts`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-file-colors | 文件颜色 (`file-colors`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-scopes | 作用域 (`scopes`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-notifications | 通知 (`notifications`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-data-editors | 数据编辑器和查看器 (`data-editors`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-trusted-locations | 受信任的位置 (`trusted-locations`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-required-plugins | 必需插件 (`required-plugins`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-quick-lists | 快速列表 (`quick-lists`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-path-variables | 路径变量 (`path-variables`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-presentation-assistant | Presentation Assistant (`presentation-assistant`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-group.editor | 编辑器 (`group.editor`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-editor.general | 常规 (`editor.general`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-editor.general.console | 控制台 (`editor.general.console`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.general.import | 自动导入 (`editor.general.import`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.general.breadcrumbs | 路径导航 (`editor.general.breadcrumbs`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.general.sticky-lines | 粘性行 (`editor.general.sticky-lines`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.code | 代码编辑 (`editor.code`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.font | 字体 (`editor.font`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-editor.console-font | 控制台字体 (`editor.console-font`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.colors | 配色方案 (`editor.colors`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.code-style | 代码样式 (`editor.code-style`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.inspections | 检查 (`editor.inspections`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.templates | 文件和代码模板 (`editor.templates`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.encoding | 文件编码 (`editor.encoding`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.live-templates | 实时模板 (`editor.live-templates`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.file-types | 文件类型 (`editor.file-types`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.copyright | 版权 (`editor.copyright`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.inlay-hints | 嵌入提示 (`editor.inlay-hints`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-editor.inlay-hints.cpp | C/C++ (`editor.inlay-hints.cpp`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.emmet | Emmet (`editor.emmet`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.todo | TODO (`editor.todo`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.textmate | TextMate 捆绑包 (`editor.textmate`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.intentions | 意图 (`editor.intentions`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-group.editor.proofread | 自然语言 (`group.editor.proofread`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-editor.spelling | 拼写 (`editor.spelling`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.grazi | 语法和风格 (`editor.grazi`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.language-injection | 语言注入 (`editor.language-injection`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.duplicates | 重复项 (`editor.duplicates`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-editor.reader-mode | 阅读器模式 (`editor.reader-mode`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-vcs | 版本控制 (`vcs`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-vcs.commit | 提交 (`vcs.commit`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-vcs.shelf | 搁置 (`vcs.shelf`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-vcs.file-status-colors | 文件状态颜色 (`vcs.file-status-colors`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-vcs.log | 日志 (`vcs.log`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-vcs.changelist | 更改列表 (`vcs.changelist`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-vcs.mapping | 目录映射 (`vcs.mapping`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-vcs.confirmation | 确认 (`vcs.confirmation`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-vcs.issue-navigation | 问题导航 (`vcs.issue-navigation`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-vcs.git | Git (`vcs.git`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-vcs.github | GitHub (`vcs.github`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-vcs.gitlab | GitLab (`vcs.gitlab`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-vcs.perforce | Perforce (`vcs.perforce`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-group.mcp | MCP 服务器 (`group.mcp`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-ai.air | Air (`ai.air`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-ai.air.agent-ui | 智能体 UI (`ai.air.agent-ui`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.air.accounts | 帐户 (`ai.air.accounts`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.air.mcp-servers | MCP 服务器 (`ai.air.mcp-servers`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.air.sessions | 会话 (`ai.air.sessions`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.air.terminal-sessions | Terminal Sessions (`ai.air.terminal-sessions`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.air.storage | 存储 (`ai.air.storage`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.air.advanced | Advanced (`ai.air.advanced`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.air.local-apps | Local Apps (`ai.air.local-apps`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.air.worktree | 工作树 (`ai.air.worktree`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.air.commit-message | 提交消息 (`ai.air.commit-message`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.air.chat | 聊天 (`ai.air.chat`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.air.remote-control | 远程控制 (`ai.air.remote-control`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.air.hooks | 钩子 (`ai.air.hooks`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.mcp-server | MCP 服务器 (`ai.mcp-server`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-ai.mcp-server.tools | 公开的工具 (`ai.mcp-server.tools`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-ai.skills | 技能 (`ai.skills`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-group.language | 语言和框架 (`group.language`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-language.servers | 语言服务器 (`language.servers`) | 已接通 | 配置层级（应用级/工程级切换）；每服务器：启用（布尔开关）、命令（文本）、参数（文本）、环境变量（文本）；健康状态（状态/命令/失败/重试）、最近日志、重启入口 | keyide-product-idea::settings_pages::language_servers | P0 | 进行中 | 根设置页/搜索/Apply/Reset 集成测试（基线保持）；待逐项控件状态/校验/截图 |
| IDEA-SET-language.cpp | C/C++ (`language.cpp`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-language.cpp.clangd | Clangd (`language.cpp.clangd`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.cpp.clang-tidy | Clang-Tidy (`language.cpp.clang-tidy`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.cpp.general | 常规 (`language.cpp.general`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.cpp.codegen | 代码生成 (`language.cpp.codegen`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.cpp.includes | #include 的顺序 (`language.cpp.includes`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.cpp.internal | 内部 (`language.cpp.internal`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.qml | QML (`language.qml`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.rust | Rust (`language.rust`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-language.rust.linter | 外部 Linter (`language.rust.linter`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.rust.rustfmt | Rustfmt (`language.rust.rustfmt`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.rust.cargo | Cargo (`language.rust.cargo`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.devicetree | Devicetree (`language.devicetree`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.javascript | JavaScript (`language.javascript`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-language.javascript.libs | 库 (`language.javascript.libs`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.javascript.linters | 代码质量工具 (`language.javascript.linters`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-language.javascript.eslint | ESLint (`language.javascript.eslint`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.javascript.jshint | JSHint (`language.javascript.jshint`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.javascript.templates | 模板 (`language.javascript.templates`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.javascript.storybook | Storybook (`language.javascript.storybook`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.javascript.prettier | Prettier (`language.javascript.prettier`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.javascript.styled-components | 样式化组件 (`language.javascript.styled-components`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.javascript.vite | Vite (`language.javascript.vite`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.javascript.webpack | Webpack (`language.javascript.webpack`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.js-runtime | JavaScript 运行时 (`language.js-runtime`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.markdown | Markdown (`language.markdown`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.mermaid | Mermaid (`language.mermaid`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.nodejs | Node.js (`language.nodejs`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.platformio | PlatformIO (`language.platformio`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.sql-dialects | SQL 方言 (`language.sql-dialects`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.sql-scopes | SQL 解析作用域 (`language.sql-scopes`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.typescript | TypeScript (`language.typescript`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-language.typescript.angular | Angular (`language.typescript.angular`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.typescript.tslint | TSLint (`language.typescript.tslint`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.typescript.vue | Vue (`language.typescript.vue`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.xslt | XSLT (`language.xslt`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.xslt-assoc | XSLT 文件关联 (`language.xslt-assoc`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.external-resources | 架构和 DTD (`language.external-resources`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-language.json-schema | JSON 架构映射 (`language.json-schema`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.json-schema.remote | 远程 JSON 架构 (`language.json-schema.remote`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.stylesheets | 样式表 (`language.stylesheets`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-language.stylesheets.dialects | 方言 (`language.stylesheets.dialects`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.stylesheets.stylelint | Stylelint (`language.stylesheets.stylelint`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.stylesheets.tailwind | Tailwind CSS (`language.stylesheets.tailwind`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-group.language.python | Python (`group.language.python`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-language.python.type-engine | 类型引擎 (`language.python.type-engine`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.python.docs | 外部文档 (`language.python.docs`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.python.repositories | 软件包仓库 (`language.python.repositories`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-group.language.python.tools | 工具 (`group.language.python.tools`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-language.python.tools.integrated | 集成工具 (`language.python.tools.integrated`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.python.tools.external | 外部工具 (`language.python.tools.external`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-language.python.tools.managers | 软件包管理器 (`language.python.tools.managers`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-group.tools | 工具 (`group.tools`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-tools.trusted-domains | 受信任的域 (`tools.trusted-domains`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.screen-forwarding | 屏幕转发 (`tools.screen-forwarding`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.ssh-agent-forwarding | SSH 代理转发 (`tools.ssh-agent-forwarding`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.ai-assistant | AI Assistant (`tools.ai-assistant`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.csv-formats | CSV 格式 (`tools.csv-formats`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.features-trainer | Features Trainer (`tools.features-trainer`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.http-client | HTTP 客户端 (`tools.http-client`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.rsync | Rsync (`tools.rsync`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.ssh-console | SSH 终端 (`tools.ssh-console`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.ssh-config | SSH 配置 (`tools.ssh-config`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.web-browsers | Web 浏览器和预览 (`tools.web-browsers`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.xpath | XPath 查看器 (`tools.xpath`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.actions-on-save | 保存时的操作 (`tools.actions-on-save`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.feature-suggester | 功能建议程序 (`tools.feature-suggester`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.startup-tasks | 启动任务 (`tools.startup-tasks`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.diagrams | 图表 (`tools.diagrams`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.external-tools | 外部工具 (`tools.external-tools`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.diff-merge | 差异与合并 (`tools.diff-merge`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.terminal | 终端 (`tools.terminal`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-tools.remote-external-tools | 远程 SSH 外部工具 (`tools.remote-external-tools`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-group.tools.database | 数据库 (`group.tools.database`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-database.query-execution | 查询执行 (`database.query-execution`) | 分组节点 | 分组标题/折叠展开/父组挂靠/关键词 | keyide-product-idea::settings_catalog；keyide_ui::settings::ui::tree | P0 | 进行中 | 目录节点计数/树结构/搜索基线测试 |
| IDEA-SET-database.query-execution.results | 输出和结果 (`database.query-execution.results`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-database.query-execution.params | 用户形参 (`database.query-execution.params`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-database.explorer | 数据库资源管理器 (`database.explorer`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-database.data-views | 数据编辑器和查看器 (`database.data-views`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-database.ai-tools | AI 工具 (`database.ai-tools`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-database.query-files | 查询文件和控制台 (`database.query-files`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-database.other | 其他 (`database.other`) | 占位叶页 | 无字段：按 IDEA 页面框架展示分类标题/空态/禁用控件；不实现领域内部（P2） | keyide-product-idea::settings_catalog；keyide_ui::settings::ui 占位页 | P0（外层）/P2（内部） | 未开始 | 待补页面标题/空态/禁用态几何断言与截图 |
| IDEA-SET-keymap | 按键映射 (`keymap`) | 已接通 | 方案选择器（继承/内置/用户覆盖）；搜索框（按动作/快捷键过滤）；动作列表（动作 id/名称/分组/当前快捷键）；快捷键单元格内联编辑；冲突三选一（替换/保留/取消）；移除/重置；即时持久化 keymap.settings | keyide-product-idea::settings_pages::keymap；keyide_ui::settings::ui | P0 | 进行中 | 根设置集成测试（基线保持）；待逐项状态/截图 |
| IDEA-SET-plugins | 插件 (`plugins`) | 已接通 | 宿主汇总（运行/未激活/失败/禁用计数）；插件卡（名称/状态/激活方式/静态贡献/权限/最近错误）；启用/禁用切换；重启/停止按钮；清单更新行（installed/available/降级）；最近错误列表；动态插件设置页入口 | keyide-product-idea::settings_pages::plugins_page/plugin_page | P0 | 进行中 | 根设置集成测试（基线保持）；待逐项状态/截图 |
| IDEA-SET-backup-sync | Backup and Sync (`backup-sync`) | 占位页 | 无字段（IDEA 备份与同步占位，禁用态/说明） | keyide_ui::settings::ui 占位内容 | P0 | 进行中 | 根设置集成测试（基线保持）；待逐项状态/截图 |
| IDEA-SET-advanced-settings | 高级设置 (`advanced-settings`) | 已接通 | 凭据后端（选择/说明/真实加密读写状态）；遥测开关（布尔+统计）；更新频道（稳定/预览等）、静默更新开关、检查更新按钮；崩溃保留摘要；远程开发边界摘要 | keyide-product-idea::settings_pages::operations_page | P0 | 进行中 | 根设置集成测试（基线保持）；待逐项状态/截图 |
| IDEA-SET-plugin-schema | 运行时有插件设置页 (`plugin:<id>`) | 动态 schema 页 | 字段（按 manifest `settings` schema：string/integer/boolean/enum/settings key；`label/description/placeholder/default/min/max/scope`）；校验错误、禁用态、占位页；修改→应用/重置/取消→写回 SettingsService | keyide_ui::settings::ui + 插件 Extension Host 贡献；keyide-product-idea::settings_pages::plugin_page | P0（外层）/P2（领域内部） | 进行中 | 插件 schema 页/Apply/校验/持久化/运行时宿主状态集成测试（基线保持）；待动态表单全部控件状态 |

### 4.1 设置项通用行为清单（每页逐项检查）

| ID | 行为/状态 | 目标 | 优先级 | 当前状态 | 验收证据 |
| --- | --- | --- | --- | --- | --- |
| IDEA-SET-BHV-01 | 页面加载/空态/加载失败错误页/重试 | `settings::ui` | P0 | 进行中 | provider 缺失/错误页基线测试 |
| IDEA-SET-BHV-02 | 搜索关键词（页名/描述/字段/插件关键词）与无结果空态 | `settings::ui::tree` + provider | P0 | 进行中 | 搜索/分类测试；待每页关键词补齐 |
| IDEA-SET-BHV-03 | 脏标记/修改集合/应用按钮启用禁用 | `settings::ui::actions` | P0 | 进行中 | Apply/Reset/Cancel 基线测试 |
| IDEA-SET-BHV-04 | 字段校验错误内联显示并阻止 Apply，Reset 恢复原值 | `settings::ui::forms` + provider `validate` | P0 | 未开始 | 待逐页错误文案/禁用态测试 |
| IDEA-SET-BHV-05 | 应用级/工程级作用域覆盖与继承显示 | `SettingsPagesProvider` + `SettingsService::get_in` | P0 | 进行中 | 语言服务器作用域测试；待其余带作用域页 |
| IDEA-SET-BHV-06 | 离开未保存页的确认/取消/放弃切换 | `settings::ui::actions` | P1 | 未开始 | 待补交互测试 |
| IDEA-SET-BHV-07 | 取消关闭窗口不落盘；确定=应用后关闭；Esc/窗口关闭等价取消 | `SettingsView` | P1 | 进行中 | 关闭/Apply 基线测试；待全部页面覆盖 |
| IDEA-SET-BHV-08 | 搜索跳转到页并高亮分类；总览页链接可点 | `settings::ui` | P0 | 进行中 | 导航/总览基线测试；待逐链接截图 |
| IDEA-SET-BHV-09 | 亮/暗主题下所有设置控件与错误态一致 | `design` + `settings::ui` | P0 | 未开始 | 待截图/几何对比 |

## 5. P2 不做/深耦合（只做外层适配，写入缺口总账）

| ID | 范围 | 为什么不做/边界 | 处理 | 优先级 | 当前状态 |
| --- | --- | --- | --- | --- | --- |
| IDEA-P2-01 | 编辑器文本渲染内核/补全/重构 UI 内部/LSP 协议/PSI/语法高亮解析内部 | 需改 gpui-kit 文本引擎/平台语言运行时；阶段 B 只对齐外框/状态/弹层位置 | 外层适配；保留现有 provider/弹层 | P2 | 不做 |
| IDEA-P2-02 | 调试器/DAP 栈帧/变量求值/断点协议内部 | 需改平台调试运行时 | 只对齐 Debug 面板外框与空态/禁用态 | P2 | 不做 |
| IDEA-P2-03 | Diff 算法/内部渲染细节 | 需改平台 diff 算法/gpui-kit 文本；已具备 Ide Diff 面板外框/行色 | 外层适配 | P2 | 不做 |
| IDEA-P2-04 | VCS/Git 逻辑、CMake/构建同步、索引/搜索后端 | 领域运行时内部不改 | 只对齐 Commit/Targets/Problems 外壳 | P2 | 不做 |
| IDEA-P2-05 | Extension Host 进程/协议/Wasm/权限裁决内部 | 需改平台协议 | 只消费插件贡献 DTO/设置页/状态 | P2 | 不做 |
| IDEA-P2-06 | Database/Python/Rust 等产品专属窗口内部功能 | 领域后端未实现/依赖闭源；只做 IDEA 风格占位/禁用态/说明 | 产品包占位 provider | P2 | 不做 |
| IDEA-P2-07 | 任何需要改 gpui-base/gpui-kit、平台协议、扩展宿主/进程通信才能做的视觉细节 | 上游/协议约束 | 记录缺口；若必须改先评审登记 | P2 | 不做 |

## 6. 阶段 B 执行顺序与续做入口

1. 先做 P0 全局状态矩阵 + 主窗口壳层逐区截图/几何补齐（IDEA-THM-04、IDEA-SHELL-01..15）。
2. 设置窗口：先逐页补齐已接通 5 页字段/校验/状态，再处理 171 占位叶页统一外壳/空态/禁用态/关键词，再补 `backup-sync`/`keymap`/`plugins`/`advanced-settings`/动态插件页。
3. P1 交互：动作触发、竖条、编辑器标签、设置、通知/状态栏、布局持久化。
4. 每完成一项：实现 → 单测/集成/几何或截图 → 全量门禁 → 更新本账与相关文档 → 代码/文档分开提交。

**下一片唯一入口**：`IDEA-THM-04`（全局组件状态矩阵）→ `IDEA-SHELL-01`（标题栏汉堡态）。阶段 A 侧：F-8 继续迁移剩余领域运行时（见 `docs/2026-12-20-ui-foundation-plan.md` §8）。

