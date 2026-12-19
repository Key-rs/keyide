# keyide UI 框架地基审计（F-0，2026-12-20）

> 审计对象：根包 `src/` 当前生产源码（排除 `tests/`、`*_tests.rs`、`tests.rs` 与 `#[cfg(test)]` 内联测试）。  
> 目的：为 `docs/2026-12-20-ui-foundation-plan.md` 的 F-1..F-10 提供可追踪的耦合清单、边界清单与迁移验收基线。  
> 本审计不改变生产行为。

---

## 1. 根包模块现状与目标归属

### 1.1 已迁移/薄出口（无需再迁移实现）

| 根包入口 | 当前内容 | 目标归属 |
| --- | --- | --- |
| `src/dock/{build,commit,diff,debug,notifications,problems,run,structure,targets,terminal,tree}.rs` | 薄 re-export + 集成测试 | 实现已在 `keyide-ui::panels::*` 或插件 crate |
| `src/terminal_runtime/mod.rs` | 薄 re-export | `keyide-ui::terminal` |
| `src/vcs.rs`、`src/vcs_actions.rs` | 薄 re-export + 测试 | `keyide-plugin-git` / `keyide-ui::actions` |
| `src/theme/{mod,icons,gradient}.rs` | 薄 re-export + 适配测试 | `keyide-product-idea`（F-3 起渐变经 `keyide_ui::design::TitleBarGradientProvider` 消费） |
| `src/settings_schema.rs` | 薄适配 + 测试 | `keyide-ui::settings::schema` |
| `src/settings/{tree,catalog}.rs` | 薄 re-export | 通用模型待迁 `keyide-ui::settings`，数据已在 `keyide-product-idea::settings_catalog` |
| `src/settings_entry_menu/mod.rs` | 产品菜单数据 + 组件注入 | 组件在 `keyide-ui::settings::entry_menu`；数据后续可迁产品包 |
| `src/appearance.rs` | 产品提供者注入薄适配 + 测试 | 实现在 `keyide-ui::design::appearance` |
| `src/action/state.rs` | 薄 re-export + 测试 | `keyide-ui::actions::state` |
| `src/local_history.rs` | `open` 组合根适配 + 测试 | 实现在 `keyide-product-idea::local_history` |
| `src/product_conventions.rs` | 薄 re-export | `keyide-product-idea::product_conventions` |
| `src/action/{mod,carrier,keymap,palette,tree,views,search,rules,expanded_menu,state}.rs` | 薄 re-export + 集成测试（F-4 起纳入薄出口门禁） | 实现在 `keyide-ui::actions::*` |
| `src/action/catalog.rs` | 薄 re-export + 集成测试 | 数据在 `keyide-product-idea::action_catalog`；minimal 独立最小目录 |
| `src/*_actions.rs` | 薄 re-export（F-4） | `keyide-ui::actions::builtin` |
| `src/workspace_action_handlers.rs` | `Workspace` 方法适配器（过渡） | F-6 随 Workspace 迁入 `keyide_ui::workbench`；`ActionHost::invoke_handler` 钩子已预留 |
| `src/plugin/mod.rs` | 薄 re-export（F-2，纳入薄出口门禁） | 实现在 `keyide-ui::tool_windows::registry` |
| `src/dock/panels.rs` | 组合根薄适配：仅编辑区过渡工厂（F-7 迁出）+ gpui-kit 面板注册桥接（F-6 迁出）；其余工厂由通用默认表/插件工厂提供 | `keyide-ui::panels::factories` + 插件 crate + `keyide-ui::chrome` |

### 1.2 仍需迁移的根包模块（按目标归属）

