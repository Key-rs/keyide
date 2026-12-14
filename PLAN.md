# keyide 构建计划

用 gpui-kit 重写用户在用的 CLion。本文件是**做什么、按什么顺序做、做到什么程度算完**的唯一出处；
怎么写代码（分层、命名、错误处理、提交门槛）在 [CONVENTIONS.md](CONVENTIONS.md)。

改范围先改这里，再改代码。里程碑状态每完成一项当场更新，不留"回头再补"。

## 1. 目标与边界

- 目标：一台机器上跑得动的 C/C++ IDE 外壳——停靠布局、工具窗口、编辑器区、工程模型、插件宿主。
- 第一版**不做**：多人协作、远程开发、vim/emacs 输入方案、主题市场。
- 判断"该不该做"的标准：CLion 里每天真的会用的东西才进第一版。

## 2. 参照来源与许可边界

**布局的唯一出处是用户屏幕上的 CLion（2026-12-14 定）。** 凡本文件与 CLion 实际界面冲突，以 CLion 为准改本文件。

| 层 | 参照物 | 搬什么 | 能搬代码吗 |
| --- | --- | --- | --- |
| **界面布局** | 用户本机的 CLion 窗口（截图 + 实测尺寸） | 区域划分与位置：标题栏内容、左/右/底边缘的工具窗口竖条、项目树表头与节点样式、编辑器标签条、底部运行控制台、状态栏左右两侧、通知气泡的落点 | ❌ 布局可照做；**图标美术与吉祥物不能提取**，用 gpui-kit 的 Lucide 目录找等价物 |
| 交互概念 | IntelliJ Platform 的面板叫法、keymap、配色方案 | 工具窗口语义、快捷键（Alt+1 / Alt+7 / Alt+F12）、面板命名 | ❌ Kotlin+Swing，只可参考概念 |
| 实现写法 | gpui-kit `examples/dock/src/main.rs`、`crates/story/src/stories/dock_story.rs` | 逐行参照：`DockSkin::dock_area` 建区、`set_center`/`set_dock`/`set_dock_size`、`panel_handle` + 名称注册、布局 JSON 持久化、浮层与通知 | ✅ 同语言同库，Apache-2.0 |
| 结构参考 | OpenIDEA `src/workbench/*`（本机克隆 `programs/_openidea_sdk`） | 降级为次要参考：只在 CLion 看不到的内部结构（面板注册表、插件 ABI、工程色算法）上参考它的做法 | ❌ React+TS，落不进 Rust GPUI |

一句话：**布局照 CLion，代码写 gpui-kit，OpenIDEA 只当内部结构的旁证。** 没有一行从外部 IDE 源码搬过来。

### 2.1 CLion 布局对照清单（M3 起的验收基准）

从用户 2026-12-14 的截图逐区读出来的。分区独立可测，标 ⚠ 的是截图读不确切、需要用户核对的项。

| 区域 | CLion 实际内容 | keyide 现状 |
| --- | --- | --- |
| 标题栏左 | CLion 图标 → `工程名 ▾` → `分支 ▾` | 只有一块占位文本 |
| 标题栏右 | `dev ▾`(构建 profile) → `运行配置 ▾` → 运行 / 调试 / 停止 → `⋮` → 搜索 → 设置 → 窗口按钮 | 全无 |
| **左边缘竖条·上组** | 实测 6 个元素：`folder`(选中态) / `commit` / `changes` / 一条短分隔线 / `project-tree` / `⋯` | ✅ `chrome::rail` 已画（gpui-kit 不提供边缘竖条，只能自写）。**内容缺**：只挂了项目、结构两块，分隔线与 `⋯` 未画 |
| **左边缘竖条·下组** | 实测 7 个：`run` / 事件日志(四横线) / `build`(锤子) / `coverage`(六边形) / `terminal` / `problems`(!) / `dependencies`，**贴状态栏上沿对齐** | ✅ 下组已并入左竖条（不是独立整行）。**内容缺**：只有 build、terminal 两枚 |
| **右边缘竖条** | 实测 4 个：`notifications`(铃铛+蓝点徽标) / `database` / Python / 一枚圆形 `R` 标志（未确认）。只有上组，无下组 | ✅ 已画，挂了 Targets 一枚。铃铛的**徽标点**是竖条按钮的一种状态，M4 要接 |
| 左侧工具窗 | 表头 `项目 ▾`；根节点后跟灰色完整路径；节点含 `外部库`、`临时文件和控制台` | 占位面板，无树 |
| 编辑器区 | 标签条（带 ✕）、行号、声明上方的 `N 个用法` inlay hint | 占位面板 |
| 底部工具窗 | 固定标签 `运行` + 会话标签 `Run keyide ✕`；下面一条工具条；再下面是控制台 | 占位面板，标签叫"构建/终端" |
| 状态栏左 | 导航路径 `keyide > src > main.rs` | 三个侧栏开关按钮 ← **这是我自己加的，CLion 没有，要删** |
| 状态栏右 | `Cargo Check`、`行:列`、`LF`、`UTF-8`、`4 个空格`、目标三元组、绿色状态点 | 一个右侧开关按钮 |
| 通知 | 右下角气泡：标题 + 摘要 + 状态圆标 | 已接 `push_notification`，落点一致 |

