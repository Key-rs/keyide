# P8 主窗口 UI 逐像素补齐计划（对标 CLion 2026.3 Islands）

日期：2026-12-17
状态：P8.1、P8.3、P8.2、P8.4a、P8.4b、P8.4c、P8.5 已完成（keyide 提交 `3bfdebd` + `24f489a` + P8.2 + P8.4a + P8.4b + P8.4c；PR longbridge/gpui-kit#4852 已合并为 main `6ae4b255`，本地 gpui-kit main 同步至 `f75c04d7`）；已知性能/局部空白问题留待后续专项处理，其余差异见 §4。

## 1. 对比取证

用户给出 CLion 2026.3 三张截图与 keyide 一张截图（均约 1384 宽；CLion 1384×991，keyide 1384×992），
并对照本机 CLion 安装包主题 `ManyIslandsDark.theme.json`、CLion 截图逐像素测量与 keyide 实机截图
`.scratch/p81c-main.png` / `.scratch/p81d-terminal.png`。CLion 截图分区/颜色（RGB）：

| 项 | CLion 2026.3 截图实测 | P8.1 前 keyide | P8.1 处理 |
| --- | --- | --- | --- |
| 窗口底色 | `#26282C` (38,40,44，`main-window-bg = gray-30`) | 面板间 1px 分隔线，无窗口底色缝 | dock/center/split 背景统一 `title_bar.background = #26282C` |
| 面板 Islands | 圆角半径约 10（`Island.arc = 20` 为直径）；横向间隙 4px（x492..495），纵向 4~5px；顶部/左右紧贴 41 宽竖条 | 方角、1px 描边贴在一起 | 侧/底 dock 加内缩 4px；每个标签组 `rounded(10)` + 反圆角 SVG 遮罩（GPUI `overflow_hidden` 只做矩形裁剪，无法直接圆角裁剪子树） |
| 面板头 | 高 41（`ToolWindow.Header.height`）；无下划线；底沿 hairline `#26282C`；多标签为 28 高圆角 chip，选中 `#26282C` + `#40434A` 描边，首 chip 距面板左 8；右侧 `⋮` `−`，右留 8 | 平铺文字标签、全高命中、无右侧动作 | 新增 `keyide.header.tab-*` 令牌（高 28 / 圆角 6 / 间距 4 / 内边距 6 / 左 8 / 选中 bg gray-30 / 边框 gray-50）；`⋮` 更多占位、`−` 调 `TabGroupContext::close` 关闭当前面板 |
| 状态栏 | 高 32（y959..990）、底色 `#26282C`、无顶描边；左 `图标 + test`、右 `齿轮 + Cargo Check` + 最右 16px 状态图标；文字/图标 gray-120、12px | 高度 32 但完全空白 | 左侧：活动文件时 `工程 > 相对路径` 面包屑，否则 VCS 分支（未就绪回退工程名）；右侧：16px `expui/general/settings_dark.svg` + `Cargo Check`，按截图预留最右 16px 状态槽（右内距 12 + 间距 15，使齿轮/文字落点对齐 x1242..1333）；`Workspace` 观察 editor/vcs 重画 |
| 终端面板 | 等宽字体（PowerShell/PS 提示行），状态信息行高约 31 + 1px 分隔线，输出行等宽，提示行亮色 | 无衬线 13px、黑色输入框、上下两条边线、底部提示行像表单 | 改 `JetBrains Mono` 13px；状态行 31 高 + 1px `gray-50` 底分隔；输出行 20 高；输入行无边框透明底、等宽 `cwd>` 提示，整行点击聚焦输入 |
| 左侧面板内标签栏 | 选中 `本地` chip 为蓝底 `#233558`（聚焦态），未聚焦 Run 面板 chip 为灰底 `#26282C` + `#40434A` | 无 chip | 选中 chip 使用非聚焦档 gray-30/gray-50（与 Run 面板截图一致）；聚焦态蓝底待后续按焦点实现 |

## 2. P8.1 已落地（提交 `3bfdebd`）