| 根包模块 | 当前职责 | 主要阻塞 | 目标归属 | 计划切片 |
| --- | --- | --- | --- | --- |
| `src/action/{mod,carrier,keymap,palette,tree,views,search,rules,expanded_menu}.rs` | 动作内核/载体/键位/命令面板/菜单树 | `kernel`/`workspace_runtime`/`workspace_session`/`plugin::Registry`/`theme`/`settings` | `keyide-ui::actions` | F-4 |
| `src/action/catalog.rs` | IDEA 菜单/组/占位动作目录数据 | 产品数据 + 引用根 `*_actions` 类型 | `keyide-product-idea::action_catalog` | F-4 |
| `src/*_actions.rs`（workspace/run/debug/editor/test/build/settings） | 动作结构体 | 依赖 gpui-kit `Action` derive | `keyide-ui::actions::builtin` | F-4 |
| `src/settings/{mod,actions,appearance,chrome,content,drafts,forms,icons,keymap,language_servers,operations_page,plugin_page,plugins_page,render,sidebar}.rs` | 设置窗口/目录树/搜索/专属页/草稿 | 绑定根运行时；产品文案含生态词；`theme`/`kernel`/`workspace_*` | 通用壳/容器 `keyide-ui::settings::ui`；产品页/数据 `keyide-product-idea::settings_pages` | F-5 |
| `src/dock/{layout,tool_windows,dnd,persistence,locator,panels,skin}` | 停靠区/工具窗布局/拖拽/持久化/皮肤 | `workspace_runtime`（`WorkspaceHandle.tool_layout`）、`plugin::Registry`、`theme` | `keyide-ui::tool_windows::dock` / `chrome` | F-6 |
| `src/chrome/{title_bar,rail,status_bar}.rs`、`title_bar/widgets.rs` | 标题栏/竖条/状态栏 | `product`/`theme`/`action::carrier`/`workspace_runtime`/`plugin::Registry`；产品图标/文案 | 通用 `keyide-ui::chrome` + 产品 provider | F-3/F-6 |
| `src/workspace.rs`、`workspace_action_handlers.rs`、`workspace_actions.rs` | 主窗视图/动作处理器/窗口会话 | `dock`/`chrome`/`action`/`workspace_runtime`/`product`/`theme` | `keyide-ui::workbench::ide_frame` + 产品 handler 注册 | F-6 |
| `src/dock/{editor,editor_popups}.rs`、`src/editor_session.rs` | 编辑区面板/编辑器会话 | `language`/`vcs`/`file_tree`/`notifications`/`action::carrier` | `keyide-ui::editor` / `panels::editor` | F-7 |
| `src/language/{runtime,router,providers,highlighter,mod}.rs` | 语言运行时/路由/诊断/高亮 | `kernel`/`workspace_runtime`/`workspace_session`/`settings` | 通用部分 `keyide-ui`/`keyide-platform`；语言包 provider 另定 | F-9 |
| `src/language/{psi,markdown_psi,syntax/tree_sitter}.rs` | Rust/C/C++/Markdown PSI/Tree-sitter 语法实现 | 含生态标识、`include_str!` 查询资产、tree-sitter 依赖；不能进 keyide-ui/platform | 独立语言包核心 crate（推荐）或产品核心模块 | F-9 |
| `src/{kernel,workspace_runtime,workspace_session,window_sessions}.rs` | GPUI 内核/每窗口运行时/会话/窗口绑定 | 被上述所有根 UI 直接引用 | `keyide-ui::host`/`runtime`（或先经 Host trait 隔离） | F-1/F-6/F-8 |
| `src/{run,debug/*,test_runtime/*,build_runtime,project_import,file_tree,index_runtime,task_status,notifications,operations,extension_host_runtime,search_everywhere,diff,debug_log,dialogs}.rs` | 领域运行时/服务 | 根 `kernel`/`settings_schema`/`theme`/`product` 引用；部分产品数据 | 通用运行时 `keyide-ui::host`/`platform`；产品数据/插件逻辑外置 | F-8 |
| `src/product.rs`、`src/app.rs`、`src/main.rs`、`src/plugins/*` | 产品选择/组合根/启动/插件清单 | 组合根本身 | 保留根包（薄化） | F-10 |
| `src/settings_entry_menu/mod.rs`、`src/theme/*`、`src/i18n.rs`、`src/language_pack.rs`、`src/appearance.rs` | 产品数据/适配入口 | 产品数据应归产品包 | 根包只留薄入口或删除 | F-3/F-5/F-10 |

---

## 2. 根包耦合矩阵（生产源码引用计数审计）

> 统计符号：`kernel::`、`workspace_runtime::`、`workspace_session::`、`theme::`、`product::`、`plugin::Registry`、`action::`、`settings::`。  
> 仅列出有直接引用的模块；数字为文本出现次数（含 use/调用），用于排序优先级，不作为代码行数。

