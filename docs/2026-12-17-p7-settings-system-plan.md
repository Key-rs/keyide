# P7 设置系统计划（CLion 分类树与设置窗口）

日期：2026-12-17
状态：进行中（P7.0 计划完成；P7.1/P7.2 待落地）

## 1. 目标与验收

P6.2 的设置 UI 是 `Dialog` 浮层内的三页列表（运行配置 / 调试适配器 / 测试命令 + 只读插件页），与 CLion 2026.3 的实际设置窗口存在结构性差距。P7 把设置系统对齐到 CLion 设置窗口：

1. **独立模态窗口**：标题 `设置 - keyide`（读取产品显示名），`WindowKind::Dialog` 挂在主窗口上；默认 1040×700、最小 900×700；关闭后主窗口恢复可用；单实例（再次触发 `ShowSettings` 只激活已有设置窗口）。
2. **完整分类树**：左侧顶部搜索框 + 可展开分类树。按 CLion 2026.3 实际注册（`<groupConfigurable>` + `<applicationConfigurable>` / `<projectConfigurable>` + provider）整理完整根分类、子分类与页面占位；根分组粗体、折叠箭头、缩进、蓝色选中行、hover、无命中空态。截图根列表口径：外观与行为、按键映射、编辑器、插件、版本控制、构建/执行/部署、语言和框架、MCP 服务器、工具、Backup and Sync、高级设置（有插件页时追加“其他设置”）。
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

- **窗口**：`settings::open` 通过 `gpui_kit::open_window` 打开 `WindowKind::Dialog` 独立窗口；`TitlebarOptions { title: Some("设置 - <产品名>"), appears_transparent: false }` 走原生标题栏；默认尺寸取 `theme::settings`（1040×700），最小 900×700，居中于主窗口；`SettingsWindowSlot(Option<AnyWindowHandle>)` Global 防重复打开；`open` 入口签名不变（仍由 `Workspace::on_show_settings` 调用）。
- **模块拆分**（单文件 ≤400 行，目标 ≤250）：
  - `settings/mod.rs`：`SettingsView` 状态、构造、`open`/窗口选项、输入订阅；
  - `settings/catalog.rs`：CLion 分类/页面静态目录（含中文标题、说明、关键词、占位/内置种类）与插件页合并；
  - `settings/tree.rs`：`TreeNode`/`NodeKind`、查找/路径/搜索匹配/首命中；
  - `settings/actions.rs`：选中/历史/展开/清搜索/侧栏/pin/帮助/Apply/OK/Cancel/Esc；
  - `settings/render.rs`：根布局、侧栏搜索与树、顶栏、页脚与按钮；
  - `settings/content.rs`：内容分发、总览页、占位页、空态；
  - `settings/forms.rs`：三个内置表单页 + 插件页 + 表单组件（原 `pages.rs` 拆出）；
  - `settings/drafts.rs`：草稿/解析/校验沿用；`settings/tests.rs`：无头测试。
- **树数据**：静态目录用 builder 函数构建 `Vec<TreeNode>`（约 190 节点）；所有节点 id 全局唯一（内置 `run/debug/test`、插件 `plugin:<id>` 保持不变）；空组不生成（`project` 占位不显示；`other` 仅在插件页存在时生成）；`MCP 服务器` 根组复用 `ai` 组子页。默认选中 `run`（保持 P6.2 首屏可用性），并展开其祖先分组。
- **搜索**：沿用 `InputState` + `InputEvent::Change` 订阅；按标题/说明/关键词/id 的 AND token 匹配；过滤时仅显示命中节点及祖先并自动展开；当前选中被过滤掉时自动落到首个命中页（不写历史）；清空搜索保留当前页。无命中时树显示空提示、右侧不渲染 `settings-title`、内容显示空态。
- **导航**：`history: Vec<String>` + `history_index`；行/链接/错误切页写历史，后退/前进清搜索并展开目标祖先；总览链接先清搜索再选中子页。
- **渲染**：根 `settings-root` 满窗 flex 列；左 `settings-sidebar`（宽 260，搜索面板 + 树滚动区，行 id `settings-page-<id>`、展开箭头 id `settings-toggle-<id>` 并 `stop_propagation`）；右顶 `settings-header`（icon + `settings-title`，右侧 `settings-back` / `settings-forward` / `settings-pin` / `settings-sidebar-toggle`）；内容滚动 `settings-scroll`；页脚 `settings-footer`（`settings-help` + `settings-message` + `settings-ok` / `settings-cancel` / `settings-apply`）。按钮顺序、id 变化会同步改测试与文档。
- **状态标记**：脏页在树行尾显示蓝点并让非选中行文字用链接蓝；校验失败页非选中时文字用错误红；切换页面清消息（错误状态保留到下一次成功应用或修正后重新应用）。`apply_all` 仍返回 `Result<(), (String, String)>`，页 id 不变。
- **主题令牌**：在现有 20 个 `keyide.settings.*` 基础上新增 `keyide.settings.link`（`text-link` = blue-100）与 `keyide.settings.link-hover`（blue-90）；如后续需要行高/缩进再加入，保持 `unread_keys` 守卫。
- **pin/帮助占位**：pin 只切换 `pinned` 与图标/aria-label（对应 CLion Float/Window 语义未实现，登记边界）；帮助按钮写页脚消息“帮助：设置文档尚未接入（占位）”，不打开外部链接。

## 4. 子切片

1. **P7.0 计划**：本文件 + PLAN §1.4 增 P7 行（P6.5 已完成保持）；无代码。
2. **P7.1 设置窗口与完整分类树**：新增设置窗口选项/单实例、`tree.rs`/`catalog.rs`（完整 CLion 分类与占位页）、新 `render.rs`/`content.rs`/`forms.rs`/`actions.rs`，迁移内置三页与插件页；新增链接令牌与 5 个图标资源；搜索过滤与总览/占位渲染；测试覆盖窗口几何/树/总览/搜索/持久化/校验。
3. **P7.2 交互细节**：后退/前进、展开/折叠、侧栏切换、pin、帮助、`确定/取消/应用(A)`（Apply 禁用态）、dirty/error 树标记、Esc 先清搜索再关窗、单实例激活；补齐无头测试与实机截图（`.scratch/p7-settings-*.png`）。
4. **P7.3 验收与文档**：全量门禁、实机验证记录、更新本文件状态/完成记录、PLAN §1.4/§5、CONVENTIONS 模块树/边界/决策记录；按代码/文档分开提交。

## 5. 风险与取舍

- **独立窗口的测试**：`gpui_kit::open_window` 从 `Workspace` 点击处理里异步建窗；无头测试需 `run_until_parked` 后从 `cx.windows()` 取新窗口句柄。单测仍可用 `cx.add_window_view(SettingsView::new)` 直接验证视图逻辑。
- **原生标题栏**：Windows 下由 DWM 按系统明暗绘制标题栏，不保证与 Islands Dark 完全同色；这是“独立窗口 + 标题 设置 - keyide”的直接实现，偏离记录为已知边界。
- **树规模**：约 190 节点全部自绘（非虚拟列表）；当前规模可接受，展开/搜索只渲染可见行。
- **pin**：模态窗口下无 Float/Window 双模式，pin 仅视觉占位；帮助仅页脚提示。均登记边界。

## 6. 完成记录

（待 P7.1/P7.2/P7.3 完成后补充。）