- **主题令牌**：`clion-islands-dark.json` 新增 `keyide.islands.gap=4`、`keyide.islands.radius=10`、`keyide.header.tab-height=28` / `tab-radius=6` / `tab-gap=4` / `tab-padding=6` / `tab-left=8` / `tab-selected-bg=tab-selected-bg-inactive` / `tab-selected-border=tab-selected-border-inactive`；`theme/resolve.rs` 的 `Chrome`/`Header` 结构、`KEYS` 与测试夹具同步，`unread_keys` 归零。
- **Islands 停靠区**：`dock/skin` 拆为 `mod.rs`（`KeyideDock`：dock 四周 4px 缝隙、dock/center/split 背景 `#26282C`）、`chrome.rs`（`KeyideTabGroup` 圆角组底与活动面板包装）、`chrome/header.rs`（面板头/标签 chip/动作/圆角反角遮罩/底线判定）、`chrome/tests.rs`；每个文件 <400 行。
- **圆角反角遮罩**：GPUI 的 `overflow_hidden` 是矩形裁剪，圆角由四角 10×10 SVG（`M0 0 H10 A10 10 0 0 0 0 10 Z` 等反圆角路径，填窗口底色）覆盖实现；无标题栏的编辑区分组四角由活动面板包装补齐。
- **面板头**：单标签仍按 `labelLeftRightInsets` 左缩进 12；多标签按 28 高 chip 横排（间距 4、内边距 6、首 chip 左 8），选中 chip 圆角 6、灰底灰边，未选中透明 hover；右侧 24×24 图标盒（`tab-height - tab-gap`）放 `moreVertical_dark.svg` 与 `minimize_dark.svg`，右留 8；`−` 点击调用 `TabGroupContext::close` 关闭当前面板，`⋮` 暂为占位。
- **状态栏**：`chrome/status_bar.rs` 填充左/右槽位；右侧 `Cargo Check` 保留 16px 最右槽位对齐 CLion；`Workspace::new` 观察 `WorkspaceSession.editor` / `vcs` 以便文件切换/分支就绪刷新；无头测试断言左右槽位垂直居中、右内距与 aria 文案。
- **终端面板**：`dock/terminal.rs` 改为 JetBrains Mono 13px、状态行 31 高 + `gray-50` 分隔、输出行 20 高、无边框输入行 + `cwd>` 提示，整行点击聚焦；保留 `terminal-status`/`terminal-output`/`terminal-input-row`/`terminal-stop` 测试 id 与全部行为。
- **验证**：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo check`、`cargo test` 全绿：**平台 151 + 根包 260 = 411 passed**；实机截图 `.scratch/p81c-main.png`（Islands 圆角/缝隙、chip 头、状态栏）、`.scratch/p81d-terminal.png`（终端）。

## 2.1 P8.3 底栏跨列（提交 `24f489a` + gpui-kit PR #4852，已合并 main `6ae4b255`）

- **上游改动（gpui-kit，PR #4852）**：从 `origin/main`（`b5f92946`，2026-12-17）拉分支 `feat/dock-bottom-spans-sides`，在 `gpui-base` 的 `DockArea` 上新增默认关闭的运行时开关：
  - `bottom_dock_spans_sides(&self) -> bool`（默认 `false`）；
  - `set_bottom_dock_spans_sides(&mut self, spans: bool, cx: &mut Context<Self>)`；
  - 开启后根 frame 由 `row[Left, column[Center, Bottom], Right]` 改为 `column[row[Left, Center, Right], Bottom]`；`center_frame` 仍承载中心区，底栏（含闭合条）横跨全宽；RTL、zoom、拖拽、缩放、布局树与 `DockAreaState` 持久化不变，开关不落盘；
  - 附带 base 无头测试（默认/开启几何、开关还原、dump 不变；底栏 resize/关闭/重开）、Dock story "Bottom dock spans sides" 选项、EN/zh-CN 文档。
  - 上游验证：`fmt --all -- --check`、`clippy -p gpui-base --features test-support --lib -- -D warnings`、`cargo test -p gpui-base --features test-support --lib dock::` 188 passed、`cargo test -p gpui-component --features test-support --lib dock::` 59 passed、`cargo check -p gpui-component-story --lib`。
- **keyide 接线**：`Workspace::new` 创建 `DockArea` 后调用 `dock_area.update(cx, |area, cx| area.set_bottom_dock_spans_sides(true, cx))`；`KeyideDock::render_dock` 原有左/右/底 4px 内缩自然让底栏横跨左右面板下方，左/右/中面板位于上方；新增 `src/workspace/tests.rs` 断言开关启用。
- **依赖说明**：keyide 的 `../../gpui-kit` path 依赖指向本地 gpui-kit `main`（已同步至 `f75c04d7`，含 PR #4852 合并提交 `6ae4b255`）。
- **验证**：keyide `fmt` / `clippy -D warnings` / `check` / `test` 全绿：**平台 151 + 根包 261 = 412 passed**；实机截图 `.scratch/p83-main.png`：底栏横跨 x41..1344（左中右面板下方），三块上方面板高度正常，底部圆角/4px 缝隙保留。

## 2.2 P8.2 纯视觉壳层补齐

- **顶部渐变底**：`theme::gradient::image` 生成 300 高整窗渐变图，由 `Workspace::render` 根容器铺 `#26282C` 底 + 左上角绝对定位渐变层；`chrome/title_bar.rs` 自绘颜色层改透明并去掉 40 高重复渐变；`chrome/rail.rs` 竖条与 `dock/skin/mod.rs` 的 dock frame/center/split 改透明，让 4px 缝隙和竖条顶部在 y<300 透出渐变；状态栏保持不透明 `#26282C`。
- **真圆角**：删除 `dock/skin` 四角实色反圆角 SVG 遮罩（`CORNER_*` / `corner_mask`）；`KeyideTabGroup::frame` 的 `bg(panel_background)+rounded(10)` 成为唯一圆角底，面板头带改透明、编辑区根/标签条透明，编辑部高亮主题的 `editor_background` / `editor_gutter_background` 也改为透明，使圆角处自然露出根渐变/根底色。
- **标题栏与运行态**：先按平台常量 `CustomHeader.HEADER_HEIGHT_NORMAL = 40` 保留 40 高（截图 y42 起面板的 2px 为截图像素/边框口径差异，未改令牌）；`title_bar` 新增 `running` 参数，`Workspace` 观察 `RunRuntime` 状态：空闲为空心绿 ▶ + 绿调试 + `⋮`，运行中为绿色实心重跑按钮（`RunWidget.runningBackground=green-80 #338555`）+ 绿调试 + 红色实心停止按钮（`stopBackground=red-80 #C54E58`）+ `⋮`；新增主题令牌 `running-background` / `stop-background` / `running-foreground`（解析器、KEYS、测试夹具同步）；从 CLion `intellij.platform.icons.jar` 逐字节提取 `expui/run/rerun_dark.svg`、`expui/run/stop_dark.svg`。
- **状态栏最右图标**：从 CLion 同 jar 提取 `expui/status/success_dark.svg`（`src/assets/icons/success_dark.svg`），`chrome/status_bar.rs` 把原 16px 空槽替换为多色 `img` 图标，保持 `Cargo Check` 齿轮/文字坐标不变；新增 `status-bar-status-icon` 测试 id 与 16×16 断言。
- **验证**：实机截图 `.scratch/p82-main.png`（左竖条与面板缝隙顶部可见渐变、面板四角无实色补丁、状态栏图标就位）；门禁全绿：**平台 151 + 根包 263 = 414 passed**；`theme/gradient.rs` 新增整高渐变淡出单测。