| 模块 | 直接耦合（审计实测） |
| --- | --- |
| `action/mod.rs` | `kernel` 10、`workspace_session` 3、`workspace_runtime` 2、`plugin::Registry` 1、`action` 5 |
| `action/carrier.rs` | `action` 28、`kernel` 1、`theme` 1、`workspace_session` 1 |
| `action/keymap.rs` | `action` 6、`kernel` 2 |
| `action/palette.rs` | `action` 3、`kernel` 4、`workspace_runtime` 6、`workspace_session` 2、`settings` 1 |
| `action/expanded_menu.rs` | `theme` 5、`action` 1 |
| `action/catalog.rs` | `action` 13、`plugin::Registry` 2 |
| `action/search.rs` | `action` 2、`plugin::Registry` 1 |
| `action/views.rs` | `action` 3 |
| `action/tree.rs` / `rules.rs` | 仅 action 类型（相对易迁） |
| `chrome/title_bar.rs` | `action` 4、`product` 2、`theme` 5 |
| `chrome/title_bar/widgets.rs` | `theme` 17 |
| `chrome/rail.rs` | `workspace_runtime` 6、`theme` 5、`plugin::Registry` 1 |
| `chrome/status_bar.rs` | `theme` 10、`workspace_runtime` 2、`workspace_session` 1、`action` 1、`kernel` 1、`product` 1 |
| `dock/layout.rs` | `workspace_runtime` 2、`plugin::Registry` 1 |
| `dock/locator.rs` | `workspace_runtime` 3、`plugin::Registry` 1 |
| `dock/tool_windows.rs` | `workspace_runtime` 2 |
| `dock/dnd.rs` | `workspace_runtime` 3、`theme` 2、`action` 1 |
| `dock/dnd/preview.rs` | `theme` 5 |
| `dock/skin/chrome.rs` | `theme` 2、`workspace_runtime` 1 |
| `dock/skin/chrome/header.rs` | `theme` 6 |
| `dock/editor.rs` | `workspace_session` 21、`theme` 12、`kernel` 9、`action` 2 |
| `dock/editor_popups.rs` | `theme` 3 |
| `dock/panels.rs` | `plugin::Registry` 1、`workspace_runtime` 1、`workspace_session` 1 |
| `settings/mod.rs` | `settings` 7、`workspace_runtime` 4、`theme` 2、`kernel` 2、`workspace_session` 1 |
| `settings/actions.rs` | `settings` 8、`workspace_session` 4、`kernel` 1、`workspace_runtime` 1 |
| `settings/keymap.rs` | `action` 5、`kernel` 2、`theme` 1 |
| `settings/appearance.rs` | `theme` 6、`kernel` 2 |
| `settings/forms.rs` | `theme` 2、`settings` 1 |
| `settings/icons.rs` | `theme` 9 |
| `settings/language_servers.rs` | `kernel` 1、`settings` 1 |
| `settings/plugins_page.rs` | `kernel` 1、`theme` 2 |
| `settings/operations_page.rs` | `kernel` 1、`theme` 1 |
| `settings/plugin_page.rs` | `kernel` 1、`settings` 1 |
| `workspace.rs` | `action` 8、`workspace_runtime` 7、`theme` 3、`product` 1、`plugin::Registry` 1 |
| `workspace_action_handlers.rs` | `action` 7、`workspace_runtime` 3、`plugin::Registry` 1、`settings` 1 |
| `editor_session.rs` | `kernel` 15、`workspace_runtime` 4、`workspace_session` 2、`theme` 1 |
| `language/runtime.rs` | `workspace_session` 11、`kernel` 7、`workspace_runtime` 4、`settings` 1 |
| `project_import.rs` | `workspace_session` 18、`kernel` 7、`workspace_runtime` 3 |
| `kernel.rs` | `workspace_session` 9、`action` 7、`kernel` 3、`plugin::Registry` 1 |
| `workspace_runtime.rs` | `kernel` 5、`workspace_session` 2、`crate::vcs` 1 |
| `window_sessions.rs` | `workspace_runtime` 1 |
| `file_tree.rs` | `workspace_runtime` 4、`kernel` 1 |
| `search_everywhere.rs` | `action` 3、`kernel` 3、`settings` 1、`workspace_runtime` 1 |
| `extension_host_runtime.rs` | `kernel` 10、`action` 5 |
| `product.rs` | `action` 5、`workspace_session` 3、`kernel` 1、`plugin::Registry` 1 |
| `app.rs` | `workspace_runtime` 10、`action` 10、`theme` 7、`product` 7、`kernel` 3、`plugin::Registry` 3、`settings` 1、`workspace_session` 1 |
| `appearance.rs` | `theme` 27、`kernel` 2 |
| `theme/mod.rs` | `theme` 3、`kernel` 1 |
| `tree_panel_service.rs` | `kernel` 2、`theme` 2、`workspace_runtime` 1 |
| `debug_panel_service.rs` | `kernel` 1、`workspace_runtime` 1、`workspace_session` 1 |
| `local_history.rs` | `kernel` 2、`workspace_runtime` 1、`workspace_session` 1 |

