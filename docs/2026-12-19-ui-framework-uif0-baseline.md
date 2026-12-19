# keyide UI 框架 UIF-0 基线记录

日期：2026-12-19
基线提交：`0e9faf6`（`main`，UIF-0 文档/边界测试在脏工作区上新增）
计划：`docs/2026-12-19-ui-framework-intellij-plan.md`
Parity checklist：`docs/2026-12-19-ui-framework-parity-checklist.md`
工具链：Rust + gpui-kit（本机 path 依赖 `../../gpui-kit/crates/kit`；不直接依赖 `gpui`）

本文件记录 UIF-0「基线与照搬清单」的现状快照：测试计数、边界门禁、CLion/minimal 视觉与几何基线锚点、命名/API/impl 规则落点、目标模块骨架。后续切片以本文件为「不回退」对照。

## 1. 测试基线（开工前/边界测试加入后）

命令：`cargo test --workspace`（工作区根目录）

| 目标 | 结果 |
| --- | --- |
| 根包 `keyide`（bin 单测） | **436 passed**；0 failed；0 ignored |
| `keyide-platform`（lib 单测） | **385 passed**；0 failed；**5 ignored** |
| `keyide-platform` 进程集成（`tests/extension_host_process.rs`） | **3 passed**；0 failed |
| `keyide-ui`（lib 单测，含新增 6 项边界测试） | **6 passed**；0 failed |
| doc-tests | 0 passed |
| **合计** | **830 passed，5 ignored，0 failed** |

补充：
- `cargo test -p keyide-ui`：6 passed（`boundary_tests::*`）。
- `keyide-platform` 的 5 个 ignored 为既有性能/规模基准（`#[ignore]`），非 UIF-0 新增。
- UIF-0 只新增测试与文档/模块骨架，未改任何产品行为、主题、资产、布局或现有测试。

## 2. 边界门禁

### 2.1 既有平台边界（`crates/keyide-platform/src/boundary_tests.rs`）

- 平台生产源码/公共 API 不含 gpui/gpui-kit 类型与产品/生态硬编码；
- 模块单向依赖、Cargo 依赖方向（平台正式依赖无 gpui/gpui-kit）；
- 产品静态插件边界与产品核心/UI 边界（PLG-3）；
- 注入违规自测。

### 2.2 新增 `keyide-ui` 边界（`crates/keyide-ui/src/boundary_tests.rs`）

`cargo test -p keyide-ui` 执行 6 项：

1. `ui_production_source_has_no_product_or_ecosystem_hardcoding`：生产源码不出现产品/生态词（CLion/JetBrains/IntelliJ/CMake/GDB/Git/Rust/Cargo/C++/Java/Kotlin/Python/clangd/rust-analyzer/Xcode/Eclipse/VSCode 等）、根包/产品 crate 引用；
2. `ui_production_source_uses_gpui_kit_not_direct_gpui`：默认只用 `gpui_kit`；直接 `gpui` 仅允许计划 §10.2 已登记且列入 `REGISTERED_GPUI_EXT_FILES` 的 `gpui_ext/` 文件（当前为空，未登记即红）；
3. `ui_production_source_has_no_asset_includes_or_fs`：生产源码不得 `include_bytes!`/`include_str!`/`std::fs`/`std::process`；
4. `ui_crate_dependencies_stay_platform_and_gpui_kit_only`：`keyide-ui` 正式依赖只允许 `keyide-platform` + `gpui-kit`；`keyide-platform` 正式依赖无 `gpui`/`gpui-kit`；根包不直接依赖 `gpui` 且通过 `gpui-kit` 启动；
5. `ui_boundary_scanner_catches_injected_violations`：合成违规源串证明扫描器有效（含未登记 `gpui_ext/` 报红、`gpui_kit` 不误报）；
6. `root_crate_production_source_uses_gpui_kit_not_direct_gpui`：根包 `src/` 生产源码不直接使用 `gpui`。

## 3. 视觉 / 几何基线（CLion 默认 + minimal）

UIF-0 不改外观；以下为现有测试/截图锚点，后续每片必须保持不回退。截图位于本地未跟踪的 `.scratch/`（不作为仓库提交资产），用于人工比对；自动化门禁以无头几何/令牌/行为测试为准。

### 3.1 测试锚点