## 2.3 P8.4a 工具窗双组模型

- **CLion 源码口径**：`WindowInfoImpl.kt` 的 `anchor/order/side_tool(isSplit)/weight/sideWeight/visible`；`defaultToolWindowlayoutProvider.kt` V2 左侧 Project（主组）+ Structure（`isSplit=true`）；`ToolWindowDropArea.kt` 的目标区两半与 `ToolWindowPane.kt` 的 splitter 语义。P8.4a 先落数据/布局层，拖放留 P8.4b。
- **状态与布局**：新增 `src/dock/tool_windows.rs`：`ToolWindowState { name, anchor, order, is_split, visible }`、`default_states`、`group_contributions`、`install_default_hidden`、`show_in_group`、`hidden_from_area`；全局隐藏集合 `HiddenToolWindows` 由各面板 `BasePanel::visible` 读取（无全局时默认可见，无头夹具行为不变）。`dock/layout.rs` 按每边主组 + split 组构建：左侧 `v_split[project/commit/pull-requests, structure]` 两组同时显示 `project` 与 `structure`；底部 primary 同时装 `build/terminal/problems/run/debug/diff`，默认可见 `build`；右侧 primary 同时装 `notifications/database/python-console/rust/targets`，默认可见 `targets`；空侧（minimal）跳过。
- **占位工具窗与图标**：`plugins/platform.rs` 新增 `database`（`intellij.database.jar!icons/expui/database_dark.svg`）、`python-console`（`intellij.python.community.impl.jar!icons/.../pythonConsoleToolWindow@20x20_dark.svg`）、`rust`（复用 `intellij-rust` 同字节 `rust@20x20_dark.svg`）；CMake `targets` 保留为普通工具窗，右竖条 order 调整到 4，后续 P8.4b 可自由拖走。
- **切换与隐藏**：竖条点击 `FocusToolWindow` 改走 `click_semantics(shown) -> Hide/Show`；`locator::reveal` 用 `show_in_group` 隐藏同组其他窗口并 `select_panel`；`locator::hide` 仅隐藏并保留竖条按钮；面板头 `−` 改派发新动作 `HideToolWindow(PanelName)`，由 `Workspace` 隐藏当前工具窗口。
- **持久化**：`LAYOUT_VERSION` 抬到 2；新增 `tool-window-hidden` 存档（`HiddenFile { version, hidden }`）与 `persistence::load_in/save_in/load_hidden_in/save_hidden_in(config_dir, ...)`；`Workspace` 改用当前 `Application::config_dir()`（不再误读真实 APPDATA），测试根装配 `init_with_plugins` 使用独立临时配置目录避免旧存档干扰。
- **验证**：实机截图 `.scratch/p84a-main.png`：左侧项目 + 结构上下两组同时显示、底部 Build、右侧 5 枚竖条图标；新增 `tool_windows`/`persistence`/`workspace` 无头断言（默认可见/隐藏、split 结构、切换到 commit 后 project 自动隐藏且 structure 保持、hide/reveal 往返）。门禁全绿：**平台 151 + 根包 267 = 418 passed**。

## 2.4 P8.4b 工具窗拖拽与跨区放置