**结论**：根包耦合呈“内核/运行时中心辐射”结构：`kernel`/`workspace_runtime`/`workspace_session` 被 UI 各层直接引用，且 `theme`/`product`/`plugin::Registry`/`action` 交叉引用。没有 Host Services 层时，把任一 UI 文件搬入 `keyide-ui` 都会形成反向依赖或需要复制根类型。

---

## 3. 生产源码生态词审计（不含注释/测试）

以下文件在生产源码字符串/标识符中含 `idea/jetbrains/intellij/cmake/gdb/git/rust/cargo/cpp/java/kotlin/python/clangd/...` 等词，**不能原样进入 `keyide-ui`/`keyide-platform`**：

| 文件 | 词示例/原因 | 处理方向 |
| --- | --- | --- |
| `src/action/catalog.rs` | IDEA 菜单数据、`CMake`/`Git` 等动作文本 | 迁 `keyide-product-idea::action_catalog`（F-4） |
| `src/chrome/title_bar/widgets.rs` | 产品工具栏图标 key（`rust@20x20` 等） | 迁产品工具栏 provider/数据（F-3） |
| `src/dock/editor.rs` | `rust` 文件类型特殊图标分支等 | 文件类型/图标 provider 通用化（F-7） |
| `src/language/psi.rs`、`src/language/syntax/tree_sitter.rs`、`src/language/markdown_psi.rs` | Rust/C/C++/Python 语法、`include_str!` 查询资产、tree-sitter 依赖 | 独立语言包核心 crate / 产品核心（F-9） |
| `src/settings/{appearance,content,drafts,forms}.rs` | `IDEA`/`gdb`/`python`/`cargo` 等产品页面文案 | 通用壳迁 keyide-ui，产品页/文案迁 `keyide-product-idea::settings_pages`（F-5） |
| `src/workspace_policy.rs` | `.git`/`.idea` 忽略目录默认值 | 产品约定迁产品包（F-8/F-10） |
| `src/plugins/mod.rs`、`src/product.rs`、`src/theme/*`、`src/i18n.rs`、`src/language_pack.rs` | 产品组合根/产品数据/薄入口 | 保留根组合根或产品包（F-3/F-10） |

另：生产源码使用 `std::fs`/`std::process`/`include_*!` 的文件：`src/debug_log.rs`、`src/diff.rs`、`src/language/psi.rs`、`src/settings/tests_apply.rs`（测试辅助模块需在 F-5 处理），迁移时必须走平台服务/日志/产品资产，不得进入 `keyide-ui`。

---

## 4. Host Services 调用点清单（按缺口 G1..G8）

