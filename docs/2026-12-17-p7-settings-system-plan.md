# P7 设置系统计划（CLion 分类树与设置窗口）

日期：2026-12-17
状态：已完成（P7.0–P7.4 全部完成，代码提交 `908a338` + `229b404` + `32f6c50`）

## 1. 目标与验收

P6.2 的设置 UI 是 `Dialog` 浮层内的三页列表（运行配置 / 调试适配器 / 测试命令 + 只读插件页），与 CLion 2026.3 的实际设置窗口存在结构性差距。P7 把设置系统对齐到 CLion 设置窗口：

1. **独立模态窗口**：自绘深色标题栏显示 `设置 - keyide`（`WindowKind::Dialog` 挂在主窗口上，系统窗口名同样为 `设置 - keyide`）；默认 1040×700、最小 900×700，居中于主窗口；关闭后主窗口恢复可用；单实例（再次触发 `ShowSettings` 只激活已有设置窗口）。**设置入口两步走（P7.4）**：点击标题栏齿轮先弹出 CLion 式设置入口菜单，点击菜单里的 `设置…` 才打开设置窗口；`Ctrl+Alt+S` / 命令面板 `ShowSettings` 仍直接打开。
2. **完整分类树**：左侧顶部搜索框 + 可展开分类树。按 CLion 2026.3 实际注册（`<groupConfigurable>` + `<applicationConfigurable>` / `<projectConfigurable>` + provider）整理 213 个静态节点（34 个分组 + 176 个占位页 + 3 个内置可编辑页；有 `SETTINGS_PAGE_EP` 插件页时运行期追加“其他设置”分组），覆盖根分类、子分组与嵌套子页；根分组粗体、折叠箭头、缩进、蓝色选中行、hover、无命中空态。截图根列表口径：外观与行为、按键映射、编辑器、插件、版本控制、构建/执行/部署、语言和框架、MCP 服务器、工具、Backup and Sync、高级设置（有插件页时追加“其他设置”）。
3. **总览页与占位页**：点击分组/复合页显示其说明文字与可点击子页链接（如版本控制：提交、搁置、文件状态颜色、日志、更改列表、目录映射、确认、问题导航、Git、GitHub、GitLab、Perforce）；未实现的叶子页显示明确占位页；已接通的运行配置/调试适配器/测试命令与 `SETTINGS_PAGE_EP` 插件页继续可编辑/可保存。
4. **顶栏与页脚交互**：右侧顶栏后退/前进历史、固定（pin，占位态切换）、侧栏显示/隐藏；底部左侧 `?` 帮助（占位提示）与消息区，右侧按钮按 `确定 / 取消 / 应用(A)` 排列；`应用` 无改动时禁用；Esc 先清搜索再关窗；`Ctrl+F8` 等既有动作不受影响。
5. **保存与校验不回退**：`运行配置 → RunRuntime::save_configurations`，`调试适配器 → debug.adapter + DebugRuntime::reload_settings`，`测试命令 → test.command + TestRuntime::reload_project`；插件页继续消费 `SETTINGS_PAGE_EP`；`settings` 模块不出现 `std::fs`；无工程时仍可见错误。
6. **默认外观冻结**：只新增/扩展 `keyide.settings.*` 令牌与设置窗自身资源，不动主窗口标题栏/首屏/面板布局/已有主题值；不引入新依赖。
7. **验收**：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo check`、`cargo test` 全绿；无头测试覆盖独立窗口/树/总览链接/搜索/导航/侧栏/按钮/持久化与校验/runtime reload；实机截图 `.scratch/p7-settings-*.png`；更新 PLAN §1.4/§5 与 CONVENTIONS 模块树/边界/决策记录。

**P7 不做**：逐页实现 CLion 全部设置项（主题编辑器、按键映射编辑、版本控制/Git/CMake/工具链真实配置等，均先占位）；真正的帮助文档系统；Float/Window 双模式切换与多项目设置窗口；发布前品牌替换。

## 2. 调查取证（2026-12-17）

- **IntelliJ 源码**（`_ref/intellij-community`，`platform/platform-impl`）：
  - `newEditor/SettingsDialog.java`：模态 `DialogWrapper`，`setTitle(name ?? CommonBundle.settingsTitle())`，最小 900×700，按钮 `OK / Cancel / Apply`（`isApplyButtonNeeded=true`），`doCancelAction` 先让 `SettingsEditor.cancel` 清搜索再关闭。
  - `newEditor/SettingsEditor.java`：布局 `searchPanel + treeView`（左）与 `ConfigurableEditorBanner + 历史工具栏`（右顶）+ `LoadingDecorator(editor)`；`withHistoryToolbar` 含 Back/Forward；`ConfigurableEditorBanner` 显示面包屑与“重置”链接；`updateStatus` 控制 Apply 启用、modified/error 前景色；`cancel` 在 filter 持有文本时先清空搜索。
  - `newEditor/SettingsTreeView.java`：根节点非粗体？实际渲染器对根直属组使用粗体（`myRegularGroups=false`）；行内缩进 `3 + level * 16`，chevron 图标 16px；选中为整行宽选中条；修改项用 `Tree.modifiedItemForeground`（链接蓝），错误项用 `Tree.errorForeground`（红）；节点可带“新”徽标。
  - `newEditor/ConfigurablesListPanel.kt`：复合页/分组总览由 `createConfigurablesListPanel(description, configurables)` 渲染说明文字 + 子页链接列。
  - `newEditor/SettingsFilter.kt`：搜索按配置树过滤，自动选命中项；无命中时树为空；清空搜索后恢复；导航时先清 filter。
  - `newEditor/SettingsDialogExtensions.kt` / `SettingsNonModalDialog.kt`：非模态窗口含侧栏切换动作；pin 用于 Float/Window 切换。P7 为模态窗，pin 仅保留视觉占位态。
  - 主题 `ManyIslandsDark.theme.json`：`text-link = blue-100 (#71A1FE)`、`selection-bg-active = blue-50`、`Tree.rowHeight.compact = 22`、`Tree.rowHeight = 24`、`SearchField` 错误态背景 `feedback-error-bg`。
- **CLion 2026.3.1 安装扫描**（`D:\Program Files\JetBrains\CLion`，`.scratch/clion-settings-inventory.json`）：
  - 13 个 `<groupConfigurable>`（根组：`appearance` 70、`editor` 60、`project` 40、`build` 30、`language` 20、`ai` 15、`tools` 10、`other` -10；子组：`proofread`、`profiler`、`database.main`、`python.group.settings`、`python.tools.group.settings`）。
  - 194 个注册配置页，含 provider 动态提供的 `版本控制`（`VcsManagerConfigurable`，root weight 45，描述“配置与项目中使用的版本控制相关的设置”）、`MCP 服务器`、`技能`、`Air`、`日志`、`Git/GitHub/GitLab/Perforce` 等。
  - 中文本地化来自 `plugins/localization-zh/lib/localization-zh.jar` 的 `messages/*.properties`；`CommonBundle` 按钮文案 `确定` / `取消` / `应用(&A)`。
  - 空分组（`project`、`profiler`、`other`）在无内容时不出现在根列表；截图根列表显示 `MCP 服务器`（对应 `ai` 组位置），因此 P7 以截图口径命名该根组为“MCP 服务器”，页内保留 Air / MCP 服务器 / 技能三页与说明。
- **CLion 图标**：`intellij.platform.icons.jar` 提取 `actions/back_dark.svg`、`actions/forward_dark.svg`、`expui/general/help_dark.svg`、`expui/general/pin_dark.svg`、`expui/general/pinSelected_dark.svg` 到 `src/assets/icons/`（原文件名、Apache-2.0 头保留）；chevron 与侧栏切换用现有资源/默认图标。

## 3. 技术裁定

- **窗口**：`settings::open` 通过 `gpui_kit::open_window` 打开 `WindowKind::Dialog` 独立窗口，基于 `TitleBar::window_options()` 隐藏原生标题栏并用 gpui-kit `TitleBar` 自绘 36px 深色标题栏（`titlebar-bg` 令牌 = gray-30，#26282C，同 `MainToolbar.background`；文本 `设置 - keyide` + 最小化/最大化/关闭）；系统窗口名仍设 `设置 - keyide`。实机发现 Windows 原生标题栏在系统“标题栏使用强调色”下会被染成亮蓝，与 Islands 深色主题冲突，因此改自绘标题栏。标题固定为截图口径 `设置 - keyide`（不读取默认 CLion 参考产品显示名，主窗口标题栏/CLion 品牌仍冻结）。默认尺寸取 `theme::settings`（1040×700，含自绘标题栏），最小 900×700，居中于主窗口；`SettingsWindowSlot(Option<AnyWindowHandle>)` Global 防重复打开并激活已有窗口；`open` 入口签名不变（仍由 `Workspace::on_show_settings` 调用）。
- **模块拆分**（单文件 ≤400 行，实际最大 398 行）：
  - `settings/mod.rs`：`SettingsView` 状态、构造、`open`/窗口选项/单实例、输入订阅；
  - `settings/catalog.rs` + `catalog_ide.rs` / `catalog_build.rs` / `catalog_language.rs` / `catalog_tools.rs`：CLion 分类/页面静态目录（中文标题、说明、关键词、占位/内置种类）与插件页合并；
  - `settings/tree.rs`：`TreeNode`/`NodeKind`、查找/路径/搜索匹配/首命中；
  - `settings/actions.rs`：选中/历史/展开/清搜索/侧栏/pin/帮助/Apply/OK/Cancel/Esc；
  - `settings/render.rs` + `sidebar.rs` + `chrome.rs`：根布局、侧栏搜索与树、自绘标题栏、顶栏与页脚按钮、空态；
  - `settings/content.rs`：内容分发、总览页、占位页、空态；
  - `settings/forms.rs`：三个内置表单页 + 插件页 + 表单组件（原 `pages.rs` 拆出并重命名）；
  - `settings/icons.rs`：CLion 提取的小图标与页面图标；
  - `settings/drafts.rs`：草稿/解析/校验沿用；`settings/tests.rs` + `tests_apply.rs`：无头测试。
- **树数据**：静态目录用 builder 函数构建（213 个静态节点，见 §1）；所有节点 id 全局唯一（内置 `run/debug/test`、插件 `plugin:<id>` 保持不变）；空组不生成（`project` 占位不显示；`other` 仅在插件页存在时生成）；`MCP 服务器` 根组复用 `ai` 组子页（Air / MCP 服务器 / 技能）。默认选中 `run`（保持 P6.2 首屏可用性），并展开其祖先分组。
- **搜索**：沿用 `InputState` + `InputEvent::Change` 订阅；按标题/说明/关键词/id 的 AND token 匹配；过滤时仅显示命中节点及祖先并自动展开；过滤模式下节点若无命中子节点则不显示箭头；当前选中被过滤掉时自动落到首个叶子命中页（无叶子命中退回首个可见节点，不写历史）；清空搜索保留当前页。无命中时树显示空提示、右侧不渲染 `settings-title`、内容显示空态。
- **导航**：`history: Vec<String>` + `history_index`；行/链接/错误切页写历史，后退/前进清搜索并展开目标祖先；总览链接先清搜索再选中子页。
- **渲染**：根 `settings-root` 满窗 flex 列（1040×700）：自绘标题栏 36px（`settings-window-title`，文本 `设置 - keyide`）+ 主体（左 `settings-sidebar` 宽 260、搜索面板 + 树滚动区，行 id `settings-page-<id>`、展开箭头 id `settings-toggle-<id>` 并 `stop_propagation`；右 `settings-header` 52px 含 icon + `settings-title` 与 `settings-back` / `settings-forward` / `settings-pin` / `settings-sidebar-toggle`）+ 内容滚动 `settings-scroll` + 页脚 `settings-footer` 56px（`settings-help` + `settings-message` + `settings-ok` / `settings-cancel` / `settings-apply`）。选中行只应用选中底色，不再被 hover 覆盖。按钮顺序 `确定 / 取消 / 应用(A)`。
- **状态标记**：脏页在树行尾显示蓝点（`settings-modified-<id>`，aria-label `已修改`）并让非选中行文字用链接蓝；校验失败页非选中时文字/圆点用错误红（aria-label `错误`）；导航切页清消息但保留 `error_page` 标记直到下一次成功 apply；`apply_all` 仍返回 `Result<(), (String, String)>`，页 id 不变。
- **主题令牌**：新增 3 个 `keyide.settings.*` 令牌：`titlebar-bg`（gray-30 = #26282C）、`link`（blue-100 = #71A1FE，ManyIslandsDark `text-link`）、`link-hover`（blue-90 = #538AF9）；同时把 `row-selected-bg` 由 blue-40 改为 blue-50（#2A4371，SettingsTreeView `ALWAYS_PAINT_SELECTION_AS_FOCUSED` + Tree 默认 `selectionBackground = selection-bg-active`）。`clion-islands-dark.json` palette 补 `blue-50`/`blue-100`（防止 `try_parse_color` 回落到 gpui-kit 内嵌 shadcn 浅蓝）；`resolve.rs` 的测试全量主题串同步补 `titlebar-bg` 与链接令牌。
- **pin/帮助占位**：pin 只切换 `pinned` 与图标/aria-label（对应 CLion Float/Window 语义未实现，登记边界）；帮助按钮写页脚消息“帮助：设置文档尚未接入（占位）”，不打开外部链接。

## 4. 子切片

1. **P7.0 计划** ✅：本文件 + PLAN §1.4 增 P7 行（P6.5 已完成保持）；无代码（提交 `87273e7`）。
2. **P7.1 设置窗口与完整分类树** ✅：设置窗口选项/单实例（`TitleBar` 自绘深色标题栏）、`tree.rs`/`catalog*.rs`（213 静态节点 + 插件合并）、`sidebar.rs`/`chrome.rs`/`render.rs`/`content.rs`/`forms.rs`/`actions.rs`/`icons.rs`；迁移内置三页与插件页；新增 `titlebar-bg`/`link`/`link-hover` 令牌与 palette `blue-50`/`blue-100`，`row-selected-bg` 改 blue-50；提取 5 个 CLion 图标；搜索过滤与总览/占位渲染；测试覆盖窗口几何/标题栏/根列表/总览链接/历史/展开/侧栏/搜索/持久化/校验。
3. **P7.2 交互细节** ✅：后退/前进、展开/折叠、侧栏切换、pin、帮助、`确定/取消/应用(A)`（Apply 禁用态）、dirty/error 树标记、Esc 先清搜索再关窗、单实例激活；新增 `settings_escape_clears_search_then_closes_window` 真实输入/Esc 测试与修改/错误标记断言。
4. **P7.3 验收与文档** ✅：门禁全绿（平台 151 + 根包 256 = 407 passed）；实机验证与截图 `.scratch/p7-settings-*.png`；同步本文件、PLAN §1.4/§5、CONVENTIONS。
5. **P7.4 设置入口菜单**（2026-12-17 用户追加）✅：齿轮按钮改为 `ToggleSettingsEntryMenuAction`，在 `Workspace` 上以 `deferred(anchored)` 弹出 CLion `SettingsEntryPointGroup` 菜单（含 SettingsSync 项与 `CustomizeMainToolbarGroup`，8 项 + 4 分隔线 + 首项预选 + 图标/快捷键/状态/子菜单箭头）；`设置…` 项才打开设置窗口，其余项关闭菜单并给占位通知；支持上下键/回车/Esc/外部点击/齿轮切换关闭。
6. **整合提交**：P7.1/P7.2 代码合为 `908a338`；P7.4 代码提交 `229b404`；文档单独提交。

## 5. 风险与取舍

- **独立窗口的测试**：`gpui_kit::open_window` 从 `Workspace` 点击处理里异步建窗；无头测试 `run_until_parked` 后从 `cx.windows()` 取新窗口句柄（集成用例断言 2 窗、取消/单实例后仍 2 窗）。单测用 `cx.add_window_view(SettingsView::new)` 验证视图状态与表单。
- **原生标题栏 → 自绘标题栏**：初次实机用 `appears_transparent=false` 原生标题栏，本机 Windows 开启了“标题栏使用强调色”，整个标题栏被染成亮蓝，与 Islands 深色外观冲突；改为 `TitleBar::window_options()` + gpui-kit `TitleBar` 自绘 36px 深色标题栏（`titlebar-bg=gray-30`），包含 `设置 - keyide` 文本与窗口控件，系统窗口名仍为 `设置 - keyide`。主窗口标题栏/CLion 参考品牌仍冻结。
- **palette 回落**：`blue-50`/`blue-100` 原先不在 keyide 自带 palette 中，`try_parse_color` 会把它们当作 gpui-kit 内嵌 shadcn 色阶（浅蓝/近白），实机表现为选中行变白；补入 ManyIslandsDark 的 `#2A4371`/`#71A1FE` 后实拍确认蓝色选中行与蓝色链接正常。
- **树规模**：213 个静态节点全部自绘（非虚拟列表）；当前规模可接受，展开/搜索只渲染可见行。
- **pin/帮助**：模态窗口下无 Float/Window 双模式，pin 仅视觉占位（切换图标/aria-label）；帮助仅页脚提示。均登记边界。
- **默认页与展开态**：默认选中 `run` 并展开“构建、执行、部署”，保证打开即可见可编辑页；与截图“版本控制选中且全部折叠”的差异来自用户点击上下文，版本控制总览页一键可达。

## 6. 完成记录

### P7.0（2026-12-17）

- `87273e7`：新增本计划文档、PLAN §1.4 增 P7 行与简介；记录 IntelliJ `SettingsDialog`/`SettingsEditor`/`SettingsTreeView`/`SettingsFilter`/`ConfigurablesListPanel` 源码取证与 CLion 2026.3.1 安装包扫描（13 个分组、194 个注册页、中文本地化、图标）。

### P7.1/P7.2（2026-12-17 完成）

代码提交 `908a338`：`src/settings/` 重构为独立设置窗口 + CLion 分类树；`src/theme/clion-islands-dark.json` + `resolve.rs` 增加 3 个令牌与 palette 2 色、`row-selected-bg` 改 blue-50；新增 5 个 CLion 图标 `src/assets/icons/{back,forward,help,pin,pinSelected}_dark.svg`。

- **目录**：`settings/catalog*.rs` 收录 213 个静态节点：根列表 11 项（外观与行为 13 子页含系统设置 9 子页；按键映射；编辑器 20 子页/子组含常规 4 子页、字体 > 控制台字体、自然语言 > 拼写/语法和风格、嵌入提示 > C/C++；插件；版本控制 12 子页；构建、执行、部署 3 内置页 + 18 CLion 页/子组（含工具链、CMake、Docker、动态分析、嵌入式、构建工具、调试器层级）；语言和框架 17 页 + Python > 工具层级；MCP 服务器（Air 13 子页 + MCP 服务器 > 公开的工具 + 技能）；工具 20 页 + 数据库 > 查询执行层级；Backup and Sync；高级设置）；插件页存在时追加“其他设置”分组。标题/说明尽量逐字取 CLion 中文资源，占位叶子页说明使用通用文案。
- **界面**：自绘 36px 深色标题栏（`设置 - keyide` + 图标 + 最小化/最大化/关闭）；左侧 260 宽搜索框 + 树；右侧 52 高标题栏（页面图标 + `settings-title` + 后退/前进/pin/侧栏切换）；内容滚动区（总览：说明 + 蓝色子页链接列；占位：说明 + “此页面尚未实现”卡片；内置页：原有运行/调试/测试表单与插件元数据页）；底部 56 高页脚（`?` 帮助 + 消息 + `确定 / 取消 / 应用(A)`）。树根分组粗体、根选中/悬停/修改蓝点/错误红点、搜索时自动展开命中分支且无命中子节点不显示箭头。
- **交互**：行点击选中并写历史；chevron 展开/折叠且不冒泡；总览链接清搜索并切子页；后退/前进清搜索并展开目标祖先；侧栏切换隐藏/显示；pin 切换图标与 aria-label；帮助写页脚占位消息；Esc 先清搜索再关窗；单实例激活已有窗口；`确定` 应用成功后关闭、校验失败留窗并显示错误；`取消` 直接关闭；Apply 无改动禁用；插件页组在“其他设置”下可展开/搜索到。
- **保存**：沿用 P6.2 路径（RunRuntime / debug.adapter + DebugRuntime / test.command + TestRuntime），`settings` 生产代码无 `std::fs`；`apply_all` 返回契约不变，错误页切页 + 树错误红点。
- **无头验证**：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo check`、`cargo test` 全绿；**平台 151 + 根包 256 = 407 passed**（设置 5 条：独立窗口几何/标题栏/根列表/总览链接/历史/侧栏/pin/帮助/单实例/取消；搜索过滤与空态；Apply 持久化与 runtime reload；校验切页/错误标记；真实输入 + Esc 两次行为）。静态 catalog 35、装配 47、键位 18、候选 32、窗口组 12 与面板计数均未漂移。
- **实机验证**（临时工程含预置 `run.configurations` / `debug.adapter` / `test.command`，临时 `KEYIDE_CONFIG_DIR`，`.scratch/p7-settings-*.png`）：
  - 标题栏齿轮 / 打开设置（P7.1 时一步直达；P7.4 起改为先弹菜单再点 `设置…`，见下）：窗口名与自绘标题栏均为 `设置 - keyide`，客户区 1040×700、深色标题栏（`p7-settings-window.png`）；版本控制总览显示说明与 12 个蓝色子页链接（`p7-settings-vcs.png`）；点击 Git 链接显示占位页（`p7-settings-placeholder.png`）。
  - 搜索框 Ctrl+V 粘贴 `调试`：树过滤为构建组/调试器分支，自动选中调试适配器，右侧显示已加载 `gdb --interpreter=dap` 表单（`p7-settings-search.png`）；Esc 清搜索留窗并保持选中（`p7-settings-esc-cleared.png`）；侧栏切换隐藏左侧栏（`p7-settings-sidebar-hidden.png`）；帮助显示页脚占位消息（`p7-settings-help.png`）。
  - 点击取消关闭设置窗口后主窗口可再次点齿轮打开；点击自绘标题栏关闭按钮可关闭设置窗口并恢复主窗交互。

### P7.4 设置入口菜单（2026-12-17 完成）

代码提交 `229b404`：新增 `src/settings_entry_menu/{mod,view,tests}.rs`、`ToggleSettingsEntryMenuAction`、`Workspace` 菜单实体与 `deferred(anchored)` 覆盖层；新增 3 个 CLion 图标 `runAnything_dark.svg`（`intellij.platform.icons.jar!expui/general/runAnything_dark.svg`）、`gearPlain_dark.svg`（`general/gearPlain_dark.svg`）、`statusDisabled_dark.svg`（`intellij.settingsSync.core.jar!icons/expui/statusDisabled_dark.svg`）；主题新增 `keyide.settings.menu-bg`（gray-30）与 `menu-border`（gray-40）。

- **取证**：CLion 2026.3.1 `intellij.platform.ide.impl.jar!idea/PlatformActions.xml` 的 `SettingsEntryPointGroup`（`RunAnything` / sep / `ShowSettings` / `ShowPlugins` / sep / `ChangeLaf` / `ChangeKeymap` / `ChangeView`）；`intellij.settingsSync.core.jar!intellij.settingsSync.core.xml` 在 `ShowPlugins` 后插入 `SettingsSyncSeparator` + `SettingsSyncStatusAction`（`Backup and Sync…` + 右对齐弱化状态 `关闭`，`SettingsSyncBundle.status.action.settings.sync.is.off=关闭`）；`SettingsEntryPointAction.java:214-219` 在 `ActionPlaces.MAIN_TOOLBAR` 末尾追加分隔线与 `CustomizeMainToolbarGroup`（`自定义主工具栏` → 子菜单箭头）；`SettingsEntryPointGroup.java` 对非 `NoDots` 项补 `…`；`$default.xml` 中 `RunAnything` 为 `ctrl control`（显示 `Ctrl Ctrl`）、`ShowSettings` 为 `Ctrl+Alt+S`。菜单面板按 `Popup.background=popup-bg=gray-30`、`Popup.borderColor=popup-border=gray-40`、`*.selectionBackground=selection-bg-active=blue-50`、首项预选（`preselect=true`）。
- **菜单内容（逐项对齐截图）**：200px 面板、圆角 8、4px 内边距、4px 项圆角、28px 行高、16px 图标槽；首项打开即选中（蓝底白字）。顺序：`运行任何内容…`（终端图标，右 `Ctrl Ctrl`）｜分隔线｜`设置…`（齿轮图标，右 `Ctrl+Alt+S`）｜`插件…`｜分隔线｜`Backup and Sync…`（禁用圆圈图标，右弱化 `关闭`）｜分隔线｜`主题…`｜`按键映射…`｜`视图模式…`｜分隔线｜`自定义主工具栏`（右 `>` 子菜单箭头）。共 8 项 + 4 分隔线，快捷键/状态/箭头与项均有 test id 与 aria-label。
- **交互**：齿轮按钮改派发 `ToggleSettingsEntryMenuAction`（`ShowSettingsAction` 保留给 `Ctrl+Alt+S`/命令面板/菜单）；菜单渲染在 `Workspace` 最上层 `deferred(anchored().position(gear_left, titlebar_height + 2).snap_to_window_with_margin(8))`；打开时记录并聚焦菜单，关闭恢复原焦点；鼠标悬停/↑↓切换选中（跳过分隔线），Enter 激活，Esc 关闭，点击菜单外关闭（齿轮按钮区域内的按下忽略由齿轮动作切换，避免关闭后又被外部点击重开），再次点齿轮切换关闭；`设置…` 关闭菜单后调用 `settings::open`，其余 7 项关闭菜单并 `Notification::info("<项名>尚未接入（占位）")`。
- **验证**：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo check`、`cargo test` 全绿：**平台 151 + 根包 258 = 409 passed**（新增 2 条菜单测试：8 项顺序/标签/分隔线/快捷键/状态/箭头/首项选中/↓ 跳分隔线/Esc/外部点击关闭；占位项点击关闭并通知；更新设置集成测试为齿轮→菜单→`设置…` 两步并断言点齿轮不直接开窗、单实例再触发仍为两步）。静态 catalog 35、装配 47、键位 18、候选 32 不变。
- **实机验证**（临时工程 + 临时 `KEYIDE_CONFIG_DIR`，`.scratch/p7-settings-menu*.png`）：点击主窗口齿轮，弹出与目标截图一致的菜单（`.scratch/p7-settings-menu.png`，局部 `.scratch/p7-settings-menu-crop.png`）；点击 `设置…` 后弹出 `设置 - keyide` 设置窗口；取消关闭设置窗后再次点齿轮打开菜单，再点齿轮菜单收起（`.scratch/p7-settings-menu-closed.png` 与打开态对比菜单区域变化）。
- **边界**：`主题…`/`按键映射…`/`视图模式…`/`运行任何内容…`/`插件…`/`Backup and Sync…`/`自定义主工具栏` 仅关闭菜单并弹占位通知，不展开二级菜单（`自定义主工具栏` 保留右箭头）；菜单项图标/快捷键/状态为静态文案，不随系统主题列表/按键映射实际值动态变化；菜单宽度固定 200px 且吸附窗口边距 8px（不越出窗口边缘）。

### P7.4 像素校正（2026-12-17 完成，提交 `32f6c50`）

用户反馈首版字体明显偏大、菜单里的设置齿轮图标不对；按 IntelliJ 新 UI 列表弹窗源码与本机 CLion 实测重新逐像素对齐：

- **字体与字号**：本机 CLion `options/other.xml` `NotRoamableUiSettings.fontSize=12.0`；中文 locale 下 `LafManagerImpl.useInterFont()` 因 `LANGUAGE_WITH_PACK_LIST` 为 false 回退系统字体，JBR 探针实测 `win.messagebox.font = Microsoft YaHei UI 12`（`w("运行任何内容…")=82`、`w("     Ctrl Ctrl")=64`、`w("Backup and Sync… 关闭")=137`）。菜单面板与项统一 `font_family("Microsoft YaHei UI")`、`text_size(px(12.))`，替代原先 13px。
- **几何（`PopupListElementRenderer` / `PopupUtil` / `GroupHeaderSeparator`）**：行高 `List.rowHeight=24`（原 28）；列表上下内边距 `Popup.Body.*InsetNo*=8`（原 4）；行外左右选中条缩进 8、圆角 `Popup.Selection.arc=8`→半径 4、高 24；行内左右内边距 8（合计距面板边 16），图标 16 + `ActionsList.icon.gap-2=4`（原 8）；快捷键右侧总留白 16；分隔线 `Popup.separatorInsets=4,8` → 1px 线 + 上下 4、左右 8（9px）；面板实测 **200×246**（1px 边框 ×2 + 上下 8×2 + 8×24 + 4×9）。子菜单项右内边距 0，16px 箭头盒贴选中条右缘；辅助文本 `Backup and Sync…` 的 `关闭` 由右侧列改为文本内联（HTML status，间隔 4px）。
- **颜色**：快捷键未选态与内联状态用新增 `keyide.settings.menu-secondary = gray-80 (#73767C)`（`*.acceleratorForeground = text-secondary`；`Popup.mnemonicForeground` 回退 `Component.infoForeground = text-secondary`）；正文与选中态用 `text = gray-130`（`*.selectionForeground = text-default`）；选中条仍 `row-selected-bg = blue-50`；`menu-bg/menu-border = gray-30/gray-40`。
- **图标**：`设置…` 从旧版粗齿轮 `gearPlain_dark.svg` 换成新 UI `expui/general/settings_dark.svg`（16px 描边齿轮，删除旧资源）；`自定义主工具栏` 箭头从 Lucide 14px 换成 CLion `chevronRight_dark.svg` 16px；`运行任何内容…` 仍为 `expui/general/runAnything_dark.svg`，`Backup and Sync…` 仍为 `icons/expui/statusDisabled_dark.svg`。
- **验证**：全量门禁全绿（**平台 151 + 根包 258 = 409 passed**）；菜单无头测试新增面板 200×246 与各行 24 高断言；实机重拍 `.scratch/p7-settings-menu.png` 与局部 `.scratch/p7-settings-menu-crop.png`（面板 y=42..287 高 246、选中蓝条 y=51..74 高 24，字体与齿轮图标对齐 CLion 截图）。

### 已知边界（P7）

- 占位页（除运行配置/调试适配器/测试命令与 `SETTINGS_PAGE_EP` 插件页外）仅展示说明与“尚未实现”提示，不提供真实设置项；根分组/子页文案取自 CLion 中文资源，个别仅登记的 provider 页以通用说明占位。
- pin 仅视觉占位，无 Float/Window 双模式或多项目设置窗口；帮助按钮不打开在线文档。
- 设置窗口标题固定 `设置 - keyide`（目标截图口径），不随产品显示名变化；主窗口 CLion 参考品牌/标题栏保持冻结。
- 搜索暂不接入 CLion SearchableOptions 内容命中高亮（Spotlight），仅按标题/说明/关键词/id 过滤与自动选中。
- 设置窗口内容为即时渲染，未实现 IntelliJ 页面级延迟加载与 60 秒后台 reset；当前树规模下无感。
- 设置入口菜单中除 `设置…` 外 7 项仅占位通知；`自定义主工具栏` 子菜单未展开，未随当前主题/按键映射生成动态条目标题；菜单面板宽度固定并吸附窗口内边缘。