- **可变布局状态**：`tool_windows.rs` 新增全局 `ToolWindowLayout { entries: Vec<ToolWindowState> }`（`name/anchor/order/is_split/visible`），`install_default_layout`/`restore_layout`/`group_entries`/`rail_slots`/`show_in_group`/`apply_move`/`move_tool_window`/`layout_from_area`；`anchor_of`/`is_split` 供 locator 与布局构建器读取。纯 `apply_move(entries, name, target_anchor, insert_order, target_split)` 负责换边、换组、组内插序、重排 order、目标组只显示新窗口并隐藏旧窗口。
- **持久化**：`tool-window-layout` 存档（`ToolWindowLayoutFile { version, entries: Vec<SavedToolWindowState> }`）取代原 hidden 集合；`Workspace` 保存/恢复该状态，旧存档或缺失时从 DockArea 活动面板推导；`layout::rebuild` 按状态重建三块侧栏并保留原 dock 尺寸。
- **拖拽源**：竖条按钮（`rail.rs` 的 `rail-cell` `.on_drag`）与单工具窗 header 整带（`header.rs`）携带 `ToolWindowDrag { name }`，预览为 `ToolWindowDragPreview`（CLion 式小标题牌）。
- **放置目标与反馈**：新增 `dock/dnd.rs`：`rail_drop_target` 把竖条沿 Y 轴分两半（上半主组 `is_split=false`、下半 split 组 `is_split=true`）并按 40px 行高估算插入顺序；`pane_drop_target` 按 `ToolWindowDropArea` 两半语义（左右边按 Y、底部按 X）决定主组/split 组；`DragFeedback` 全局记录目标与光标位置，`Workspace` 画 `tool-window-drop-tooltip`（移动到 左上方/左下方/右侧/底部…），竖条与面板边缘画蓝色 drop 指示；`commit_move` 更新状态并调用 `layout::rebuild`，触发 `LayoutChanged` 自动落盘。
- **验证**：实机用鼠标拖拽把「结构」竖条按钮从左竖条拖到右竖条下半区，生成 `p84b-drag.png`，配置落盘显示 `structure` 已变为 `anchor=right, is_split=true, visible=true`，左侧原 split 组不再占位；新增 `dnd` 纯逻辑/无头测试、`tool_windows::apply_move` 单测与 workspace 跨区移动重建测试。门禁全绿：**平台 151 + 根包 273 = 424 passed**。

## 2.5 P8.4c 焦点态蓝底、恢复默认布局与拖拽收尾

- **焦点态蓝色令牌**：`Header` 新增 `tab_selected_bg_focused=tab-selected-bg-active`（blue-40 `#233558`）/ `tab_selected_border_focused=tab-selected-border-active`（blue-60 `#2E4D89`），`Stripe` 新增 `focused_bg=blue-80`（`#3871E1`，`toolbar-selected-bg-active`）；`theme/resolve.rs`、`clion-islands-dark.json`、测试夹具与断言同步。
- **焦点态渲染**：`header.rs::tab` 按组内面板 `focus_handle.contains_focused(window, cx)` 在聚焦时用蓝底/蓝边 chip，未聚焦用灰底；`locator::is_focused` 判定聚焦工具窗，`rail.rs::cell` 在已显示且聚焦时画 `#3871E1` 蓝块，仅显示未聚焦保持灰块；`locator::reveal` 选中后调用 `window.focus(&panel.focus_handle(cx), cx)`。
- **恢复默认布局**：新增 `dock::ResetToolWindowLayoutAction`，目录条目 `ResetToolWindowLayout`（「恢复默认布局」，MainMenu + ActionSearch）并挂到窗口组末尾（前有分隔线）；`Workspace::on_reset_tool_window_layout` 调 `layout::apply_default(&dock_area, window.bounds().size, window, cx)`，重置工具窗状态/侧栏/大小并触发落盘；命令列表/搜索/树/面板计数测试同步。
- **拖拽收尾**：左/右竖条顶层 section 撑满高度（`flex_1`），整条竖条都可作为落点；竖条 drop 指示按目标组/插入顺序计算精确 Y 偏移（含分隔线高度）；`chrome.rs` 面板 drop 高亮与 `dnd::tooltip` 保留。
- **验证**：实机点击项目树后左竖条项目图标显示 `#3871E1` 聚焦蓝块（`.scratch/p84c-main.png`）；新增 reset action 的 workspace 无头回归（拖走结构后恢复默认布局回到左侧 split）；门禁全绿：**平台 151 + 根包 273 = 424 passed**。

## 2.6 空编辑区快捷键提示