| 缺口 | 调用点/消费模块 | F-1 接口承接 | 后续切片 |
| --- | --- | --- | --- |
| G1 窗口/工作区上下文 | `chrome/rail.rs`、`chrome/status_bar.rs`、`dock/layout.rs`、`dock/locator.rs`、`dock/tool_windows.rs`、`dock/dnd.rs`、`dock/skin/chrome.rs`、`workspace.rs`、`workspace_action_handlers.rs` | `UiHost::{application,project,window_host}`、`WindowHost::{window_id,application,project,active_file,context_data,open_file}` | F-6/F-8 |
| G2 面板/工具窗注册表 | `plugin/mod.rs`、`dock/panels.rs`、`action/mod.rs`、`action/views.rs`、`chrome/rail.rs`、`dock/locator.rs` | `keyide-ui::tool_windows::registry` + `PanelFactoryResolver` | F-2 |
| G3 动作宿主 | `action/{mod,carrier,keymap,palette,tree,views,search,rules,expanded_menu}.rs`、`*_actions.rs`、`settings/keymap.rs`、`workspace_action_handlers.rs` | `ActionHost` + `ActionCatalogProvider` + `ActionHandlerRegistry` | F-4 |
| G4 设置页宿主 | `settings/*`、`app.rs`（open settings）、`workspace_action_handlers.rs`、`settings_actions.rs` | `SettingsHost` + `SettingsPageProvider` | F-5 |
| G5 产品品牌/外观内容 | `chrome/title_bar.rs`、`chrome/title_bar/widgets.rs`、`chrome/status_bar.rs`、`workspace.rs`、`appearance.rs` | `ProductBrand`、`TitleBarGradientProvider`、产品工具栏/状态栏 provider | F-1/F-3/F-6 |
| G6 停靠布局状态 | `dock/tool_windows.rs`、`dock/layout.rs`、`dock/persistence.rs`、`workspace_runtime.rs`（`tool_layout`） | `ToolWindowManagerImpl` 唯一真源 + `WindowHost` 持久化/恢复 | F-6 |
| G7 编辑器/语言边界 | `editor_session.rs`、`dock/editor.rs`、`dock/editor_popups.rs`、`language/*` | `LanguageHost`、`WindowHost`、文件类型图标 provider | F-7/F-9 |
| G8 产品占位/专属窗口 | `dock/panels.rs`（占位/工厂）、`keyide-product-idea` | 产品面板工厂/provider 注册 | F-10 |

---

## 5. 边界门禁现状（F-0 基线）

- `keyide-ui` 边界测试 9 项（`crates/keyide-ui/src/boundary_tests.rs`）：
  1. 产品/生态词与根包/产品引用扫描；
  2. gpui-kit 优先/直接 gpui 白名单；
  3. 资产/`std::fs`/`std::process` 禁止；
  4. Cargo 依赖方向（keyide-ui 仅 platform+gpui-kit；平台无 gpui/gpui-kit；根包无 gpui）；
  5. 注入违规自测；
  6. 根包生产源码无直接 gpui；
  7. 产品包/插件 crate 依赖只允许 keyide-ui+keyide-platform 且无直接 gpui-kit/gpui；
  8. 根包过渡顶层白名单 + 已迁模块薄出口禁回流；
  9. minimal 产品包不依赖/引用 IDEA 产品包/资产/插件。
- 当前根包顶层白名单（`ROOT_TRANSITIONAL_ENTRIES`）见 `crates/keyide-ui/src/boundary_tests.rs`；F-1 已新增 `host.rs` 登记。
- 当前已迁薄出口清单见 `MIGRATED_THIN_ROOT_FILES`；后续每片完成后把新迁模块加入该清单并把根包入口变薄。

---

## 6. F-0 验收

- [x] 根包模块按“已迁移/待迁移”分类并标明目标归属；
- [x] 根包耦合矩阵（直接引用符号统计）落盘；
- [x] 生产源码生态词/资产/fs 清单落盘，明确不可进 keyide-ui/platform 的文件；
- [x] Host Services 调用点按 G1..G8 映射到 F-1..F-10；
- [x] 边界测试基线记录；
- [x] 不改变生产行为；全量门禁保持全绿。

**下一步**：F-1 Host Services 核心（已同步开始实现：`keyide-platform::ui::host` DTO、`keyide-ui::host` traits/Global/ProductBrand、根 `src/host.rs` 过渡实现与测试）。

---

## 7. F-6 施工后状态（2026-12-20）