命名跟着 CLion 中文界面走，不自创词：项目、结构、提交、运行、终端、事件日志、问题、外部库。

不可照搬的两样：**JetBrains 的图标美术与吉祥物**是受版权保护的素材，不提取；竖条图标从 gpui-kit 自带的 Lucide 目录里选语义最接近的，尺寸与排布照 CLion。

### 2.2 每个区域抄谁（2026-12-14 定）

结论：**布局看 CLion，代码一律抄 gpui-kit。** 另外两家不产代码——CLion 是 Kotlin+Swing 且拿不到源码，
OpenIDEA 是 React+TS 落不进 Rust。gpui-kit 同语言同库、Apache-2.0，而且每个区域都有能直接跑的 story：

| CLion 区域 | gpui-kit 部件 | 参照出处（`crates/story/src/stories/`） |
| --- | --- | --- |
| 左/右边缘竖条 | **自写 `chrome::rail`**，不用 `Sidebar`（见下方更正） | `button_story.rs` 的 ghost 按钮 + §2.5 的 37×40 |
| 项目树 | `tree::Tree` + `TreeState` | `tree_story.rs` |
| 状态栏左右 | `StatusBar::left/right` | `status_bar_story.rs` |
| 状态栏左侧导航路径 | `Breadcrumb` + `BreadcrumbItem` | `breadcrumb_story.rs` |
| 底部运行面板的工具条 | `Toolbar` + `ToolbarGroup` | `toolbar_story.rs` |
| 右键菜单 | `menu`（`PopupMenuItem` 等） | `menu_story.rs` |
| Search Everywhere / 命令面板 | `command`（`CommandPalette`） | `command_story.rs` |
| 停靠区与开合 | `DockArea`（已接） | `dock_story.rs` |
| 通知气泡 | `WindowExt::push_notification`（已接） | `notification_story.rs` |

**一处改档**：上一轮我把面包屑整条推给编辑器层，依据是 OpenIDEA 里没有壳层面包屑。这个判断只对一半——
CLion 把它放在**状态栏左侧**（截图里 `keyide > src > main.rs`），而 gpui-kit 有现成的 `Breadcrumb` 组件。
所以槽位现在就能按 CLion 的样子钉死，只是里面的段要有工程和文件才填得进去；先做空态，不做假路径。

**另一处改档（竖条）**：上一轮我把竖条映射到 gpui-kit 的 `Sidebar`，实测不成立，三条理由：
`crates/component/src/sidebar/mod.rs:35` 的 `COLLAPSED_WIDTH = px(48.)` 与 CLion 的 **37** 对不上，`SidebarCollapsible::Icon`
是"整条侧栏收成图标宽"的交互，而 CLion 的竖条**永远在**、收起的是旁边的工具窗口（那是 `DockArea` 的事）；
`Sidebar<E: SidebarItem>` 还硬绑 `SidebarMenu` 的导航语义。`crates/shell` 也翻过，只有 QuickJS 驱动的表单/表格外壳，
grep `stripe|activity.?bar|tool.?window.?button` 除 `data_table` 的误命中外**零结果**——gpui-kit 里没有现成 IDE 竖条。
所以 §2.1 早就写对的结论保留：**这块自己写**，只抄 `Button` 的 ghost/selected 画法和 §2.5 的尺寸表。

### 2.3 配色与图标的出处（2026-12-14 实测）

比抄两家源码都细的路：**直接读本机 CLion 安装目录里的成品资源**（`D:\Program Files\JetBrains\CLion`，`CL-263.8311.200`）。

| 要的东⻄ | 出处 | 内容 |
| --- | --- | --- |
| 配色与尺寸 | `lib/intellij.platform.resources.jar!/themes/islands/ManyIslandsDark.theme.json`（54 KB，主题名 "Islands Dark"） | 三段：`colors` 调色板（`gray-10..160`、`blue-*`、`green-*`、`red-*`）、`ui` 的 LaF 键、`icons` 图标着色 |
| 工具窗口图标 | `lib/intellij.platform.icons.jar!/expui/toolwindows/` | 27 个，每个带 `_dark` 与 `@20x20` 变体 |

已抽出的样例值：`ToolWindow.Stripe.background` 与 `StatusBar.background` 都指 `main-window-bg-alt`；
`NavBar.borderWidth: 0`；`Button.minimumSize: "72,28"`（compact `"72,24"`）；`borderWidth: 6`；`toolWindowAlpha: 0.2`。