- **来源**：参考图 `pasted-image-7.png`（1773×1005，背景 `#191A1C`）+ 平台 `EditorEmptyTextPainter.java` / `DefaultEditorEmptyTextProvider.kt`；用户确认只做展示，六行快捷键动作可后续再接。
- **文案与配色**：`EditorPanel::render` 在 `active_editor` 为空时于 `editor-content` 内渲染 `editor-empty-hint` 提示块：`随处搜索 Shift Shift` / `项目视图 Alt+1` / `转到文件 Ctrl+Shift+N` / `最近的文件 Ctrl+E` / `导航栏 Alt+Home` / `将文件拖放到此处以打开`。动作文案色 `Label.infoForeground` → `text-secondary = gray-80 #73767C`（参考图像素核心值 RGB 115,118,124）；快捷键色 `Shortcut.foreground` → `text-muted = gray-100 #9FA2A8`（核心值 159,162,168）。
- **令牌与几何**：`theme` 新增 `keyide.editor.empty-hint-font-size=16`（`JBUI.Fonts.label(16f)`）、`empty-hint-line-pitch=39`（`withLineSpacing(1.8f)`；参考图六行行顶 y360/400/438/477/517/555，间隔恒 39）、`empty-hint-gap=8`（动作与快捷键两空格）、`empty-hint-baseline-lift=24`（GPUI 行盒基线折回 0.375 锚点）、`empty-hint-label-foreground`、`empty-hint-shortcut-foreground`；`Editor` 结构、`KEYS` 守卫、夹具与主题测试同步。
- **定位**：提示块绝对定位铺满内容区宽度、水平居中；首行基线取内容高度 × `EditorEmptyTextPainter.heightRatio()` 0.375（参考图首行墨顶 360/1005 = 35.8%，实机 1384×992 窗口六行墨顶 y276/316/354/393/433/471，比例/行距与参考图逐项一致）。
- **验证**：新增无头测试 `the_empty_editor_shows_the_six_centered_shortcut_hints`（六行存在、行高/行距/左对齐符合令牌，打开文件后提示隐藏）；实机截图 `.scratch/empty-hint-live.png`；门禁全绿 **平台 151 + 根包 280 = 431 passed**。

## 2.7 工具窗自由拖拽修复（2026-12-17 用户反馈）

- **根因**：GPUI 的 `on_drag_move` 监听器挂在整帧的鼠标监听表里，拖拽期间每次移动会调用**所有**注册了该监听的元素，而不只指针下那个。右侧竖条 section 在组件树里位于 dock 区域之后，即使指针已经移到左面板/底面板，它的回调仍会用 `anchor=Right` 和光标 y 重新计算 `DropTarget` 覆盖 `dnd::feedback`，于是任何拖拽落点都被记成右侧主组（按 y 算 order），项目移到右侧后再拖到别处看起来完全不动。
- **修复**：`dnd.rs` 新增 `update_rail_feedback` / `update_pane_feedback`，先校验 `drag.bounds.contains(&position)` 才计算并写入 feedback；`chrome/rail.rs` 与 `dock/skin/chrome.rs` 改用这两个入口。`Workspace` 根节点新增 `on_drag_move<ToolWindowDrag>` 调 `clear_stale_feedback`（指针落在编辑区/标题栏等无效区域时按位置清掉残留高亮）与 `on_drop` 清理 feedback。提示文案改为 左上方 / 左下方 / 右上方 / 右下方 / 底部左侧 / 底部右侧。
- **侧栏开合同步**：`layout.rs` 新增 `sync_dock_open`，`apply_default` 与 `rebuild` 后按 `is_empty` 同步 dock 开关：把某侧最后一块可见面板拖走会收起空侧栏；把面板拖回原本收起的侧栏（竖条/面板落点）会自动 `toggle_dock` 展开。
- **验证**：实机连续四步拖放通过：项目左竖条→右面板（Right primary）→ 项目右竖条→左面板上半（Left primary，右栏空后自动关闭）→ 结构左竖条→底面板左半（Bottom primary）→ 结构底部 header→右竖条上半（Right primary，右栏自动重开、底栏空后关闭）；`KEYIDE_DEBUG` 日志逐次命中 `commit move` / `sync dock open`。新增无头回归 `drag_feedback_ignores_regions_not_under_the_pointer`（源竖条 bounds 外不覆盖已有左目标）与拖空侧栏关闭后拖入重新展开断言。门禁全绿 **平台 151 + 根包 281 = 432 passed**。
- **底部竖条图标分区（2026-12-18 用户截图反馈）**：平台 `ToolWindowPaneNewButtonManager.getStripeFor(BOTTOM, isSplit)` 为 `isSplit ? right : left`。此前 `rail.rs` 把 Bottom anchor 的全部图标（含 split 组的数据库）都放进左竖条底部，右竖条底部为空；现将 `slots_in_group` 按 split 拆开：左竖条下组只画 Bottom 主组（build/terminal/problems），右竖条下组只画 Bottom split 组（数据库等，紧贴右下角），两个分组各自使用固定 split 的落点（`update_rail_section_feedback` + `fixed_rail_drop_target`）与独立高亮指示，不画分隔线；右竖条底部为空时 section 高度为 0，仍可把模块拖到底面板右半创建首个 split 组。实机把数据库拖到下方右半后：左竖条底仅 build/terminal/problems，数据库图标出现在右下角（`.scratch/bottom-stripe-fixed.png`）；新增单测 `bottom_primary_and_split_buttons_go_to_opposite_stripes`。门禁全绿 **平台 151 + 根包 282 = 433 passed**。

## 2.8 P8.5 拖拽预览逐像素对齐（2026-12-18 用户反馈）