- G1 窗口/工作区上下文：`keyide_ui::workbench::ide_frame::{Workspace, FrameHost}` + `keyide_ui::chrome::status_bar::StatusBarHost` 已按显式 `HostWindowId` 注入；根 `host.rs` 为过渡实现（F-8 收敛）。
- G2 面板/工具窗注册表：`keyide_ui::tool_windows::dock::panels` 完成工厂桥接与上下文注入钩子；根 `dock/panels.rs` 仅保留编辑区过渡工厂（F-7）。
- G5 产品品牌/外观内容：`keyide_ui::design` 新增通用令牌/字体/图标与渐变访问器；`chrome/*` 与 `ide_frame` 只消费快照/provider。
- G6 停靠布局状态：`keyide_ui::tool_windows::dock::layout_state::ToolWindowLayoutStore` 成为唯一真源（`HostWindowId` 键）；`WorkspaceHandle.tool_layout` 已删除。
- G7 编辑器/语言边界、G8 占位：仍待 F-7/F-9/F-10。
- 薄出口门禁新增：`chrome/{rail,status_bar,title_bar}.rs`、`dock/{dnd,layout,locator,persistence,tool_windows}.rs`、`dock/skin/{mod,chrome}.rs`、`workspace.rs`；顶层白名单移除 `workspace_action_handlers.rs`。
- 测试：根包 348 + 平台 409（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 63 + `keyide-product-minimal` 5 + `keyide-ui` 141 = 976 passed（5 ignored）。

---

## 8. F-7 施工后状态（2026-12-20）

- G7 编辑器/语言边界：`EditorSession` 泛化为 `keyide_ui::editor::session` + `EditorHost`；`EditorPanel`/`editor_popups` 迁 `keyide_ui::panels::editor`/`keyide_ui::editor::popups`；语言位置换算/编辑/路由器迁平台，高亮器与诊断转换迁 `keyide_ui::editor`。`src/language/{runtime,providers}.rs` 与语言包仍待 F-9。
- 薄出口门禁新增：`dock/editor.rs`、`dock/editor_popups.rs`、`dock/panels.rs`、`editor_session.rs`；根 `editor_session` 目录为测试模块（白名单登记）。
- 测试：根包 337 + 平台 419（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 63 + `keyide-product-minimal` 5 + `keyide-ui` 145 = 979 passed（5 ignored）。

---

## 9. F-8 部分进度与阶段 B 总账（2026-12-20）

- F-8.1 已完成（`3de077d`）：`index_runtime`/`task_status`/`run` 迁入 `keyide_ui::runtime::{index,task_status,run}`，根文件薄出口；`task_status` 改 `host_application`，`run` 告警改 `host_services`，运行测试辅助接口公开。薄出口门禁登记 `index_runtime.rs`/`task_status.rs`/`run.rs`，顶层白名单补测试目录 `index_runtime`/`task_status`。
- F-8.2 已完成（`f254d3c`）：
  - `kernel`/`window_sessions` 实现删除：`WindowHandle` + 显式 `WindowRuntimeRegistry`（`keyide_ui::runtime::window`）按 `AnyWindowHandle`/`HostWindowId` 查询，支持主/活动运行时、待开队列、关闭清理、`with_active_window`；应用全局改由 `keyide_ui::host::{install_application,current_application}` 提供；旧 `current_runtime`/`current_handle`/`install_compat`/`with_window_compat`/`WorkspaceHandle.tool_layout` 删除并加边界门禁。
  - 窗口会话适配迁 `keyide_ui::runtime::window_sessions`；`WorkspaceSession`/`WorkspaceRuntime`/`bind_project` 与 `build`/`debug`/`file_tree`/`project_import`/`test_runtime`/`extension_host`/`language`/`vcs` 迁 `keyide_ui::runtime::*`；`debug_log` 迁 `keyide_platform`，`diff` 工作区来源迁 `keyide_platform::diff`，Search Everywhere 迁 `keyide_ui::search`，通知/确认回调辅助迁 `keyide_ui`。
  - 产品约定（编译数据库产物/参数、C/C++ 语言策略、默认调试适配器与 DAP 环境变量、LSP `clientInfo`）经 `LanguageRuntimeOptions`/`WorkspaceRuntimeOptions`/`DebugRuntime::with_default_adapter` 注入；`extension_host` 扫描走平台 `LocalFileSystem`+`WorkspaceScanPolicy`。
  - 根 `src/` 顶层白名单移除 `kernel.rs`/`window_sessions.rs`/`debug_log.rs`/`dialogs.rs`；薄出口门禁登记 `build_runtime.rs`/`debug/mod.rs`/`diff.rs`/`extension_host_runtime.rs`/`file_tree.rs`/`language/runtime.rs`/`notifications.rs`/`project_import.rs`/`search_everywhere.rs`；`workspace_session.rs`/`workspace_runtime.rs` 仅保留组合根与面板数据服务装配。
  - 测试：根包 331 + 平台 422（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 63 + `keyide-product-minimal` 5 + `keyide-ui` 150 = **981 passed**（5 ignored，0 failed）；新增 `window` 2、`dialogs::pending` 2、删除门禁 1；`debug_log` 3 随迁平台。