竖条图标的权威名单（就是 §2.1 里两个 ⚠ 的答案）：
`project` `structure` `commit` `changes` `repositories` `vcs` `find` `hierarchy` `coverage` `debug` `run`
`services` `messages` `problems` `todo` `notifications` `dependencies` `documentation` `web` `bookmarks`
`dataflow` `learn` `palette` `task` `ant` `build`。

**为什么不抄另外两家**：

- OpenIDEA 的 `plugins/official/harbor-night/themes/*.theme.json` 开头注释自陈"Keys are the CSS variables of
  `src/styles/tokens.css`，grouped like its Islands Light block"——它是 Islands 主题的**二手转写**，粒度必然更粗。
  它的用处剩下一条：告诉我一个 IDE 壳需要哪些语义 token（已经替我归纳过一轮）。
- IntelliJ Platform 源码已于 2026-12-14 克隆到 `D:\Users\ASUS\ZCodeProject\_ref\intellij-community`
  （`--depth 1 --filter=blob:none --sparse`，只检出 `platform/` + `images/`，落盘 500 MB，其中 `.git` 133 MB）。
  配色数值不需要它——theme JSON 在 CLion 的 jar 里就是同一份内容。它解决的是**归属**问题，见 §2.4。

**许可边界（钉死）**：读**数值与名字**（十六进制色值、LaF 键名、图标名与尺寸档位）属于取事实，可以照搬；
**JetBrains 的 SVG 美术文件不提取、不打包、不改名后使用**，竖条图标从 gpui-kit 自带的 Lucide 目录里挑语义等价物。

### 2.5 精确复制 UI 的方法（2026-12-14 定，替代"照截图估"）

四档取数，成本从低到高。**每一档都要在代码里留下来源键名注释**，取不到就登记缺口，不许猜。

| 档 | 要什么 | 从哪拿 | 状态 |
| --- | --- | --- | --- |
| 1 | 尺寸、配色、字号、图标名、间距 | 本机 CLion 的 `lib/intellij.platform.resources.jar!/themes/islands/ManyIslandsDark.theme.json` | ✅ 已抽出，见下表 |
| 2 | 区域归属、菜单挂点与顺序 | 同一批 jar 里的 `META-INF/*.xml`：`intellij.clion.main.nolang.jar!/META-INF/CLionPlugin.xml` 一个文件 5 条 `<toolWindow>` + **84 条 `<add-to-group>`** | ✅ 已核 |
| 3 | 默认快捷键 | **只有源码有**——jar 内 `*keymap*` 命中为空。取 `_ref/intellij-community/platform/platform-resources/src/keymaps/$default.xml` | ✅ alt 1 / alt 7 / alt F12 已核 |
| 4 | 最终像素矩形、当前上下文哪些项可见 | Windows UI Automation 量**正在运行的 CLion**。CLion 是 Swing，Java Access Bridge 向 UIA 暴露到什么程度**未实测**；拿不到就退回截图量像素（丢语义边界，不丢尺寸） | ✅ 走了降级路线：用 PIL 扫 `clion-2026-12-14.jpg`（1872×1080，缩放 100%）的行/列亮度带，结果见下表。UIA 语义边界仍未做 |

三条硬规矩：

- **无出处不进表**。`src/theme.rs` 里每个常量都要写明来源的 theme 键名；没有出处的数值算自创设计，正是 §2.1 要避免的事。
- **用户可变态不抄**。CLion 的工具窗口宽度来自 `UISettings.toolWindowLeftSideCustomWidth`（源码 `platform/editor-ui-api/src/com/intellij/ide/ui/UISettings.kt:262,268`），是用户自己拖出来的，没有"正确值"。抄结构与默认值，不抄他机器上的拖动结果。
- **第 4 档没做之前，几何一律用第 1 档的声明值**，并在本节登记缺口，别用"看着差不多"顶替。

已抽到的竖条与壳层数值（全部第 1 档，Islands Dark，已把 token 解析到十六进制）：

| 用途 | theme 键 | 值 |
| --- | --- | --- |
| 竖条按钮尺寸 | `StripeToolbar.Button.size` | **37 × 40** |
| 竖条图标内缩 | `StripeToolbar.Button.leftStripeIcon.padding` | `5,5,5,2`（compact `4,5,4,3`） |
| 竖条底色 | `ToolWindow.Stripe.background` | `#26282C` |
| 竖条分隔线 | `ToolWindow.Stripe.separatorColor` | `#FFFFFF21` |
| 竖条描边 | `ToolWindow.Stripe.borderColor` | `transparent` |
| 图标常态 | `ToolWindow.Button.foreground` | `#9FA2A8` |
| 图标选中态 | `ToolWindow.Button.selectedForeground` / `selectedBackground` | `#FFFFFF` / `#3871E1` |
| 面板底色 | `ToolWindow.background` | `#191A1C` |
| 面板头描边 | `ToolWindow.Header.borderColor` | `#26282C` |
| 状态栏 | `StatusBar.background` / `Widget.foreground` / `topBorderWidth` | `#26282C` / `#9FA2A8` / `0` |
| 标题栏 | `MainToolbar.background` / `Icon.insets` / `Dropdown.maxWidth` | `#26282C` / `6,5,4,5` / `350` |
| 工程标签 9 色 | `RecentProject.Color1..9.MainToolbarGradientStart` | `#664832 #5e4724 #45522f #335661 #394773 #613861 #503d70 #325959 #365439` |