- **依据**：CLion `ToolWindowDragHelper`（目标区域高亮、缩略图与 tooltip 定位/文案）、`AbstractDroppableStripe.paintComponent`（竖条分隔线与 30×30 占位框/虚线）、`SquareStripeButtonLook.paintDraggingButton` 与用户三张参考图（`.scratch/ref-drop-a.png` / `ref-drop-b.png` / `ref-rail.png`）。
- **区域预览**：`KeyideTabGroup::frame` 用 `ElementExt::on_prepaint` 把每组真实窗口 bounds 记入 `dnd::record_group_bounds`（按 `(placement, split)` 存）；`dnd::target_bounds` 在双组存在时直接取目标组 bounds，仅单组时按轴切一半；`Workspace` 根在 tooltip 之前铺无 hitbox 的 `ToolWindow.DragAndDrop.areaBackground` `#366ACF4D` 矩形，旧 `settings.link` 1px 边框高亮删除。实测叠在 `#191A1C` 上为 `(34,50,82)`（理论 `(33.76,50.16,82.06)`）。
- **竖条预览**：新增 `Slot::DropPlaceholder`，按目标主/split 组与 `order` 插入槽位序列；分隔线仍为 24×1 并在 11px 槽居中，拖拽态读 `ToolWindow.Stripe.DragAndDrop.separatorColor`（blue-80 `#3871E1`）；占位块 30×30 圆角 6 填充 `#3671E580`。侧边竖条（非底部固定分区）补 1px 方框虚线：照 `BasicStroke(1f, CAP_SQUARE, ..., floatArrayOf(4f, 4f))` 实测像素落成 5px 实段/3px 间隔，从填充块 `(left+1, top)` 起笔；GPUI `border_dashed` 在当前窗口后端不落任何像素，故改由 1px div 逐段铺。底部固定分区只画圆角填充不画虚线（与参考图 2 一致）。文件拆出 `chrome/rail/drop.rs` 与 `chrome/rail/tests.rs`，`rail.rs` 334 行。
- **图标预览与 HelpTooltip**：`ToolWindowDragPreview` 从旧文字牌改为 30×30 圆角 6 背景 `buttonFloatingBackground` gray-50 `#40434A` + 居中 20px 图标（前景按参考图像素反推 `#C3C5CB`），整层 `THUMB_OPACITY=0.85`；`on_drag` 记录 `cursor_offset`，tooltip 以缩略图 bounds 定位：左侧类目标放预览右侧 +10，其余放预览左侧 -10-width，y 与预览垂直居中；样式 104×34 / 圆角 4 / `#33353B` / `#D1D3D9` / 12px Microsoft YaHei UI；文案改为 `移至 左侧 顶部` / `左侧 底部` / `右侧 顶部` / `右侧 底部` / `底部 左侧` / `底部 右侧`。实测文字 bbox 79×11（参考 80×11），间距 10px 与垂直居中逐像素一致。
- **双组落点**：`placement_and_split`（从 `header.rs` 移到 `chrome.rs`）按 `PaneRef::Split` 子节点下标判 `0 = 主组 / >0 = split 组`；`update_pane_feedback` 双组时保留所在组身份，仅单组时按面板半区决定 `is_split`；`dnd` 拆为 `dnd.rs` + `geometry.rs` + `preview.rs`。
- **验证**：新增/更新测试：`drop_labels_match_clion_move_targets`、`region_bounds_follow_existing_groups_or_split_single_group`、`drop_preview_inserts_placeholder_at_target_order_and_keeps_separator` 与主题 `the_shipped_theme_lands_on_the_clion_drag_preview_tokens`。实机（独立 `CARGO_TARGET_DIR` + 隔离配置）验证右面板上/下半区、左右双组面板、左右竖条分区、底部左右半区与 header/rail 拖拽源，截图 `.scratch/verify-rail-right-top.png` / `verify-pane-right-bottom.png` / `verify-left-primary.png` / `verify-left-split.png` / `verify-bottom-left.png` / `verify-final-drag.png`。门禁全绿 **平台 151 + 根包 285 = 436 passed**。

## 2.9 标题栏窗口三键修复（2026-12-18 用户反馈）