- F-9 已完成（`4ee58a7`）：新增 `crates/keyide-language-pack-core` 独立核心语言包（`syntax`/`psi`/`markdown_psi`/`providers`，Rust/C/C++ Tree-sitter 语法与 PSI、Markdown 注入、gpui-kit LSP provider seam、`psi/queries/*.locals.scm` 资产）；`contribution_batch`/`install_contributions`/`install_registries` 注入产品文件类型/语言描述（产品包仍不依赖 tree-sitter）；`keyide_ui::language` 承接通用语言注册表查询与初始快照；根 `src/language/{psi,markdown_psi,providers,edits}.rs`、`src/language/syntax/`、`src/language/psi/queries/` 删除，`language/{mod,highlighter,router,runtime}.rs` 与 `language_pack.rs` 薄化；平台边界新增语言包核心边界门禁（依赖白名单/无 gpui/无产品包依赖/资产仅 queries/通用层无资产）。
  - 测试：根包 311 + `keyide-language-pack-core` 21 + 平台 423（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 63 + `keyide-product-minimal` 5 + `keyide-ui` 150 = **983 passed**（5 ignored，0 failed）；新增核心语言包装配/回滚与边界门禁各 1 项；既有 PSI/语法/Markdown/Provider 测试随迁移保留。
- F-10.1 部分完成（`a3d1f24`）：产品占位（Database/Python/Rust）外置到 `keyide_product_idea::placeholders`（产品文案/图标/工厂；`PlatformPlugin` 只保留平台描述符）；通用面板投影服务迁 `keyide_ui::panels::{console_service,targets_service,editor_services,debug_service}`；项目树投影/图标迁 `keyide_product_idea::tree_panel`；设置入口菜单产品数据/路由迁 `keyide_product_idea::settings_entry_menu`，根 `settings_entry_menu/mod.rs` 薄出口；删除根 `console_services.rs`/`targets_service.rs`/`editor_panel_services.rs`/`debug_panel_service.rs`/`tree_panel_service.rs` 与旧 `settings_entry_menu/view.rs`；测试 984 passed（5 ignored，0 failed）。
- F-10.2 已完成（`6f7af1e`）：根 `src/` 最终收口——顶层精确只剩 `main.rs`、`app.rs`、`product.rs`、`plugins/` 生产组合根与仅 `#[cfg(test)]` 引用的 `tests/` 测试目录；`host.rs`、`appearance.rs`、`i18n.rs`、`theme/`、`workspace_policy.rs`、`settings_schema.rs`、`product_conventions.rs`、`settings_pages.rs`、`local_history.rs`、`language_pack.rs`、`language/`、`action/`、`dock/`、`chrome/`、`settings/` 等原根模块已迁出：产品适配进入 `keyide-product-idea`（`appearance`/`i18n`/`language`/`runtime_options`/`settings_schema`/`workspace_policy` 等），通用宿主实现/启动装配进入 `keyide-ui`（`host::{ProductHooks,root}`、`runtime::workspace`、`setup`），测试入口整体归位 `src/tests/`。最终边界门禁 `root_crate_source_stays_within_final_whitelist` 精确断言顶层白名单、旧路径禁回流、`main.rs` 模块声明与根生产源码禁用实现/`std::fs`；平台静态插件边界同步语言包产品数据单元新位置。测试 986 passed / 5 ignored / 0 failed（`keyide-ui` 152，新增 2 项）；阶段 A 完成，阶段 B 入口 `IDEA-THM-04` → `IDEA-SHELL-01`。