`alt.` 前缀是同一批键在**窗口非激活态**下的另一组值（如 `alt.ToolWindow.background = tool-window-bg-alt`），M4 一并接进来，现在先只用常态。
最后一行顺带补上了 §3-M3 第 3 项"工程标签色"缺的调色板——槽位规则早已钉死，色值现在有了。

**第 4 档实测结果（2026-12-14，`tools/measure_stripe.py <截图>` 扫 CLion 截图；原始探针脚本与截图在 `.scratch/`，不入库）**：

| 量什么 | 实测 | 与第 1 档声明值的关系 |
| --- | --- | --- |
| 竖条宽度 | 左 x0..40 = **41**，右 x1832..1871 = **40** | `StripeToolbar.Button.size` 的宽是 37，多出的 4 像素是竖条内缩，主题无对应键 → 取实测 41 |
| 按钮间距 | 下组 7 个字形中心 789.5 / 829.5 / 869.5 / 909.5 / 949.5 / 989.5 / 1029.5 → **间距恒为 40** | 与 `Button.size` 的高 40 互为印证 |
| 图标本体 | 字形高 16–18、横向占 20（x10..29） | 即 20×20 档；theme 未写 `iconSize`，落到 `defaultStripeToolbarButtonIconSize()` = 20 |
| 选中态底色 | 圆角块 x5..34 × y45..75 → **30 × 30**，在 41 宽里左右各空 5/6 | 第 1 档只给了 `selectedBackground = #3871E1`，**实测这块是灰的（#4E4E50 级）**，见缺口 2 |
| 分隔线 | 上组内 y231–232 一条 2 像素亮线（#5C5B60），横向约 24 宽居中 | 主题键 `ToolWindow.Stripe.separatorColor` 只说颜色，宽度与位置是运行时结果 |
| 标题栏 / 状态栏 | 中列 x=900：y0..42 = **43**，y1048..1079 = **32**，两处底色都是 #27282C | 与 `MainToolbar.background` / `StatusBar.background` 一致 |
| 下组归属 | 最后一个按钮底边 1049.5，正好压在状态栏上沿 1048 | **底部按钮属于左竖条的下组**，不是独立整行 → 缺口 3 结案 |
| 上组起点 | 右竖条首枚字形中心 58.5 = 标题栏 43 + 15.5 | 上组紧贴标题栏下沿，无额外留白 |

**已登记的缺口**（1、3 已于 2026-12-14 第 4 档实测结案）：

1. ~~竖条的总高度与图标本体尺寸 theme JSON 没直接给~~ **已结案**：间距恒 40、字形本体 20×20、选中块 30×30，
   数值见上面的实测表，`theme.rs` 的 `WIDTH=41` / `CELL_HEIGHT=40` / `ICON_TOKEN=26.666_667` 就是照它定的。
2. `selectedBackground = #3871E1` 与实测**对不上**：截图里选中块是灰的（#4E4E50 级），没有蓝色分量。两种解释——
   截图那一刻鼠标正压在这枚按钮上（hover 盖过 selected），或 Islands Dark 在竖条上根本不走这个键。
   **不猜**：等 UIA 档或让用户把鼠标移开后重截再定。`leftStripeIcon.padding` 由 `Button` 自管内缩，不采用；
   `borderColor = transparent` 与"分隔线"本是一件事，也不单独进表。
   **keyide 侧已确认的偏差**：同一个测量口径跑 keyide 自己的截图，选中行有 37/41 个像素偏离底色，
   即 gpui-kit 的 `ghost + selected` 是把高亮**铺满整个按钮盒**；CLion 是 x5..34 的 **30×30 圆角内缩块**。
   这条要 M4 处理（覆写选中背景的形状，不是只换个色）。
3. ~~底部竖条的排布没有权威依据~~ **已结案**：底部按钮**属于左竖条的下组**，末枚按钮底边 1049.5 压在状态栏上沿 1048，
   不是独立整行。代码按此实现（`chrome::rail` 把 BOTTOM 组并进左竖条下组）。
4. `panels::PanelKind::Targets` 对应 CLion 哪个工具窗口仍未定。新证据（第 3 档）：`$default.xml` 有
   `ActivateServicesToolWindow` = `alt 8`，而 CLion 的 CMake 目标/配置确实挂在 Services 窗口里——倾向 `services`，
   但在 CLion 自己的 XML 里核实之前不改名，`alt 8` 也先不绑。