| 区域 | 代表测试 | 文件 |
| --- | --- | --- |
| 主窗口尺寸/客户区 | `the_default_window_size_is_the_measured_clion_client_area`、`the_default_window_size_clears_the_minimum` | `src/app/tests.rs` |
| 标题栏 | `all_modes_fit_the_window_width_and_keep_the_window_buttons_at_the_edge` | `src/chrome/title_bar.rs` |
| 左侧竖条 | `the_rail_box_is_exactly_the_stripe_width`、`the_panel_slots_keep_the_registry_order`、`a_stripe_without_a_split_cell_draws_no_separator`、`a_plugin_contribution_takes_a_rail_slot_without_touching_the_core` | `src/chrome/rail/tests.rs` |
| 底部竖条分区 | `bottom_primary_and_split_buttons_go_to_opposite_stripes` | `src/chrome/rail/tests.rs` |
| 停靠布局/尺寸 | `side_docks_take_a_fraction_of_the_matching_window_axis`、`side_docks_have_a_usable_width`、`every_default_open_panel_lands_in_exactly_one_region`、`every_panel_maps_back_to_the_region_it_sits_in` | `src/dock/layout.rs` |
| 面板头/皮肤 | `src/dock/skin/chrome/tests.rs` 全量（Islands 圆角/缝隙/头部 chip） | `src/dock/skin/chrome/tests.rs` |
| 编辑器面板/空态 | `the_editor_panel_takes_the_token_strip_band`、`the_empty_editor_shows_the_six_centered_shortcut_hints` | `src/dock/editor.rs` |
| 状态栏 | `the_status_bar_fills_both_slots_at_the_measured_height` | `src/chrome/status_bar.rs` |
| 设置窗 | `settings_window_opens_from_gear_with_clion_tree_overview_navigation_and_sidebar`、`settings_search_filters_tree_and_shows_empty_state` | `src/settings/tests.rs` |
| 设置 Apply/校验 | `src/settings/tests_apply.rs` 全量 | `src/settings/tests_apply.rs` |
| 设置入口菜单 | `src/settings_entry_menu/tests.rs` 全量 | `src/settings_entry_menu/tests.rs` |
| 主题令牌守卫 | `src/theme/` 单测（令牌 KEYS 守卫、CLion Islands 主题落地、拖拽预览令牌等） | `src/theme/` |
| 工具窗布局/拖拽/持久化 | `src/dock/tool_windows.rs`、`src/dock/dnd.rs`、`src/dock/dnd/tests.rs`、`src/dock/persistence.rs`、`src/workspace/tool_window_tests.rs`、`src/workspace/tests.rs` | 对应文件 |
| 多窗口/会话恢复 | `window_session_restores_project_geometry_and_layout_after_restart`、`two_project_windows_keep_isolated_runtimes_documents_trees_and_switch_only_own_project`、`windows_on_same_project_share_documents_but_isolate_editors_tabs_and_tool_window_layouts`、`restart_restores_multiple_project_windows_with_geometry_tabs_and_layouts` | `src/p2_1_tests.rs`、`src/p2_1b_tests.rs` |
| 对话框/通知/插件 UI 流 | `plugin_dialog_status_notification_and_toolwindow_extensions_flow_through_product` | `src/p1_5c_tests.rs` |
| 通用确认对话框 | 既有 `DialogRuntime`/`DialogService` 产品集成测试 | `src/` 现有测试 |
| minimal 第二产品 | `minimal_product_has_its_own_inline_logo_and_independent_plugin_table`、`minimal_product_assembles_only_minimal_panels_and_keeps_the_default_registry` | `src/product.rs` |
| CLion/minimal 静态插件边界 | `boundary_tests` 产品静态插件/核心 UI 边界 + minimal 组合断言 | `crates/keyide-platform/src/boundary_tests.rs`、`src/product.rs` |

### 3.2 本地截图证据（`.scratch/`，未跟踪）

- CLion 主窗/壳层：`p81c-main.png`、`p82-main.png`、`p83-main.png`、`p84a-main.png`、`p84b-drag.png`、`p84c-main.png`、`empty-hint-live.png`、`verify-final-drag.png`；
- 竖条/拖拽预览：`verify-rail-right-top.png`、`verify-pane-right-bottom.png`、`verify-left-primary.png`、`verify-left-split.png`、`verify-bottom-left.png`、`verify-header-drag.png`、`bottom-stripe-fixed.png`；
- 设置窗：`p6-settings-final.png`、`p7-settings-window.png`、`p7-settings-full.png`、`p7-settings-search.png`、`p7-settings-vcs-full.png`；
- 编辑器/终端：`p81d-terminal.png`、`editor-8c-clean-official.png`、`p6-terminal-panel-crop.png`；
- minimal：`p5-minimal-start4.png`、`p5-minimal-edit2.png`、`p5-minimal-notifications.png`。

### 3.3 冻结规则

- CLion 默认主题/图标/资产/布局/几何/文案不得回退；每片先搬后改，跑通现有几何/令牌/无头测试；外观相关改动需重新截图与 `.scratch` 基线对照；
- `minimal` 产品外观与行为不回退，且不得加载 CLion/生态专属贡献；
- 主题 key/令牌、动作 id、设置 key、持久化 schema 迁移保持兼容。

## 4. 模块骨架与规则落点

- 命名/API/impl 规则：`docs/2026-12-19-ui-framework-parity-checklist.md` §1；
- UI 现状→目标归属表：同文件 §2；
- 照搬 parity checklist：同文件 §3（UIF-0 全部行已登记，状态初始化）；
- 平台 UI 公共 API 骨架：`crates/keyide-platform/src/ui/mod.rs`（仅文档，已由 `crates/keyide-platform/src/lib.rs` 导出 `pub mod ui;`，无 gpui-kit/gpui 类型）；
- keyide-ui 模块骨架文档：`crates/keyide-ui/src/lib.rs` 模块文档（`data`/`actions`/`workbench`/`tool_windows`/`editor`/`settings`/`dialogs`/`popups`/`notifications`/`status_bar`/`welcome`/`design`/`components`/`context`/`gpui_ext`）；
- gpui 隔离层骨架：`crates/keyide-ui/src/gpui_ext/mod.rs`（仅文档，当前无例外；每个例外须登记计划 §10.2 + 边界测试白名单）。

## 5. 已知说明与下一步

- 根包现有 UI 代码（`workspace.rs`、`dock/`、`chrome/`、`action/`、`settings/`、`theme/`、`editor_session.rs` 等）在 UIF-0 原样保留，是后续切片的迁移来源与外观基线；
- `keyide-platform/src/ui/` 当前只有 `mod.rs` 文档骨架，未声明未实现的空子模块，避免死代码；
- 下一步 **UIF-1**：先落 `keyide-platform::ui::{data,action}` 与 `keyide-ui::{data,actions}`，从 DataContext/Action/Presentation/更新会话/多载体开始，并接真实消费者（CLion 菜单/工具栏/右键/命令面板/工具窗菜单）。