- **现象与根因**：① 右簇里窗口按钮外层 `div().ml(controls_gap)` 没有 `.h_full()`，窗口按钮 `.h_full()` 百分比高度退化成内容高度，hover/pressed 底盒只有 16px 高而不是 47×40 全栏高；② 窗口图标误用工具栏图标前景 `bar.icon`（#C3C5CB），参考图实测最小化/最大化峰值纯白 255、关闭 243（45° 1px 线抗锯齿），应单独用白色前景；③ 功能上，自定义按钮嵌在 kit `TitleBar` 的 `#bar` 内，`#bar` 的 `WindowControlArea::Drag` hitbox 先插入 `window_control_hitboxes`，WM_NCHITTEST 命中列表先查到 Drag 返回 HTCAPTION；同时按钮的 `on_mouse_down` 调 `window.prevent_default()` + `cx.stop_propagation()`，GPUI Windows 把 WM_NCLBUTTONDOWN 当作已处理直接返回 `Some(0)`，既不设置 `nc_button_pressed` 也不交给系统，三键全部失效。
- **修复**：`title_bar.rs` 右簇窗口按钮外层补 `.h_full().flex()`；`widgets.rs` 的 `window_button` 在 Windows 端改为 `.occlude().window_control_area(area)`，让按钮 hitbox 遮挡父级 Drag 并在 `mouse_hit_test.ids` 只剩按钮自身，同时不在 Windows 挂 `on_mouse_down`；非 Windows 保留 `on_mouse_down` + `on_click` 调 `minimize_window/zoom_window/remove_window`。新增 `keyide.title-bar.window-foreground = icon-over-accent`（#FFFFFF）与 `_note.titlebar.window-controls`，`TitleBar::window_foreground` 字段/KEYS/夹具/主题测试同步。
- **验证**：无头标题栏测试补三键 47×40、贴边顺序与整高断言；实机（独立 `CARGO_TARGET_DIR` + 隔离配置）点验：hover 底盒宽 47 高 40 全栏、图标峰值 255；点击最大化 `IsZoomed=1` 且窗口矩形 (-8,-8,1880,1088)、图标切 `restore_dark`；再点还原回 (184,-4,1584,996)；点最小化 `IsIconic=1`；点关闭窗口销毁、进程退出。截图 `.scratch/win-test-hover.png` / `.scratch/win-fixed-maximized.png`。门禁全绿 **平台 151 + 根包 285 = 436 passed**。

## 2.10 撤回 gpui-kit PR #4856（2026-12-18 复核）

评审要求真实 app 能观察到 `cx.notify()` 的一帧约束延迟才保留新的 1.0 公开 API。将 keyide `locator::reveal/hide` 的 `refresh_panels` 换回 `cx.notify()` 后全量测试通过，新增 `revealing_a_hidden_tool_window_repaints_in_the_same_frame` 验证隐藏/恢复 `structure` 拆分面板首帧即重绘出面板头，未复现可见空白或 split flicker；因此撤回 gpui-kit PR #4856 并把 `gpui-kit` 工作分支复位到 PR #4852 头 `8c959574`；随后 PR #4852 合入 main（`6ae4b255`），本地 gpui-kit main 已同步至 `f75c04d7`。门禁全绿 **平台 151 + 根包 286 = 437 passed**。


## 3. 验收口径

- 主窗口默认布局（无工程配置）出现：`#26282C` 窗口底 + 4px 缝 + 10px 圆角面板；左/右/底 dock 与中心编辑区均无方角漏出。
- 面板头：多标签 chip 几何（x=面板左+8、高 28、间距 4、选中灰底灰边）与 `⋮`/`−`（右留 8、24×24、点击 `−` 关闭面板）；单标签标题左缩进 12。
- 状态栏：左分支/面包屑、右 `Cargo Check`（12px、gray-120、齿轮 16、最右 16px 槽），高度 32、无顶描边。
- 终端：JetBrains Mono、31 高分隔行、20 高输出行、无边框输入行可点击聚焦、回车执行内建 `cd` 仍通过。

## 4. 仍未补齐的差异（后续 P8.2+）