5. **UIA 语义档仍未做**。这一档丢的是"这块像素属于哪个控件"，所以：上组 6 个元素里除 folder 外的名字、
   右竖条第四枚圆形 `R` 标志、铃铛徽标点的触发条件，都只是看图认出来的，没进 `theme.rs` 也没进面板表。

### 2.4 哪些细节静态可读、哪些必须实测（2026-12-14 用克隆源码核实）

结论：**分组归属、图标、快捷键是静态可读的，不用运行 CLion**；只有"最终像素位置"和"当前上下文里哪些项可见"必须实测。

**取数优先级（2026-12-14 复核后定）：先读 CLion 自带 jar，读不到再查克隆源码。** 归属信息在 jar 里就是终点，
而且比平台源码更对路——`intellij.clion.main.nolang.jar!/META-INF/CLionPlugin.xml` 一个文件里就有 CLion 自己的
5 条 `<toolWindow>`（`Project` left / `Notifications` right / `Coverage` right，带 `factoryClass` 与 `secondary`）
和 **84 条 `<add-to-group group-id=...>`**（`RunMenu`、`ProjectViewToolbar`、`EditorPopupMenu`、`XDebugger.Actions`…）。
这些内容平台源码里要么没有，要么散在几十个模块。jar 里唯一没有的是 keymap（`*keymap*` 命中为空），键位才需要源码。

静态可读的两类来源，数量差异要先知道：

| 内容 | 出处 | 实测数量 |
| --- | --- | --- |
| 工具窗口注册（id / anchor / order / secondary / icon） | `platform/**/resources/*.xml` 的 `<toolWindow>` | 仅 **14** 条 |
| 工具窗口注册（同上，但在代码里 `registerToolWindow`） | `platform/**/*.kt`、`*.java` 里的 `ToolWindowAnchor.*` | **414** 处（LEFT 161 / BOTTOM 103 / RIGHT 101 / TOP 49） |
| 动作挂到哪个菜单、排在哪一项前后 | `add-to-group` 声明，`platform/` 下 **47** 个文件命中 | 静态 |
| 默认快捷键 | `platform/platform-resources/src/keymaps/$default.xml` | 静态 |

已核实的键位归属（`$default.xml`，动作 ID 就叫 `Activate<名字>ToolWindow`）：`alt 1` → Project（同动作还挂 `alt 6`）、`alt 7` → Structure、`alt F12` → Terminal。这与 §M3 已绑的键一致。

已核实的 anchor：`Project`/`Structure`/`Commit`/`Bookmarks`/`Settings` = left，`Notifications`/`UI Theme Color Picker` = right，`Problems View`/`TODO`/`Version Control`/`Statistics Event Log` = bottom。**Run 与 Terminal 不在这 14 条 XML 里**——它们是代码侧注册的（`RunnerContentUi` 等），要读 Kotlin 才拿得到，不能指望 grep XML。

必须实测的三样：

1. **像素几何**。Swing 的 LayoutManager 在运行时算位置；theme JSON 给的是输入（`Button.minimumSize`、`borderWidth`、`componentSpacing`），不是结果——
   `platform/jewel/ide-laf-bridge/src/main/kotlin/org/jetbrains/jewel/bridge/theme/IntUiBridgeMenu.kt:102` 就是在按 dp 读这些 LaF 键。
   另一半输入是**用户可变态**：`platform/editor-ui-api/src/com/intellij/ide/ui/UISettings.kt:262,268` 的
   `toolWindowLeftSideCustomWidth` / `RightSideCustomWidth` 说明工具窗口宽度本机说了算，源码里没有唯一答案。
   量真实几何用 Windows UI Automation 抓正在运行的 CLion 元素矩形，比盯截图准。
   注意 CLion 是 Swing，Java Access Bridge 是否向 UIA 暴露完整元素树**尚未实测**；拿不到就退回截图量像素，只丢语义边界不丢尺寸。
2. **动态菜单内容**：某个 action 在当前上下文是否出现，由 `AnAction.update()` 在运行时决定，源码里只有默认值。
3. **中文文案不在本仓库**。`find *_zh_CN.properties` 全仓只有 **1** 个（`AgreementsBundle_zh_CN.properties`）。截图里"项目/结构/提交/运行/事件日志"这套叫法来自单独的语言包插件，不在 intellij-community。所以 §2.1 的命名以**用户屏幕上的截图为准**这条不变。

每个里程碑必须自带"不做什么"，防止范围自己长。

### M1 骨架 — ✅ 完成（2026-12-14）

- 范围：`main.rs` + `app.rs`，TitleBar 窗口选项，gpui-kit 走本机路径依赖。
- 不做：任何面板、任何 IO。
- 验收：`cargo check` 294 crate 首次 1m58s 通过，零告警；CLion 侧诊断 `errors: []`。
- 关键处置：工具链钉 `1.100.0`（`gpui-macros` 用 `str::trim_prefix`，1.99.1 直接 E0658 编不过）。

### M2 停靠 — ✅ 完成（2026-12-14）

- 范围：`DockArea` 接入，center + 左/右/底，六块占位面板，布局持久化与版本判定。
- 不做：真实面板内容、面包屑、工程标签色、Overlay。
- 产出：`src/dock/{panels,layout,persistence}.rs`、`src/chrome/{title_bar,status_bar}.rs`、`src/workspace.rs`，共 814 行。
- 验收：`cargo fmt --check` / `cargo clippy --all-targets -- -D warnings` 干净，`cargo test` 14 项全绿；
  实机运行后 `%APPDATA%\keyide\dock-layout.json` 落盘 1971 字节。
- 已踩过的坑（写在这里防复发）：
  - `DockLayout::panel()` 走裸实体适配，皮肤层向下转型取不到标题与工具栏 → 一律用 `panels::handle()` + `.panel_view()`。
  - `window.prompt` 只在 `&mut Window` 上有，异步块里拿到的是后台窗口句柄 → 对话框必须在挂起任务之前弹。

### M3 壳语义 — 进行中

原本列了四件事。做完第一件后，另外两件被证据改了位置，记录如下。

1. **工具窗口开合** — ✅ 完成，其中两个产物已在切片三换掉。
   - 当时加的是 `dock::ToggleToolWindow(DockPlacement)` + `alt-1`（左栏）/ `alt-f12`（底部）绑定。
     键位取自 `platform/platform-resources/src/keymaps/$default.xml`（§2.5 第 3 档）：
     `ActivateProjectToolWindow` = alt 1、`ActivateStructureToolWindow` = alt 7、`ActivateTerminalToolWindow` = alt F12。
     动作与负载类型已被切片三的 `FocusToolWindow(PanelKind)` 取代，见下面第 5 项。
   - 状态栏按钮读 `DockArea::is_dock_open` 实时态画选中样式（`Selectable::selected`；`toggled` 只管无障碍元数据），
     `LayoutChanged` 时 `cx.notify()` 重绘。这三个按钮同样在切片三删掉了（CLion 没有），选中样式搬去竖条。
   - 当时欠的"**按名字选具体面板**"已还：`DockArea::select_panel(PanelId, ...)`（`crates/base/src/dock/dock_area.rs:635`）
     配 `PaneTree::panels()` + `PanelView::panel_name`（`crates/base/src/dock/panel.rs:99,100`）反查身份，
     **不需要自建注册表**——实现落在 `dock/locator.rs`。
2. **面包屑三态** — ❌ 移出 M3，归入"之后"的编辑器层。
   - 证据：OpenIDEA 里根本没有叫 breadcrumb 的壳层组件，`breadcrumb` 只作为 keywords 出现在
     `src/editor/core/actions.ts` 的 `navigate.navigationBar`（"Jump to Navigation Bar"，`when: "projectOpen"`），
     即它是**编辑器层的弹层（Navigation Bar），且以"工程已打开"为前置条件**。放在壳语义里程碑会做成一块死 UI。
3. **工程标签色** — ⏸ 推迟到工程模型落地时一起做，规则先钉在这里。
   - 已查实的语义（OpenIDEA `src/workbench/projectColor.ts` + `tabColors.ts`）：9 个颜色槽（对应 IDEA 的
     `RecentProject.ColorN`）；槽位 = 工程名 hash（`h = h*31 + code`，取绝对值后 `% 9 + 1`）；
     标题栏方块显示 initials（驼峰取两个大写字母，否则首末词首字母，否则单字母，都无则 `?`）；
     可按工程根路径覆盖为槽位号或 `#rrggbb`，覆盖值持久化。
   - 没有工程就没有可着色的标签，所以这块必须跟工程模型同批。纯函数部分（hash、initials）届时直接照上面规则实现并单测。
4. **Overlay 层** — 🔧 范围已被证据改写：不用造宿主，接现成的。
   - 证据：`gpui_kit::open_window` 在 build 闭包返回后自己做 `base::Root::new(view, ...)`
     （`crates/kit/src/lib.rs:210`），而 `Root` 装的 `WindowState` 插件已经带
     `notification_layer` / `sheet_layer` / `dialog_layer`（`crates/component/src/root.rs:280,327,355`）。
     对外的就是 `WindowExt`：`open_alert_dialog` / `open_sheet` / `push_notification` / `close_dialog`。
     也就是说 M2 跑起来那一刻宿主就在了，之前用 `window.prompt` 是绕过了它走平台原生模态。
   - 已落地：Stale 存档的重置确认改用 `open_alert_dialog`（危险动作挂 `ButtonVariant::Danger`）；
     存档损坏、`load` 失败退回默认、落盘写入失败三处降级改为通知层可见，`eprintln!` 仍留一份给日志。
   - **硬约束**：构造期不能开浮层。`Root` 是在视图构造完之后才装的，`WindowState::update` 里是
     `expect(ROOT_MISSING)`，所以 `Workspace::new` 路径上的一切浮层必须 `window.defer(cx, ...)` 排到首帧之后。
   - 待做：右键菜单（`menu`）、命令面板（M5）都挂在这层上；退出前落盘失败仍然只能进 stderr——那时候窗口已经没了。