1. **底栏跨列布局（结构性）**：✅ P8.3 已完成（gpui-kit PR #4852 / keyide `24f489a`），见 §2.1；原差异为 CLion 底栏横跨 `x41..1343` 而旧 gpui-base 把 Bottom 放进 `center_frame`。
2. **顶部渐变底**：✅ P8.2 已完成（见 §2.2）。
3. **标题栏**：✅ P8.2 已完成（保持 40 高；运行态重跑/停止按钮与最右状态栏图标已落地，见 §2.2）；截图 y42 起面板的 2px 口径差待后续若做整窗逐像素复核再确认。
4. **右边缘竖条与工具窗自由拖拽**：✅ P8.4a/P8.4b/P8.4c/P8.5 已完成（右竖条占位图标、主组 + split 双组、竖条切换/隐藏、竖条/header 拖拽与竖条/面板落点、跨区移动与 `tool-window-layout` 持久化、焦点蓝块/蓝 chip、恢复默认布局）；拖拽预览已按 §2.8 对齐 CLion（`#366ACF4D` 区域填充、30×30 虚线占位块、24×1 蓝色分隔线、30×30 图标缩略图、HelpTooltip 定位/样式/文案）。
8. **已修复的两个回归（2026-12-17 用户反馈）**：
   - **拖动窗口卡顿**：P8.2 把 300 高的根渐变图放进 `Workspace::render`，每帧重新跑 Floyd–Steinberg 抖动并编码 697×300 PNG；现改为按主题令牌缓存在 `Workspace.gradient_cache`（相同颜色/尺寸直接复用同一 `Arc<Image>`，换主题才重算），同时 `tool_windows::anchor_of/is_split` 改直接查全局状态避免每次竖条渲染克隆全部条目。修复后无头测试套件根包耗时 3.5s → 1.16s；实机 120 次窗口移动 debug CPU 约 11.3ms/次。
   - **树行距随面板高度变化**：`dock/tree.rs` 的项目树行与 `structure/commit/run/debug/diff/targets` 的固定高行放在 `flex_col` 里但未设 `flex_none()`，面板变矮（结构窗展开）时 flex-shrink 把 24 高行压扁成更密间距、结构收起又回弹成稀疏；全部列表行补 `.flex_none()`，新增 workspace 无头测试断言结构展开/收起两态下 `tree-row` 高度与间距恒为 24。
   - **图标快速连点后失效 + 底部栏隐藏后点不开 + 隐藏工具窗留下大块空白**：三个叠加原因——① `Panel::visible` 依赖外部状态，切换可见性后若 `active_ix` 未变，`select_panel` 不会通知 TabGroup，分组不重绘；② 隐藏某边最后一块工具窗后 dock 仍保持打开占位；③ `reveal` 会把焦点移到面板，面板被隐藏/关闭后该 `FocusHandle` 脱离渲染帧但仍是 `window.focus`，竖条按钮 `on_click` 调 `Window::dispatch_action` 时查不到可派发节点而静默丢动作，所以快速连点几次或隐藏底栏/结构后永远点不开。修复：gpui-kit 新增 `DockArea::refresh_panels`（本地提交 `4c00c1dc`，PR #4852 分支）重新同步分组与约束；`locator::reveal/hide` 改后调用它；`locator::hide` 在该边 `is_empty` 时 `toggle_dock` 关闭 dock 释放空间，并在隐藏前若焦点在该面板内则恢复到可见 fallback 面板或 `DockArea` 焦点句柄；`Workspace::new` 调 `DockSkin::set_collapsed_tab_bar_visible(false)` 让关闭的底栏不保留 29px 折叠条。诊断：新增 `src/debug_log.rs`，`KEYIDE_DEBUG=1` 时把竖条点击（含当前焦点是否仍在渲染帧）、`FocusToolWindow` 到达、`reveal/hide` 前后焦点与布局变化写 stderr 和 `<config>/debug.log`（`KEYIDE_DEBUG_LOG` 可覆盖路径）。回归：`rapid_repeated_tool_window_toggles_keep_working` 连续 8 轮交替开关结构/底栏并断言焦点始终在渲染帧内；`hiding_and_revealing...` 断言隐藏结构仍显示项目树、隐藏项目/底栏后 dock 关闭、树行消失且中心编辑区吃掉空出的宽高、重新显示后恢复；实机 10 次快速连点结构与底栏均保持交替，header `−` 隐藏底部栏后可正常从竖条重开（日志逐次命中 `rail click`/`FocusToolWindow`/`hide|reveal done`）。门禁全绿 **平台 151 + 根包 277 = 428 passed**。
   - **拖动/换位几次后再次失效 + 拖空侧栏留白（2026-12-17 用户反馈）**：`layout::rebuild` 每次拖放都调用 `panels::handle` 重新创建所有分组面板实体，原聚焦面板（如项目树）被销毁后其 `FocusHandle` 脱离渲染帧，之后竖条点击的 `Window::dispatch_action` 再次被静默丢弃；同时把某侧最后一块可见工具窗拖走后该侧 dock 仍保持打开并留下空面板。修复：`layout.rs` 新增 `collect_views`/`view_for`，`apply_default`/`rebuild` 按名字复用已有 `Arc<dyn BasePanelView>`（保留焦点句柄与面板内部状态）；`locator::focused_tool_window`/`refocus_if_hidden` 在原聚焦面板被换位隐藏时把焦点交回 `DockArea` 句柄；`rebuild` 末尾对 `is_empty` 的侧栏调用 `toggle_dock` 关闭释放空间；诊断日志补充 `commit move`、`focus fallback after layout change`、`rebuild closes empty dock`。回归新增：拖拽后 project 面板 id 不变、焦点仍在渲染帧、后续 `FocusToolWindow(build)` 正常派发；拖动结构覆盖右侧聚焦的 targets 后焦点交回停靠区且竖条动作正常；把左栏最后可见面板拖走后左 dock 关闭。实机验证：点击项目树聚焦 → 拖结构到右侧 → 底栏开关 → 拖项目到右侧关闭空左栏 → 底栏仍可反复开关。门禁全绿 **平台 151 + 根包 279 = 430 passed**。
5. **左边缘竖条与面板分组**：CLion 左侧为独立工具窗口（每枚竖条按钮一个工具窗，Project 单独标题、`⋯`）；keyide 将 `项目/结构/提交/拉取请求` 塞进同一标签组。另缺 CLion 的运行/调试/Coverage 等占位工具窗及激活焦点蓝底区分（当前选中格仅按“可见”高亮）。
6. **编辑区/占位**：✅ 无文件打开时的居中六行快捷键提示已按 CLion `EditorEmptyTextPainter` 补齐（见 §2.6）；提示仅做展示，快捷键动作未接入（用户明确功能可后续再做）。CLion 有编辑区标签条（`main.rs`/`test`）或 AI 聊天面板（本阶段不属于平台 UI 范围，不做 AI 会话功能）。
7. **占位内容**：`目标` 面板的 CMake 提示、构建面板占位、以及 AI/数据库/Python/Rust 等未实现工具窗仍为占位/未呈现；后续按“未实现可占位”补壳层。