5. **边缘竖条 + 按面板激活** — ✅ 完成（2026-12-14 目视对拍已做，三门槛全绿 + 像素实测）。
   - 落地内容：`src/theme.rs`（竖条令牌，全部带 §2.5 来源键名）、`src/chrome/rail.rs`（三块竖条，只画不发判定）、
     `src/dock/locator.rs`（实时反查身份 + `reveal` 复原被关掉的面板）、`dock::FocusToolWindow(PanelKind)` 取代
     `ToggleToolWindow(DockPlacement)`，`alt-1` / `alt-7` / `alt-f12` 改绑面板。状态栏那三个我自加的侧栏开关已删。
   - 语义照 CLion，不是照我上轮的开关：**点一个竖条按钮 = 打开该侧工具窗口并激活这一块面板**；
     点的正是当前激活面板且窗口已开 → 收起。判定做成 `dock::click_semantics(dock_open, panel_active)` 纯函数并单测。
   - 顺带关掉 `DockSkin::set_toggle_button_visible`（标签条上那个"收起相邻停靠区"的箭头）：CLion 没有这个入口。
   - 对拍结果（截图在 `.scratch/v2-*.jpg`，测量走 `tools/measure_stripe.py`）：竖条底色 #27282C 宽 41、分隔线 #434345、
     停靠区 #0A0A0A；选中字形 #F8F8F8 ≈ `ICON_SELECTED`，未选 #A2A3A7 ≈ `ICON`；左竖条 5 枚图标全部落画。
     点 (20,53) 与按 `Alt+1` 效果一致：左侧停靠区收起（帧差 3640 / 3418 个采样点，全落在 x0..599），
     再点一次复原，往返后与初始帧只剩 223 点差异且全在 x0..99（竖条 hover 残影）。
   - **目视对拍抓出三个真缺陷**，都已定位根因修掉，写在这里防复发：
     1. **整窗白底**。`gpui_component::init` 里硬写 `Theme::change(ThemeMode::Light, ...)`
        （`crates/component/src/theme/mod.rs:36-42`），不翻这一层，`theme::rail` 的深色令牌就是画面里唯一的深色块。
        修：`app::init` 在 `gpui_kit::init` 之后主动 `Theme::change(ThemeMode::Dark, None, cx)`。
     2. **竖条图标画不出来**。`gpui_kit::assets::IconName` 是全量 1830 个名字，但 rust-embed 只按
        `crates/assets/default-icons.txt` 那 107 条生成 `#[include]`；`folder-tree` / `list-tree` / `boxes` / `hammer`
        不在名单里，`Assets::load` 直接 `Err(could not find asset at path ...)`，而 `svg().path()` 画不出来**不报错**，
        画面表现只剩一个空位。修：`src/assets.rs` 用 `icon_assets!` 单独内嵌这 5 枚，自建 `AppAssets` 合并回退到
        `Assets`，`application().with_assets(AppAssets)` 挂上。先写失败测试看到 Err 再实现（RED→GREEN）。
     3. **竖条点击与快捷键全被吞**。`Window::dispatch_action`（`gpui/src/window.rs:3244`）从**当前焦点节点**往上冒泡，
        无焦点时回落到 dispatch tree 的根节点，而 `dispatch_path(root)` 只含根与其祖先、**不含后代**——
        挂在 Workspace 根 div 上的 `.on_action` 于是收不到动作。证据：先点编辑区再点竖条能切标签，直接点零像素变化。
        修：`Workspace` 持 `focus_handle`，render 里 `.track_focus(...)`，`new` 里窗口空着时补一次 `window.focus(...)`。
        （`App::on_action` 是全局 bubble 监听，但回调只有 `&mut App`，拿不到 `&mut Window`，`toggle_dock`/`reveal` 用不了。）
   - 剩余缺口见 §2.5 的 2、4、5 条：竖条内 `⋯` 按钮与其上方 24 宽分隔线未画、选中底色与主题键冲突待澄清、
     `Targets` 未改名、OS 层窗口 title 是空串（自定义标题栏的副作用，影响任务栏与 Alt-Tab，待列里程碑）。

- 不做：菜单栏与命令面板（M5）；窗口非激活态的 `alt.*` 配色（M4）；竖条按钮的拖拽重排（属编辑器/工程层之后的事）。
- 验收：手工清单逐条写进提交信息；有分支的纯函数（颜色槽 hash、initials）必须有单测。
  键位绑定不做单测——`KeyBinding::new` 是声明不是逻辑，为它写断言等于复述字面量。

### M4 视觉 — 待做

- 范围：设计令牌整表落地——间距、字号、标签高度、配色方案（含 `alt.*` 非激活态），形成一处定义、多处引用。
- 依据：**已定，见 §2.5 第 1 档**。上一轮写的"目前无依据、两条路待定"作废——数值不用扒 OpenIDEA 的 CSS，
  本机 CLion 的 `ManyIslandsDark.theme.json` 就是成品真值；竖条那批键已经随切片三落进 `src/theme.rs`。
- 剩余缺口：见 §2.5 末尾那份编号清单的 **2、4、5** 条（选中底色与主题键冲突、`Targets` 的 CLion 叫法、UIA 语义档）。
  原清单的图标本体尺寸与底部竖条排布已随切片三实测结案。另加三件：竖条内 `⋯` 按钮与 24 宽分隔线、铃铛徽标点、
  **选中态高亮的形状**（现在是铺满按钮盒，CLion 是 30×30 圆角内缩块，见缺口 2）。
- 不做：自创图标体系。

### M5 入口层 — 待做

- 范围：菜单栏、命令面板（Search Everywhere 的等价物）、快捷键表落地。
- 不做：插件贡献点（属于插件宿主）。

### 之后 — 不在第一版排期

编辑器 + clangd、工程模型（CMake 解析与目标列表）、插件宿主（对齐 OpenIDEA 的 WIT ABI）。

## 4. 已知缺口与风险

| 项 | 现状 | 处置 |
| --- | --- | --- |
| 视觉规格 | 尺寸与配色有第 1 档真值 + 第 4 档实测；**选中态底色两处来源互相矛盾**（见 §2.5 缺口 2） | M4 用 UIA 档或重截澄清，不靠猜定色 |
| gpui-kit 图标目录 | `IconName` 全量 1830 个名字，二进制只嵌 `default-icons.txt` 的 107 条；缺的不报错，画出来是空位 | 每加一枚新图标都要过 `assets.rs` 的 `every_rail_icon_ships_in_the_binary`，别靠目视发现 |
| OpenIDEA 克隆是稀疏 + partial 检出 | 文件在 git 对象里，磁盘上没铺出来，只能 `git show HEAD:<path>` 读；`git grep HEAD` 会为补对象联网，github 443 超时直接失败 | 检索改用 `git ls-tree` 列名 + 按需 `git show`，或先 `git sparse-checkout` 铺开 |
| 磁盘代价 | 单个 Rust 工程 `target/` 涨得极快，keyide 一次 `cargo check` 就 9.41 GB | 工程一律建在 D 盘；同时并存多个 Rust 工程前先算账 |
| 工具链漂移 | 钉死 1.100.0；上游 Zed/gpui 升版本时可能再撞编译期失败 | 出错先比对上游 `rust-toolchain.toml`，不要盲升 stable |

## 5. 进度记录

| 日期 | 事件 |
| --- | --- |
| 2026-12-14 | M1 通过：钉 `1.100.0` 后 `cargo check` 零告警，CLion 假报错消失 |
| 2026-12-14 | M2 通过：停靠区 + 布局持久化，14 项单测全绿，实机落盘成功 |
| 2026-12-14 | 立 `CONVENTIONS.md`；本计划文档落进仓库根目录 |
| 2026-12-14 | M3 切片一：工具窗口开合（动作 + Alt+1/Alt+F12 + 状态栏选中态），14 项单测仍全绿 |
| 2026-12-14 | M3 切片二查实浮层宿主已由 `open_window` 装好，降级提示改走通知层与 AlertDialog |
| 2026-12-14 | 克隆 intellij-community（稀疏，仅 `platform/`+`images/`，500 MB 落 D 盘），据此钉死 §2.4 的静态/实测分界 |
| 2026-12-14 | M3 切片三：三块边缘竖条 + `FocusToolWindow(PanelKind)` 按面板激活，删状态栏自加开关，新增 `theme.rs`/`dock/locator.rs`；21 项单测 + `clippy -D warnings` + `fmt --check` 全绿，**目视对拍仍待用户放行** |
| 2026-12-14 | 第 4 档实测改走截图量像素（UIA 未做）：竖条 41 宽 / 间距 40 / 字形 20 / 选中块 30×30 / 分隔线 24 宽 / 标题栏 43 / 状态栏 32，底部按钮归左竖条下组——§2.5 缺口 1、3 结案 |
| 2026-12-14 | M3 切片三目视对拍通过，顺带修掉三个真缺陷：整窗白底（`gpui_kit::init` 固定 Light）、竖条图标不画（Lucide 未内嵌，自建 `AppAssets`）、动作被吞（无焦点时只走 dispatch tree 根，加 `track_focus` 锚点）；23 项单测全绿 |
