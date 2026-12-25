# IDEA 像素级 UI 返工测量表（2026-12-21）

> 路径迁移注记（2026-12-22）：原 `products/idea/src/settings_pages/*` 公共页已迁往 `ui/core/src/settings/pages/*`，VCS/Git/GitHub 页迁往 `plugins/{vcs,git,vcs-github}/src/settings/*`；`settings_builtin/` 迁往 `ui/core/src/settings/builtin/`，`settings_catalog/` 迁往 `ui/core/src/settings/catalog.rs`。以下历史测量条目中的旧测试名保留为当时记录。

> 当前规划入口见 `PLAN.md`（2026-12-21 新版总计划）；本文件保留为已完成设置外壳与 17 个设置页（含 SET-7 `notifications`、`data-editors`、`quick-lists`、`required-plugins`、`trusted-locations`）的数值证据附录（原返工账已删除，历史见 git）。全部数值来自真实截图像素与 IDEA Community 源码/主题 JSON；截图仅作本机证据保存在 `.scratch/`，不入库。

## 1. 采集环境与参考源

| 项 | 值 |
| --- | --- |
| 屏幕 | Windows 1920×1080，系统缩放 100% |
| IDEA 参考（当前实机） | `IntelliJ IDEA OSS\bin\idea64.exe`（IC-271.SNAPSHOT，Islands Dark，英文 UI），窗口标题 `IntelliJ IDEA Home`，窗口矩形 (241,40,1395,1000)，客户区 **1379×992**；只读 `PrintWindow(PW_RENDERFULLCONTENT)` 抓取，未操作该窗口 |
| IDEA 参考截图 | `.scratch/idea-ref/user-idea-home-20261220.png`（Home 实机） |
| IDEA 历史实拍（汉堡展开 + 文件菜单） | `.scratch/user-exp-native.png`（1384×991，IDEA 2026.3.1 中文界面） |
| IDEA 主题真值 | `.scratch/idea-ref/ManyIslandsDark-from-idea-2026.3.theme.json`（从本机 IDEA OSS `lib/intellij.platform.resources.jar!/themes/islands/ManyIslandsDark.theme.json` 只读提取；与 `_ref/intellij-community` 同名文件一致） |
| IDEA 源码依据 | `_ref/intellij-community/.../islands/IslandsGradientPainter.kt`、`ProjectWindowCustomizerService.kt`、`IdeJMenuBar.kt`、`ActionMenu.kt`、`DarculaMenuItemBorder.java`、`MainMenuWithButton.kt`（commit `7f5226889`） |
| 中文/快捷键参考 | `IntelliJ IDEA\plugins\localization-zh\lib\localization-zh.jar`（仅提取标签文本，不入库）；IDEA OSS `intellij.platform.resources.jar!/keymaps/$default.xml`、各 action XML |
| keyide 当前实拍 | 隔离配置 `KEYIDE_CONFIG_DIR=%TEMP%\keyide-rework-cfg`、隔离工程 `%TEMP%\keyide-rework-project`；窗口 1384×992 @ (20,20)，客户区 **1368×984**；`.scratch/ui-parity-rework/R0-*.png`、`R2-01-*.png` |

## 2. Home 标题栏渐变（用户本机 IDEA 2026.3 实机）

IDEA Home 标题栏/根背景：主色 `#26282C`，水平自左向右升到峰值后 700px 内淡回主色；纵向 300px 淡回。
用 `IslandsGradientPainter` 同款算法（`blendColorsInRgb` v=0.85、`sqrt(main²(1-v)+center²v)`、左半 96/97、右半 600、
纵向 `alpha=(y+0.5)/300`、Floyd–Steinberg 抖动）对 `user-idea-home-20261220.png` 逐像素拟合：

| 点 (x,y) | 实测 | 模型（main `#26282C`, center `#48314A`, left 96, right 600, fade 300） |
| --- | --- | --- |
| (0,0) | `#26282C` | `#26282C` |
| (40,0) | `#332C37` | `#332B37` |
| (80,0) | `#3F2F42` | `#3F2F42` |
| (100,0) | `#443046` | `#443046` |
| (120,0) | `#433045` | `#433045` |
| (200,0) | `#3F2F42` | `#3F2F41` |
| (300,0) | `#3A2D3D` | `#3A2D3D` |
| (400,0) | `#352C39` | `#352C39` |
| (500,0) | `#302B34` | `#302B34` |
| (600,0) | `#2B2A30` | `#2B2930` |
| (695,0) | `#26282C` | `#26282C` |
| (100,10) | `#433045` | `#433045` |

反解中心色 = `#48314A`（紫）。旧实现 Home 用 `#365439`（绿，来源 Color9），与实机色调不符；
已改 `idea-islands-dark.json` 的 `gradient-9` 为 `#48314A` 并重钉 `gradient.rs` / `theme::{mod,resolve}` 断言。
Home 面板顶部实测在 y=43（标题栏/岛间隙），keyide 当前 `title_bar_height=40`；记入 R2 剩余项。

## 3. 汉堡展开态：菜单栏与文件弹出菜单（`.scratch/user-exp-native.png` 实测）

### 3.1 菜单栏（12 组标题自然宽度排列，文字 12px，行高 40）

| 菜单 | 实测墨迹 x 范围（native） | keyide R2-01（客户区窄 16px 不影响左簇） |
| --- | --- | --- |
| 文件(F) | 50–87 | 50–87 |
| 编辑(E) | 101–138 | 101–138 |
| 视图(V) | 152–190 | 152–191 |
| 导航(N) | 205–245 | 205–245 |
| 代码(C) | 260–298 | 259–298 |
| 重构(R) | 313–351 | 312–350 |
| 构建(B) | 366–404 | 364–402 |
| 运行(U) | 419–458 | 416–456 |
| 工具(T) | 472–509 | 469–507 |
| Git(G) | 523–554 | 520–552 |
| 窗口(W) | 568–610 | 566–609 |
| 帮助(H) | 625–664 | 623–663 |

标题间墨迹间隙 native 13–14px，keyide 12–13px（≈1px/项，由字体 advance 与 6px 内缩决定；逐项核对通过，保留为字体渲染差异）。
选中标题 hover 盒：native 文件(F) x44..94、y2..34（≈50×32、圆角 8、`toolbar-bg-hovered` 透明叠色）；keyide `button_size=30`、`px=6`、圆角 8。

### 3.2 展开态右簇（60% header 遮罩下）

- native：菜单条结束后保留 `dev ▾ / Run keyide ▾ / build / run / debug / ⋮`（被 60% 遮罩压暗，文字峰值亮度 ≈109/255），
  **不显示「新建会话」**，搜索/设置/窗口三键位置不变（窗口键相对右缘固定）。
- keyide R0 缺陷：展开态仍渲染「新建会话」整组（宽约 133px），右簇左移导致 `dev` 被不透明菜单条盖住只剩 `v` 残片（实测 (672,673) 2px 亮条）。
- keyide R2-01 修复后：`right_bar` 展开态跳过新建会话并把搜索前距切到 `run_newchat_gap`；右簇相对客户区右缘位置与 native 一致
  （展开态 `dev` x776..788 vs native 792..803，差 16 = 客户区宽度差 1384-1368；窗口键 1245/1292/1339 vs native 1261/1308/1355 同差 16）。

### 3.3 文件弹出菜单（IDEA 实测 vs keyide）

| 指标 | IDEA 实测（native） | keyide R0（旧 gpui-kit PopupMenu） | keyide R2-01（自绘 popup） |
| --- | --- | --- | --- |
| 弹层矩形（含 1px 边框） | x 44..300 → 宽 **257**；y 39..626 → 高 **588** | x 44..219 宽 175；顶 y≈35；底 487 被截断 + 滚动条 | x 44..300 宽 **257**；y 39..626 高 **588** |
| 边框 / 圆角 / 底色 | 1px `#33353B`；圆角 ≈8；`#26282C` | `#33353B`；`#26282C`（库默认圆角/内距） | 1px `#33353B`；圆角 8；`#26282C` |
| 上下内边距 | 5 | 库默认 | 5 |
| 行高 / 分隔条 | 26 / 3（1px 线居中） | 25–26 / 约 8 | 26 / 3 |
| 文本左缘（无图标行同） | x=77（≈33 from border） | x=56（无图标槽，17px 偏左） | x=77（图标槽 16 @ x56、gap 5） |
| 字号/字重/文本色 | 12px normal `#D1D3D9` | 12px 未接线文本 dim | 12px normal；启用 `#D1D3D9`；Stub 置灰（见 §5） |
| 图标色 | `#C3C5CB` | 不显示图标 | `#C3C5CB`（folder/settings/saveAll/refresh/print 等） |
| 快捷键/箭头右缘 | x≈283（右边距 16），色 ≈`#73767C` | 快捷键不显示 | 右内距 16，`#73767C` |
| 分隔行 y（native 实测） | 150,179,234,263,292,321,428,509,564,593（底边框 626） | 142,175,233,266,299,332,415（截断） | **150,179,234,263,292,321,428,509,564,593（底边框 626）逐像素一致** |
| 两行项「修复 IDE / 使缓存失效…」 | y 383..393 / 409..419（行距 26，同一项 52 高） | 单行「修复 IDE 使缓存失效…」 | 两行同一项 52 高，文字落点 383/409 |

文件菜单行（IDEA 实测，20 可见行 + 10 分隔线）：
`新建(N)› / 打开(O)… / 最近的项目(R)› / 关闭项目(J) // 连接到远程… // 设置(T)… Ctrl+Alt+S / 插件… // 创建 CMakeLists.txt // 文件属性› // 本地历史记录(H)› // 全部保存(S) Ctrl+S / 从磁盘全部重新加载 Ctrl+Alt+Y / 修复 IDE⏎使缓存失效… // 管理 IDE 设置› / 新建项目设置› / 将文件另存为模板(L)…› // 导出› / 打印(P)… // 省电模式 // 退出(X)`。
小计：文件菜单 30 个节点（12 动作行 + 8 子菜单行 + 10 分隔线），弹出高度 1+5+20×26+26(两行额外)+10×3+5+1 = 588。

### 3.4 12 组菜单目录（IDEA Community OSS 安装包 action XML 提取）

| 菜单 | 顶层节点（含分隔） | 全部叶子动作（含子菜单递归，去重前） | 来源 |
| --- | --- | --- | --- |
| 文件(F) FileMenu | 30 | 27（其中 20 行手工按实测截图校准） | `idea/PlatformActions.xml` + 实测截图 |
| 编辑(E) EditMenu | 35 | 60 | `idea/PlatformActions.xml` + `IdeaPlugin.xml` |
| 视图(V) ViewMenu | 37 | 59 | `idea/PlatformActions.xml` |
| 导航(N) GoToMenu | 32 | 35 | `idea/PlatformActions.xml` |
| 代码(C) CodeMenu | 37 | 64 | `idea/LangActions.xml` |
| 重构(R) RefactoringMenu | 26 | 42 | `idea/LangActions.xml` |
| 构建(B) BuildMenu | 9 | 8 | `execution.impl.actions.xml` + `IdeaPlugin.xml` |
| 运行(U) RunMenu | 10 | 34 | `execution.impl.actions.xml` |
| 工具(T) ToolsMenu | 14 | 21（剔除 `Internal` 内部操作） | `intellij.platform.ide.impl.actions.xml` |
| Git(G) VcsGroups | 56 | 103 | `META-INF/VcsActions.xml` + vcs 插件 XML |
| 窗口(W) WindowMenu | 运行期窗口成员 15（14 条 Activate* + 恢复默认布局） | — | 面板注册表现算（保留既有语义） |
| 帮助(H) HelpMenu | 28 | 30 | `idea/PlatformActions.xml` |
| 合计 | 314 顶层节点 | **552 叶子出现 / 512 唯一动作 id** + 19 条非菜单入口 = 静态 531 条 | 生成物 `products/idea/src/menu_data.rs` |

## 4. 颜色对照（Islands Dark）

| 区域 | IDEA 主题/截图真值 | keyide 实现 |
| --- | --- | --- |
| 主窗/弹层底 `popup-bg` = `layer-1-bg` = gray-30 | `#26282C` | 一致 `#26282C` |
| 弹层描边/分隔线 `popup-border` = `layer-1-border` = gray-40 | `#33353B` | 一致 `#33353B` |
| 菜单文本 `text-default` = gray-130 | `#D1D3D9` | 一致 |
| 菜单图标 `icon-default` | `#C3C5CB` | 一致 |
| 快捷键/箭头 `text-secondary` = gray-80 | `#73767C` | 一致 |
| 行 hover `selection-bg-hovered` | `#FFFFFF1A`（transparent-white-10） | `settings.row_hover_bg` |
| 禁用文本 `text-disabled` = gray-60 | `#4C4F56`（主题 `*` 表） | 用 `menu_secondary.opacity(0.78)` ≈ `#5E6167`，比主题略亮（保证可读；记入偏差） |
| 标题栏打开工程渐变 center | `#664832`（Color1） | `#664832`（不变） |
| 标题栏 Home 渐变 center | 实测反解 `#48314A` | 已改 `gradient-9` → `#48314A` |

## 5. 返工后仍存在差异 / 待复验（2026-12-21 当前）

1. 菜单 552 个叶子动作中仅 **10 类**有真实动作接线（打开文件夹、全部保存、设置、本地历史 3 子项、构建、重新构建、搜索/查找操作）；其余为 IDEA 一致的置灰禁用态（带真实标题/快捷键/图标；待深层后端接通后逐一转 Live）。原生截图里这些行是启用的亮色，故视觉上整列比 native 暗——按“禁止假按钮/占位通知”规则保留禁用，不计为完成。
2. 动态子菜单（新建/最近的项目/新建项目设置/将文件另存为模板 等）仅有箭头无可展开子项（数据由 IDEA 运行期动态生成）；文件属性/本地历史/管理 IDE 设置/导出 已有静态子项。
3. 图标仅覆盖常用动作（打开/设置/保存/刷新/打印/撤销/重做/剪切/复制/粘贴/删除/搜索/前进/后退/历史/帮助）；`创建 CMakeLists.txt` 暂用 CMake 工具窗图标（native 为 CMake 专用图标）。
4. 展开菜单右上 `⋮` 在 keyide 中位于遮罩下变暗（native 同为遮罩下）；标题 hover 盒高度 30 vs native ≈32；标题墨迹间隙 12–13 vs native 13–14。
5. Home 态渐变仅完成令牌/算法单元测试；keyide 的 Home 态桌面实拍（无工程启动）待可达后复验；Home 面板顶部 y=43 vs keyide 40。
6. 设置窗口（R3）尚未返工：当前 1040×700 窗口中 171 个占位页（“此页面尚未实现”+禁用按钮）、帮助为占位提示等仍存在（见返工总账）。

## 6. 设置窗口 R0 基线（待 R3 返工）

`.scratch/ui-parity-rework/R0-settings.png`（1040×700）：左侧树 260px、右侧内容页、标题栏 “设置 - keyide” + 窗口三键、
页脚 确定/取消/应用(A)。缺陷：171 占位叶页显示“此页面尚未实现 / 已在分类树中占位”；帮助按钮 toast 为“帮助：设置文档尚未接入（占位）”；
占位页禁用按钮 aria 带“（尚未实现）”；大量选项缺失。R3 逐项测量表待补。


## 7. R2-05 / R2-06 补充测量与实拍（2026-12-21）

- 展开态/合并态右簇：隐藏新建会话后，keyide 展开态 `dev` 墨迹 x776..788、Run keyide 868..933、窗口键 1245/1292/1339（客户区宽 1368），
  与 native（客户区 1384）相对右缘差值一致；合并态 `R2-06-merged-after.png` 12 组标题墨迹从 x=50 到 帮助(H)≈663，与展开态一致；
  历史合并态 strip（`.scratch/user-a8587ef0.png`，1869 宽）显示 12 组标题 + dev/Run/图标/新建会话/搜索/设置/窗口键，间距同为约 13px 墨迹间隙。
- 旧合并态缺陷实录 `R2-06-merged.png`：gpui-kit `AppMenuBar` 未按实测间距布局，`工具(T) Git(G) dev` 挤压且 窗口(W)/帮助(H) 被右簇挤出裁掉。
- 合并态弹出菜单 `R2-06-merged-edit-popup.png`：x=92（编辑(E) 标题左缘）、y=39、宽 257；编辑菜单 30+ 行超过可用高度时在弹层内滚动（`overflow_y_scroll`）。
- 设置入口菜单（`R2-05-settings-entry.png`）：7 项 + 3 分隔线，面板高 213（2 边框+16 内距+7×24+3×9）；原第 8 项「自定义主工具栏」无后端且只弹占位通知，已移除。
- 标题栏新建会话：无会话后端 → 0.4 弱化 + a11y_disabled + 不进 Tab、不派发动作（`R2-05-main.png`）。
- 右竖条 5 枚图标（notifications/database/python-console/rust/targets）在 `R2-rail-right-zoom.png` 3× 放大下均完整、无裁剪（旧审计误判裁剪源于缩略显示）。
- 占位扫描：26 → 24 → 9（剩 4 处非可见 + 5 处设置 UI，R3 处理）。

## 8. R2-07 菜单层级返工测量与实拍（2026-12-21，提交 `179731d`）

### 8.1 参考对照
| 项 | 参考（实拍/XML） | keyide 实拍（客户区 1368×984 @20,20，隔离 cfg `%TEMP%\\keyide-r207b-cfg`） | 差异/结论 |
| --- | --- | --- | --- |
| Git 菜单一级行 | CLion `.scratch/idea-ref/git-menu-clion.png`：22 行（提交/推送/更新项目/拉取/提取/合并/变基/分支/新建分支/新建标记/重置HEAD/新建工作树/工作树/显示Git日志/补丁文件▸/未提交的更改▸/选定文件▸/GitLab▸/GitHub▸/管理远程/克隆/VCS操作弹出窗口） | `R2-07-git.png`：23 行 = 同参考顺序 + 必需保留的「浏览 VCS 仓库 ▸」；合并/变基/分支按用户要求为带 › 的二级子菜单 | 行序/分组一致；+1 行（+26px）；宽 257（IDEA native 实测）vs CLion 图 225 |
| Git popup 几何 | x517..741（225 宽含 1px 边框）、y39..640（高 602）、圆角 8、bg `#26282C`、border `#33353B`、行高 26、分隔条 3 | x514..770（**257 宽**）、y39..666（**628 高**）、圆角 8、bg `#26282C`、border `#33353B`、行高 26、分隔条 3 | 宽/高公式一致；分隔 y：keyide `176,231,338,393,500,633` vs CLion `176,231,338,393,500,607`（前 5 条逐像素一致，末条 +26 = 多 1 行） |
| Git 二级子菜单锚点 | CLion 参考仅一级；IDEA 规则：右缘贴父弹层右侧、纵向对齐父行内容顶 | `R2-07-git-github-sub.png`：x769..1025（257 宽）、y528（=39+1+5+row_offset(23)=483 → 528）；`branches` y233；`patch` y421；`selected` y473、10 行全列（7 行动作+2 分隔+…含提交文件/添加/从仓库移除/注解/比较/历史） | 与 `ActionMenu.kt` 右缘-2/行偏移一致；右边缘不足时翻到父弹层左侧，底部不足上移（单测 `nested_submenus_flip_left_and_shift_up_near_window_edges`） |
| View 一级 | IDEA Community 2026.3 Home 参考（`view-menu-idea-vs-keyide.png` 右）：Tool Windows▸/Appearance▸/Quick Definition/Show Siblings/Quick Type Definition/Recent Locations/Recent Files/Recently Changed Files/Recent Changes/Quick Switch Scheme…/Reset Font Size in All Editors/Bidi Text Base Direction▸（12 行，无 Java 编辑器动作） | `R2-07-view.png`：16 行可选 = 参考 12 项（含用户点名的 Quick Documentation）+ 有效编辑器▸/编辑器比较▸/编辑器操作▸；5 条分隔线位置 98/283/390/419/448；popup x146..402（257 宽）/y39..481（443 高 = 16×26+5×3+12） | 对齐参考并满足“有效编辑器/编辑器比较等入子菜单”；不再把外观/工具窗/编辑器动作平铺一级 |
| View 工具窗口子菜单 | IDEA `ToolWindowsGroup` 运行期生成 | `R2-07-view-toolwindows-sub.png`：x401..657（257 宽）/y45..475（431 高），16 行 = 项目/结构/构建/提交/数据库/调试/差异/通知/问题/拉取请求/Python 控制台/运行/Rust/目标/终端 + 分隔 + 恢复默认布局（与窗口(W) 运行期成员同源） | 动态组有真实可点成员（14 工具窗 + 恢复默认布局 live） |
| View 外观子菜单 | IDEA `ViewAppearanceGroup` | `R2-07-view-appearance-sub.png`：x401..657，21 行（演示/免打扰/全屏/Zen/紧凑/缩放/Presentation Assistant/主菜单/主菜单模式/工具栏…导航栏▸/状态栏▸），含三级「导航栏」「状态栏微件」「主菜单模式」 | 嵌套真实子项，无空壳 > |
| 合并态 | 与展开态共用同一套菜单树/渲染（R2-06 结构） | `R2-07-merged.png`、`R2-07-merged-git.png`（23 行 Git 弹层）、`R2-07-merged-edit.png`、`R2-07-merged-navigate.png`（在文件中导航 ›）、`R2-07-merged-code.png` | 合并态与展开态同树同几何，无第二套实现 |

### 8.2 12 组菜单树统计（`menu_data.rs`，`179731d`）
| 菜单 | 顶层节点（含分隔） | item 出现 | 子菜单 | 备注 |
| --- | --- | --- | --- | --- |
| FileMenu 文件(F) | 30 | 39 | 9 | 原 20 行实测不变；新建/最近项目/新建项目设置/另存为模板/行分隔符/导出等子菜单非空 |
| EditMenu 编辑(E) | 35 | 60 | 5 | 容器已拍平，无空壳 |
| ViewMenu 视图(V) | 21（16 行+5 分隔） | 58 | 9 | 紧凑一级；工具窗动态；导航栏/状态栏微件/主菜单模式/有效编辑器/编辑器比较/编辑器操作/双向文本为子菜单 |
| GoToMenu 导航(N) | 33 | 34 | 1 | 在文件中导航子菜单 |
| CodeMenu 代码(C) | 38 | 65 | 6 | 代码补全/分析代码/折叠/转换为 Kotlin 子菜单 |
| RefactoringMenu 重构(R) | 28 | 42 | 2 | 提取/引入、迁移子菜单 |
| BuildMenu 构建(B) | 9 | 8 | 1 | Groovy 资源子菜单 |
| RunMenu 运行(U) | 10 | 34 | 2 | 调试操作/切换断点子菜单 |
| ToolsMenu 工具(T) | 11 | 19 | 3 | 剔除 Internal/PSI Viewer 内部操作 |
| VcsGroups Git(G) | 29（23 行+6 分隔） | 54 | 9 | 合并/变基/分支/补丁文件/未提交的更改/选定文件/GitLab/GitHub/浏览 VCS 仓库 |
| WindowMenu 窗口(W) | 13 | 69 | 6 | 静态表仅用于注册/搜索；运行时由面板注册表现算 15 成员 |
| HelpMenu 帮助(H) | 28 | 30 | 1 | 诊断工具子菜单 |
| **合计** | **314 节点** | **512 item 出现 / 507 唯一** | **54** | 分隔 107；静态表条目 526（507 菜单叶子 + 19 非菜单）；命令面板候选 526 |

### 8.3 自动化验收（新增 13 条，全量 1028 passed / 5 ignored）
- `app/src/tests/action/menu_tree_tests.rs`（5）：View 紧凑结构与子菜单/快捷键/反面平铺断言；Git 标准顺序与 9 个子菜单逐项、图标/快捷键/反面平铺断言；12 组递归无空静态子菜单、无内部 group id 标题泄漏、首尾/相邻分隔线规整、计数钉死；负向 fixture 必须失败；运行期 `ToolWindowsGroup` 填充 15 成员。
- `app/src/tests/action/expanded_menu_tests.rs`（+4）：三级 fixture 鼠标 hover 逐级展开（[0,0,0,0]）、禁用行点击不关闭不派发、Live 叶子点击派发并关闭全部层级、外点关闭；键盘 Down/Right/Up/Enter/Space/Esc/Left 逐级返回（0→1→2→3→2→1→0→关闭）；40 行长菜单在 700 高窗口限高 653 并保留滚动项；关闭后归还焦点可再次点汉堡展开。
- `ui/core/src/actions/expanded_menu.rs` 单测（+3）：根弹层横向夹紧 + 限高；子菜单右侧越界翻左、底部越界上移、高度受限；三级子菜单按父弹层逐级锚定。
- 既有文件菜单 30 节点/20 可见行/分隔线 y=150..593/native 几何测试保持通过；搜索候选/静态条目计数按新真值改钉 526（507 菜单叶子+19），工具窗动作 group 链因 View ▸ 工具窗口先出现而更新为 `视图(V) | 工具窗口(T)`。

## 9. R3-03 设置占位页替换（2026-12-21，提交 `c3f1517`）

### 9.1 覆盖统计
| 项 | 数值 |
| --- | --- |
| 目录叶页总数（`build_tree(None)`） | 180（8 个已接通/活页：look-feel、keymap、plugins、run、debug、test、language.servers、advanced-settings + 172 个 `NodeKind::Placeholder`） |
| 原占位页 | 172（全部由 `GenericPagesDraft` 真实控件页替换，`settings-placeholder-*` 节点已删除） |
| 真实选项数 | 500（每个叶页 >= 2 项、>= 1 分组；复选框/单选组/文本/数字/路径五类控件） |
| 持久化 key | `idea.settings.<page_id>.<option_key>`（`SettingScope::Application`，`SettingsService::register_raw` 注册类型/范围/必填校验） |
| 页面控件 | 分类路径、页面标题、页面说明、分组卡片（FormSection/FormRow）、复选框（已启用/未启用）、单选组、文本/数字/路径输入、恢复已保存的值按钮；帮助按钮返回“帮助：<标题> — <页面说明>” |
| 可见占位扫描 | 9 → **5**（`TOTAL 5`，全部为内部日志/expect/测试断言，**可见占位 = 0**） |

### 9.2 实拍
- `R3-settings-run.png`（1040×700 @ (184,158) 窗口，客户区 1040×700，隔离 cfg `%TEMP%\\keyide-r3-cfg`）：标题栏 36、侧栏 260、页头 52、页脚 56；运行配置页。
- `R3-settings-search.png`：搜索 “HTTP” 定位「外观与行为 › 系统设置 › HTTP 代理」，真实页显示 代理模式 单选组（无代理/自动检测/手动，默认无代理）、主机 `localhost` 文本、端口 `8080` 数字、需要身份验证复选、恢复已保存的值。
- 参考限制：`.scratch/idea-ref/` 仅含 IDEA Home 实拍（本机 IDEA OSS 只打开了 Home 窗口，按只读约束未操作），无 IDEA Settings 窗口参考截图；R3-01 外观像素对照待补参考或按源码度量（见总账）。

### 9.3 测试
- `every_leaf_page_renders_real_generic_controls_without_placeholder`：172 个叶页逐页选中并渲染，断言 `settings-generic-page-<id>` 存在、标题/说明/分类路径齐全、无任何 `settings-placeholder-*`，且每个选项都渲染出 `bool` / `choice` / `input` 之一；搜索标题/id 尾词均命中；帮助返回当前页真实说明。
- `generic_leaf_page_bool_choice_input_validate_apply_persist_and_reset`：输入 9999 越界校验拒绝并 `error_page=system-settings.updates`、不写盘；改成 48 + 切换单选“抢先体验版” + 切换复选“自动检查更新”后 Apply 持久化三项并清脏；再改动后点“恢复已保存的值”清脏且不写盘；重开设置窗口读回 `48` 与“抢先体验版”。
- 既有 16 条设置测试全部通过；全量 1029 passed / 5 ignored / 0 failed。

## 10. R3-01 设置窗口外壳对齐 IDEA 2026.3 Settings 实拍（2026-12-21，提交 `74d76a1`）

### 10.1 IDEA 参考采集（授权只读操作本机 IDEA Community 2026.3 OSS）
- 打开 Settings：对 `IntelliJ IDEA Home` 发送 Ctrl+Alt+S，窗口标题 `Settings – IntelliJ IDEA Home`；外框 `(486,190,900×700)`，客户区 **884×692**（Windows 8px 透明边）。
- pinned 态（默认）：自绘 40px 标题栏（IDEA 图标 + 标题 + 仅关闭 X，无最小化/最大化）；点击 pin 切到 unpinned 态会重建窗口句柄并换成 Windows 原生标题栏（min/max/close），已再次点击 pin 恢复 pinned 态（`idea-settings-pin-state.png` = unpinned 参考，`idea-settings-repinned2.png` = 恢复后）。
- 参考截图（`.scratch/idea-ref/settings/`）：`idea-settings-overview.png`（Appearance & Behavior > Appearance）、`idea-settings-search-http.png`（HTTP Proxy）、`idea-settings-keymap.png`、`idea-settings-edit…` 实际文件 `idea-settings-editor-general.png`（Editor > General）、`probe-git.png`（Version Control > Git）、`probe-plugins.png`（Plugins）、`probe-backup.png`（Backup and Sync）、`idea-settings-advanced.png`（Advanced Settings）、`idea-settings-notifications.png`（Notifications）、`idea-settings-cmake.png`（搜索 CMake 无结果：树 “Nothing to show” + 内容区空态 “Select configuration element in the tree to edit its settings”）、`idea-settings-terminal-page.png`、`crop-sidebar-top.png`/`crop-header.png`/`crop-footer.png`（2× 放大）。
- IDEA Home 新实拍：`.scratch/idea-ref/idea-home-20261221.png`（1379×992）。

### 10.2 实测 vs keyide 返工后（`R3-01-settings-after.png`，客户区 884×692）
| 区域 | IDEA 实测（`idea-settings-overview.png`） | keyide `74d76a1` 实拍 | 差异结论 |
| --- | --- | --- | --- |
| 客户区尺寸 | 884×692（外框 900×700） | 884×692（外框 900×700） | 0 |
| 全窗底色 | 侧栏/内容/页脚/标题栏均 `#191A1C`；侧栏右分隔线 x=255 `#26282C` y40..641；页脚顶线 y=641 `#26282C` | 一致（sep_x=255，sep_y=641） | 0 |
| 标题栏 | 高 40、无底边线；图标 16×16 bbox (12,12)-(27,27)；标题 13px `#D1D3D9` 墨迹 x41.. y15..27；关闭 X 墨迹 (863,15)-(872,24)，无 min/max | 高 40、无底边线；图标 bbox (13,11)-(26,26)；标题墨迹 x40 y13..26；关闭 (863,14)-(872,23)，仅关闭键 | 图标/文字 1px 内缩与上移（字形/CJK 字体度量，允许） |
| 侧栏 + 搜索 | 宽 256；搜索框边框盒 x8..246、y50..77（239×28）、圆角 4、边 `#40434A`、无占位文字、放大镜 x18..33 | 同：`(8,50)-(246,77)` 逐像素一致，圆角 4，无占位文字 | 0 |
| 分类树 | 行高 25（选中条 x0..254 y112..136）、整行选中 `#2A4371`、选中文字 `#D1D3D9`；根组 13px 半粗文本 x40，子页 13px 文本 x50；滚动条 7px thumb `#3D3E3F` x246..252；部分页行右有项目范围小图标 | 行高 25、选中条 x0..254、#2A4371、文字 #D1D3D9；缩进 14+10×depth+16+10（x40/x50）；无行右范围图标；滚动条未显示（kit 隐藏式） | 滚动条与行右范围图标记为残余差异（R3-02 元数据/kit 滚动条） |
| 页头 | 高 36；面包屑 x272 y51..63 13px 半粗 `#D1D3D9`（`祖先 › 页名`）；右侧 back 墨迹 (806..817,52..61)、forward (832..843,52..61)、pin 盒 (853..874,46..67) 22×22 底 `#3E3F40` 图标 `#C3C5CB`；无页面图标/侧栏切换钮 | 高 36；面包屑 x272 y51..62；右侧三枚 24×24 gap2 右距 9；pin 默认未固定态透明，点击固定后底 `#40434A`（近 #3E3F40）；已删除页面图标与侧栏切换钮 | pin 默认态底色差异（keyide 默认未固定语义）；其余 ≤1px |
| 页脚 | 高 50 + 顶线 1px（y641）；帮助圆环 bbox (15,656)-(37,678) 色 `#BFC2C8`；OK 蓝盒 `(629,653)-(700,680)` `#3871E1` 白字；取消 `(713..784)` 边 `#40434A`；应用 `(797..868)` 边 `#33353B` 字 `#4C4F56` 禁用；按钮 72×28 圆角 4 间距 12 右距 15 | 高 51（含 1px 顶线 y641）；OK `(629,653)-(700,680)` 逐像素一致；取消/应用边框位置一致；帮助圆环 (15,656)-(36,677) | 帮助 1px 内，允许 |
| 颜色令牌 | 选中 `#2A4371`、主按钮 `#3871E1`、正文 `#D1D3D9`、图标 `#C3C5CB`、禁用文字 `#4C4F56`、分隔 `#26282C` | 暗色 JSON 逐项一致（新增 `keyide.settings.text-disabled` = gray-60；暗色 palette 补 gray-60 `#4C4F56`）；亮色补 text-disabled gray-60 | 0 |
| 默认页 | Appearance & Behavior > Appearance | 运行配置（产品默认页保留，R3-04 处理外观页内容） | 记为产品差异 |

### 10.3 证据与测试
- keyide 对比图：`.scratch/ui-parity-rework/R3-01-compare.png`（左 IDEA / 右 keyide）、`R3-01-settings-after.png`、`R3-01-settings-after-raw.png`、`R3-01-main-before.png`。
- 测试：`products/idea/src/theme/mod.rs::the_shipped_theme_lands_on_the_measured_settings_window`（新钉 884×692/256/全窗 `#191A1C`/选中/主按钮/正文/禁用文字）；`app/src/tests/settings/tests.rs` 改钉窗口 884×692、侧栏 256、页头 36、标题栏 40、页脚 51、无侧栏切换钮、保留关闭键。
- 门禁：fmt/clippy/check/test 全绿，**1030 passed / 5 ignored / 0 failed**（根 348、language-pack 21、platform 423+5、进程集成 3、cmake 7、product-idea 65、product-minimal 5、keyide-ui 158）。

## 11. R3 参考截屏与设置页线索（2026-12-21 采集，供 R3-02/R3-03/R3-04）
- Appearance & Behavior 实机根树：Appearance（选中）、Accessibility、Menus and Toolbars、System Settings▸（Updates、Notifications? …）、File Colors、Scopes、Notifications、Data Editor and Viewer、Quick Lists、Required Plugins、Trusted Locations、Path Variables、Presentation Assistant；顶层 Keymap、Editor▸、Plugins、Version Control▸（Git、GitHub、GitLab、Commit…）、Build, Execution, Deployment▸、Languages & Frameworks▸（Schemas and DTDs…）、Tools▸（Features Trainer、Terminal…）、**Advanced Settings**（顶层，位于 Version Control 之后/Tools 附近，Git 搜索截图可见）、Backup and Sync。搜索 CMake 返回 “Nothing to show”（本机 IDEA Community 无 CMake 设置页）。
- 页面真实选项线索：HTTP Proxy 页为 No proxy / Auto-detect（Automatic proxy configuration URL）/ Manual（HTTP/SOCKS、Host name、Port 80、No proxy for、Proxy authentication、Login/Password/Remember、Check Connection）；Editor > General 含 Mouse Control / Soft Wraps / Virtual Space / Scroll Offset；Git 页含 Path to Git executable / Commit 告警 / Push / Protected branches；Advanced Settings 含 Appearance（Enable Islands UI for custom themes, Requires restart）/ Bookmarks / Code Review Tools / Compiler；Notifications 含 balloon/system/location/list/Popup type/Show in tool window/Play sound/Don't ask again；Keymap 页含 Windows 方案下拉、Get more keymaps 链接、搜索框、动作树（Main Menu/Editor Actions/…）；Plugins 页含 Bundled/Suggested 区与详情面板。上述与现有 `catalog_*` 中大量 Ultimate/CLion 页（C/C++、Rust、Python、Docker、CMake、Database、AI、JavaScript/TypeScript 等）不符，R3-02/R3-03 需按 OSS 实机树逐项裁剪/纠正。

## 12. R3-02 设置分类树裁剪首片（2026-12-21，提交 `029c072`）

### 12.1 IDEA Community 2026.3 实机依据
- 根顺序（`idea-settings-overview.png` 实拍 y88..632，22 行）：外观与行为▾（Appearance、Accessibility、Menus and Toolbars、System Settings▸、File Colors、Scopes、Notifications、Data Editor and Viewer、Quick Lists、Required Plugins、Trusted Locations、Path Variables、Presentation Assistant）、Keymap、Editor▸、Plugins、Version Control▸、Build, Execution, Deployment▸、Languages & Frameworks▸、Tools▸、Backup and Sync（Advanced Settings 由 Git 搜索树确认在 Version Control 之后）。
- 外观与行为子页实测顺序：Appearance、Accessibility、Menus and Toolbars、System Settings、File Colors、Scopes、Notifications、Data Editor and Viewer、Quick Lists、Required Plugins、Trusted Locations、Path Variables、Presentation Assistant（旧目录把 Quick Lists 放在 Required Plugins 之后、Trusted Locations 之前，已纠正）。
- Version Control 搜索树（`probe-git.png`）：Git、GitHub、GitLab（本机 OSS 插件目录无 Perforce 插件）。
- 语言和框架 HTTP 搜索树（`idea-settings-search-http.png`）：`Languages & Frameworks > Schemas and DTDs > Default XML Schemas`（旧目录缺此页，已补 `language.default-xml-schemas`）。
- CMake 搜索（`idea-settings-cmake.png`）：树 “Nothing to show” + 内容 “Select configuration element in the tree to edit its settings”，本机 OSS 无 CMake 设置页；OSS `plugins/` 列表无 python/rust/cli(JavaScript/TypeScript)/database/AI Assistant/Docker/Make/Cargo/XSLT/CSS 等插件；`platform-tasks`、`platform-coverage`、`execution-serviceView`、`mcpserver`（仅插件市场 Bundled，无设置页）、`featuresTrainer`、`terminal`、`vcs-git/github/gitlab`、`grazie`、`markdown`、`mermaid`、`json`、`yaml`、`toml`、`java`/`Kotlin`/`Groovy`/`Maven`/`Gradle` 等存在。
- OSS 提取脚本 `extract_settings_tree.py` + `resolve_settings_tree.py`（不入库）：239 个 Configurable 标签，含 10 个 groupConfigurable（appearance/editor/proofread/project/build/profiler/language/ai/tools/other）；`ai` 组因无子页在实机隐藏。

### 12.2 keyide 裁剪结果
| 项 | 裁剪前 | 裁剪后（`029c072`） |
| --- | --- | --- |
| 目录节点（含分组） | 213 | **106**（93 叶页 + 13 分组） |
| Placeholder 叶页（通用真实控件页） | 172 | **85** |
| 已接通/活页 | 8 | 8（look-feel、keymap、plugins、run、debug、test、language.servers、advanced-settings） |
| 通用目录投影页数 | 180 | **93** |
| 通用页持久化选项总数 | 500 | **256** |

- 删除：`group.mcp`（Air 13 页 + MCP 服务器工具 + 技能）、`vcs.perforce`、`build.toolchains/build.cmake/build.meson/build.compiledb/build.makefile/build.custom-targets/build.python-interpreter/build.docker/build.python-console/build.cloud/build.dynamic-analysis/build.embedded/build.tools/build.env-dashboard/build.debugger.python/build.deploy`、`language.cpp/language.qml/language.rust/language.devicetree/language.javascript/language.js-runtime/language.nodejs/language.platformio/language.sql-dialects/language.sql-scopes/language.typescript/language.xslt/language.xslt-assoc/language.stylesheets/language.python`、`tools.ai-assistant/group.tools.database`；共 87 叶页 + 20 分组。
- 保留产品已接通页（run/debug/test/language.servers/advanced-settings）与实机可见页（Features Trainer、Terminal、Markdown、Mermaid 等）。
- keyide 实拍：`.scratch/ui-parity-rework/R3-02-settings-tree-after.png`（884×692）：根列表止于 `Backup and Sync`、`高级设置`；构建组展开为 运行配置/调试适配器/测试命令/调试器▸/覆盖率/运行目标。
- 测试：`ui/core/src/settings/catalog.rsmod.rs::community_tree_prunes_unbundled_pages_and_keeps_observed_order`（根顺序/外观子页顺序/VCS 11 子页/禁留 id/默认 XML 架构/106-93-13 计数）；`app/src/tests/settings/tests.rs` 改钉 85 通用页/256 选项/11 VCS 子页；`app/src/tests/settings/mod.rs` 改钉投影 93 页；全量门禁绿 **1031 passed / 5 ignored**（product-idea 66）。
- 余项（后续）：Community 实机剩余分组/页面已由 `e4fd18e` 补齐（Java/Kotlin/Groovy/Maven/Gradle/HTML/XML/JSON/YAML/TOML/Editor General 子页/System Settings 子页等），行右范围图标与滚动条已完成（见 §13）；其中 Java 生态页按新指令标“不做（非目标：Java 生态）”，其余页面内容逐页对齐转入 `docs/2026-12-21-settings-pages-parity-ledger.md`。

## 13. R3-02 余项收尾：侧栏滚动条 + 行右工程范围图标（2026-12-21，提交 `c1db3d0`）

### 13.1 环境
- IDEA 参考：`.scratch/idea-ref/settings/idea-settings-overview.png`（Islands Dark，Settings 客户区 884×692，窗口外框 900×700 @486,190）。
- keyide 实拍：`.scratch/ui-parity-rework/R3-02-after.png`（未展开外观组、20 行不溢出 → 无滑块）与 `R3-02-after-expanded.png`（展开外观与行为后 33 行溢出 → 显示滑块）；隔离配置 `%TEMP%\keyide-r302-cfg`、临时工程 `%TEMP%\keyide-r302-project`、窗口 1384×992 @20,20、Settings 客户区 884×692。

### 13.2 实测 vs keyide
| 区域 | IDEA 实测 | keyide `c1db3d0` 实拍/实现 | 差异结论 |
| --- | --- | --- | --- |
| 侧栏滚动条可见性 | 外观组展开（23+ 行溢出）时显示；未溢出（如搜索结果少）不显示 | `Scrollbar::vertical(&sidebar_scroll)` 叠于列表右缘；`row_count` 不超视口时 kit 自动跳过绘制；实拍未展开无滑块、展开有滑块 | 0 |
| 滚动条几何 | 滑块 x246..252（7px）、y89..596（随内容）；圆角 3.5；轨道透明（9px 区 x246..254） | 实拍 x246..252（7px）、y88..456（随内容）；圆角 3.5；轨道透明 | 宽度/圆角/位置一致；长度随 keyide 目录行数 |
| 滚动条颜色 | 叠底 `#191A1C` 上实测 `#3D3E3F`；叠选中 `#2A4371` 实测 `#485977`；ManyIslandsDark `ScrollBar.thumbColor` = `#80808059`（#808080 @ 35%） | 主题令牌 `keyide.settings.scrollbar-thumb` = `#80808059`；实拍叠底像素 (61,62,63) = `#3D3E3F`，与参考逐值一致 | 0 |
| 行右工程范围图标 | SVG 9×9（`expui/general/projectConfigurable_dark.svg`，绘制 9×8，bbox x229..237）；色 `#6F737A`；行右距（右缘 237，侧栏右内缘 255 → 17px） | 主题令牌 `keyide.settings.scope-icon` = `#6F737A`；内联 SVG 9×9、`size(9)`、`mr(9)`+行 `pr(8)`；实拍 bbox x229..237 y246..253（9×8）、主色 (111,115,122)=`#6F737A`（边缘抗锯齿 1–2 级差） | 位置/尺寸/颜色一致；仅抗锯齿边缘 |
| 适用行 | System Settings、File Colors、Scopes、Required Plugins、Path Variables、Version Control 等工程作用域行 | `run/debug/test/vcs.mapping/vcs.git/vcs.github/vcs.gitlab/language.servers` 等 `project_scoped` 节点；实拍运行配置/调试适配器/测试命令/Maven/Gradle/编译器/远程 Jar 仓库/语言服务器等行右显示 | 节点标记按目录元数据一致 |
| 主题 token 测试 | — | `theme::tests::the_shipped_theme_lands_on_the_measured_settings_window` 增钉 `scope_icon=#6F737A`、`scrollbar_thumb=#80808059`；`r3_05_scope_icons_keywords_dirty_markers_option_model_and_leave_confirm` 范围图标断言改钉 9×9 | 全绿 |

### 13.3 门禁
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check --workspace --all-targets` 全绿。
- `cargo test --workspace -j 2`：**1091 passed / 5 ignored / 0 failed**（根 349、language-pack 21、platform 429+5、进程集成 3、cmake 7、product-idea 66、product-minimal 5、keyide-ui 211）。

## 14. 设置页逐页像素对齐 #1：`look-feel` 外观（2026-12-21，提交 `ed1724a`）

### 14.1 环境与参考
- IDEA 参考：`.scratch/idea-ref/settings/look-feel.png`（IDEA Community 2026.3，Settings – IntelliJ IDEA Home，客户区 884×692，Islands Dark，English UI；只读导航到 Appearance & Behavior › Appearance）。
- keyide 实拍：`.scratch/ui-parity-rework/settings/look-feel/after.png`（884×692，隔离配置 `%TEMP%\keyide-parity-cfg` + 临时工程 `%TEMP%\keyide-parity-project`，Islands Dark，zh-CN），`before.png`（重做前卡片式旧页），`compare.png`（左 IDEA / 右 keyide），`after-light.png`（切 Islands Light 后实拍）。
- 语义/默认值来源：`_ref/intellij-community/platform/platform-impl/src/com/intellij/ide/ui/AppearanceConfigurable.kt`、`UISettingsState.kt`、`MainMenuDisplayMode.kt`、`AntialiasingType.java`、`IdeBundle.properties`（中文标签参考本机 `localization-zh.jar` 文本数据，未入库）。

### 14.2 外壳与内容逐项坐标（客户区 884×692，expected ID vs actual keyide）
| 区域 | IDEA 实测 | keyide `ed1724a` 实拍/几何断言 | 差值/结论 |
| --- | --- | --- | --- |
| 页头作用域图标 | 面包屑 Appearance 后 9×9 窗口图标 @ (527,51)-(535,59) | 同位置 9×9 `settings-header-scope`，#6F737A | 一致 |
| 内容视口/滚动条 | 纵向滑块 x875..881、y77..378（长 302，#3D3E3F）；横向滑块 y632..638、x259..841（长 583） | 纵向 x875..881、y78..379（长 302）；横向 y632..638、x258..840（长 583） | 长度/粗细/颜色一致；整体 1px 偏移（滚动视口原点取整） |
| 主题行 | 标签 x272；下拉盒 (320,85) 180×28、#26282C/边 #40434A/圆角 4；同步复选框 (516,91) 16×16；齿轮 16×16 | 标签 x272；下拉盒 (320,85) 180×28、同色同圆角；同步复选框 x516；齿轮图标受中文标签宽度右移（English 641 vs zh 654） | 下拉盒 0 差；齿轮位置差为 CJK 文案宽度 |
| 编辑器配色方案 | 标签 x296；下拉盒 (429,122) 194×28；后缀“Theme default”#73767C；齿轮 x636..651 | 标签 x296；下拉盒 (429,122) 194×28；后缀“主题默认”#73767C；齿轮 x635..650 | 0–1px（字形） |
| 不同工具窗口背景 | 复选框 (296,167) 16×16；说明 x320、两行 y193..218（英文 2 行） | 复选框 (296,167) 16×16；说明 x320、首行 y193..204（中文 1 行，容器高 35 保持后续行位） | 几何一致；行数差异为 CJK 文案宽度 |
| 自定义字体 | 复选框 (272,248) 16×16（行高 28）；字体下拉 (400,242) 266×28 禁用边 #33353B/字 #4C4F56；大小标签 x682；字号组合框 (714,242) 86×28（58+1+27 分隔） | 同坐标同尺寸同色；下拉盒几何断言 (400,242,266,28)/(714,242,86,28) | 0 |
| 分组标题 UI 选项 | 文本 x272 y306..318；横线 y312 #33353B x341..874 | 文本 x272 y306..317；横线 y312 x341..874 | 横线逐像素；文本 1px 字形差 |
| 双列复选框（左） | x296：紧凑模式 y332、始终显示完整路径 y384、项目颜色 y413、保持弹窗 y495；说明 x320 y358/439.. | 同行位 y332/384/413/495；说明 x320 y358/440（中文 1 行，固定高度保持 45px 槽位） | 行位 0 差；说明行数/宽度为 CJK 差异 |
| 双列复选框（右） | x611：Alt 拖放 y332、平滑滚动 y361（问号图标）、控件助记符 y390、菜单助记符 y419、菜单图标 y448 | 同行位 y332/361/390/419/448；x611 | 0 |
| 主菜单 | 标签 x296；下拉盒 (370,532) 221×28（“Hide under Hamburger Button”） | 标签 x296；下拉盒 (370,532) 221×28（“隐藏在汉堡按钮下方”） | 几何 0；文案本地化 |
| 背景图像按钮 | (296,580) 150×28、边 #40434A、圆角 4 | (296,580) 150×28、同边色 | 0 |
| 颜色令牌 | 内容底 #191A1C；下拉底 #26282C 边 #40434A；说明 #73767C；复选未选 #2B2D30/边 #5A5D63；选中 #3574F0；禁用字 #4C4F56；分隔线 #33353B；滚动条 #80808059 叠底 #3D3E3F | 主题令牌 `text-secondary/control-bg/control-border/checkbox-checked` 与实拍逐值一致；`the_shipped_theme_lands_on_the_measured_settings_window` 钉死 | 0 |
| 内容像素差统计（阈值 8，x256..866/y76..632） | — | 重做前 78903 px（23.26%）→ 重做后 31834 px（9.39%），剩余集中在中文/英文字形与 CJK 宽度差、隐藏下方分组的 1px 文字差 | 记录 |

### 14.3 选项/行为/未接线
- 已实现真实控件与草稿：主题下拉（Islands Dark/Light → Apply 调 `set_theme` 并同步图标主题）、编辑器配色方案下拉（主题默认/显式主题）、与操作系统同步（勾选禁用主题与配色下拉）、不同工具窗口背景、使用自定义字体（勾选启用字体/字号下拉，字体 4 项、字号 12/13/14/16/18/20）、紧凑模式、窗口标题完整路径、项目颜色、保持弹窗、主菜单 3 模式、仅按 Alt 拖放、平滑滚动、控件/菜单助记符、菜单图标、背景图像对话框（路径输入+确定/取消，写 `background_image_path`）、树视图 3 项、工具窗口 7 项 + 动态预览、演示模式缩放 5 项、抗锯齿 IDE/编辑器各 3 项（Subpixel/Greyscale/No antialiasing）。
- 持久化：UI 选项经 `idea.settings.look-feel.*`（29 个 App 作用域 raw key，`register_raw` 校验 bool/string）在 Apply 事务提交；取消/放弃页面恢复已保存草稿；主题/配色经 `appearance.settings` 随 Apply 提交。测试 `appearance_page_switches_theme_icon_syntax_language_and_reflows_text` 覆盖默认值、主题/配色切换、字号字体选择、菜单模式、背景对话框、Apply 落盘、放弃恢复、重开读回。
- 运行时未接线（总账登记）：同步系统、工具窗口背景色、自定义字体、紧凑模式、标题完整路径、项目颜色、保持弹窗、主菜单模式、Alt 拖放、平滑滚动、助记符/菜单图标、树视图/工具窗口/演示缩放/抗锯齿设置、背景图像渲染目前仅持久化真实控件值，尚未驱动对应运行时；图标主题/界面语言从本页移至既有外观 API（后续在系统设置页提供入口）。
- 测试：`appearance_page_switches_theme_icon_syntax_language_and_reflows_text`（重写覆盖 23 个控件/默认值/Apply/落盘/放弃/直接 API 图标与语言/树本地化）；新增 `appearance_page_matches_measured_layout_geometry`（主题/配色/字体/字号/主菜单/按钮盒与复选行位、页宽 640）。
- 门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1092 passed / 5 ignored / 0 failed**（根 350）；可见占位扫描 `TOTAL 5`（可见 0）。
- 实拍 Islands Light：`after-light.png`（主题与配色显示 Islands Light/主题默认、浅色控件/滚动条正常）。

## 15. 设置页逐页像素对齐 #2：`accessibility` 可访问性（2026-12-21，提交 `c58da85`）

### 15.1 环境与参考
- IDEA 参考：`.scratch/idea-ref/settings/accessibility.png`（首屏）、`accessibility-bottom.png`、`accessibility-bottom2.png`（滚动到底部两组声音信号），Islands Dark，客户区 884×692，English UI。
- keyide 实拍：`.scratch/ui-parity-rework/settings/accessibility/{before,after,compare}.png`，隔离配置 `%TEMP%\keyide-parity-cfg` + 临时工程，884×692，Islands Dark，zh-CN。
- 语义来源：`AccessibilityConfigurable.kt`、`SoundSignalsSettingsGroup.kt`、`UISettingsState.kt`、`IdeBundle.properties`/`UIBundle.properties`/`XDebuggerBundle.properties`（中文标签参考本机 localization-zh 文本数据）。

### 15.2 逐项坐标（expected ID vs actual keyide）
| 区域 | IDEA 实测 | keyide `c58da85` 实拍/几何断言 | 差值 |
| --- | --- | --- | --- |
| 内容宽度/滚动条 | 无横向滚动条；纵向滑块 x875..881、y77..365（长 289，#3D3E3F）；标题线右缘 x853 | 无横向滚动；纵向 x875..881、y78..366（长 289）；标题线右缘 x853（页宽 582） | 长度/颜色一致；纵向 1px 起点偏移 |
| 分组标题线 | Vision 线 y94；Screen Reader Mode 线 y264；Sound Signals 线 y434，均右至 x853 | Vision 线 y94；Screen Reader 线 y264；Sound Signals 线 y434（文本列中文标题宽度使线起点左移，CJK 文案差） | 竖向逐像素；线起点随标题宽度 |
| Vision / 缩放行 | 标签 x296；“Zoom:”组合框 (339,114) 86×28（57+1+28 分隔）、100%；说明文字 x437 起 #73767C “Change with …”；100% 时无重置链接 | 标签 x296；组合框 (339,114) 86×28；说明 x437 起 “通过 Alt+Shift+=…” #73767C；改 125% 出现“重置为默认”链接，点击回 100% | 盒 0 差；说明中文更长（CJK） |
| 视觉复选框 | 使用对比度滚动条 (296,154) 16×16；调整色觉 (296,183) 16×16 + 蓝色“How it works ↗” #71A1FE；说明 x320 y209..219 #73767C | 同行位同尺寸；链接 #71A1FE“运作方式 ↗”；说明 x320 首行 y209（CJK 1px 墨迹） | 盒 0 差；文本宽度 CJK 差 |
| 屏幕阅读器模式 | 支持屏幕阅读器 (296,284) + 右侧“Requires restart”；说明 x320 y310；播报通知 (320,336) 禁用已勾选 #393B40/勾 #6F737A/字 #4C4F56；公告模式 (477,365) 230×28 禁用边 #33353B/字 #4C4F56 | 全部同坐标同色；几何断言 (24,200)/(48,252)/(205,281,230,28) 相对页面原点 (272,84)；勾选支持后播报/公告模式启用并联动 | 0 |
| 声音信号 | Events 组 (296,454) + 子项 x320 y483/512/541（行距 29）；Status bar progress (296,578)；Code highlighting (296,615) 及其后 Diff view/Editor gutter/Editor folding 组；子项扬声器图标列 x530，glyph #C3C5CB | 同坐标同尺寸同行距；6 组 19 项全部渲染，三态组复选框点击全选/取消、单勾部分态显示横线；扬声器预览按钮 (530,483) 16×16 可点击触发系统提示音（Windows MessageBeep） | 0（图标 glyph 2px 宽差） |
| 禁用/选中令牌 | 禁用已勾选底 #393B40、勾 #6F737A、边 #5A5D63；链接 #71A1FE；说明 #73767C | 新增 `control-disabled-bg` = #393B40（亮色 #E9EAEE），复用 control-border/scope_icon/link/text-secondary；主题测试增钉 | 0 |
| 内容像素差（阈值 8） | — | after vs ref：25467/339160 = 7.51%（主要为中文/英文文案宽度与 CJK 墨迹 1–2px；结构坐标 0 差） | 记录 |

### 15.3 选项/行为/未接线
- 真实控件与草稿（29 个 `idea.settings.accessibility.*` raw key，App 作用域）：zoom（10 档 + 重置）、contrast_scrollbars、color_blindness + 运作方式说明、support_screen_readers（联动播报与公告模式）、announce_notifications（默认 true）、announce_mode（2 项）、sound_events 三子项、sound_status_bar_progress、Code highlighting 4 项、Diff view 4 项、Editor gutter 4 项、Editor code folding 2 项（合计 19 个声音信号，默认全关）。
- 测试：`accessibility_page_controls_defaults_linkage_apply_persist_and_reset`（28 控件存在/默认值/联动/链接说明/缩放重置/三态组/预览/Apply 落盘/放弃恢复/重开读回）、`accessibility_page_matches_measured_layout_geometry`（页宽 582 与 11 个控件相对坐标）；`every_leaf_page_renders_real_generic_controls_without_placeholder` 改为 115 通用页/351 选项 + 可访问性专用页断言。
- 运行时未接线：缩放 UI、对比度滚动条、色觉校准配色、屏幕阅读器支持/播报、公告模式与各声音信号触发目前仅持久化真实控件值；声音预览按钮在 Windows 上调用 `MessageBeep` 播放系统提示音。
- 门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1094 passed / 5 ignored / 0 failed**（根 352）；可见占位扫描 `TOTAL 5`（可见 0）。

## 16. 设置页逐页像素对齐 #3：`menus-toolbars` 菜单与工具栏（2026-12-21，提交 `b58f536`）

- 参考：`.scratch/idea-ref/settings/menus-toolbars.png`（首屏）、`menus-toolbars-bottom.png`（滚动到底部）。keyide 实拍/证据：`.scratch/ui-parity-rework/settings/menus-toolbars/{after,compare}.png`、`diff.json`（自动 diff：content 26778/339160=7.90%，sidebar 10.64%，header 12.35%，footer 2.63%）。
- 源码规格：`CustomizationConfigurable` / `CustomizableActionsPanel`（`_ref`），fixture `.scratch/settings-spec/menus-toolbars.json`。
- 几何对照：Add 按钮 (275,88) 72×28（边框 #40434A 圆角 4）；编辑/上移/下移/删除/还原图标按钮中心 x369/399/429/482/515，分隔线 x447；搜索框 (571,88) 294×28；列表盒 (272,124) 596×501 边框 #26282C；23 个根组行高 24（首行选中盒 (285,129) 570×24 #33353B 圆角 4），文本 x307/308、chevron x292..295；内部滑块 x858..864 y128..546（长 419，#80808059 叠底 #3D3E3F，与参考 y128..547 长 420 差 1px）。
- 行为：23 个菜单/工具栏根组与可展开子项；Add 对话框 9 个真实动作；自定义项编辑/上移/下移/删除；内置组隐藏与还原选定组/恢复所有默认设置；搜索实时过滤；`idea.settings.menus-toolbars.{hidden_groups,custom_entries}` 草稿 Apply/Reset/重开读回。测试：`menus_toolbars_page_tree_customize_apply_persist_and_restore`、`menus_toolbars_page_matches_measured_layout_geometry`。
- 运行时未接线：自定义条目/隐藏组尚未驱动主窗菜单与竖条；通用页计数更新为 114 页/347 选项；全量 **1096 passed / 5 ignored / 0 failed**（根 354）。
- 新流程：已按用户要求建立源码规格 fixture 批量抽取脚本 `.scratch/ui-parity-rework/_tools/build_settings_specs.py` → `.scratch/settings-spec/<page-id>.json`（109 非 Java 页：103 有选项，91 使用现有 spec.rs 作为显式 fallback，12 由源码直接抽取选项，48 页映射到 IDEA 源码类），自动截图 diff 脚本 `.scratch/ui-parity-rework/_tools/settings_page_diff.py` 输出 `diff.json`/`compare.png`。

## 17. 设置页批量自动验收进度（2026-12-21，源码 fixture 流程）

- 工具：`.scratch/ui-parity-rework/_tools/build_settings_specs.py`（109 非 Java 页 fixture：68 页映射 ConfigurableEP；48 页映射 IDEA 源码类；12 页源码直抽选项；91 页回退现有规格；`title_en` 82+22 补齐）、`settings_page_diff.py`（自动 diff JSON + compare.png）、`capture_batch.py`（IDEA 搜索导航截参考 + keyide 搜索导航截 after + diff）。
- 通用实现：`fixture_specs.rs`（99 页/294 选项生成规格，其余 15 页回退旧规格）+ IDEA 式通用表单（单组不画标题线、16px 复选框、28px 输入、恢复按钮）+ 99 个逐页 fixture 行为测试。
- 本轮自动采集页（#4–#21）content 区域 diff（阈值 8，区域 x256..866/y76..632，详细 JSON 见 `.scratch/ui-parity-rework/settings/<id>/diff.json`）：

| 页面 id | content diff | 状态 | 说明 |
| --- | --- | --- | --- |
| `system-settings.updates` | 7.30% | 待复验 | 自动 diff 已存盘；视觉残差见逐页总账 |
| `system-settings.privacy` | 13.54% | 待复验 | 自动 diff 已存盘；视觉残差见逐页总账 |
| `system-settings.date-format` | 5.37% | 待复验 | 自动 diff 已存盘；视觉残差见逐页总账 |
| `system-settings.language-region` | 5.97% | 待复验 | 自动 diff 已存盘；视觉残差见逐页总账 |
| `system-settings.certificates` | 5.54% | 待复验 | 自动 diff 已存盘；视觉残差见逐页总账 |
| `system-settings.http-proxy` | 4.85% | 完成（`d929c0c`） | 见 §23；中文标签列宽自适应右移 45px，其余 0 偏移 |
| `system-settings.passwords` | 2.81% | 完成（`8e35198`） | 见 §24；控件/图标 0 偏移，仅中文文案与动态配置路径差异 |
| `system-settings.elevation` | 4.84% | 阻塞 | 自动 diff 已存盘；视觉残差见逐页总账 |
| `system-settings.trusted-hosts` | 4.71% | 阻塞 | 自动 diff 已存盘；视觉残差见逐页总账 |
| `file-colors` | 3.82% | 完成（`096260f`） | 见 §25；表格/颜色块/行/链接 0 偏移；中文复选流式右移 |
| `scopes` | 1.04% | 完成（`d7ef019`） | 见 §26；MasterDetails 空态/分隔线/工具栏 0 偏移 |
| `notifications` | 12.83% | 待复验 | 自动 diff 已存盘；视觉残差见逐页总账 |
| `data-editors` | 22.03% → 7.61% | 完成（`d224f00`） | 见 §28；专用页/实时预览表/横向滚动，控件与网格几何 0 偏移，残差为密集文字子像素栅格与中英文文案 |
| `quick-lists` | 8.54% → 2.38% | 完成（`93577e4`） | 见 §29；Master-Details 空态/条目态/动作选择弹层，面板与表单 0 偏移，残差全为中英文文案字形/行数 |
| `required-plugins` | 6.10% → 1.89% | 完成（`20b68ba`） | 见 §30；说明文字 + 596×497 列表盒/工具栏/空态 + 项目级依赖编辑弹层，结构 0 偏移，残差仅中英文文案字形 |
| `trusted-locations` | 6.02% → 1.36% | 完成（`599ff5d`） | 见 §31；说明文字 + 596×511 列表盒/四按钮工具栏/空态 + 双存储列表编辑，结构 0 偏移，残差仅中英文文案与 ↑↓ 图标 1px |
| `path-variables` | 6.28% | 待复验 | 自动 diff 已存盘；视觉残差见逐页总账 |
| `presentation-assistant` | 8.25% | 待复验 | 自动 diff 已存盘；视觉残差见逐页总账 |

## 18. 设置页逐页像素对齐 #4：`system-settings.updates` 更新（2026-12-21，提交 `39088a3`）

### 18.1 环境与参考
- IDEA 参考：`.scratch/idea-ref/settings/system-settings.updates.png`（884×692，Islands Dark，English UI，侧栏分隔线 x255）。
- keyide 实拍/证据：`.scratch/ui-parity-rework/settings/system-settings.updates/{after,compare}.png`、`diff.json`（隔离配置 `%TEMP%\keyide-parity-cfg` + 临时工程，884×692，zh-CN）。
- 源码真值：`_ref/intellij-community/.../UpdateSettingsConfigurable.kt`（版本行/复选行 DSL 顺序与缩进/按钮/分隔组/推荐行/Toolbox 图标 40×40 与 12px 上间距/左间距 10）、`UpdateOptions.kt`（`isCheckNeeded`/`isPluginsCheckNeeded` 默认 true）、`IdeBundle/JavaBundle` 中文键、`UpdateSettingsUIProvider` 扩展的 JDK 两项；`toolbox.svg` 逐字节取自本机 IDEA OSS `lib/intellij.platform.icons.jar!/nodes/toolbox.svg`（Apache-2.0，已登记 THIRD_PARTY_NOTICES）。

### 18.2 逐项坐标（IDEA 参考 vs keyide 实拍/几何断言）
| 区域 | IDEA 实测 | keyide `39088a3` 实拍/几何断言 | 差值 |
| --- | --- | --- | --- |
| 页面宽度/原点 | 内容区 x272..867（宽 596），纵向滚动条 x875..881 | 页宽 596，原点 (272,85)，滚动条 x875..881 | 0 |
| 当前版本行 | 文本 y88..99 x272..706；主文 13px + 构建号 12px #73767C 同行 | 文本 y87..100（13px 中文墨迹），主文 + `Community 快照 · 2026-12-21` #73767C 同行 | 行位 0；墨迹/动态版本文案差 |
| 检查 IDE 更新 | 复选框 (272,122) 16×16 #3574F0；标签 x296..426；右侧 EAP 锁定提示 x444 起 #73767C | 复选框 (272,122) 16×16；标签 x296..376；提示 x393 起 #73767C（`EAP 版本只能通过 EAP 通道更新`）；标签与提示间距同为 17px | 盒 0；提示列左移来自中文标签较窄 |
| 检查插件更新 / 自动更新插件 | 复用 (272,151)、(296,180)；说明 x320，英文两行 y206..216 / y221..231 | (272,151)、(296,180)；说明 x320 中文 1 行 y206..217，固定两行槽位 39px 保持后续行位 | 控件 0；说明行数为 CJK 差异 |
| 检查更新按钮 + 上次检查 | 按钮 (272,255) 147×28 边 #40434A 圆角 4；文字居中；上次检查 x436 起 #73767C（`Last checked: …`） | 同坐标同尺寸同色；`检查更新(&C)…`；`上次检查: 从不` x436 起；点击调 `UpdaterService::check_now` 并刷新为“刚刚”+ 真实结果提示 | 0 |
| 显示新功能 / 检查 JDK 更新 | 复选框 (272,303)、(272,332) 16×16 | 同坐标同尺寸；默认均勾选 | 0 |
| 更新后自动删除旧 JDK | 子项缩进：复选框 (296,361) 16×16（未选 #2B2D30/边 #5A5D63），标签 x320 | 同坐标同尺寸同色；默认未勾选，点击可切换并持久化 | 0 |
| 分隔线 | y404，x272..867，1px #33353B | 几何断言相对页面 (0,319,596,1)，绝对 y404 #33353B | 0 |
| Toolbox 推荐 | 40×40 图标元素 (272,417)（彩色内容 x277..306 y420..453）+ 文字列 x322：标题 y420..432（白色半粗体 + 蓝色 Toolbox App #71A1FE + ↗）、说明两行 y440..452 / y457..469（行高 17，标题后 3px） | 图标元素 (272,417) 40×40（彩色 SVG 渐变/明暗与参考一致，内容 x277..306 y420..453）+ 标题 y420..433 + 说明 y440..451 / y457..468；链接点击显示真实 Toolbox App 地址 | 盒 0；CJK 字形墨迹 1px/宽度差 |
| 颜色令牌 | 内容底 #191A1C；选中复选 #3574F0；未选盒 #2B2D30/边 #5A5D63；按钮边 #40434A；分隔线 #33353B；次要文字 #73767C；链接 #71A1FE | 全部复用主题令牌并实拍逐值一致；toolbox.svg 彩色图不经单色 Icon 染色（用 `img(ImageFormat::Svg)` 保留渐变） | 0 |
| 内容像素差（阈值 8，x256..866/y76..632） | — | after vs ref：24723/339160 = 7.29%（sidebar 18.16%、header 13.86%、footer 2.63%）；remaining 全为英文参考 vs 中文文案字形/宽度与版本/日期/上次检查动态文本，控件/分隔线/图标像素位置 0 偏移 | 记录 |

### 18.3 选项/行为/测试
- 真实控件与 6 个 `idea.settings.system-settings.updates.*` raw key（App 作用域）：check_ide_updates=true、check_plugin_updates=true、plugins_auto_update=true、show_whats_new=true、check_jdk_updates=true、remove_outdated_jdks=false；16px 复选框 + 28px 描边按钮 + 彩色 Toolbox SVG + 分隔线。
- 行为：勾选切换实时脏标记；检查更新按钮调用真实 `UpdaterService::check_now()` 并刷新上次检查文案与消息；推荐链接显示真实 URL；Apply 事务写回 6 个键并清脏；放弃恢复已保存值；重开窗口读回持久化值；频道采用 EAP 锁定提示（参考实拍无频道下拉）。
- 测试：`updates_page_controls_defaults_apply_persist_and_reset`（14 控件/默认值/开关/检查更新/链接/Apply 落盘/放弃/重开）、`updates_page_matches_measured_layout_geometry`（页宽 596 与 9 处相对坐标：6 复选行、按钮、分隔线、推荐图标）；移除旧的通用 fixture 测试，通用页更新为 113 页/339 选项 + 3 个专用占位页（可访问性/菜单与工具栏/更新）。
- 未接线：频道选择（EAP 锁定态）、忽略更新管理（`ignoredBuildNumbers`）、JDK 自动清理执行仅持久化/提示，未驱动真实更新网络策略与 JDK 清理。
- 门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1196 passed / 5 ignored / 0 failed**（根 454）；可见占位扫描 `TOTAL 5`（可见 0）。

## 19. 设置页逐页像素对齐 #5：`system-settings.privacy` 数据共享（2026-12-21，提交 `301a692`）

### 19.1 环境与参考
- IDEA 参考：`.scratch/idea-ref/settings/system-settings.privacy.png`（884×692，Islands Dark，English UI，侧栏分隔线 x255）。
- keyide 实拍/证据：`.scratch/ui-parity-rework/settings/system-settings.privacy/{after,compare}.png`、`diff.json`（隔离配置 `%TEMP%\keyide-parity-cfg` + 临时工程，884×692，zh-CN）。
- 源码真值：`ConsentConfigurable.java` / `ConsentSettingsBody.kt` / `ConsentSettingsUi.java` / `UsageStatisticsConsentUi.kt` / `AiDataCollectionConsentUi.kt`（`_ref/intellij-community`）；同意项名称/正文取自本机 IDEA OSS `lib/intellij.platform.resources.jar!/consents.json`（`ai.data.collection.and.use.policy`、`eap`、`rsch.send.usage.stat`，无官方 localization-zh 翻译）；说明/分组标题与 AI 额外提示取自 `IdeBundle.properties` 中文资源。

### 19.2 逐项坐标（IDEA 参考 vs keyide 实拍/几何断言）
| 区域 | IDEA 实测 | keyide `301a692` 实拍/几何断言 | 差值 |
| --- | --- | --- | --- |
| 页面宽度 | 内容区 x272..867（宽 596） | 页宽 596、原点 (272,85) | 0 |
| 顶部说明 | 2 行 x272，行盒 y91/106（字形 y94..104、y109..119），链接 here #71A1FE + ↗ | 2 行槽位高 30（相对 0,6,596,30），中文说明 + 蓝色可点击“此处 ↗”；点击显示 `product_data_collection` URL | 槽位 0；行内 `here` 与中文宽度差 |
| 分组标题 | 文本 y158..170 x272..514；分隔线 y164 x521..867 #33353B | 标题块相对 (0,69,596,21)，文本 y158..169；分隔线 y164 右至 x867（中文标题较短使线起点 x484） | 竖线 y 0；线起点随中文标题宽度 |
| AI 详细数据收集 | 复选框 (296,184) 16×16 未选；标签 x320（13px 宽 259） | 复选框相对 (24,99,16,16) 即绝对 (296,184)；标签 x320 宽 255（Segoe UI 13px） | 盒 0；标签字宽 4px |
| AI 注释 3 段 | x320 宽 420：段1 4 行 y210/225/242/257（含链接行 +2px 行盒）、段2 2 行 y285/301、段3 4 行 y328/343/358/373；段间距 13 | 段1 4 行 y210/225/242/257（`collect`、`non-anonymous information ↗` 两段可点击策略链接），段2 固定 30px 槽 y285，段3 固定 60px 槽 y328/343/358/373；段间距 13 | 行位 0；中文/英文墨迹 1px |
| EAP 反馈 | 复选框 (296,399) 未选；标签 x320；注释 3 行 y425/440/457（Privacy Policy ↗ 链接行 +2px） | 复选框相对 (24,314,16,16) 即 (296,399)；标签齐全；注释 3 行 y425/440/457，`Privacy Policy ↗` 可点击显示 company/privacy URL | 0 |
| EAP 匿名统计 | 复选框 (296,483) 16×16 已勾选 #3574F0；标签 x320；注释段1 3 行 y509/524/539、段2 2 行 y567/582（here ↗） | 复选框相对 (24,398,16,16) 即 (296,483) 已勾选；段1 3 行 y509/524/539、段2 y567/582（`here ↗` 链接） | 0 |
| 颜色/字体 | 背景 #191A1C；次要文字 #73767C；链接 #71A1FE；复选已选 #3574F0/未选 #2B2D30 边 #5A5D63；正文 Segoe UI（13px 标签/12px 注释） | 同令牌同色；consents.json 英文正文用 Segoe UI（13/12px）匹配参考字宽，IdeBundle 中文说明沿用 YaHei | 英文标签/注释字宽差 ≤13px；颜色 0 |
| 内容像素差（阈值 8，x256..866/y76..632） | — | after vs ref：48672/339160 = 14.35%（sidebar 17.87%、header 15.09%、footer 2.63%）；亮度差 11.78%。差值来自 24 行正文的逐字形栅格（IDEA ClearType 子像素 AA 彩色边缘 vs keyide 灰度 AA；单行包围盒内约 38–42% 像素为 AA 差异）与中文说明/英文原文差异；控件/段落/行位坐标 0 偏移 | 记录 |

### 19.3 选项/行为/测试
- 真实控件与 3 个 `idea.settings.system-settings.privacy.*` raw key（App 作用域）：`ai_data_collection=false`、`eap_feedback=false`、`eap_usage_statistics=true`（参考 EAP 实拍已勾选）。
- 行为：三复选切换与脏标记；4 个链接（顶部此处、AI collect/non-anonymous information、Privacy Policy、使用统计此处）点击显示真实 URL；Apply 事务写回 3 键并清脏；放弃恢复已保存值；重开读回。
- 测试：`privacy_page_controls_defaults_links_apply_persist_and_reset`（12 控件/默认值/4 链接/切换/Apply/放弃/重开）、`privacy_page_matches_measured_layout_geometry`（页宽 596 + 5 处相对坐标：顶部说明、分组标题、3 个复选框）；移除旧通用 fixture 测试，通用页更新为 112 页/336 选项 + 4 个专用页（可访问性/菜单与工具栏/更新/数据共享）。
- 未接线：同意项仅持久化，未接入 JetBrains 遥测/反馈订阅/崩溃上报运行时；链接仅弹消息展示 URL（未打开系统浏览器）。
- 门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1197 passed / 5 ignored / 0 failed**（根 455）；可见占位扫描 `TOTAL 5`（可见 0）。

## 20. 设置页逐页像素对齐 #6：`system-settings.date-format` 日期格式（2026-12-21，提交 `8725bee`）

- 参考：`.scratch/idea-ref/settings/system-settings.date-format.png`（884×692，Islands Dark）；keyide 实拍/证据：`.scratch/ui-parity-rework/settings/system-settings.date-format/{after,compare}.png`、`diff.json`。
- 源码真值：`DateTimeFormatConfigurable.kt`（覆盖/缩进组/16 列文本框/校验/预览/美化组）、`DateTimeFormatManager.java`（默认 override=false、use24Hour=true、pattern=`dd MMM yyyy`、pretty=true）、`DateFormatUtil.java`（示例日期 2100-12-31 23:59、`HH:mm`/`h:mm a`）、`IdeBundle.properties` 中文键。
- 几何对照：覆盖复选框 (272,85) 16×16；日期文本框 (375,114) 176×28（禁用态背景 #191A1C、边 #33353B、文字 #4C4F56）；24 小时复选框 (296,154) 16×16 禁用已选（#393B40 底/#6F737A 勾）标签 x320 #4C4F56；预览 x296 y183 行高 15（`31 12月 2100 23:59`，禁用 #4C4F56）；美化复选框 (272,218) 16×16 #3574F0、标签 x296 #D1D3D9；说明 x296 y241 行高 15（“今天/昨天/10 分钟前”斜体）；键位与描述均通过几何断言（页宽 596）。
- 行为：覆盖切换启用/禁用缩进组；日期模式输入框实时更新预览；校验非法模式字母/未闭合引号/含时间模式字母（引号内除外），错误实时显示并阻止 Apply 落盘；24 小时切换 12/24 小时预览（`11:59 下午`/`23:59`）；美化格式切换；`idea.settings.system-settings.date-format.{override_system_date_format,use_24_hour_time,date_format_pattern,pretty_formatting}` Apply/放弃/重开读回。测试：`date_format_page_controls_defaults_linkage_validation_apply_persist_and_reset`、`date_format_page_matches_measured_layout_geometry`。
- 自动 diff（阈值 8）：content 8100/339160 = 2.39%（mean delta 1.43；sidebar 17.84%、header 14.95%、footer 2.63%）；剩余为中文标签/提示与英文参考文案及字体栅格差，控件/文本框/复选框/预览/说明位置 0 偏移。
- 通用页更新为 111 页/332 选项 + 5 个专用占位页；门禁 fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1198 passed / 5 ignored / 0 failed**（根 456）；可见占位扫描 `TOTAL 5`（可见 0）。

## 21. 设置页逐页像素对齐 #7：`system-settings.language-region` 语言和区域（2026-12-21，提交 `57be612`）

- 参考：`.scratch/idea-ref/settings/system-settings.language-region.png`（884×692，Islands Dark）；keyide 实拍/证据：`.scratch/ui-parity-rework/settings/system-settings.language-region/{after,compare}.png`、`diff.json`。
- 源码真值：`LanguageAndRegionConfigurable.kt` / `LanguageAndRegionUi`（两行下拉、commentRight 重启提示、区域注释超链接、Apply 后重启提示）、`Region.java`（8 个区域及 displayOrdinal：africa/americas/apac/china/europe/middle_east/oceania 后分隔线 + not_set）、`IdeBundle` 中文（语言:/区域:/需要重新启动/区域注释 3 段 `<br>`），帮助链接 topic `region-settings` → `https://www.jetbrains.com/help/idea/region-settings.html`。
- 几何对照：行1/行2 下拉 (338,85)/(338,125) 均 213×28、bg #26282C、边 #40434A、圆角 4、chevron 12px；标签 x272 垂直居中；重启提示 x565 y95..105 #73767C；区域注释 x338 行高 15（字形 y162/177/192），末段蓝色“文档 ↗”可点击；页宽 596，几何断言覆盖两下拉与注释块 (66,0/40,213×28)/(66,75,530×45)。
- 行为：语言下拉列出 `available_languages`（zh-CN/en-US）与“获取更多语言…”（点击提示插件页 Language Pack）；区域下拉列出 6 区域 + 分隔线 + “未指定”；两者选择进入草稿脏态；Apply 时语言经 `appearance::set_language` 立即生效并持久化（测试切 en-US → 恢复 zh-CN），区域写 `idea.settings.system-settings.language-region.region`（默认 china）；放弃草稿/重开读回；文档链接显示真实 URL。测试：`language_region_page_controls_dropdowns_apply_persist_and_reset`、`language_region_page_matches_measured_layout_geometry`。
- 自动 diff（阈值 8）：content 9615/339160 = 2.83%（mean delta 1.79；sidebar 11.83%、header 16.70%、footer 2.63%）；剩余为中文选中项（简体中文/中国大陆）与英文参考（English/China Mainland）、中文提示宽度及字体栅格差，下拉盒/标签/提示/注释位置 0 偏移。
- 通用页更新为 110 页/330 选项 + 6 个专用占位页；门禁 fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1199 passed / 5 ignored / 0 failed**（根 457）；可见占位扫描 `TOTAL 5`（可见 0）。

## 22. 设置页逐页像素对齐 #8：`system-settings.certificates` 服务器证书（2026-12-21，提交 `a8c6e34`）

- 参考：`.scratch/idea-ref/settings/system-settings.certificates.png`（884×692，Islands Dark）；keyide 实拍/证据：`.scratch/ui-parity-rework/settings/system-settings.certificates/{after,compare}.png`、`diff.json`。
- 源码真值：`CertificateConfigurable.java`（树空态、ToolbarDecorator 添加/移除、文件过滤 .crt/.cer/.pem/.der、Apply 写入 trust manager）、`CertificateConfigurableUi.kt`（复选框 + 占比 0.3 的分割器/标签 TOP + 无证书详情占位）、`IdeBundle` 中文（自动接受非可信证书(&A)/接受的证书:/无证书/未选择任何证书/选择证书/证书文件/格式错误/证书已存在/无法添加/无法移除）。
- 几何对照：复选框 (272,85) 16×16；标签「接受的证书:」x272 字形 y117..128；边框盒 (272,137) 596×120、1px #26282C、工具栏分隔线 y162；+ 图标横竖各 13px 中心 (285,149)、颜色 #C3C5CB（实拍 bbox 279..291×143..155 完全一致）；− 图标中心 (311,149)、13×1px #5A5A5A（bbox 305..317×149 一致）；空态「无证书」12px #73767C 居中 x≈570 字形 y192..202（参考 y192..201）；详情空态「未选择任何证书」13px #D1D3D9 居中 y445..455（参考 445..454）；几何断言覆盖页宽 596、复选框 (0,0,16,16)、边框盒 (0,52,596,120)、+ 按钮 (1,53,24,24)、− 按钮 (27,53,24,24)、详情区 (0,358,596,*)。
- 行为：接受非可信证书草稿切换；添加按钮打开「选择证书」页内对话框（证书文件过滤 .crt/.cer/.pem/.der，路径输入 + 确定/取消），校验空路径/扩展名/文件存在可读/非空/重复；成功加入列表并选中，列表项显示文件名、详情区显示真实文件名/绝对路径/字节数，移除按钮在有选中项时可用并可删除；`idea.settings.system-settings.certificates.{accept_non_trusted,accepted}`（bool + 路径数组）Apply/放弃/重开读回。测试：`certificates_page_controls_dialog_add_remove_apply_persist_and_reset`（含空路径/坏扩展名/缺失文件/有效文件/移除重加/Apply/放弃/重开）、`certificates_page_matches_measured_layout_geometry`。
- 运行时未接线：添加对话框以路径输入替代原生文件选择器；未解析 X.509 证书 CN/有效期/指纹，未写入 JVM/系统信任库（仅持久化路径列表）；列表/详情截图非空态无 IDEA 参考（总账登记）。
- 自动 diff（阈值 8）：content 4240/339160 = 1.25%（mean delta 1.18；sidebar 17.67%、header 15.95%、footer 2.63%）；剩余为中文文案与英文参考、字体栅格差；边框/图标/空态/详情文字位置 0 偏移。
- 通用页更新为 109 页/327 选项 + 7 个专用占位页；门禁 fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1200 passed / 5 ignored / 0 failed**（根 458）；可见占位扫描 `TOTAL 5`（可见 0）。

## 23. 设置页逐页像素对齐 #9：`system-settings.http-proxy` HTTP 代理（2026-12-21，提交 `d929c0c`）

- 参考：`.scratch/idea-ref/settings/system-settings.http-proxy.png`（884×692，Islands Dark，English UI）；keyide 实拍/证据：`.scratch/ui-parity-rework/settings/system-settings.http-proxy/{after,manual-dialog,compare}.png`、`diff.json`。
- 源码真值：`ProxySettingsUi.kt`（无代理/自动检测+PAC 复选与 URL/清空密码/手动 HTTP+SOCKS/主机/端口 0..65535 spinner/例外主机 RawCommandLineEditor+示例/代理认证登录密码记住/检查连接；自动组、手动组、认证组联动与 enabledIf）、`HttpProxyConfigurable.java`、`OverrideCapableProxySettings.kt`（默认 DIRECT/AUTO 状态、`ProxyPort` 默认 80、`ProxyConfiguration.autodetect`）、`UIBundle/IdeBundle` 中文（`proxy.direct.rb` 等 21 条 + 校验错误 6 条/连接检查 6 条）。
- 几何对照：页面宽 582；单选圆钮视觉 18×18（16px 槽位居中溢出 1px）中心 (279.5,98.5)/(279.5,127.5)/(279.5,259.5)/(303.5,288.5)/(373.5,288.5) 与参考一致；PAC 复选 (296,154) 16×16（下移修正 1px）；PAC URL 框 (532,149) 322×28、示例 x532 y186；清除密码 (296,212) 124×28；主机/端口/例外标签 x296；中文最长标签「不为以下项使用代理:」约 121px，按 IDEA FormBuilder 网格自适应列宽 130px，三行字段列整体右移 45px（主机 (426,310) 428×28、端口 spinner (426,350) 93×28 + 分隔 x491 + 文本墨迹 x470..484 + 实心三角 (500,358..369)/(500,366..370)（参考 +45）、例外 (426,390) 428×28 + 展开双向箭头 (831,397) 14×14 与参考 0 偏移），字段右边仍为 x=854；评论示例 x426（紧随例外字段起点）；代理身份验证复选 (296,451) 16×16、登录/密码框 (385,480)/(385,520) 469×28、记住复选 (385,560) 16×16 与参考一致；检查连接 (272,589) 132×28 0 偏移。颜色令牌：内容底 #191A1C、复选选中 #3574F0、未选 #2B2D30/边 #5A5D63、禁用 #393B40、描边 #40434A、禁用输入边 #33353B、字禁用 #4C4F56、链接 #71A1FE、外链箭头 #C3C5CB 全部逐像素一致。
- 行为/测试：默认自动检测（auto）、PAC 关、HTTP、端口 80、未认证；模式切换联动 PAC/手动/认证组禁用；系统代理链接、清空密码（清 auth/remember/login/password + CredentialStore）；例外主机展开对话框（多行 Textarea、逗号/换行归一化、确定/取消）；校验空主机/无效主机/端口/登录/密码/PAC URL 并在页脚报错阻止 Apply 并定位页；HTTP/SOCKS 单选与端口 ±、检查连接（本地监听成功/失败）；Apply 写 10 个 raw key，记住密码勾选才写 CredentialStore、取消记住/切走删除；放弃恢复已保存值；重开读回。测试：`http_proxy_page_controls_modes_validation_apply_persist_and_reset`、`http_proxy_exceptions_dialog_remember_credentials_and_edge_validation`、`http_proxy_page_matches_measured_layout_geometry`；通用页测试迁移到 `system-settings.passwords`。通用页更新为 108 页/323 选项 + 8 个专用占位页。
- 运行时未接线：系统代理设置链接仅显示 `ms-settings:network-proxy` 提示、检查连接为同步 TCP 连接探测（无 URL 输入对话框/真实 HTTP 请求）、记住密码仅控制 CredentialStore 落库、代理配置未驱动真实 HTTP 客户端。
- 自动 diff（阈值 8）：content 16443/339160 = 4.85%（mean delta 2.838；sidebar 17.64%、header 14.60%、footer 2.63%）；剩余为英文参考 vs 中文文案、CJK/拉丁字体栅格与中文标签导致的字段列右移 45px，其余控件盒/图标/文字行位 0 偏移。
- 门禁 fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1202 passed / 5 ignored / 0 failed**（根 460）；可见占位扫描 `TOTAL 5`（可见 0）。

## 24. 设置页逐页像素对齐 #10：`system-settings.passwords` 密码（2026-12-21，提交 `8e35198`）

- 参考：`.scratch/idea-ref/settings/system-settings.passwords.png`（884×692，Islands Dark，English UI；由本机 IDEA Community 2026.3 只读导航重新采集，旧批次该文件误为 HTTP 代理重复图）；keyide 实拍/证据：`.scratch/ui-parity-rework/settings/system-settings.passwords/{after,menu,browse-dialog,compare}.png`、`diff.json`。
- 源码真值：`PasswordSafeConfigurable.kt`（保存密码 buttonsGroup：Windows 仅显示 In KeePass / Do not save；KeePass 缩进组：数据库 TextFieldWithBrowseButton + 文件夹选择、actionsButton 清除/导入/更改主密码、PGP 复选框 + 中列宽下拉；PGP 无密钥文案；Apply 校验与 KeePass 后端切换）、`PasswordSafeSettings.kt`（默认 provider、`keepassDb`、`pgpKeyId`、`isRememberPasswordByDefault=true`）、`CredentialStoreBundle.properties` 中文（保存密码:/在 KeePass 中/数据库:/使用 PGP 密钥保护主密码(未配置密钥)/不保存，重启后忘记密码/清除密码/导入/更改主密码/移除密码/校验错误 6 条）。
- 几何对照：页面宽 596（x272..867）；「保存密码:」x272 行高 16；在 KeePass 圆钮视觉 18×18 槽位 (296,110) 中心 (303.5,117.5)、标签 x320；数据库行标签 x320 宽 64、路径框 (384,139) 456×28 边 #40434A 底 #191A1C、框内文件夹图标墨迹 (817,147)-(830,158) color≈#868A91、框外齿轮+右下角标墨迹 (850,146)-(860..865,161) #C3C5CB；PGP 复选 (320,185) 16×16 边 #5A5D63/底 #2B2D30、标签 x344、下拉框 (709,179) 159×28 禁用边 #33353B 底 #191A1C + chevron 墨迹 (850,192)-(857,195)；不保存圆钮中心 (303.5,226.5) 标签 x320——以上盒位/图标/文字行位与参考 0 偏移。字体差异：中文 13px 墨迹高 12px vs 英文 x-height 9px（标题/标签基线一致）。
- 行为/测试：默认 Keepass、数据库默认 `<config_dir>/c.kdbx`（隔离配置下动态路径，参考 IDEA 为 `%APPDATA%/JetBrains/IdeaIC2027.1/c.kdbx`）、pgp_enabled=false；Keepass/不保存切换禁用/启用数据库行、文件夹、齿轮与 PGP 组；文件夹按钮打开「选择 KeePass 数据库文件」对话框（目录自动追加 c.kdbx、空/.kdbx 扩展名错误、确定/取消）；齿轮菜单清除（文件存在才启用）/导入/更改主密码（路径非空才启用），点击给出后端不可用错误并关闭；PGP 勾选后下拉可点并提示未配置 PGP 密钥；Apply 校验路径为空/目录/非 .kdbx 并在页脚报错定位页；Apply 持久化 `idea.settings.system-settings.passwords.{provider,keepass_db,pgp_enabled}`；放弃恢复已保存值；重开读回。测试：`passwords_page_controls_providers_linkage_validation_apply_persist_and_reset`、`passwords_page_matches_measured_layout_geometry`；通用页测试迁移到 `language.mermaid`。通用页更新为 107 页/320 选项 + 9 个专用占位页。
- 运行时未接线：KeePass kdbx 数据库读写/加解密与主密码流程、PGP 密钥列表（gpg）未接入；菜单操作仅返回后端不可用错误；provider 仅持久化，未切换真实 PasswordSafe 存储。
- 自动 diff（阈值 8）：content 9533/339160 = 2.81%（mean delta 2.781；sidebar 17.84%、header 14.09%、footer 2.63%）；剩余为英文参考 vs 中文文案、动态配置路径文本与字体栅格差，所有控件盒/图标/行位 0 偏移。
- 门禁 fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1203 passed / 5 ignored / 0 failed**（根 461）；可见占位扫描 `TOTAL 5`（可见 0）。

## 25. 设置页逐页像素对齐 #13：`file-colors` 文件颜色（2026-12-21，提交 `096260f`）

- 参考：`.scratch/idea-ref/settings/file-colors.png`（884×692，Islands Dark，English UI）；keyide 实拍/证据：`.scratch/ui-parity-rework/settings/file-colors/{after,color-menu,compare}.png`、`diff.json`。
- 源码真值：`FileColorsConfigurable.kt`（三复选联动、596 表格 TableModel、工具栏 +/−/↑/↓、表头/颜色单元格/帮助图标、说明与「管理作用域」链接跳转 scopes）、`FileColorsModel.java`（默认预定义作用域 非项目文件=Yellow、测试=Green，应用级 local 与项目级 shared 两组）、`FileColorManagerImpl.java`（三开关默认 true、7 内置颜色 Blue/Green/Orange/Rose/Violet/Yellow/Gray + 自定义、颜色名排序）；暗色色值取 ManyIslandsDark `FileColor.{Yellow:#291f1c,Green:#1c261c,...}`；中文文案/作用域名取自 localization-zh `IdeBundle/CredentialStoreBundle/AnalysisBundle/ProjectConceptBundle`。
- 几何对照：页面宽 596；顶部三复选框 y85 16×16（启用未勾选 #2B2D30/#5A5D63；后两项禁用已勾选 #393B40/#6F737A，因中文标签更长采用 16px 间距流式布局，后两项分别右移约 8px/50px 防重叠）；表格 (272,114) 596×444 边框 1px #26282C、工具栏高 25（+ 墨迹 (279,120)-(292,134) #C3C5CB、− (305,126) 13px、↑ (332,121)-(343,132)、↓ (358,121)-(369,132) 禁用 #5A5A5A）、表头高 25 + 列分隔 x471/x669、表头标签 x276/x474/x672、帮助 ? 图标 (787,145)-(800,158) 0 偏移；行高 28：行0 y165 非项目文件=黄色 #291F1C 色块 x471..668（198×28）+ 下拉箭头墨迹 (654,176)-(661,181) + VCS 复选 (674,171) 16×16，行1 y193 测试=绿色 #1C261C + VCS (674,199)；说明 12px #73767C 墨迹 (272,567) 行位 0，两行固定布局槽位（中文单行）保持链接「管理作用域(&M)…」墨迹 (273,612)-(379,624) 与参考 (273,612)-(375,623) 同行；无页面滚动条（去除 2px 溢出）。
- 偏差记录：源码 `FileColorManagerImpl._isEnabled` 默认 true，但参考 IDEA 实机为未启用状态（enabled=false、tabs=true、project_view=true）；为与参考实拍 1:1 对齐，keyide 默认取参考状态并在图表/测试中固定。
- 行为/测试：填充/启用联动（未启用时后两项禁用）；行选择与单选按钮组启用态；移除行；+ 两步弹层（作用域→颜色含 7 内置色块+自定义）；添加已存在作用域更新颜色并选中；上移/下移仅同组（local/shared 不互移）；VCS 勾选把行移入共享组、取消移回本地并做重复作用域覆盖；行颜色下拉（内置/自定义）；自定义颜色对话框校验 #RRGGBB 错误与成功；VCS 帮助图标页脚提示；管理作用域链接延迟跳转 `scopes` 页；Apply 持久化 `idea.settings.file-colors.{enabled,use_in_editor_tabs,use_in_project_view,local_scopes,local_colors,shared_scopes,shared_colors}`；放弃恢复、重开读回。测试：`file_colors_page_controls_colors_order_vcs_custom_apply_persist_and_reset`、`file_colors_page_matches_measured_layout_geometry`。通用页更新为 106 页/317 选项 + 10 个专用页。
- 运行时未接线：三开关/颜色配置仅持久化并驱动本页，未驱动编辑器标签页/项目视图实际着色；VCS 共享仅本页分组持久化未写 `.idea`；添加弹层的重复作用域确认对话框简化为直接更新颜色；内置颜色未接入亮色主题令牌（固定 ManyIslandsDark 值）。
- 自动 diff（阈值 8）：content 12966/339160 = 3.82%（mean delta 2.482；sidebar 18.09%、header 10.32%、footer 2.63%）；剩余为英文参考 vs 中文文案与字体栅格、复选流式中断位与工具栏 SVG 抗锯齿差，表格/颜色/行/链接几何 0 偏移。
- 门禁 fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1204 passed / 5 ignored / 0 failed**（根 462）；可见占位扫描 `TOTAL 5`（可见 0）。

## 26. 设置页逐页像素对齐 #14：`scopes` 作用域（2026-12-21，提交 `d7ef019`）

- 参考：`.scratch/idea-ref/settings/scopes.png`（884×692，Islands Dark，English UI；由本机 IDEA Community 2026.3 只读导航重采，旧批次该文件误为文件颜色重复图）；keyide 实拍/证据：`.scratch/ui-parity-rework/settings/scopes/{after,compare}.png`、`diff.json`。
- 源码真值：`ScopeChooserConfigurable.java`（MasterDetails：工具栏 Add 本地/共享、Delete、Copy、SaveAs、MoveUp/MoveDown 溢出；空态 `scopes.no.scoped` 与 `scope.chooser.select.scope.text`；添加输入校验非空/非预定义；重名 Apply 校验）、`ScopeConfigurable.java`（共享复选 `share.scope.checkbox.title` + help、模式编辑 `label.scope.pattern`）、`IdeBundle/LangBundle/ProjectBundle/AnalysisBundle/ProjectConceptBundle` 中文资源。
- 几何对照：页面视觉原点 (256,76) 全出血 628×565（左侧紧贴侧栏分隔、右侧到窗口 884，滚动容器 y76..632 裁切底部 8px）；左栏 (256,76) 125×565、分隔线 (381,76) 1×565 #26282C、右栏 (382,76) 502×565；左工具栏 h23 底部 1px #26282C（y98）；+ 图标墨迹 x262..276 y79..93 #C3C5CB（带右下三角），− x288..300 y85 13×1、复制 x315..326 y79..91、另存为 x341..352 y80..91、溢出 › x369..373 y82..89（禁用 #5A5A5A）；左空态文字「未添加作用域。」13px #73767C 在左栏居中（盒 (256,275,125,16)，参考英文墨迹 (264,277)-(371,289)）；右空态文字「在此处选择作用域以查看或编辑其详细信息」13px #D1D3D9 在右栏居中（盒 (382,350,502,16)，参考英文墨迹 (503,352)-(763,364)）。
- 行为/测试：空态下删除/复制/另存为禁用；溢出菜单含上移/下移且空态禁用；+ 打开本地/共享弹层 → 添加新作用域对话框（默认唯一名「未命名」），校验空名/预定义名/重名；确认后加入列表并选中，右栏出现共享复选+帮助、名称与模式输入；编辑名称/模式实时反映到列表/脏状态；共享复选与帮助提示；复制配置插入「未命名」副本；另存为相反作用域对话框；溢出菜单上移/下移；删除选中项；Apply 校验名称（空/预定义/重复）并持久化 `idea.settings.scopes.{names,shared,patterns}`；放弃恢复、重开读回。测试：`scopes_page_controls_add_validate_copy_save_move_apply_persist_and_reset`、`scopes_page_matches_measured_layout_geometry`。通用页更新为 105 页/314 选项 + 11 个专用页。
- 运行时未接线：作用域列表仅持久化名称/共享/模式字符串，未接入 PSI/包集模式语法校验与项目索引、检查、搜索的实际作用域匹配；共享标志仅本地存储未写 `.idea`；作用域行无共享/本地图标与模式验证即时错误（源 ScopeEditorPanel 预览未实现）。
- 自动 diff（阈值 8）：content 3522/339160 = 1.04%（mean delta 0.90；sidebar 12.28%、header 9.55%、footer 2.63%）；剩余为英文参考 vs 中文文案、工具栏 SVG 抗锯齿与分隔线底部 8px 裁切差。
- 门禁 fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1205 passed / 5 ignored / 0 failed**（根 463）；可见占位扫描 `TOTAL 5`（可见 0）。

## 27. 设置页逐页像素对齐 #15：`notifications` 通知（2026-12-21，提交 `c919783`）

### 27.1 环境与参考
- IDEA 参考：`.scratch/idea-ref/settings/notifications.png`（884×692，Islands Dark，English UI；侧栏分隔线 x255，内容区 x272..867）。
- keyide 实拍/证据：`.scratch/ui-parity-rework/settings/notifications/{before,after,compare}.png`、`diff.json`（隔离配置 `%TEMP%\keyide-parity-notif-cfg` + 临时工程，884×692，zh-CN；`before.png` 为重做前通用页旧实拍）。
- 源码真值：`NotificationsConfigurable.java` / `NotificationsConfigurableUi.kt` / `NotificationsConfigurablePanel.java` / `NotificationSettingsUi.kt` / `NotificationSettings.kt` / `DoNotAskConfigurableUi.kt` / `NotificationsConfigurationImpl.java` / `NotificationLocation.kt`（`_ref/intellij-community`）；中文标签取自本机 `localization-zh` `IdeBundle`（`notifications.configurable.*`）与 `IdeCoreBundle`（`notification.type.*`）；`expui/actions/notifications{TopRight,BottomRight,TopLeft,BottomLeft}_dark.svg` 与 `playSound_dark.svg` 逐字节取自本机 IDEA OSS `lib/intellij.platform.icons.jar`（Apache-2.0，已登记 `THIRD_PARTY_NOTICES.md`）。

### 27.2 逐项坐标（IDEA 参考 vs keyide 实拍/几何断言）
| 区域 | IDEA 实测 | keyide `c919783` 实拍/几何断言 | 差值 |
| --- | --- | --- | --- |
| 页面宽度/原点 | 内容区 x272..867（宽 596） | 页宽 596、原点 (272,85)，内容全高 540 无纵向滚动条 | 0 |
| 显示气球通知 / 启用系统通知 | 复选框 (272,85)/(272,114) 16×16 已选 #3574F0；标签 x296 | 相对页 `(0,0,16,16)`/`(0,29,16,16)`；标签 pl8 即 x296；点击切换与分区联动 | 0 |
| 通知位置行 | 标签 x272 行高 28（字形 y152..161）；下拉盒 (398,143) 191×28（x398..588）、1px 边 #40434A、bg #26282C、圆角 4；方向图标墨迹 x409..420；文本 Bottom Right x430 起；`default` 后缀 x512 起 #73767C；chevron 墨迹 x571..578 | 相对页标签 `(0,58,126,28)`、下拉 `(126,58,191,28)` 即绝对 (398,143)；图标 16×16 起点 x407（墨迹 409..420）、文本 pl7 即 x430、后缀 pl6、chevron 12px 右距 8；`bottom_right` 显示“右下”+`default` | 盒/图标/字位 0；中文标签较短 |
| 通知组列表盒 | (272,183) 364×214（含 1px #26282C 边框、圆角 4）；内首行 (281,184) 332×24 选中底 #33353B；行高 24、文字 pl8 x289；内部滚动条轨道 9px / 滑块 7px 右距 | 列表盒相对 `(0,98,364,214)`；首行 `(9,99,332,24)` 同坐标同色；行高 24、pl8；Scrollbar track 9 / thumb 7 inset 2 | 盒/行 0；滚动条滑块长度随真实分组数（keyide 11 组 vs 参考 9+ 组） |
| 右侧“弹出窗口类型” | 标签 x652 字形 y193..204；下拉 (728,183) 127×28（Bg #26282C、边 #40434A、圆角 4）文本 Balloon x738 起 | 标签相对 `(380,98,76,28)`（绝对 x652）；下拉 `(456,98,127,28)`（绝对 728,183）；`controls::combo_box` 同令牌；中文“气球”/“粘性气球”/“无弹出窗口” | 盒 0；中文文案宽差 |
| 在工具窗口中显示 / 播放声音 | 复选框 (652,223)/(652,252) 16×16（工具窗已选 #3574F0、播放未选 #2B2D30/边 #5A5D63）；标签 x676；扬声器图标墨迹 (759..771,254..265) #C3C5CB | 相对 `(380,138,16,16)`/`(380,167,16,16)`；标签 pl8 即 x676；预览按钮 `(486,167,16,16)` 即绝对 (758,252)（墨迹 759..771/254..266），Icon 用 s.icon #C3C5CB | 0（图标 1px 墨迹高差） |
| 不再询问标签/边框盒 | 标签字形 y420..432 x272；边框盒 (272,440) 596×185 1px #26282C；禁用减号图标 (279..291,452) #5A5A5A | 标签相对 y332 高 16；盒相对 `(0,355,596,185)`；减号按钮相对 `(1,356,24,24)`，13×1 横线居中墨迹 (279..291,452) #5A5A5A | 0 |
| 颜色令牌 | 内容底 #191A1C；选中复选 #3574F0；未选盒 #2B2D30/边 #5A5D63；下拉边 #40434A；列表边框/分隔 #26282C；选中行 #33353B；次要字/默认后缀 #73767C；列表边框 #26282C | 全部复用 `s.content_bg / checkbox_checked / control_bg / control_border / input_border / border / menu_border / text_secondary / menu_bg`；实拍逐值一致 | 0 |
| 内容像素差（阈值 8，x256..866/y76..632） | — | 重做前 43511/339160=12.83% → 重做后 **16786/339160 = 4.95%**（mean delta 4.424；sidebar 12.73%、header 10.46%、footer 2.63%）；剩余为英文参考 vs 中文文案/字体栅格、真实通知分组名不同（keyide 11 个真实分组 vs IDEA 静态组列表）与滚动条滑块长度 | 记录 |

### 27.3 选项/行为/测试
- 真实控件与 4 个 `idea.settings.notifications.*` raw key（Application 作用域）：`show_balloons=true`、`system_notifications=true`、`notification_location="bottom_right"`（4 项：右上/右下/左上/左下）、`groups={}`（分组覆盖：`display_type` none/balloon/sticky_balloon、`should_log`、`play_sound`）；`do_not_ask=[]`（可选已持久化列表，本页可选中移除）。列表分组来自 `NotificationService::group_descriptors()` 真实注册分组（IDE 内置 10 组 + 产品/插件组），显示名按小写排序；无分组时显示“未配置通知”。
- 行为：两项全局开关；位置下拉菜单 4 项带方向图标与 `default` 后缀；分组行选择不置脏；弹出窗口类型菜单 3 项（无弹出窗口/气球/粘性气球）且受“显示气球通知”联动禁用（菜单不可打开、显示无弹出窗口）；“在工具窗口中显示”/“播放声音”切换选中组设置；扬声器按钮调用 Windows `MessageBeep` 并页脚提示“已预览声音：<组>”；不再询问列表选中行后减号启用，移除进入草稿；Apply 事务写回并清脏，同时把分组 `display_type` 同步回 `NotificationService` 描述符（Toast/通知中心真实消费者读取）；放弃草稿恢复已保存值；重开窗口读回持久化值。
- 测试：`notifications_page_controls_groups_menus_apply_persist_and_reset`（控件存在/默认值/分组选择/弹出类型菜单/工具窗/播放声音/预览/系统通知/位置菜单/显示气球联动/Apply 落盘/描述符同步/放弃/重开）、`notifications_page_do_not_ask_list_removal_apply_persist_and_reset`（预置两条不再询问、选中移除、Apply 持久化、重开读回）、`notifications_page_matches_measured_layout_geometry`（页宽 596 与 15 处相对坐标：两复选、位置标签/下拉、列表盒、首行、右侧标签/下拉、两复选、扬声器、不再询问标题/盒/减号按钮）。
- 运行时未接线：`show_balloons`/`system_notifications`/`notification_location`/分组 `should_log`/`play_sound` 目前仅持久化（分组 `display_type` 已驱动 Toast/通知中心描述符）；不再询问列表无运行时询问拦截后端，仅持久化可移除条目；位置下拉尚未驱动真实通知气泡摆放。
- 通用页规格清理：`spec.rs`/`fixture_specs.rs` 删除 notifications 旧 4 选项通用规格；`notifications` 工厂 key 切换为专用页。
- 门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1144 passed / 5 ignored / 0 failed**（根 375、platform 441+5 ignored、product-idea 72、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。

## 28. 设置页逐页像素对齐 #16：`data-editors` 数据编辑器和查看器（2026-12-21，提交 `d224f00`）

### 28.1 环境与参考
- IDEA 参考：`.scratch/idea-ref/settings/data-editors.png`（884×692，Islands Dark，English UI；侧栏分隔线 x255，内容区 x272..867）。
- keyide 实拍/证据：`.scratch/ui-parity-rework/settings/data-editors/{before,after,compare}.png`、`diff.json`（隔离配置 `%TEMP%\keyide-parity-dataed-cfg` + 临时工程，884×692，zh-CN；`before.png` 为重做前通用页旧实拍 22.03%）。
- 实时 IDEA 对照：本机 IDEA Community Settings → `Data Editor and Viewer` 打开核对启用态（勾选自定义字体、交替行颜色、布尔值 `Text`/`Checkboxes` 下拉与预览表实时刷新）；实时窗口侧栏宽 286px 与旧参考 255px 不同，像素测量以恢复的 884×692 旧参考为准。
- 源码真值：本机 IDEA 2026.3 内置 `com.intellij.grid` 插件（`grid-plugin.jar` / `intellij.grid.impl.jar` / `intellij.grid.core.impl.jar`）：`DataGridAppearanceConfigurable.java` / `DataGridAppearanceConfigurableKt.java` / `DataGridFontOptionsPanel.java` / `DataGridAppearanceSettingsImpl.java` / `TableAndTextCsvFormatPreview.java`；复用 `_ref/intellij-community` 的 `AbstractFontOptionsPanel.java` 与 `EditorFontsConstants.java`；中文标签对应本机 `localization-zh` 的 `IdeBundle`/`DataGridBundle` 资源；20 行预览数据取自 `TableAndTextCsvFormatPreview` 的 `DUMMY_HEADER`/`DUMMY_DATA`；排序双三角与复选勾图标为独立绘制 SVG，未复制图标资产。

### 28.2 逐项坐标（IDEA 参考 vs keyide `d224f00` 实拍/几何断言）
| 区域 | IDEA 实测 | keyide `d224f00` 实拍/几何断言 | 差值 |
| --- | --- | --- | --- |
| 页面宽度/原点/滚动 | 内容区 x272..867（宽 596），页面宽 692 触发横向滚动条（y632..638，滑块 x258..828）；纵向滚动条 x875..881 | 页宽 692、原点 (272,85)、页高 736，`page_content_width("data-editors")=Some(692.)`，横向滚动条真实出现；纵向滚动条真实出现 | 0（滑块长度随壳层内边距，见像素差） |
| 使用自定义字体 | 复选框 (272,85) 16×16；标签 x296 字形 y88..97 | 相对页 `(0,0,16,16)`，标签 pl8 即 x296；勾选联动启用行 2 并置脏 | 0 |
| 字体族下拉（行 2） | 下拉盒 (296,114) 266×28（1px 边、圆角 4、禁用底透明）；禁用文字 JetBrains Mono x305 起 y123..132 #4C4F56；chevron 右侧 | 相对页 `(24,29,266,28)` 即 (296,114)；padding-left 8 → 墨迹 x305 y123..132 #4C4F56；启用后菜单 4 项（页面根部覆盖层，不被后续控件遮挡） | 盒/文字起点 0；UI 字体宽度与 chevron 1px 差 |
| 字号输入 | 框 (610,115) 44×28；禁用文本 `13.0` 12px 墨迹 x620..641 y124..132 #4C4F56 | 相对页 `(338,30,44,28)` 即 (610,115)；禁用态自绘 #4C4F56 12px（不走 Input 0.5 透明度），墨迹 x620..642 y124..132；启用态 Input padding 8px，4–40，非法回退 12.0 | 盒/墨迹起点 0；UI 字体宽 1px |
| 行高输入 | 框 (742,115) 44×28；禁用文本 `1.2` 墨迹 x752..766 y124..132 #4C4F56 | 相对页 `(470,30,44,28)` 即 (742,115)；墨迹 x752..767 y124..132；启用后 0.6–3.0，非法回退 1.0 | 盒/墨迹起点 0；UI 字体宽 1px |
| 大小/行高标签 | 标签起点 x306/x398，行高 28 垂直居中，禁用 #4C4F56 | 相对 `(306,29,28)`、`(398,29,28)` 区域（绝对 x306/398），同色同基线 | 0 |
| 交替行颜色 | 复选框 (272,163) 16×16；标签 x296 字形 y166..175 | 相对页 `(0,78,16,16)` 即 (272,163)；勾选后奇数行 #1F2024/偶数行 #191A1C、隐藏 1px 水平分隔线（`striped ⇒ showHorizontalLines(!striped)`） | 0 |
| 将布尔值显示为 | 标签 x272 行高 28 字形 y193..204；下拉 (421,192) 116×28 文本起点 x431；菜单项 Text/Checkboxes | 相对标签 `(0,107)`、下拉 `(149,107,116,28)` 即 (421,192)；本地下拉 padding-left 8 → 文本起点 x430；菜单 2 项（文本/复选框） | 盒 0；中文字形高度差 |
| 预览表面板/表头 | 面板 (272,252) 宽 692，边框 #26282C、圆角；表头高 26 bg #292A2C，表头下 1px #26282C；列边界 x305/433/553/665/753（列宽 33/128/120/112/88/209）；5 列排序三角 6×8 #A6A8AA（右距 15.5、top 9，含 create_date） | 相对预览 `(0,167,692,569)`；表头 26+1；实拍列边界 x305/433/553/665/753；5 列排序图标同位置；表头字 #BCBEC4 走预览字体 JetBrains Mono | 0 |
| 预览表行/单元格 | 首行正文 y280，行高 26 + 1px 分隔 #323438（pitch 27）；行号列数字居中（墨迹 x286..291/282..295）；首列数字右对齐 pr5（x437 起 MARY）；active 文本模式 `• true`（墨迹 677..721 y286..295 ± 2px 上移）；行号 #4B5059、正文 #BCBEC4 | 预览首行 `(1,195,690,27)` 即绝对 y280；行号列居中、数字列右对齐；active 单元格 pl6 + gap8 + pb4（上移 2px）实拍墨迹 x677..721 y286..295；行号/正文颜色逐值一致 | 0 |
| 颜色令牌 | 内容底 #191A1C；表头底 #292A2C；表头/正文 #BCBEC4；行号 #4B5059；网格线 #323438；条纹行 #1F2024；排序图标 #A6A8AA；未选复选 #2B2D30/#5A5D63；选中 #3574F0；边 #40434A；菜单底 #26282C；禁用字 #4C4F56 | 全部复用现有主题令牌或页面网格常量；默认/交替行/复选框三种模式实拍抽样与参考/实时 IDEA 逐值一致 | 0 |
| 内容像素差（阈值 8，x256..866/y76..632） | — | 重做前 74731/339160=22.03% → 重做后 **25794/339160 = 7.61%**（mean delta 4.379；sidebar 18.01%、header 13.96%、footer 2.63%）。分段：控件 4.15%（中英文案 + UI 字体宽差）、网格表头 14.03% + 行 9.17%（密集等宽文字 ClearType vs gpui 子像素栅格，字形框位置一致）、横向滚动条 7.78%（滑块长度受壳层 px16 内边距影响）；结构/坐标/颜色 0 偏移 | 记录 |

### 28.3 选项/行为/测试
- 真实控件与 6 个 `idea.settings.data-editors.*` raw key（Application 作用域）：`use_custom_font=false`、`alternate_row_colors=false`、`show_boolean_as="text"`（text/checkboxes）、`font_family="JetBrains Mono"`、`font_size=13.0`、`line_height=1.2`。schema 校验：字号 4–40、行高 0.6–3.0、字体族非空、布尔模式 text/checkboxes、两布尔项为布尔值。
- 行为：勾选自定义字体启用字体族/字号/行高并进入脏态；取消勾选恢复全局默认 JetBrains Mono/13.0/1.2，字体字段不计入脏态且 Apply 不写字体覆盖（对应 IDEA `isModified` 语义）；字体菜单 4 项（与外观页字体列表一致的已支持字体族），字号/行高输入实时更新预览表行高 `round(font_size * line_height + 10).max(13)`、字体与间隔；非法/越界文本按 `EditorFontsConstants` 回退并夹取（字号非法回退 12.0、范围 4–40；行高非法回退 1.0、范围 0.6–3.0）；交替行颜色切换条纹并隐藏水平网格线；布尔值菜单切换预览 active 列 `• true/false` 与 16×16 居中复选框；两个下拉菜单作为页面根部覆盖层绘制（最后绘制，避免被后续兄弟控件遮挡）；Apply 事务写回 raw settings 并清脏，校验错误定位到 `data-editors`；放弃草稿恢复已保存值与输入框文本；重开窗口读回持久化值。
- 测试：`data_editors_page_controls_live_preview_apply_persist_and_reset`（全控件/默认值/禁用字体下拉不可开/字体菜单 4 项选择/字号行高实时预览行距 27→51/交替行/布尔菜单与复选框预览/Apply 持久化 6 键/放弃恢复/重开读回）、`data_editors_font_dirty_semantics_and_fallback_clamp_persist`（未勾选字体脏语义与取消恢复/非法字号回退 12.0/行高上界 3.0/下界字号 4.0、行高 0.6 夹取持久化）、`data_editors_page_matches_measured_layout_geometry`（内容宽 692、页面绝对原点 (272,85)、页宽 692 与 11 处控件/预览相对坐标尺寸共 14 项断言 0 偏移）。
- 运行时未接线：当前无数据编辑器/CSV/grid 运行时服务消费这些配置；Apply 仅持久化 raw settings（预览表本身是真实静态示例数据与实时字体/行高/条纹/布尔渲染，不连接真实文件）；字体族菜单限制为 keyide 支持的 4 个字体族（未枚举系统全部字体）。
- 通用页规格清理：`spec.rs`/`fixture_specs.rs` 删除 data-editors 旧 3 选项通用规格；`plugin_pages.rs` 的 data-editors 由 `generic` 改为 `factory(..., "data-editors")`，保留 owner `plugin("com.intellij.grid")`、group.appearance/weight100 与标题/关键词，source bundle 改为 `messages.IdeBundle`。
- 门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1147 passed / 5 ignored / 0 failed**（根 378、platform 441+5 ignored、product-idea 72、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。

## 29. 设置页逐页像素对齐 #17：`quick-lists` 快速列表（2026-12-21，提交 `93577e4`）

### 29.1 环境与参考
- IDEA 参考：`.scratch/idea-ref/settings/quick-lists.png`（884×692，Islands Dark，English UI；侧栏分隔线 x255，内容页 x272..867）。
- keyide 实拍/证据：`.scratch/ui-parity-rework/settings/quick-lists/{after,compare}.png`、`diff.json`（隔离配置 `%TEMP%\keyide-parity-quicklists-cfg` + 临时工程，884×692，zh-CN；旧通用页 8.54% 基线来自原 `after/compare/diff` 与复算 28975/339160）。
- 实时 IDEA 对照：本机 IDEA Community Settings → `Quick Lists` 打开空态与 `+` 新增空条目后的编辑态截图核对（实时窗口侧栏宽 286 → 页面宽 562；按 `Splitter(0.3)` 换算到参考宽 596：左面板 30%=177、7px 不可见分隔、标签列 87、动作盒 412×454）；核对后以 Cancel 关闭，未写入 IDEA 配置。
- 源码真值：`_ref/intellij-community` 的 `QuickListsPanel.java` / `QuickListsUi.java` / `QuickListPanel.java` / `QuickListContent.kt` / `QuickListsManager.kt` / `QuickList.java` / `ChooseActionsDialog.java` / `ListModelEditor.java` / `ListModelEditorBase.java`；中文文案取自本机 `IntelliJ IDEA/plugins/localization-zh/lib/localization-zh.jar` 的 `IdeBundle`（`quick.lists.*`、`dialog.title.add.actions.to.quick.list`）、`KeyMapBundle`（`no.quick.lists`、`no.actions`、`quick.list.panel.*`、`keymap.action.add.separator`）与 `UIBundle`（`button.text.*`）；`+`/`−`/分隔符/上下移/复选勾图标均为按像素测量独立绘制的矢量图形，未复制 JAR 图标资产；弹层动作树复用 keyide 真实 `ActionRegistry` 分组/动作标题。

### 29.2 逐项坐标（IDEA 参考/实时编辑态 vs keyide `93577e4` 实拍/几何断言）
| 区域 | IDEA 实测 | keyide `93577e4` 实拍/几何断言 | 差值 |
| --- | --- | --- | --- |
| 页面/Splitter | 页面 (272,85) 596×540，x449..455 为 7px 纯背景不可见分隔；无滚动条 | 页原点 (272,85)、尺寸 596×540，`page_content_width("quick-lists")=None`；无横向/纵向滚动条 | 0 |
| 左侧列表面板 | 1px #26282C 直角边框 (272,85)..(448,624) 177×540；工具栏客户区 24px + 底线 y110 | 相对页 `(0,0,177,540)`；工具栏相对 `(1,1,175,25)`，底线实拍 y110 | 0 |
| `+` / `−` 工具栏 | `+` 墨迹 (279..291,91..103) 13×13 #C3C5CB 中心 (285,97)；`−` 墨迹 (305..317,97) 13×1 #5A5A5A 中心 (311,97) | 按钮盒相对 `(2,1,24,24)`/`(28,1,24,24)`；实拍 `+`/`−` 墨迹与参考完全一致（仅 6 个抗锯齿端点像素差） | 0（AA 端点 6px） |
| 空态列表文字 | `No quick lists` 13px #73767C 水平居中 x360，墨迹顶 y280（JBList StatusText 上 1/3 规则） | 「没有快速列表」13px #73767C；相对页 x 中心 88.5±1、文本盒 y193 高 16（视口上 1/3 规则），实拍墨迹 y280..292 | 位置 0；字形宽/墨迹高 1px 差 |
| 右栏空态说明 | 文本区 x481 起宽 362（右栏 x456 + 左右内边距 25+25），13px #D1D3D9，行距 17，垂直居中；英文 3 行墨迹 y333..379 | 包装器相对 `(184,0,412,540)`，文本盒 x210 宽 362、块中心 y270；中文 2 行自动换行（实拍 y340..368，x481..830） | 左缘/宽度/居中 0；中英文行数不同 |
| 选中条目列表行 | 实时 IDEA：左面板内选中空行高 24、左右距面板内容 8px、#33353B、圆角 4（参考宽换算 x281..439, y115..138） | 相对页 `(9,30,159,24)`，实拍 (281,115,439,138)，圆角 4、#33353B | 0 |
| 标签与输入框 | 实时 IDEA：右栏 x456 起；标签 `显示名称:`/`描述:` x457（+1）、行高 28 分别 y91/y131 居中；输入框 x543..867、高 28、边框 #40434A、行距 12（实拍换算式） | 标签相对页 `(185,6)/(185,46)` 高 28；输入框相对 `(271,6,325,28)` / `(271,46,325,28)`，实拍边框 (543,91)-(867,158) | 0 |
| 动作盒与工具栏 | 实时 IDEA：动作盒 x456..867 (412×454)、顶 y171（rel 86）、1px #26282C 直角；工具栏 24px + 底线 y196；按钮槽 26px，`+`/分隔符/`−`/上/下 图标相对盒 7..19/33..45/59..71/86..97/112..123 | 相对页 `(184,86,412,454)`；5 按钮相对 `(186,87,24,24)`/`(212,87,24,24)`/`(238,87,24,24)`/`(264,87,24,24)`/`(290,87,24,24)`；实拍图标相对盒位置与实时 IDEA 逐项一致（上/下移笔画多 1px 顶行） | 0（上下移 AA 1px） |
| 动作列表空态/行 | `No actions` 13px #73767C，水平居中于动作盒、1/3 规则（实时 IDEA 墨迹 y337..346，中心 y341.5）；动作行高 24、分隔符文字 `-------------` | 空态包装器相对页 `(185,249,410,16)`（实拍中文墨迹 y336..347、中心 341.5，水平中心 661.5）；首个动作行相对 `(193,116,394,24)` | 0（中文字形高 1px） |
| 添加操作弹层 | `ChooseActionsDialog` 标题「将操作添加到快速列表」，搜索框 + 动作树多选 + 确定/取消（ActionsTree 完整分类/快捷键过滤属运行时未接线） | 弹层相对页 `(88,36,420,448)`，含标题/搜索框（placeholder「搜索操作」）/可滚动分组动作树（真实 `ActionRegistry` 分组 + 其他操作，支持分组展开折叠、搜索过滤、复选多选）/取消/确定；确认后按注册表 DFS 顺序追加 | 弹层无官方参考图；功能对照源码 |
| 颜色令牌 | 页面底 #191A1C；边框/分隔 #26282C；主文字 #D1D3D9；次要/空态 #73767C；启用图标 #C3C5CB；禁用图标 #5A5A5A；选中行 #33353B；输入边 #40434A | 全部复用主题令牌并实拍逐值一致（禁用图标常量 #5A5A5A） | 0 |
| 内容像素差（阈值 8，x256..866/y76..632） | — | 重做前 28975/339160=8.54% → 重做后 **8063/339160 = 2.38%**（mean delta 2.375；sidebar 18.17%、header 10.23%、footer 2.63%）。分段：工具栏 6px（AA 端点）；列表框 718px（空态文字中文 vs 英文墨迹）；右栏 7345px（中文 2 行说明 vs 英文 3 行说明）；边框、面板、表单、动作盒、全部控件坐标与颜色 0 差 | 记录 |

### 29.3 选项/行为/测试
- 真实持久化：1 个 `idea.settings.quick-lists.lists` raw key（Application 作用域，默认 `[]`），JSON 数组，元素 `{"name": string, "description": string, "actions": [string...]}`；schema 校验顶层为数组、元素为对象、name/description 为字符串、actions 为字符串数组。空串等价 IDEA 的 null 描述。
- 行为：空态左面板 + 空态说明卡片；`+` 追加空条并选中，末项已全空时仅选中不重复添加；选中切换先保存当前编辑字段再载入新条；名称输入实时更新左侧列表行与草稿，描述/动作进入草稿；`−` 删除选中条目并调整选中；动作工具栏：添加操作打开弹层（真实 `ActionRegistry` 分组树 DFS 顺序展示、搜索、展开/折叠、多选，确认按注册表顺序追加；普通动作去重、分隔符可重复），添加分隔符追加 `QuickList.$Separator$` 并显示 `-------------`，移除/上移/下移作用于所选动作；Apply 先 trim 名称/描述，空名称但描述或动作非空的条目返回页级错误「快速列表应具有非空名称」，全空条目静默丢弃，成功时持久化并清脏；放弃恢复已保存列表并重新选中第 0 项；重开自动选中第 0 项并读回。按 IDEA `isModified` 语义，仅名称/描述首尾空白差异不计脏（持久化裁剪一致）。
- 测试：`quick_lists_page_add_edit_actions_apply_persist_and_reset`（空态/禁用移除/添加/名称描述/分隔符/弹层搜索选择真实动作 `$Copy`/去重/上移下移/移除/第二项校验错误/Apply 持久化/放弃恢复/重开读回）、`quick_lists_empty_item_removed_validation_and_remove_persist`（空末项复用/空名+分隔符校验报错/空条目静默丢弃/裁剪持久化与重载/删除条目持久化空列表）、`quick_lists_page_matches_measured_layout_geometry`（空态与条目态及弹层共 27 项几何断言 0 偏移）。
- 运行时未接线：当前仅持久化快速列表定义，未把 `QuickList.<name>` 注册为可执行动作或驱动 `InvokeQuickListAction` 弹窗/快捷键绑定；未支持 `bundledQuickListsProvider` 插件只读快速列表；动作选择弹层基于 keyide `ActionRegistry` 菜单分组/动作标题（无 IDEA 的 Editor Actions/Main Menu/Macros/Intentions/Plugins 完整分类、快捷键过滤面板与动作图标）；动作列表行仅显示真实动作标题或分隔符文本，不绘制动作图标。
- 通用页规格清理：`spec.rs`/`fixture_specs.rs` 删除 quick-lists 旧 3 个臆造通用选项（`show_recent`/`max_recent`/`popup_width`）；`descriptors.rs` 由 `generic` 改为 `factory(..., "quick-lists")`，保留 owner `intellij.platform.ide.impl`、group.appearance、source/bundle 与关键词，描述修正为「配置可分配快捷键的常用操作组。」。
- 门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1150 passed / 5 ignored / 0 failed**（根 381、language-pack 21、platform 441+5 ignored、真实进程 3、cmake 7、product-idea 72、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。

## 30. 设置页逐页像素对齐 #18：`required-plugins` 必需插件（2026-12-21，提交 `20b68ba`）

### 30.1 环境与参考
- IDEA 参考：`.scratch/idea-ref/settings/required-plugins.png`（884×692，Islands Dark，English UI；侧栏分隔线 x255，内容页 x272..867）。
- keyide 实拍/证据：`.scratch/ui-parity-rework/settings/required-plugins/{after,compare}.png`、`diff.json`（隔离配置 `%TEMP%\keyide-parity-required-cfg` + 临时工程，884×692，zh-CN；旧通用页 6.10% 基线为 20683/339160）。
- 实时 IDEA 对照：本机 IDEA Community Settings → `Required Plugins` 空态、`+` 打开 `Required Plugin` 原生对话框（客户区 390×208：标题、Plugin 下拉默认首项且 OK 可用、Minimum/Maximum version 占位 `<any>`、`确定/取消`、左下帮助图标）与添加一条悬停版本后的列表行（行高 24、选中底 #2A4371、16×16 插件图标、粗体名称 + 常规版本后缀）；核对后以 Cancel 关闭未写入 IDEA 配置。
- 源码真值：`_ref/intellij-community` 的 `ExternalDependenciesConfigurable.java` / `ExternalDependenciesManagerImpl.java` / `ExternalDependenciesManager.java` / `DependencyOnPlugin.java` / `ExternalDependenciesConfigurableProvider.java`；中文文案取自本机 `localization-zh.jar` 的 `IdeBundle`（`configurable.ExternalDependenciesConfigurable.display.name`、`settings.required.plugins.title`、`dialog.title.required.plugin`、`label.*`、`required.plugin.*`）、`UIBundle`（`message.nothingToShow`、`button.text.*`）与 `LangBundle`（`status.text.nothing.to.show`）；`+`/`−`/编辑铅笔/通用插件 Logo 均为按测量独立绘制的矢量图形，未复制 JAR 图标资产。

### 30.2 逐项坐标（IDEA 参考/实时编辑态 vs keyide `20b68ba` 实拍/几何断言）
| 区域 | IDEA 实测 | keyide `20b68ba` 实拍/几何断言 | 差值 |
| --- | --- | --- | --- |
| 页面/说明文字 | 页面 (272,85) 596×540；两行说明 x272 起、行距 17：行 1 y88..100、行 2 y105..117，13px #D1D3D9 | 页原点 (272,85)、尺寸 596×540，`page_content_width("required-plugins")=None`；标题容器相对 `(1,1,596,34)`，中文两行实拍墨迹行 1 y88..99 x272..420、行 2 y105..116 x272..588 | 行位/x 起点 0；中文文案较短 |
| 列表盒/工具栏 | 1px #26282C 边框 (272,128)..(867,624) 596×497；工具栏客户区 24px y129..152 + 底线 y153 | 相对页 `(0,43,596,497)`；工具栏相对 `(1,44,594,25)`，边框与分隔线实拍 y128/153/624、x272/867 完全一致 | 0 |
| `+` / `−` / `✎` | `+` 墨迹 (279..291,134..146) 13×13 #C3C5CB；`−` (305..317,140) 13×1 #5A5A5A；铅笔 (332..344,134..146) 13×13 #5A5A5A | 按钮相对 `(2,44,24,24)`/`(28,44,24,24)`/`(54,44,24,24)`；实拍 `+`/`−` 墨迹与参考逐像素一致（核心 25/13 px），铅笔核心点阵 (332..343,135..146) 28px 与参考核心重合 | 0（铅笔抗锯齿边缘 1px/工具栏总差 50px） |
| 空态文本 | `Nothing to show` 13px #73767C，水平居中 x 中心 569.5，墨迹 y308..320（列表区 y154..623 高 470 的上 1/3 槽 top=305） | 「没有要显示的内容」13px #73767C；容器相对 `(?,221,?,16)` 即绝对 top y306、水平居中；实拍墨迹 x518..621（中心 569.5）y308..319 | 中心/顶线 0；中文字形宽/高差 |
| 列表行（实时 IDEA 编辑态） | 行高 24、贯穿盒内宽；选中行 #2A4371；16×16 图标左距 7、顶距 4；文字距图标 3px；名称粗体 + 版本后缀常规 #D1D3D9 | 行相对页 `(1,73,594,24)`（绝对 y158..181）；行内 pl7 + gap3 + 16px 通用插件 Logo；选中 bg s.row_selected_bg #2A4371；名称 SEMIBOLD + 后缀 regular；后缀四分支实拍/测试：`，版本 '1.5'` / `，'1.2' 和 '2.0' 之间的版本` / `，版本至少为 '2.0'` / `，版本最高为 '3.0'` | 行位/尺寸/颜色 0；每插件 Logo 通用降级 |
| 「必需插件」对话框 | 原生窗口 390×208：标题、插件下拉（默认首项）、最低/最高版本输入占位 `<any>`、确定/取消、帮助图标（参考图无对话框） | 应用内嵌入弹层相对页 `(88,40,420,236)`：标题「必需插件」；行标签 `插件:`/`最低版本:`/`最高版本:`；插件下拉相对 `(193,77,302,28)`，版本输入相对 `(193,113,302,28)`/`(193,149,302,28)`，占位 `<any>`；下拉列表相对 `(193,106,302,168)` 展示真实插件目录（内置 5 插件 + 运行时 Extension Host 描述符，按名称忽略大小写排序，默认首项 CMake）；取消/确定；点遮罩关闭 | 弹层无官方参考图；尺寸/控件布局按实时 IDEA 对话框映射 |
| 颜色令牌 | 页面底 #191A1C；边框/分隔 #26282C；主文字 #D1D3D9；空态 #73767C；启用图标 #C3C5CB；禁用图标 #5A5A5A；选中行 #2A4371；输入框边 #40434A | 全部复用主题令牌并实拍逐值一致（禁用图标常量 #5A5A5A） | 0 |
| 内容像素差（阈值 8，x256..866/y76..632） | — | 重做前 20683/339160=6.10% → 重做后 **6418/339160 = 1.89%**（mean delta 1.787；sidebar 17.28%、header 11.92%、footer 2.63%）。分段：说明文字 5459px（中文 vs 英文文案字形）；工具栏 50px（铅笔/端点 AA）；列表区 909px（空态中文 vs 英文墨迹）；边框、面板、空态槽、控件坐标与颜色 0 差 | 记录 |

### 30.3 选项/行为/测试
- 真实持久化：`idea.settings.required-plugins.dependencies`，**Project 作用域**，默认 `[]`；JSON 数组元素 `{"plugin_id": string, "min_version": string|null, "max_version": string|null}`，Apply 前按 `(plugin_id, min_version, max_version)` 排序（对齐 `ExternalDependenciesManagerImpl.setAllDependencies` 排序的 `.idea/externalDependencies.xml` 顺序）。schema 校验：顶层数组、元素对象、`plugin_id` 非空字符串、版本字段为字符串/`null`/缺省；不校验版本格式或 `min<=max`（与源码一致）；允许未安装插件 id。仅写 Project 作用域，不降级写入 Application；与 IDEA 项目文件 `.idea/externalDependencies.xml` 暂不互通（内部 Project 设置键）。
- 行为：空态工具栏 `+` 可用、`−`/`✎` 禁用；`+` 打开「必需插件」对话框，插件下拉来自真实插件目录（`Application::plugin_catalog` 内置描述符 + `ExtensionHostService::descriptors` 运行时清单，按 id 去重，名称忽略大小写排序，编辑未知 id 时补入原 id；默认首项，匹配实时 IDEA 行为；无可见自造搜索框/占位文案）；最低/最高版本保存前 trim，空串转 `null`；确认后移除同 `plugin_id` 旧项并追加新项且选中（`replaceDependency` 语义）；`✎` 与双击行打开编辑并预填原插件与版本；`−` 直接删除选中项；空态与列表态切换；`isModified` 按规范排序列表比较（等价于源码集合比较，因同 id 始终替换）；Apply 持久化并同步内存排序、按依赖身份保留选中；放弃恢复已保存列表并清空选中；重开读回 Project 作用域持久化值。
- 测试：`required_plugins_page_dialog_versions_edit_remove_apply_and_reset`（空态/禁用按钮/添加默认 CMake/真实插件下拉与全部内置选项/四种版本后缀/编辑替换并追加/取消/Apply 持久化排序+Project 作用域/内存排序与选中/schema 非法类型拒绝/放弃恢复/重开读回）、`required_plugins_cancel_trim_replace_and_empty_apply`（打开后取消/添加后移除不脏/无条件版本 null 持久化/双击编辑预填与 trim null 化/移除后空数组持久化）、`required_plugins_page_matches_measured_layout_geometry`（页面原点尺寸、标题/列表盒/工具栏/3 按钮/空态槽、对话框与 3 行控件/下拉列表、首行共 13 项几何断言 0 偏移）。
- 运行时未接线：页面说明沿用 IDEA 原文「将通知您」，但 keyide 尚未实现项目打开时 `CheckRequiredPluginsWorker` 的缺失/禁用/版本冲突检查与通知（也未实现自动启用/市场安装动作）；每插件真实 Logo 无描述符图标字段，统一使用独立绘制的通用插件 Logo；移除为单选删除（IDEA JList 多选可批量移除，简化）；嵌入弹层为应用内视觉近似（未实现 Esc/Enter 快捷键、原生模态焦点陷阱、帮助按钮与组合框打字速搜）；Apply 后不会立即执行依赖检查。
- 通用页规格清理：`spec.rs`/`fixture_specs.rs` 删除 required-plugins 旧 3 个臆造通用选项（`auto_install`/`required_ids`/`check_compatibility`）；`descriptors.rs` 由 `generic` 改为 `factory(..., "required-plugins")`，provider 修正为 `com.intellij.externalDependencies.impl.ExternalDependenciesConfigurableProvider`，保留 owner/group/scope/source/bundle。
- 门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1153 passed / 5 ignored / 0 failed**（根 384、language-pack 21、platform 441+5 ignored、真实进程 3、cmake 7、product-idea 72、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。

## 31. 设置页逐页像素对齐 #19：`trusted-locations` 受信任的位置（2026-12-21，提交 `599ff5d`）

### 31.1 环境与参考
- IDEA 参考：`.scratch/idea-ref/settings/trusted-locations.png`（884×692，Islands Dark，English UI；侧栏分隔线 x255，内容页 x272..867）。
- keyide 实拍/证据：`.scratch/ui-parity-rework/settings/trusted-locations/{after,compare}.png`、`diff.json`（隔离配置 `%TEMP%\keyide-parity-trusted-cfg` + 临时工程，884×692，zh-CN；旧通用页 6.02% 基线）。
- 实时 IDEA 对照：本机 IDEA Community Settings → `Trusted Locations` 空态与 `+` 打开的 `New Trusted Location` 原生对话框（客户区 360×132：标题、宽路径输入框 + 右侧文件夹浏览图标、OK/Cancel）；核对后 Cancel 关闭未写入 IDEA 配置。
- 源码真值：`_ref/intellij-community` 的 `TrustedHostsConfigurable.kt`、`TrustedPathsSettings.kt`、`TrustedPaths.kt`；中文文案取自本机 `localization-zh.jar` 的 `IdeBundle`（`configurable.trusted.hosts.display.name`=受信任的位置、`trusted.folders.settings.label`、`trusted.hosts.settings.new.trusted.folder.dialog.title`、`trusted.hosts.settings.new.trusted.folder.file.chooser.title`）、`UIBundle`/`LangBundle`（`message.nothingToShow` / `status.text.nothing.to.show`=没有要显示的内容）；`+`/`−`/↑/↓ 图标为按测量独立绘制的矢量图形，未复制 JAR 图标资产。

### 31.2 逐项坐标（IDEA 参考 vs keyide `599ff5d` 实拍/几何断言）
| 区域 | IDEA 实测 | keyide `599ff5d` 实拍/几何断言 | 差值 |
| --- | --- | --- | --- |
| 页面/说明文字 | 页面 (272,85) 596×540；单行说明 x272 起墨迹 y88..100（13px #D1D3D9） | 页原点 (272,85)、尺寸 596×540，`page_content_width("trusted-locations")=None`；标题容器相对 `(0,1,596,17)`，中文实拍墨迹 x272 y88..99 | 行位/x 起点 0；中文文案较短 |
| 列表盒/工具栏 | 1px #26282C 边框 (272,114)..(867,624) 596×511；工具栏客户区 24px + 底线 y139 | 相对页 `(0,29,596,511)`；工具栏相对 `(1,30,594,25)`，边框与分隔线实拍 y114/139/624、x272/867 完全一致 | 0 |
| `+` / `−` | `+` 墨迹 (279..291,120..132) 13×13 #C3C5CB；`−` (305..317,126) 13×1 #5A5A5A | 按钮相对 `(2,30,24,24)`/`(28,30,24,24)`；实拍 `+`/`−` 墨迹与参考逐像素一致（25/13 px） | 0 |
| `↑` / `↓` | ↑ 墨迹 (332..343,121..132) 12×12、↓ (358..369,121..132)，禁用 #5A5A5A | 按钮相对 `(54,30,24,24)`/`(80,30,24,24)`；实拍墨迹 x332..343/x358..369、y120..132（比参考高 1px，共 49 vs 44 像素） | x/宽 0；y 1px + AA |
| 空态文本 | `Nothing to show` 13px #73767C，水平居中 x 中心 569.5，墨迹 y299..311（列表区 y140..623 高 484 的上 1/3 槽） | 「没有要显示的内容」13px #73767C；容器相对 y212（页 rel，高 16）水平居中；实拍墨迹 x518..621（中心 569.5）y299..310 | 位置 0；中文字形宽/高差 |
| 列表行（编辑态） | `TrustedHostsConfigurable` JBList：行高 24、无图标、整行选中 #2A4371；文本 x 左内距 8 | 行相对页 `(1,59,594,24)`（绝对 y144..167），pl8 文本 13px s.text，选中 bg s.row_selected_bg #2A4371 | 按源码/主题规格 |
| 「新建受信任的位置」对话框 | 原生窗口 360×132：标题、路径输入框（带文件夹浏览图标）、OK/Cancel（参考图无对话框） | 应用内嵌入弹层相对页 `(108,132,380,136)`：标题「新建受信任的位置」、路径输入相对 `(121,169,354,28)`、取消/确定；点遮罩关闭；`~` 展开为主目录（HOME/USERPROFILE） | 弹层无官方参考图；文件夹浏览按钮未接线 |
| 颜色令牌 | 页面底 #191A1C；边框/分隔 #26282C；主文字 #D1D3D9；空态 #73767C；启用图标 #C3C5CB；禁用图标 #5A5A5A；选中行 #2A4371；输入框边 #40434A | 全部复用主题令牌并实拍逐值一致（禁用图标常量 #5A5A5A） | 0 |
| 内容像素差（阈值 8，x256..866/y76..632） | — | 重做前 6.02% → 重做后 **4627/339160 = 1.36%**（mean delta 1.224；sidebar 18.26%、header 12.02%、footer 2.63%）。分段：说明文字 3548px（中文 vs 英文）；工具栏 170px（↑↓ 1px/AA）；列表区 909px（空态中文 vs 英文墨迹）；边框、面板、空态槽、控件坐标与颜色 0 差 | 记录 |

### 31.3 选项/行为/测试
- 真实持久化（Application 作用域，双存储模拟源码 `TrustedPathsSettings` + `TrustedPaths`）：`idea.settings.trusted-locations.trusted_paths`（用户管理路径列表，保持顺序）与 `idea.settings.trusted-locations.explicit_trusted_paths`（明确信任路径，排序去重）；schema 校验两者均为字符串数组；不校验路径存在性/格式/重复（与源码一致）。展示合并列表 = trusted_paths 顺序 + explicit 中不在前者（按源码 `getMergedTrustedPaths`）。Apply 按源码 `applyMergedTrustedPaths`：既有条目留在原存储、新条目写入 trusted_paths、被移除的 explicit 从 explicit 存储删除；写入后按合并结果重建草稿并清选中。与 IDEA 的 `trusted-paths.xml` 文件不互通（内部设置键）。
- 行为：空态工具栏仅 `+` 可用；`+` 打开「新建受信任的位置」路径输入对话框，确认后将 `~` 展开为主目录并按源码插入规则落位（有选中行插到该索引前，否则插到 `max(len-1,0)`，原选中项右移）；`−` 删除选中行；`↑`/`↓` 移动选中行（首/尾禁用对应方向）；点击行单选；modal 取消/点遮罩不改列表；dirty 按顺序比较合并列表；Apply 持久化并清脏清选中；放弃恢复两存储合并值；重开读回；额外测试预置 explicit 存储验证新路径归 trusted_paths、explicit 保留/移除只更新 explicit 层。
- 测试：`trusted_locations_page_add_move_remove_apply_persist_and_reset`（空态/禁用按钮/取消/新增插入位置规则与 `~` 展开/选中插入右移/上移下移/移除/Apply 持久化两键/放弃恢复/重开读回）、`trusted_locations_explicit_store_routing_merge_and_schema`（预置 explicit 合并/新增归 trusted/移除 explicit 清空/非法 schema 拒绝/点击遮罩关闭）、`trusted_locations_page_matches_measured_layout_geometry`（页面原点尺寸、标题/列表盒/工具栏/4 按钮/空态槽、对话框与路径输入、首行共 11 项几何断言 0 偏移）。
- 运行时未接线：keyide 当前没有受信任项目/路径信任判定、终端禁用、`onProjectTrusted/onProjectUntrusted` 事件或系统受信任路径过滤等运行时消费者，本页仅持久化设置列表；`+` 对话框仅文本路径输入，源码 `TextFieldWithBrowseButton` 的原生文件夹选择按钮（选择受信任的位置）因无原生文件选择服务未实现；合作方 `trustedHostsConfigurableProvider` 附加面板与 Gateway 可信主机页未实现；嵌入弹层为应用内视觉近似（无 Esc/Enter 快捷键与原生模态焦点限制）。
- 通用页规格清理：`spec.rs`/`fixture_specs.rs` 删除 trusted-locations 旧 3 个臆造通用选项（`trust_on_open`/`trusted_paths`/`disable_terminal_untrusted`）；`descriptors.rs` 由 `generic` 改为 `factory(..., "trusted-locations")`，描述修正为「配置被视为受信任的本地目录。」并补充关键词 目录/路径，保留 owner/group/scope/source/bundle。
- 门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1156 passed / 5 ignored / 0 failed**（根 387、language-pack 21、platform 441+5 ignored、真实进程 3、cmake 7、product-idea 72、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。

## 32. 设置页逐页像素对齐 #20：`path-variables` 路径变量（2026-12-21，待批提交）

### 32.1 环境与参考
- IDEA 参考：`.scratch/idea-ref/settings/path-variables.png`（884×692，Islands Dark，English UI；侧栏分隔线 x255，内容页 x272..867）。
- keyide 实拍/证据：`.scratch/ui-parity-rework/settings/path-variables/{after,compare,empty}.png`、`diff.json`（隔离配置 `%TEMP%\keyide-parity-pathvars-cfg` + 临时工程，884×692，zh-CN；`empty.png` 为全新配置空态实拍；`after.png` 为通过真实「添加变量」对话框添加参考图中的 `MAVEN_REPOSITORY` 后 **Apply 并重启 keyide 进程重新打开设置读取** 的实拍，同时验证磁盘持久化；旧通用页基线 content 6.28% = 21314/339160）。
- 实时 IDEA 对照：本机 IDEA 已有参考图（tab 内 `MAVEN_REPOSITORY` 为用户全局 `path.macros.xml` 真实数据，非页面默认值）；源码与中文文案取自 `_ref/intellij-community` 的 `PathMacroConfigurable.java`、`PathMacroListEditor.java`、`PathMacroListEditorUI.kt`、`PathMacroTable.java`、`PathMacroEditor.kt`、`PathMacrosImpl.kt`、`PathMacrosCollector.kt` 与本机 `localization-zh.jar` 的 `ApplicationBundle`/`IdeBundle`。
- 外观组顺序修正：参考侧栏顺序 Quick Lists → Required Plugins → Trusted Locations → Path Variables；为 `quick-lists`/`required-plugins`/`trusted-locations` 描述符补 weights 3/2/1（依次排在 data-editors(100) 与 path-variables(-10) 之间），同步修正 `settings_catalog` 顺序金标准测试。

### 32.2 逐项坐标（IDEA 参考 vs keyide 实拍/几何断言）
| 区域 | IDEA 实测 | keyide 实拍/几何断言 | 差值 |
| --- | --- | --- | --- |
| 页面/表格盒 | 页面 (272,85) 596×540；表格盒 (272,85)..(867,563) 596×479，1px `#26282C`，直角 | 页原点 (272,85)、尺寸 596×540，`page_content_width("path-variables")=None`；`box` rel `(0,0,596,479)`，实拍边框 y85/563、x272/867 完全一致 | 0 |
| 工具栏 `+`/`−`/`✎` | 工具栏内容 24px + 底线 y110；`+` 墨迹 (279..291,91..103) 13×13 `#C3C5CB`；`−` (305..317,97) 13×1 `#5A5A5A`；铅笔 (332..344,91..103) 13×13 禁用灰 | `toolbar` rel `(1,1,594,25)`；按钮 rel `(2,1,24,24)`/`(28,1,24,24)`/`(54,1,24,24)`；实拍 `+`/`−` 墨迹与参考逐像素一致（25/13 px），铅笔核心点阵与参考核心重合；有选中行时 `−`/`✎` 切换启用 `s.icon` | 0（铅笔 AA 50px） |
| 表头/列分隔 | 表头带 y111..134，底线 y135；列宽 297 + 1px 分隔线 x570（rel 298，仅表头 y112..134）+ 296；`Name` 墨迹 (281,119)-(315,127)，`Value` (578,118)-(609,127) `#D1D3D9` 13px | `header` rel `(1,26,594,25)`；`header-name` 起点 rel (9,26)、`header-value` 起点 rel (306,26)；分隔线 rel `(298,27,1,23)`（id `settings-path-variables-divider`），实拍 x570 y112..134；实拍「名称」墨迹 x281..307、「值」x578..591 | 盒/起点 0；中文宽度更短 |
| 表体/空态/数据行 | 表体 y136..562 高 427 宽 594，无网格线；行高 24；参考行 `MAVEN_REPOSITORY` 墨迹 (276,142)-(401,153)、值 (573,141)-(749,153)；空态「没有路径变量」13px `#73767C`，`StatusText` 上 1/3 槽 | `body` rel `(1,51,594,427)`；空态 `top` rel y=188 高 16、水平中心 298±1；数据行 `row-0` rel `(1,51,594,24)`；名称文本左 rel x4（abs 276）、值左 rel x301（abs 573），实拍名称墨迹 (276,143)-(410,155)、值 (573,143)-(760,155) | 行盒/起点 0；UI 字体更宽、基线低 1–2px |
| 忽略变量行 | 标签「忽略的变量:」墨迹 (273,584)-(379,596) `#D1D3D9`；输入框 (386,576)..(867,603) 482×28、1px `#40434A`、圆角 4、底 `#191A1C`；说明「使用 ; 分隔忽略的变量」12px `#73767C` 起点 x386 | `ignored-label` rel `(0,491,h28)`；`ignored-input` rel `(114,491,482,28)`；`ignored-helper` 起点 rel `(114,526)` 高 16；实拍中文标签墨迹 (272,584)-(339,595)、说明 (386,614)-(504,625)；输入框边框/底色/圆角与参考逐值一致，输入框像素差 0 | 盒/起点 0；中文宽度更短/说明低 1px |
| 颜色令牌 | 页面底 `#191A1C`；边框/分隔 `#26282C`；主文字 `#D1D3D9`；次要/空态/说明 `#73767C`；启用图标 `#C3C5CB`；禁用图标 `#5A5A5A`；输入边 `#40434A`；选中行 `#2A4371`；空值宏名红 `#FF6464` | 全部复用 `Settings` 主题令牌或页面常量；实拍逐值一致 | 0 |
| 内容像素差（阈值 8，x256..866/y76..632） | — | 重做前 21314/339160=6.28% → 重做后 **5310/339160 = 1.57%**（mean delta 1.381；sidebar 11.67%、header 11.33%、footer 2.63%）。分段：工具栏 50px（铅笔 AA）；表头 513px（中文「名称/值」vs 英文）；数据行 2586px（同文案 UI 字体宽/基线 1–2px）；忽略标签 846px 与说明 1315px（中文更短/1px 基线）；边框、输入框、盒位、颜色 0 差 | 记录 |

### 32.3 选项/行为/测试
- 真实持久化：两个 **Application 作用域** raw key（对齐源码 `PathMacrosImpl` 全局 `path.macros.xml`；描述符保持 `projectConfigurable` 的 PROJ scope）：`idea.settings.path-variables.user_macros`（JSON 对象 name→value，默认 `{}`）与 `idea.settings.path-variables.ignored_variables`（JSON 字符串数组，默认 `[]`）。schema 校验：`user_macros` 必须为对象且值全为字符串；`ignored_variables` 必须为字符串数组。Apply 按源码 `PathMacroTable.commit` 归一化：空白值行跳过、值 trim 后 `\`→`/` 并去掉末尾 `/`；显示值按 `obtainMacroPairs` 在 Windows 转回 `\`。加载时跳过 6 个系统宏名与空忽略名。
- 行为：空态工具栏仅 `+` 可用；`+` 打开「添加变量」嵌入弹层，`✎` 打开「编辑变量」并预填当前行；OK 仅在名称匹配 `\$([\w\-.]+?)\$`（等价 `[A-Za-z0-9_.-]+`）且值 trim 非空且不为 `/` 时可用；添加时重名/系统宏（`APPLICATION_HOME_DIR`/`APPLICATION_PLUGINS_DIR`/`PROJECT_DIR`/`MODULE_WORKING_DIR`/`MODULE_DIR`/`USER_HOME`）报「名称为 {name} 的变量已存在」；编辑时名称不得为系统宏（OK 禁用），源码不校验与其他用户宏重名；添加后按名称排序并选中新行；编辑移除旧行后排序并按原下标选中；移除后优先同下标/末行；忽略变量按源码 `StringTokenizer(s, ";")` 解析（丢弃空段、逐段 trim、顺序敏感）；dirty = 表格显示列表或解析忽略列表相对 baseline 变化；Apply 只写变化键、成功后清脏清选中并重建显示；放弃/重开读回持久化值；空值行名称列红色 `#FF6464`。
- 测试：`path_variables_page_add_edit_remove_apply_persist_and_reset`（空态/禁用按钮/取消/新增排序选中/重名与系统宏报错/编辑预填替换/移除选中回落/忽略解析/Apply 持久化与归一化/放弃恢复/重开窗口读回）、`path_variables_dialog_validation_ignored_parsing_and_schema`（OK 启用条件/非法名/空值/`/`/编辑系统宏禁用/遮罩取消/忽略等价不脏/schema 非法类型拒绝/合法预置重载与未知/排序）、`path_variables_page_matches_measured_layout_geometry`（页面、表格盒、工具栏 3 按钮、表头起点与列分隔线、表体/空态、忽略标签/输入/说明、数据行共 20 项几何断言 0 偏移）。
- 运行时未接线：keyide 当前没有路径宏替换（`$NAME$`）、未知宏扫描通知、`PathMacroContributor` EP、项目级宏贡献者；`+`/`✎` 弹层为应用内嵌入近似（无 Esc/Enter 快捷键与原生模态焦点限制、无帮助按钮），值输入未实现 `TextFieldWithBrowseButton` 的目录选择器与绝对路径 `canonicalPath` 归一化；表格为单选（源码 `MULTIPLE_INTERVAL_SELECTION` 多选删除未实现）；错误为弹层内联行（源码为独立错误框）；Apply 后清理空白值草稿行（源码保留红字行至 reset）。
- 通用页规格清理：`spec.rs`/`fixture_specs.rs` 删除 path-variables 旧 3 个臆造通用选项（`variables`/`resolve_symlinks`/`ignore_case`）；`descriptors.rs` 由 `generic` 改为 `factory(..., "path-variables")`，描述改为「配置可在配置文件和工具中引用的路径变量与忽略的变量。」，保留 owner/group/scope/source/bundle/weight(-10)。`THIRD_PARTY_NOTICES.md` 已登记参考来源。
- 测试补充：`path_variables_extra_tests.rs` 3 条边界测试（空白值行 Apply 清理与重载、编辑重名排序与 JSON 覆盖语义/discard 一致性、添加弹层遮罩取消/空输入与脏态），path-variables 共 6 条测试。
- 门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1172 passed / 5 ignored / 0 failed**（根 398、language-pack 21、platform 442+5 ignored、真实进程 3、cmake 7、product-idea 76、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。

## 33. 设置页逐页像素对齐 #21：`presentation-assistant`（2026-12-21，提交 `eede672`）

### 33.1 环境与参考
- IDEA 参考：`.scratch/idea-ref/settings/presentation-assistant.png`（884×692，Islands Dark，English UI；页面原点 (272,85)、596×540）；实时活动态 `.scratch/specs/live/presentation-assistant-active.png` 实测页面内容与参考图逐像素 0 差异（确认参考图即活动态）。
- keyide 实拍/证据：`.scratch/ui-parity-rework/settings/presentation-assistant/{after,compare}.png`、`diff.json`（隔离配置 `%TEMP%\keyide-parity-pa-cfg` + 临时工程，884×692，zh-CN；旧通用页基线 content 27983/339160=8.25%）。
- 源码真值：`_ref/intellij-community/platform/platform-impl/presentation-assistant/` 的 `PresentationAssistantConfigurable.kt`、`PresentationAssistantSettings.kt`、`PresentationAssistant.kt`、`KeymapKind.kt`、`ShortcutPresenter.kt`、`ActionInfoPopupGroup.kt`；中文文案取自本机 `localization-zh.jar` `messages/IdeBundle`（`presentation.assistant.configurable.*`）；`seconds` 中文采用语义正确的「秒」（zh jar 原值「秒发送保持活动的消息」为误译，已在文件头记录决策）。
- 实时 IDEA 修正：Main/Additional 键位下拉选项顺序实测为 `Windows, Emacs, Sublime Text, Visual Studio, NetBeans, Eclipse`（Additional 前置 `macOS`）；修正了规格 §3.5 的字母序预测。

### 33.2 逐项坐标（IDEA 参考 vs keyide `eede672` 实拍/几何断言）
| 区域 | IDEA 实测 | keyide 实拍/几何断言 | 差值 |
| --- | --- | --- | --- |
| 页面/开关 | 页面 (272,85) 596×540；复选框 (272,85,16,16)，标签墨迹起点 x296 | `page_content_width("presentation-assistant")=None`；`toggle` rel `(0,0,16,16)`，标签文本起点 x=24；未勾选 `s.control_bg`/`s.control_border` | 盒 0；中文标签墨迹更短 |
| Popup size / Display for / Position 三行 | 英文参考三行控件列 rel x=97：popup size `(97,29,94,28)`、duration `(97,69,66,28)`、`seconds` 起点 rel x=169、position `(97,109,131,28)`；标签起点 x=24 | **中文标签列自适应**：中文「弹出窗口大小:」比英文宽，三行控件列移至 rel x=116（`(116,29,94,28)`、`(116,69,66,28)`、`(116,109,131,28)`），「秒」文本 rel x=189，避免与下拉重叠；控件盒尺寸/纵向位置/颜色/箭头与参考一致 | x +19（为中文标签不重叠的必要自适应；实拍无截断） |
| Keymaps 分组 | 标题「Keymaps」墨迹 rel (25,173..184)；分隔线 rel y=178 x=83..595 `#33353B` | `keymaps-header` 起点 rel (24,170) 高 16（文本「按键映射」）；`keymaps-line` rel `(83,178,513,1)`；实拍线与参考 0 偏移 | 文字起/线 0；中文更短 |
| 主键位行 | Main 下拉 `(86,198,121,28)`；`Label:` 文本起点 rel 223；主 Label 输入 `(263,199,198,28)`（低 1px） | `main-keymap` `(86,198,121,28)`、`main-label` `(263,199,198,28)`；下拉「Windows」、输入「Win/Linux」；标签 13px `s.text` | 盒/位置 0；中文标签宽度略短 |
| 附加键位行 | 复选框 `(48,245,16,16)`；标签起点 x=72；下拉 `(140,239,121,28)`（默认禁用）；Label 标签 rel 277；输入框 `(317,240,198,28)`（默认禁用） | `additional` `(48,245,16,16)`；`alternative-keymap` `(140,239,121,28)`；`alternative-label` `(317,240,198,28)`；默认禁用边框 `s.menu_border`、文字 `s.text_disabled`、禁用箭头 `#515151`，勾选后启用并保留草稿值 | 盒/位置/禁用样式 0 |
| 颜色/下拉菜单 | 页面底 `#191A1C`；下拉填充 `#26282C`、启用边框 `#40434A`、禁用边框 `#33353B`、禁用文字 `#4C4F56`、箭头 `#9FA3AA`/`#515151`；选项 `小/中/大`、6 个位置 | 全部复用 `Settings` 令牌与页面常量；实拍逐值一致；菜单根部遮罩 + 面板最后绘制、一次仅一个、选择/遮罩关闭；Main/Additional 选择自动回填默认 Label | 0 |
| 内容像素差（阈值 8，x256..866/y76..632） | — | 重做前 27983/339160=8.25% → 重做后 **10621/339160 = 3.13%**（mean delta 2.374；sidebar 11.98%、header 12.77%、footer 2.63%）。分段：中文文案字形 7 个文本带；三行控件列中文自适应 +19px（比对英文参考）；复选框圆角 4 角像素；分组线/禁用态/其余控件几何 0 差 | 记录 |

### 33.3 选项/行为/测试
- 真实持久化：9 个 `idea.settings.presentation-assistant.*` Application raw key：`show_action_descriptions=false`、`popup_size=medium`（small/medium/large）、`popup_duration_millis=4000`（整数、无范围限制）、`popup_alignment=bottom_center`（6 枚举）、`main_keymap_name=$default`、`main_keymap_label=Win/Linux`、`show_alternative_keymap=false`、`alternative_keymap_name=Mac OS X 10.5+`、`alternative_keymap_label=macOS`；schema 校验类型/枚举；未知枚举/未知键位读回默认（不改选不误写）；空 label 合法。键位目录与实时 IDEA Main/Additional 顺序一致（静态目录，不改 `KeymapService`）。
- 行为：总开关切换；Additional 控制附加下拉与 Label 启用/禁用（保留草稿）；键位下拉选择自动回填默认 Label 后可手工改写；下拉菜单一次一个/遮罩关闭；持续时间按整数秒 trim 解析并 `checked_mul(1000)` 防溢出，非法文本由 `presentation_assistant_validate` 返回「显示时间需要整数」并阻断 Apply（草稿保留）；Apply 只写变化字段（未改字段不写存储）；放弃草稿恢复已保存值；重开窗口读回持久化值。
- 测试：`presentation_assistant_page_controls_apply_persist_and_reset`、`presentation_assistant_schema_validation_and_empty_label`、`presentation_assistant_page_matches_measured_layout_geometry`（3 条；默认值/联动/自动回填/菜单/Apply 持久化/放弃/重开/非法 duration 阻断/schema 预置与未知回退/几何 9 控件+秒文本+分组线）。
- 运行时未接线：无 Presentation Assistant 运行期预览弹层/动作触发提示/拖拽偏移/悬停快捷设置菜单/Theme 行/Registry/Mac 键位通知；键位切换不改真实 KeymapService；`seconds` 文本为「秒」偏差说明见 §33.1。
- 通用页规格清理：`spec.rs`/`fixture_specs.rs` 删除 presentation-assistant 旧 3 个臆造选项（toggle/additional/main）；`descriptors.rs` 由 `generic` 改为 `factory(..., "presentation-assistant")` 并补 `keymap`/`按键映射` 关键词；`THIRD_PARTY_NOTICES.md` 已登记。
- 门禁：见 §32.3 最终全量门禁（1172 passed / 5 ignored）。

## 34. 设置页逐页像素对齐 #22：`keymap` 按键映射（2026-12-21，提交 `eede672`）

### 34.1 环境与参考
- **参考图勘误**：旧 `.scratch/idea-ref/settings/keymap.png` 实际是 Backup and Sync 页（非 Keymap）；旧 `idea-settings-keymap.png` 为 Keymap 加载/灰化旧色板状态。以实时活动态 `.scratch/specs/live/keymap-back-focused.png`（884×692，sidebar 255，页面原点 (272,85)，未聚焦选中行 `#33353B`）作为像素对照参考；页面基础色为 `#191A1C`、组合框填充 `#26282C`/边框 `#40434A`、树边框 `#26282C`、分隔线 `#33353B`、文字 `#D1D3D9`、链接 `#71A1FE`（见 `.scratch/specs/live-idea-observation.md`）。
- keyide 实拍/证据：`.scratch/ui-parity-rework/settings/keymap/{after,compare}.png`、`diff.json`（隔离配置 `%TEMP%\keyide-parity-keymap-cfg` + 临时工程，884×692，zh-CN）。
- 源码真值：`_ref/intellij-community` 的 `KeymapPanel.java` / `KeymapPanelUi.java` / `KeymapSchemeManager.java` / `KeymapScheme.java` / `KeymapImpl.kt` / `KeymapManagerImpl.kt` / `AbstractSchemesPanel.java` / `KeymapSelector.java` / `EditableSchemesCombo.java` / `ActionsTree.java` / `KeyboardShortcutDialog.java` / `ActionTreeGroupUtil.kt`；中文文案取本机 `localization-zh.jar` `messages/KeyMapBundle`/`IdeBundle`/`ApplicationBundle`/`ActionsBundle`/`ExternalSystemBundle`/`CommonBundle`；数据映射与实时测量见 `.scratch/specs/keymap-data-mapping.md`、`.scratch/specs/live-idea-observation.md`。

### 34.2 逐项坐标（实时 IDEA 活动态参考 vs keyide `eede672` 实拍/几何断言）
| 区域 | IDEA 实测 | keyide 实拍/几何断言 | 差值 |
| --- | --- | --- | --- |
| 页面 | (272,85) 596×540，`Configurable.NoScroll` | 页原点 (272,85)、596×540；`page_content_width("keymap")=None`；页面底 `#191A1C` | 0 |
| 方案下拉/帮助/齿轮/链接 | 下拉 (275,88)-(468,115) 194×28 填充 `#26282C` 边 `#40434A`；`?` 14×14 (479,95)；齿轮 (504,95)-(519,110)；链接墨迹 (275,127)-(501,139) `#71A1FE` 无默认焦点环 | `scheme` rel `(3,3,194,28)`；`help` `(207,10,14,14)`；`gear` `(231,9,16,16)`；`link` 起点 `(3,40)` 高 16；颜色与参考逐值一致 | 下拉/布局 0；链接中文文案宽度不同 |
| 分隔线/工具栏/搜索 | 分隔线 y154 x272..867 `#33353B`；工具图标 3 枚 rel (16,81)/(42,82)/(66,81)；搜索框 (573,159)-(798,186) 226×28；查找快捷键图标 rel x542..555 y82..95 | `separator` `(0,69,596,1)`（实拍 y154，像素差 0）；`expand` `(8,76,24,24)`、`collapse` `(34,76,24,24)`、`edit` `(60,76,24,24)`；`search` `(301,74,226,28)`；`find-shortcut` `(537,76,24,24)`；清除筛选按钮仅在快捷键筛选激活时出现 | 盒/位置 0；图标按测量自绘有少量 AA/形状差 |
| 动作树/选中行 | 树框 (272,190)-(867,614) 596×425 边框 `#26282C` 底 `#191A1C`；选中胶囊 (285,195)-(854,218) 570×24 圆角 4 `#33353B`；行高 24、12 个顶级组 | `tree` rel `(0,105,596,425)`；`group-editor-actions` rel `(13,110,570,24)`、`group-main-menu` `(13,134,570,24)`、`group-other` `(13,374,570,24)`；展开后动作行 x13 宽 570 高 24、y 位于 134+24k；实拍树边框/选中胶囊颜色与参考逐值一致 | 0 |
| 树内容/键帽/弹层 | 12 组顺序：Editor Actions/Main Menu/Tool Windows/Version Control Systems/External Tools/External Build Systems/Debugger Actions/Macros/Intentions/Quick Lists/Plugins/Other；展开后动作行缩进 x74、键帽高 19 边框 `#4E4F51` 文字 `#9FA2A8` 右缘距页 19px；菜单底色 `#26282C` 选中行 `#2A4371` 行高 24 | 12 组完全按真实数据生成（编辑器操作 152 条、主菜单 456 个唯一动作/12 顶层菜单组、工具窗口 15、版本控制系统 54、调试器操作 36、其他 75；6 个无真实数据组保留空组标题、不编造条目）；动作行 x=13+61=74、键帽仅显示当前方案真实生效绑定（未绑定留空）、高 19/边 `#4E4F51`/字 `#9FA2A8`/右距 19；菜单面板底色/选中/行高一致 | 组标题中文 vs 英文、图标/键帽样式按测量自绘 |
| 内容像素差（阈值 8，x256..866/y76..632） | — | 对照实时活动态参考 `.scratch/specs/live/keymap-back-focused.png`：**12377/339160 = 3.65%**（mean delta 3.325；sidebar 10.71%、header 5.08%、footer 2.63%）。分段：12 组中文标题 vs 英文（201..476 共 12 个文本带）、中文链接文案 1969px、帮助/齿轮/文件夹/工具栏图标自绘 AA 约 1k px、方案文字字体宽度；分隔线 0px、树边框/画布/选中行/输入框/组合框颜色 0 偏移 | 记录 |

### 34.3 选项/行为/测试
- 架构与持久化：`KeymapSettings`（Application `keymap.settings`，keyide 自有 JSON，不与 IDEA `keymap.xml`/`keymaps/*.xml` 互通）新增 `user_schemes: Vec<UserKeymapScheme{name,parent,overrides}>`（serde default 兼容旧配置；validator 校验方案名非空/用户间唯一/父 id 非空/覆盖动作 id 与键串合法）；`KeymapService` 新增 `sync_user_schemes`、`user_scheme_ids`、`is_user_scheme`，`effective_bindings_for` 优先应用每方案 own overrides（无条目时回退活动内置方案顶层覆盖），`set_override/overrides_snapshot` 对活动用户方案生效；`keyide_ui::actions::keymap::apply_saved_keymap_settings` 把用户方案/覆盖/活动方案同步进 `KeymapService`，`install_application_keymap` 复用同一装载路径。
- 页面行为（源码真值重做）：方案下拉只列真实存在方案（`$default` 显示 `Windows` + 用户方案 + 插件贡献方案；IDEA 内置 Eclipse/Emacs/NetBeans/Sublime/Visual Studio 未随 keyide 分发，不伪造）；`?` 点击显示方案说明（默认「具有 Windows 和 Linux 原始 IntelliJ 快捷键的默认按键映射」/用户方案「基于 X 按键映射」）；齿轮菜单「复制… / 重命名… / 恢复默认设置 / 删除…」（重命名/重置/删除仅用户方案可用，重置仅存在 own overrides 时可用）；「在 设置 中获取更多按键映射 | 插件」链接导航到插件设置页；工具栏展开全部/折叠全部/编辑快捷键（仅选中真实 Live 动作时启用）；搜索框过滤（匹配标题/id、自动展开、匹配片段黄褐底高亮）；按快捷键查找对话框（gpui 键串输入过滤 + 清除筛选按钮）；树 12 组展开/折叠/单选；编辑快捷键弹层（添加键盘快捷键/移除当前快捷键/重置快捷键/IDEA 默认参考提示）→ 键盘快捷键对话框（非法键串报「无效的快捷键」）→ 冲突确认对话框（「该快捷键已分配给其他操作。是否要移除其他分配?」+ 移除/保留/取消 三分支）；编辑内置方案自动复制为唯一名「`{显示名}` 副本」（冲突顺延「副本 2」…）；名称即时校验（「名称不得为空」/「名称已被使用。请更改为唯一名称。」）；草稿不立即写盘，`keymap_dirty` 比较活动方案与用户方案列表；Apply 在事务中写 `keymap.settings`、调用 `apply_saved_keymap_settings` + `keymap::install` 重绑 GPUI 并清脏；discard 重读持久化值。
- 真实数据映射：`settings_pages/keymap_data.rs` 只从 `ActionRegistry::entries()/groups()` 与 `menu_data::MENUS` 取动作，标题取 `Entry.text`、`live` 取 `Kind::Live`、`reference_shortcut` 取 `Entry.shortcut`（仅参考，不冒充生效绑定）；缺失 id 直接丢弃不补假标题；6 个无真实数据组（外部工具/外部构建系统/宏/意图/快速列表/插件）保留空组标题；带 4 条不变量单测（12 组顺序与空组、全部动作 id 已注册且覆盖注册表、真实标题、缺失条目不编造）。
- 测试：`keymap_tests.rs` 重写为 3 条（方案自动复制/添加/冲突保留与移除/Apply 持久化/重开读回/重命名校验；冲突取消/重置弹层/删除/搜索过滤/按快捷键查找/非法快捷键/schema 空名重名；页面与 12 组/行盒/工具栏/菜单几何断言），替换原 1 条立即写盘旧测试（根测试净 +2）；product-idea 新增 `keymap_data` 4 条单测（72→76）；platform 新增用户方案/每方案覆盖单测（441→442）。
- 运行时未接线/简化（登记 PLAN）：IDEA 内置键位方案未分发；鼠标快捷键/多快捷键/缩写/`继承自` 链接/系统快捷键冲突横幅/快捷设置弹层/Theme 行/原生按键捕获对话框未实现（编辑对话框为文本输入 gpui 键串的应用内弹层）；搜索高亮为精确子串高亮；6 个空组数据来源未接线；链接跳转插件页未带 `/tag:Keymap` 筛选；改绑/冲突语义以 keyide `KeymapService` 单键串模型为准（无鼠标/多快捷键结构）；用户方案以名称为 id（重命名同步更新子方案 parent 与 active）。
- 门禁：见 §32.3 最终全量门禁（1172 passed / 5 ignored / 0 failed；fmt/clippy/check 全绿；可见占位扫描 TOTAL 5（可见 0））。


## 35. 设置页逐页像素对齐 #23：`backup-sync`（2026-12-21）

### 35.1 环境与参考
- 参考：`.scratch/idea-ref/settings/backup-sync.png`（884×692，Islands Dark；页面原点 (272,85)、596×540）；布局测量另核对 `idea-settings-backup.png`（旧灰化色板说明见页面头）。
- 实拍/差异：`.scratch/ui-parity-rework/settings/backup-sync/{after,compare}.png`、`diff.json`（隔离配置，884×692，zh-CN）。
- 源码依据：IntelliJ Community `SettingsSyncConfigurable.kt`；中文文案取本机 `SettingsSyncBundle`（`同步 UI、代码和系统设置、按键映射、插件和工具。`、`使用 JetBrains Account 登录…`）。

### 35.2 几何与差异
| 区域 | 实测/断言 | 差值 |
| --- | --- | --- |
| 页面/说明行/登录按钮 | 页原点 (272,85) 596×540；说明容器 rel `(0,1,596,17)`（13px 文字）；登录按钮 rel `(0,29,207,28)`（1px 边框/圆角 4） | 盒 0 |
| 内容像素差（阈值 8，x256..866/y76..632） | content **6445/339160 = 1.90%**（mean delta 4.231；sidebar 11.49%、header 7.69%、footer 2.63%） | 记录（主要中英文/侧栏差异） |

### 35.3 行为/持久化/测试
- 默认未登录页无持久化键（不注册 raw key，`is_dirty` 恒 false，`build_updates` 恒空）；登录按钮只显示未接线提示并记录点击状态，不联网、不伪造登录/启用复选框/账号列表。
- 测试：`backup_sync_page_default_state_info_and_login_button_unwired`、`backup_sync_page_matches_measured_layout_geometry`（2 条）。
- 运行时未接线：SettingsSync 后端/账号服务；默认页无字段可编辑。测试检查：`backup_sync` 2 passed。

## 36. 设置页逐页像素对齐 #24：`editor.general.breadcrumbs`

### 36.1 环境与参考
- 参考：`.scratch/idea-ref/settings/editor.general.breadcrumbs.png`（884×692，Islands Dark；页面 (272,85) 596×540）；实拍 `.scratch/ui-parity-rework/settings/editor.general.breadcrumbs/{after,compare}.png`、`diff.json`。
- 源码：`BreadcrumbsConfigurable.java`、`BreadcrumbsConfigurableUI.kt`、`BreadcrumbsProvider.java`、`EditorSettingsExternalizable.java`；中文文案取本机语言包资源。

### 36.2 几何与差异
- 页面无说明/滚动条；顶部 Show 复选框、Show above 复选框、语言列表按参考 7 项默认未勾选、禁用/启用令牌和链接位置按规格绝对定位（几何断言覆盖页面/控件/语言行/链接）。
- content **5448/339160 = 1.61%**（mean delta 1.451；sidebar 20.22%、header 10.10%、footer 2.63%）；页面内容几乎仅剩中文文案字形差。

### 36.3 行为/持久化/测试
- 持久化（Application）：`idea.settings.editor.general.breadcrumbs.show_breadcrumbs`（bool 默认 true）、`show_breadcrumbs_above`（bool 默认 false）、`language_overrides`（JSON object；已知语言 ID 显式写 true/false、未知 ID 原样保留；默认参考图全未勾选）；Apply 只写变化键；禁用块草稿仍参与 dirty/Apply；`reload` 重读并重置 baseline。
- 测试：`breadcrumbs_page_apply_persist_discard_reopen_and_schema_validation`、`breadcrumbs_page_controls_defaults_linkage_and_manage_colors`、`breadcrumbs_page_matches_measured_layout_geometry`（3 条）。
- 未接线：keyide 当前无面包屑渲染器/Provider 扩展点/per-language 消费者；Manage colors 导航到 `editor.colors`（深链未接线）。

## 37. 设置页逐页像素对齐 #25：`editor.general.console`

### 37.1 环境与参考
- 参考：`.scratch/idea-ref/settings/editor.general.console.png`（884×692）；实拍 `.scratch/ui-parity-rework/settings/editor.general.console/{after,compare}.png`、`diff.json`。
- 源码：`ConsoleConfigurable.java`、`ConsoleConfigurableUI.kt`、`ConsoleEncodingComboBox.kt`、`ConsoleFoldingSettings.java`、`ConsoleBuffer.java`、`EditorSettingsExternalizable.java`、`EncodingManagerImpl.java`、`UISettings.kt`；中文文案取本机语言包与 53 条默认栈折叠规则规格。

### 37.2 几何与差异
- 页面 596×540，组件（软换行/历史限制/循环缓冲/编码下拉/正负折叠模式表）按参考坐标绝对定位；几何断言覆盖页面与全部控件/表盒/按钮位置。
- content **21697/339160 = 6.40%**（mean delta 6.038；sidebar 16.80%、header 8.96%、footer 2.63%）。实拍可见内容差异：初始折叠包含列表为空（参考图预置若干 `at ...` 模式），非错页/截图问题。

### 37.3 行为/持久化/测试
- 持久化（7 个 Application raw key）：`use_soft_wraps`、`command_history_limit`、`override_cycle_buffer_size`、`cycle_buffer_size_kb`、`default_console_encoding`、`positive_patterns`、`negative_patterns`（前缀 `idea.settings.editor.general.console.`；schema 校验、整数范围夹取；编码选项取 keyide 真实支持字符集）。
- 测试：`editor_console_page_apply_persist_discard_reopen_clamp_schema`、`editor_console_page_controls_defaults_linkage_encoding_fold_lists`、`editor_console_page_matches_measured_layout_geometry`（3 条）。
- 未接线：编辑器/控制台消费者、折叠规则运行时；Apply 只写设置。

## 38. 设置页逐页像素对齐 #26：`editor.general.sticky-lines`

### 38.1 环境与参考
- 参考：`.scratch/idea-ref/settings/editor.general.sticky-lines.png`（884×692；页面 (272,85) 596×540）；实拍 `.scratch/ui-parity-rework/settings/editor.general.sticky-lines/{after,compare}.png`、`diff.json`。
- 源码：`StickyLinesConfigurable.kt`、`StickyLinesConfigurableUI.kt`、`StickyLinesProviderConfigurable.kt`、`EditorSettingsExternalizable.java`；语言列表来自 keyide 真实 `LanguageRegistry`（C/C++/Markdown/Rust 等），不硬编码参考图 7 语言。

### 38.2 几何与差异
- 复选框 (0,0,16,16)、标签 x=24、最大行数标签/输入、语言标签与 2 行网格、Manage colors 链接按参考座标；几何断言覆盖页面与关键控件（3 行参考网格下链接 y=193；2 行实际网格按 `grid_bottom+21` 164）。
- content **6903/339160 = 2.04%**（mean delta 1.972；sidebar 22.51%、header 9.66%、footer 2.63%）；语言集合/中文文案与英文参考差异记录。

### 38.3 行为/持久化/测试
- 持久化（Application）：`show_sticky_lines`（bool 默认 true）、`max_lines`（i64 1..=20 默认 5，非法/越界校验阻断）、`language_sticky_lines`（JSON object 按语言 ID；缺省 true，未知 ID 保留）。Apply 只写变化字段；放弃/重开读回；禁用块草稿仍参与 dirty/Apply。
- 测试：`sticky_lines_validation_apply_persist_discard_reopen_and_schema`、`sticky_lines_page_controls_linkage_languages_and_manage_colors`、`sticky_lines_page_matches_measured_layout_geometry`（3 条）。
- 未接线：粘性行渲染器/语言 provider 消费、`Sticky Lines//Background` 颜色深链未接线。

## 39. 设置页逐页像素对齐 #27：`editor.code.folding`

### 39.1 环境与参考
- 参考：`.scratch/idea-ref/settings/editor.code.folding.png`（884×692，页面内容宽 582、自然高度滚动）；实拍 `.scratch/ui-parity-rework/settings/editor.code.folding/{after,compare}.png`、`diff.json`。
- 源码：`CodeFoldingConfigurable.kt`（6 个 provider 组、34 个真实设置项：32 复选 + 1 下拉 + YAML 整数限制）；中文文案取本机 `localization-zh`。

### 39.2 几何与差异
- 页面 596×540、内容宽 582（`page_content_width=Some(582.)`）、`NoScroll` 外自然滚动；顶部行槽高 28、复选框/标签/分组标题/下拉/YAML 整数框按实测坐标；几何断言覆盖页面/控件/滚动布局（测试断言 DOM bounds）。
- content **16375/339160 = 4.83%**（mean delta 4.747；sidebar 18.42%、header 10.31%、footer 2.63%）；已知壳层底部 8px 裁剪差与中文标题宽度差记录于页面头/规格。

### 39.3 行为/持久化/测试
- 持久化（34 个 Application raw key，前缀 `idea.settings.editor.code.folding.`，schema 校验）：顶部箭头/仅悬停显示轮廓/底部箭头 + 6 组 provider 设置/YAML 使用缩写与缩写长度限制（整数越界/非整数阻止 Apply）。Apply 只写变化键；菜单根部覆盖层、禁用保留草稿；放弃/重开读回。
- 测试：`editor_folding_page_apply_persist_discard_reopen_and_schema`、`editor_folding_page_defaults_linkage_and_validation`、`editor_folding_page_matches_measured_layout_geometry`（3 条）。
- 未接线：折叠运行时/刷新编辑器、插件动态贡献组撤回（静态实现 6 组真实设置）。

## 40. 设置页逐页像素对齐 #28：`editor.general.import`

### 40.1 环境与参考
- 参考：`.scratch/idea-ref/settings/editor.general.import.png`（884×692，Islands Dark；页面 (272,85) 内容宽 582、高 590、竖向滚动条）；实拍 `.scratch/ui-parity-rework/settings/editor.general.import/{after,compare}.png`、`diff.json`。
- 源码：`AutoImportOptionsConfigurable.kt`（`Configurable.VariableProjectAppLevel` 且 `isProjectLevel()==false` → 页头/侧栏无工程作用域图标）、`XmlAutoImportOptionsProvider.kt`、`XmlSettings.java`、`JavaAutoImportOptions.kt`、`ImportTable.java`、`ListTableWithButtons.java`；中文取 `JavaBundle/ApplicationBundle/XmlBundle/ProjectConceptBundle`。

### 40.2 几何与差异
- 仅 XML/Java 两段（参考配置禁用 Kotlin，不伪造 Kotlin）；复选框/下拉/帮助图标/工程图标/两张 ImportTable（工具栏/表头/空态/注释）按实测绝对定位；`page_content_width=Some(582.)`，页面 582×590。
- content **23958/339160 = 7.06%**（mean delta 5.285；sidebar 11.50%、header 9.77%、footer 2.63%）；差异主要为中英文文案、空表与滚动条占比。

### 40.3 行为/持久化/测试
- 持久化 10 键（Application：`show_xml_auto_import_tooltip`、`show_java_auto_import_tooltip_for_classes`、`show_java_auto_import_tooltip_for_static_members`、`insert_imports_on_paste`、`add_unambiguous_imports_on_the_fly`、`included_auto_static_names_ide`、`excluded_packages_ide`；Project：`optimize_imports_on_the_fly`、`included_auto_static_names_project`、`excluded_names_project`）。两表每行带 IDE/Project 作用域、Apply 按 scope 排序写回（不 trim/不过滤空行）、行内非法名称错误标记但页面级 validate 恒 Ok；目录投影保留 Project scope 但 `project_scoped=false`（页头/侧栏不显示工程图标，由 `settings_catalog::tree_node_from_snapshot` 特判）。
- 测试：`editor_import_apply_persist_discard_reopen_validation_and_schema`、`editor_import_page_controls_tables_and_scope_switching`、`editor_import_page_matches_measured_layout_geometry`（3 条）。
- 未接线：daemon 重启/进度提示；Java Code Style Imports 页路由（保留 `?` 图标/aria 不伪造跳转）；多选删除不支持。

## 41. 设置页逐页像素对齐 #29：`editor.live-templates`

### 41.1 环境与参考
- 参考：`.scratch/idea-ref/settings/editor.live-templates.png`（884×692，初始空态）；实拍 `.scratch/ui-parity-rework/settings/editor.live-templates/{after,compare}.png`、`diff.json`。
- 源码：`LiveTemplatesConfigurable.java`、`TemplateListPanel.java`、`LiveTemplateTree.java`、`TemplateSettings.java`、`LiveTemplateSettingsEditor.java`；内嵌 7 组 339 条本机 IDEA 默认模板（含中文描述）源数据登记于 `THIRD_PARTY_NOTICES.md`。

### 41.2 几何与差异
- 顶部默认展开方式行、工具栏 4 按钮、模板树、空态与详情编辑区按参考座标；默认初始态无选择显示空态；几何断言覆盖页面/工具栏/行位/编辑区控件。
- content **5374/339160 = 1.58%**（mean delta 1.400；sidebar 20.43%、header 8.24%、footer 2.63%）。

### 41.3 行为/持久化/测试
- 持久化（3 个 Application raw key，前缀 `idea.settings.editor.live-templates.`）：`default_shortcut`、`user_templates`、`deleted_defaults`；合并视图=默认目录→删 deleted→应用 user（同键用户优先）；默认展开下拉默认 Tab；新增/编辑/复制/删除模板与分组、变量弹层、模板文本保留多行（TextareaState）；校验空缩写/空文本/组内重复；Apply 只写变化字段；放弃/重开读回。
- 测试：`live_templates_defaults_expand_select_and_default_shortcut`、`live_templates_check_add_edit_remove_apply_discard_reopen_and_schema`、`live_templates_page_matches_measured_layout_geometry`（3 条）。
- 未接线/近似：模板展开运行时/快捷键/可选处理器、拖拽换组/多选/剪贴板 XML/右键菜单；选中编辑区/弹层无参考图为源码语义近似。

## 42. 设置页逐页像素对齐 #30：`tools.actions-on-save`

### 42.1 环境与参考
- 参考：`.scratch/idea-ref/settings/tools.actions-on-save.png`（884×692；参考侧栏 x286 页面宽 565；keyide 归一为页原点 (272,85) 596 宽、右列 162 锚右缘）；实拍 `.scratch/ui-parity-rework/settings/tools.actions-on-save/{after,compare}.png`、`diff.json`。
- 源码：`ActionsOnSaveConfigurable.java`、`ActionOnSaveColumnInfo.kt`、`ActivatedOnColumnInfo.kt`、`FormatOnSaveActionInfoProvider`/`BuildOnSaveInfoProvider` 等；中文文案取本机语言包。

### 42.2 几何与差异
- 页面 596×540、6 行（行高 52）、左列+右列 162、复选框/下拉/注释/悬停链接/底部 autosave 链接按实测；几何断言覆盖页面/行/复选框/下拉/注释。
- content **22536/339160 = 6.64%**（mean delta 4.323；sidebar 11.64%、header 9.47%、footer 2.63%）。

### 42.3 行为/持久化/测试
- 持久化（Project 作用域 6 raw key，前缀 `idea.settings.tools-actions-on-save.`）：`reformat_options`、`optimize_imports_options`、`rearrange_code`、`code_cleanup_options`、`build_project`、`update_copyright`（JSON 对象/布尔 schema 校验；文件类型下拉来自真实 `FileTypeRegistry`，页内含所有文件类型/真实类型项/注释联动；Apply 只写变化键；放弃/重开读回；旧通用键不读取/不迁移/不删除）。
- 测试：`actions_on_save_defaults_file_types_menu_and_dark_tokens`、`actions_on_save_apply_project_scope_discard_reopen_and_schema`、`actions_on_save_page_matches_measured_layout_geometry`（3 条）。
- 未接线：保存时操作引擎（格式化/优化/重排/清理/构建/版权均不执行）；仅项目配置文件 profile；无 `Rearranger`/编译器设置页（不渲染假链接）；`format_only_changed_lines` 仅持久化字段。

## 43. 设置页逐页像素对齐 #31：`editor.console-font`

### 43.1 环境与参考
- 参考：`.scratch/idea-ref/settings/editor.console-font.png`（884×692，页面 (272,85) 596×540）；实拍 `.scratch/ui-parity-rework/settings/editor.console-font/{after,compare}.png`、`diff.json`。
- 源码：`ColorAndFontOptions.ConsoleFontConfigurableFactory`、`ConsoleFontOptions`、`FontOptions`、`AbstractFontOptionsPanel`、`SchemesPanel`、`consoleColorScheme.kt`、`ColorAndFontOptions.java`；中文取 `ApplicationBundle/IdeBundle`。
- 目录修正：页面身份是 Editor > Color Scheme > Console Font（动态子页），`editor.console-font` 改 `factory("editor.console-font")` + parent `editor.colors` + source `reference.settingsdialog.IDE.editor.colors.ConsoleFont`/`title.console.font`/`ApplicationBundle`；`editor.colors` 改 `group_page`，`editor.font` 回到 generic 叶子；删除旧 `app.console.font` 错误 provider/source；`settings_catalog` 与 `set5_tests` 断言同步更新。

### 43.2 几何与差异
- 页面 596×540：Scheme 下拉 194×28 @(61,3)、分隔线 y35、齿轮/主题链接/帮助、委托复选框及说明、字体/回滚字体下拉（右列被页根裁剪到 596）、字号/行高/字距输入、等宽/连字复选与帮助、Reader mode 链接、596×192 预览（首行高亮/右边距线/滚动条滑块/提示带）按实测；几何断言覆盖全部关键盒。
- content **24150/339160 = 7.12%**（mean delta 3.614；sidebar 17.05%、header 11.34%、footer 2.63%）；差异来自中英文、预览示例文本与字体渲染。

### 43.3 行为/持久化/测试
- 持久化（8 个 Application raw key，前缀 `idea.settings.console-font.`）：`use_console_font`、`font_family`、`fallback_family`、`font_size`(4–40 默认 13)、`line_height`(0.6–3.0 默认 1.2)、`letter_spacing`(-0.5–1.0 默认 0；非法阻止 Apply 并显示 `Enter a number from -0.50 to 1.00`)、`ligatures`、`show_only_monospaced_fonts`；勾选/取消委托清脏语义、字号/行高夹取与非法回退、Apply/Reset/放弃/重开读回；Scheme 选择在 Apply 时经 `console_font_apply_scheme` 真实写回 `look-feel` 主题。
- 测试：`console_font_page_default_delegation_controls_menu_and_preview`、`console_font_validation_clamping_apply_persist_reset_and_schema`、`console_font_page_matches_measured_layout_geometry`（3 条）。
- 未接线：无 `.icls`/颜色方案管理器（Scheme 只列真实界面主题）、无系统字体枚举（真实 4 族等宽过滤）、预览只读无右键恢复/粗体切换/真实控制台消费者；连写/字距为等价渲染近似。

## 44. 设置页逐页像素对齐 #32：`tools.external-tools`

### 44.1 环境与参考
- 参考：`.scratch/idea-ref/settings/tools.external-tools.png`（884×692；参考侧栏 286 页面 565 归一为 596）；实拍 `.scratch/ui-parity-rework/settings/tools.external-tools/{after,compare}.png`、`diff.json`。
- 源码：`com.intellij.tools.*`（`ToolConfigurable`/`BaseToolsPanel`/`ToolsPanel`/`Tool`/`ToolManager`/`ToolsProcessor`/`ToolEditorDialog`/`ToolEditorDialogPanel`/`FilterInfo`）与 `ToolsBundle.properties`。

### 44.2 几何与差异
- 页面 596×540、边框盒、25px 工具栏 6 个 24×24 按钮（+ − ✎ ↑ ↓ 复制）、513px 列表区、空态「未配置外部工具」上 1/3（rel top 192 高 16 水平中心 298）、粗体组行/工具行高 24、三态组复选框/工具启用复选框、创建/编辑弹层与删除确认弹层按规格与测量；几何断言覆盖页面/盒/工具栏/按钮/空态/行/弹层相对坐标。
- content **4369/339160 = 1.29%**（mean delta 0.495；sidebar 14.40%、header 8.43%、footer 2.63%）。

### 44.3 行为/持久化/测试
- 持久化（Application 单键 `idea.settings.tools.external-tools.groups`，JSON 组→工具数组）：字段归一化（工作目录 `/`、空白→null）、应用内创建/编辑/复制（名称校验「指定工具名称」、输出筛选器 `⏎` 分隔与 `$FILE_PATH$` 校验、组下拉、折叠高级选项、useConsole 联动、禁用重名允许）、三态组勾选、上下移动/删除确认（标题「删除工具」/消息「是否要删除外部工具?」）、Apply 只写变化、Reset/重开读回、schema 拒绝非法类型。
- 测试：`external_tools_page_add_edit_copy_toggle_move_remove_apply_persist_and_reset`、`external_tools_dialog_validation_filters_schema_and_reload`、`external_tools_page_matches_measured_layout_geometry`（3 条）。
- 未接线：无 `ToolManager` 动作注册/Tools 菜单/Keymap 分组、无进程执行/控制台/输出筛选器运行/路径宏展开、无文件与宏选择器（仅真实文本输入）、弹层为应用内近似。

## 45. 新页面公共框架 + 示范页 #33：`editor.reader-mode`（提交 `5f6f4d8`）

### 45.1 框架组成（加法式，不改已完成 20 页）
- **组件/令牌层** `ui/core/src/settings/pages/widgets.rs`（759 行）：统一 `hsla` 颜色助手与 Islands Dark 像素度量（13px/16 文本、12px/15 次要、28px 控件、24px 行/工具栏、16px 复选/单选、分隔线 `#33353B`、工具栏前景 `#C3C5CB`/`#5A5A5A`）；`label_box`/`secondary_label`/`group_title`/`separator_line`/`checkbox_row`/`radio_row`/`combo_at`/`input_box`/`outline_button_at`/`icon_button`（11 枚自绘 SVG 常量）/`popup_backdrop`/`popup_menu`（含选中/hover/遮罩）/`empty_state_at`（上 1/3 槽位规则）/`toolbar`/`list_row`/`table_box`/`table_header`/`master_details`/`dialog_shell`；带测试 id 与 aria label，全部经 `keyide_ui::kit` 与 `controls` 实现。
- **声明式 raw 键层** `raw_keys.rs`（279 行）：`RawKeySpec`/`RawKeySet` 以字段前缀声明 key/scope/default/validator，统一 `register_raw`（幂等忽略重复注册）、`load_all`（非法存储回退默认）、`validate_all`、`build_updates`（只输出相对 baseline 变化的键）；错误 key 前缀由注册表映射回页面 id。
- **声明式表单/草稿绑定器** `form.rs`（1351 行）：`FormPageSpec`/`FormRow` 支持复选框、单选、label+combo/input、int input+单位、条件 `enabled_if`（可组合 `Cond`）、可见性 `visible_if`、说明文本、右侧 comment、自定义内容槽（`FormRow::custom` 拿到只读 `FormView`）；`FormState` 自动维护 draft/baseline/input 文本/下拉菜单，实现 `is_dirty`（含非法输入）、`validate`（数字/范围/schema）、`build_updates`、`mark_saved`、`reset`；`FormPageModule` 实现 `SettingsPageModule` 并自动创建输入 `InputState` 与变更订阅。
- **统一页面注册表** `registry.rs`（57 行）+ `settings_pages/mod.rs`：`SettingsPageModule`（id/factory_key/key_prefix/content_width/inputs/is_dirty/validate/build_updates/mark_saved/discard/render/on_settings_changed/debug_value）；`IdeaSettingsPages` 持有 `Vec<Box<dyn SettingsPageModule>>` 并遍历分发 inputs/is_dirty/page_dirty/validate/Apply 事务/错误前缀映射/mark_saved/discard/render_factory/consume_events 与 `page_content_width`；旧页保留原分支，新页只需初始化列表注册一次 + descriptor 改 factory key。
- **测试公共底座** `app/src/tests/settings/support.rs`（416 行）：`SettingsHarness::open/open_with_tag/open_again/update_window/select_page/set_input_value/input_value`、`page_bounds/rel_bounds/assert_geometry/assert_geometry_tol/view_message`、`raw_project/raw_application/write_raw_*`、`cleanup/finish` 与 `Rect` 别名；临时目录隔离、并发安全。

### 45.2 示范页 `editor.reader-mode` 参考与实拍
- 参考：`.scratch/idea-ref/settings/editor.reader-mode.png`（884×692，Islands Dark，页面 (272,85) 596×540；确认本页非错页）；实拍/差异 `.scratch/ui-parity-rework/settings/editor.reader-mode/{after,compare}.png`、`diff.json`（隔离配置，884×692，zh-CN，初始态未滚动）。
- 源码：`ReaderModeConfigurable.kt`、`ReaderModeSettings.kt`/`ReaderModeSettingsImpl.kt`、`VisualFormattingSchemesCombo.kt`、`ReaderModeProviders.kt`/`ReaderModeListener.kt`；中文取本机 `LangBundle/IdeBundle/ApplicationBundle`。旧通用伪键 `idea.settings.editor.reader-mode.*` 已删除，不读取/不迁移。

### 45.3 几何与差异
| 区域 | IDEA 实测（spec §4） | keyide 断言/实拍 | 差值 |
| --- | --- | --- | --- |
| 页面 | (272,85) 596×540 无滚动条 | 页 bounds `(272,85,596,540)`；根 id `settings-editor-reader-mode-page` | 0 |
| 复选框槽位 | 顶部 (0,0,16,16)；子项 (48,92/121/150/179/208,16,16)；Format (24,237,16,16) | 全部表驱动几何断言精确匹配；标签起点 x+24（24/72/48）、行高 16 | 0 |
| 单选/下拉 | 单选槽位 (48,266,16,16)/(48,301,16,16)；下拉 (173,295,132,28) 默认禁用 | 全部精确匹配；`enabled=false`/`format=false`/`use_active=true` 时禁用点击不生效、下拉无菜单 | 0 |
| 说明/右侧注释 | 顶部说明起点 (24,26) 预留两行高度；右侧 `增大 1.2` 固定 x=205 | 注释盒 `(24,26,560,36)`；右侧 comment `(205,179,?,16)`（中文文案更短） | 0（容器/起点） |
| 内容像素差（阈值 8，x256..866/y76..632） | — | **19479/339160 = 5.74%**（mean delta 5.008；sidebar 20.21%、header 8.29%、footer 2.63%） | 记录（中文 vs 英文文案字形 + 侧栏语言/滚动） |

### 45.4 选项/行为/测试
- 持久化（9 个 Project 作用域 raw key，前缀 `idea.settings.reader-mode.`）：`enabled=true`、`show_rendered_docs=true`、`show_warnings=false`、`show_ligatures=false`、`increase_line_spacing=false`、`show_inlay_hints=true`、`enable_visual_formatting=true`、`use_active_scheme_for_visual_formatting=true`、`visual_formatting_chosen_scheme={"name":"Default","is_project_level":false}`（schema 校验对象与字段类型）；Apply 稀疏只写变化键，清脏并关闭菜单；放弃/重开读回。
- 行为：顶部 Enable 取消时除自身外整页禁用；Format 关闭禁用单选与下拉；Choose scheme 选中启用下拉，Use active 选中禁用并保留草稿；下拉只列真实默认方案「默认 IDE」，菜单遮罩关闭；禁用控件保留草稿并参与 Apply（对齐源码 `panel.apply` 无 applyIfEnabled）；无页内 Reset 按钮，重置走壳 discard。
- 测试（2 条高信号，412 行）：`reader_mode_page_defaults_toggles_apply_persist_and_reset`（默认值/全部控件/禁用联动/菜单/遮罩/Apply 稀疏 Project/Application 无写入/重开读回/discard/schema 拒绝非法方案对象类型且不写入）、`reader_mode_page_matches_measured_layout_geometry`（页面 + 8 复选框 + 2 单选 + 下拉 + 注释 + 标题 + 标签起点 + 禁用态几何表驱动断言）。补充提交 `420b96f` 同时隔离 `appearance_tests` 并行临时目录（AtomicUsize，不改断言/像素结论）。
- 框架测试：product-idea `settings_pages::form::tests::draft_tracks_dirty_apply_diff_validate_mark_saved_and_reset`（dirty/稀疏 Apply diff/数字校验/枚举校验/reset）、`conditions_and_visibility_eval`、`raw_keys::tests::raw_key_set_defaults_validate_and_diff_only_changed_fields`、`reader_mode_page::tests::spec_has_real_keys_and_measured_geometry`、`widgets::tests::empty_state_rule_and_color_helper`；根集成 `framework_registry_dispatches_new_page_and_keeps_old_page`（注册表分发 + 旧页 `path-variables` 仍正常）。
- **减量对比**：相近复杂度旧页 `tools.actions-on-save` 实现 1684 行 + 测试 1231 行 = 2915 行，且需手改 `mod.rs` 约 15 处；新框架示范页 `reader_mode_page.rs` 224 行 + `reader_mode_tests.rs` 412 行 = 636 行（**减少 78.2%**），`mod.rs` 仅初始化注册 1 处 + descriptor factory key，其余由 widgets/form/raw_keys/registry/support 共享层承担。
- 运行时未接线：keyide 无 reader mode 匹配/编辑器应用、文档渲染/字体连字/行高/视觉格式层/code vision 运行时；全局文档渲染/连字禁用与跳转分支在无真实全局服务时不显示（不伪造链接）；Apply 仅持久化与 UI 刷新。
- 门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1209 passed / 5 ignored / 0 failed**（根 430、language-pack 21、platform 442+5 ignored、真实进程 3、cmake 7、product-idea 81、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。代码提交 `5f6f4d8`。


## 46. VCS 设置区：`vcs`（Version Control hub 总览）

- 参考：本机 IDEA Community 2026-12-21 只读补采 `.scratch/idea-ref/settings/vcs.png`（884×692，真实 Version Control 根页，说明 + 11 条链接；旧错页备份于 `.scratch/idea-ref/settings/_vcs_old/`）；旧图库无 hub 参考，现以补采图为准。
- 实现：保留 `vcs` 为 `group_page`（说明 + 子页链接），共享 `GroupOverview` 按 IDEA `ConfigurableEditor` default content 实测修正：说明行高 16px、说明到链接间距 12px、链接列缩进 24px、链接行高 16px + 5px 间距（pitch 21px）；说明与链接保持 `s.text`/`s.link` 令牌。
- 目录：VCS 子页按 IDEA `VcsManagerConfigurable.buildConfigurables()` 顺序固定权重：`vcs.changelist`(100)、`vcs.commit`(90)、`vcs.confirmation`(80)、`vcs.mapping`(70)、`vcs.file-status-colors`(60)、`vcs.issue-navigation`(50)、`vcs.log`(40)、`vcs.shelf`(30)，插件 Git/GitHub/GitLab 在末尾；`vcs.ignored-files` 在 IDEA 受 Registry `vcs.ignorefile.generation` 默认 false 控制，keyide 暂不挂入默认树（保留描述符，不渲染通用假页）。`vcs.log` provider 修正为 `com.intellij.vcs.log.ui.VcsLogConfigurableProvider`，各子页补 source/key/bundle 元数据。
- 实拍/差异：`.scratch/ui-parity-rework/settings/vcs/{after,compare}.png`、`diff.json`：content **8015/339160 = 2.36%**（mean delta 2.12；sidebar 17.21%、header 6.37%、footer 2.63%；差异来自中文界面与搜索过滤后的侧栏）。测试：`app/src/tests/settings/vcs_hub_tests.rs`（页面原点/说明盒/11 条链接顺序与 21px pitch/无 ignored-files/无状态/hub 导航跳转）；既有 `set5_tests` 链接导航与 catalog 金标准同步更新。

## 47. 设置页逐页像素对齐 #35：`vcs.changelist`（更改列表）

### 47.1 参考与实现
- 参考：`.scratch/idea-ref/settings/vcs.changelist.png`（2026-12-21 补采真实 `Version Control › Changelists`，884×692）；机制/文案/行为参考 IDEA Community (Apache-2.0) `ChangelistConflictConfigurable.kt`、`VcsApplicationSettings.java`、`VcsConfiguration.java`、`ChangelistConflictTracker.java`（见 `.scratch/specs/vcs-changelist.md`）。
- 实现：`plugins/vcs/src/settings/vcs_changelist_page.rs`（`SettingsPageModule` 注册表 + 公共 `widgets`/`raw_keys`），根 `settings-vcs-changelist-page` 596×540；真实控件：顶部两项复选框、停用更改列表组（标题/分隔线、2 复选框、枚举下拉）、冲突组（标题/分隔线、复选框、忽略冲突列表、空态「没有忽略的文件」上 1/3、Clear 按钮）。
- 启用态按真实数据源计算：`project_has_active_vcs` 通过 `keyide_platform::vcs::providers()` + `can_handle(project.root())`；活动 Git 工程且已保存 `enable_partial_changelists=true` 时 `can_track=false`（复现参考图 Conflicts 组禁用），Apply 后用新基线重算；草稿改动不提前改变启用态。

### 47.2 持久化/行为/测试
- 持久化（raw key + schema 校验，前缀 `idea.settings.vcs.changelist`）：Application：`create_changelists_automatically`(false)、`enable_partial_changelists`(true)；Project：`remove_empty_inactive_changelists`(枚举 SHOW_CONFIRMATION/DO_NOTHING_SILENTLY/DO_ACTION_SILENTLY 默认 SHOW_CONFIRMATION)、`highlight_non_active_changelist`(false)、`show_dialog`(false)、`highlight_conflicts`(true)、`ignored_conflicts`(字符串数组默认 [])。Apply 稀疏写变化键（作用域严格分离），Clear 只改草稿并写 `[]`，discard/重开读回；旧 generic 幻影键不读不迁移。
- 测试：`vcs_changelist_defaults_modes_and_enabled_linkage`（默认值/禁用联动/下拉三项顺序与选择/Apply 后 can_track 重算/作用域持久化/重开读回/discard）、`vcs_changelist_ignored_conflicts_clear_and_schema_validation`（预置列表/Clear 草稿不写盘/discard/Apply 写 []/schema 拒绝非法类型）、`vcs_changelist_page_matches_measured_layout_geometry`（页面 + 控件/分隔线/下拉/列表/空态/Clear 共 12 项几何断言 + 下拉遮罩）。
- 实拍/差异：`.scratch/ui-parity-rework/settings/vcs.changelist/{after,compare}.png`、`diff.json`：content **17755/339160 = 5.23%**（mean delta 3.70；sidebar 15.58%、header 9.85%、footer 2.63%；差异主要为中文 vs 英文文案与下拉箭头自绘 AA）。运行时未接线：无冲突跟踪器/文件状态高亮/通知联动/partial-changelist 运行时/自动清理空列表；页面仅真实控件与持久化。

## 48. 设置页逐页像素对齐 #36：`vcs.issue-navigation`（问题导航）

### 48.1 参考与实现
- 参考：`.scratch/idea-ref/settings/vcs.issue-navigation.png`（884×692，真实页，589 宽归一化到 keyide 596 宽页面原点 (272,85)）；机制/文案/行为参考 IDEA Community (Apache-2.0) `IssueNavigationConfigurable.kt`、`IssueNavigationConfiguration.java`、`IssueLinkConfigurationDialog.kt`（见 `.scratch/specs/vcs-issue-navigation.md`）。
- 实现：`plugins/vcs/src/settings/vcs_issue_navigation_page.rs`（`SettingsPageModule` + `widgets`/`raw_keys`），根 `settings-vcs-issue-navigation-page` 596×540；说明行、596×494 盒、工具栏 Add(弹出菜单)/Edit/Remove、表头两列与 298px 分隔线、空态「未配置模式」、数据行 24px、新增/编辑链接弹层（默认正则/替换/示例、实时真实 regex 校验与 `$0/$n` 替换、错误行、禁用确定）、YouTrack/JIRA URL 弹层、删除确认弹层、遮罩关闭。
- 正则能力：经平台中性封装 `keyide_platform::regex_support`（`Regex`/`Captures`，`regex` 依赖下沉平台，产品包仍只依赖 platform+ui，边界测试通过）；Java 正则与 Rust regex 语法差异、空问题 ID quirk（保持 OK 可用且不改示例）在文件头登记。

### 48.2 持久化/行为/测试
- 持久化：Project 单 raw key `idea.settings.vcs.issue-navigation.links`（JSON 数组 `{issue_regexp, link_regexp}`，默认 []，顺序敏感；schema 只校验结构/字段字符串，不在加载/Apply 时编译正则；Apply 仅变化时写；schema 非法类型拒绝）。
- 行为：Add 菜单三项顺序 YouTrack/JIRA/添加链接；YouTrack/JIRA URL 确认时补尾 `/`、缺 `://` 加 `https://`，追加 `[A-Z]+\-\d+` + `issue/$0`/`browse/$0`；添加链接不补 https，编辑时 link 缺 scheme 补 `https://`；删除确认按 `min(old_idx, len-1)` 调整选中；示例实时计算首匹配；非法正则/非法捕获组显示「无效的正则表达式: ...」并禁用确定；Apply 清选中/关弹层；discard/重开读回。
- 测试：`vcs_issue_navigation_page_add_edit_remove_apply_persist_and_schema`（空态/菜单/默认示例/添加编辑/非法正则与捕获组/YouTrack+JIRA/删除取消与确认/Apply 持久化/重开/discard/schema）、`vcs_issue_navigation_page_matches_measured_layout_geometry`（页面/说明/盒/工具栏 3 按钮/表头/列分隔/表体/空态/弹层与数据行几何断言）。
- 实拍/差异：`.scratch/ui-parity-rework/settings/vcs.issue-navigation/{after,compare}.png`、`diff.json`：content **9891/339160 = 2.92%**（mean delta 2.14；sidebar 15.18%、header 10.94%、footer 2.63%）。运行时未接线：无提交消息/日志/URL 问题链接渲染与跳转管线；弹层为应用内嵌入近似（无原生模态焦点/Esc）。

## 49. VCS 平台层补充与门禁

- `keyide-platform::vcs`：新增中性 `VcsSettingsSupport`（`display_name` + `standard_options`）与 `VcsProvider::settings_support()` 默认方法，`GitVcs` 声明 `Git` + `["Update"]`（供 Confirmation 等后续 VCS 页真实渲染标准选项）。
- 代码提交：`4ebc193 feat(vcs): VCS hub 与 changelist / issue-navigation 逐页像素对齐`；门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1215 passed / 5 ignored / 0 failed**（根 436、language-pack 21、platform 442+5 ignored、真实进程 3、cmake 7、product-idea 81、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。

## 50. 设置页逐页像素对齐 #37：`vcs.confirmation`（确认）

### 50.1 参考与实现
- 参考：`.scratch/idea-ref/settings/vcs.confirmation.png`（884×692，真实 `Version Control › Confirmation`，内容宽 582、首屏纵向滚动）；机制/文案/行为参考 IDEA Community (Apache-2.0) `VcsGeneralSettingsConfigurable.kt`、`VcsGeneralEditorOptionsExtension.kt`、`OptionsAndConfirmations.java`、`VcsConfiguration.java`、`VcsContentAnnotationSettings.java`、`ReadonlyStatusHandlerImpl.java`、`VcsApplicationSettings.java` 及本机安装包 `GitVcsApplicationSettings`/`GitLogCommitEditingConfigurable`（见 `.scratch/specs/vcs-confirmation.md`）。
- 实现：`plugins/vcs/src/settings/vcs_confirmation_page.rs`（`SettingsPageModule` + `widgets`/`raw_keys`），根 `settings-vcs-confirmation-page` 582×720；真实控件：Confirmation 组（创建/删除下拉、外部文件复选、Show options before 真实 provider 选项、只读解锁复选、Git drop commits 复选+注释）、Changes 组（冲突检查复选+5 步 spinner、最近更改复选+天数 spinner+两行注释槽、目录递归复选）、组外三行（补丁下拉、还原工作区复选+注释、历史限制复选+10 步 spinner）、折叠下方 Gutter 组（首项联动两子项）；自绘 28px 枚举下拉（8×6 chevron `#9FA3AA`）与 9×5 三角 spinner（启用 `#9A9DA1`/禁用 `#585858`）。
- 真实数据源：`Show options before` 只显示已启用 `VcsProvider::settings_support()` 声明的标准选项（当前 Git 仅 `Update` → 中文「更新」、tooltip「适用于 Git」）；Git drop commits 行仅在 Git 插件启用且 Git provider 已注册时显示（禁用后隐藏，测试覆盖）；无 provider 时不伪造任何选项。只读解锁行按参考环境恒显示，未建模 `editFileProvider`，不显示适用 VCS 注释。

### 50.2 持久化/行为/测试
- 持久化（raw key + schema 校验，前缀 `idea.settings.vcs.confirmation`，共 18 键）：Project：`add_confirmation`/`remove_confirmation`（`ask`/`do_nothing_silently`/`do_action_silently`，默认 ask）、`add_external_files_silently`(false)、`options_before`（JSON object，仅持久化 false 项，默认 `{}`，未知键保留）、`readonly_show_dialog`(true)、`check_locally_changed_conflicts_in_background`(false)、`changed_on_server_interval`(60，5..=28800，step 5)、`show_changed_in_last`(false)、`changed_in_last_days`(31，1..=31)、`show_dirty_recursively`(false)、`show_patch_in_explorer`(ask/no/yes)、`reload_context`(true)、`limit_history`(true)、`maximum_history_rows`(1000，10..=1_000_000，step 10)；Application：`show_drop_commit_dialog`(true)、`show_lst_gutter_markers`/`show_lst_error_stripe_markers`/`show_whitespaces_in_lst`(true)。Apply 稀疏写变化键，Project/Application 作用域严格分离；非 step 倍数整数可接受，越界/非整数拒绝并阻止 Apply；discard/重开恢复输入与持久值。
- 行为：三个下拉完整三项顺序（创建 Ask/不添加/无提示添加；删除 Ask/不移除/无提示移除；补丁 Ask/不执行任何操作/在资源管理器中显示）、遮罩关闭与净变化脏态；外部文件复选仅创建=`do_action_silently` 时启用、禁用保留值；冲突/最近更改/历史/Gutter 首项联动 spinner 或子项禁用保值；spinner 上下箭头按 5/1/10 步进并在边界 clamp；`options_before` 归一化为仅 false 项、预置不可见 `Add:false` Apply 后保留；schema 拒绝非法枚举/类型/越界/浮点/字符串/非法对象；Git 插件禁用后 drop commits 行与 Update 选项消失，恢复后重现。
- 布局适配：中文标签「进行以下操作之前显示选项:」宽约 169px，参考英文 checkbox（rel x172）会遮挡标签，中文 UI 将 Update 复选框右移至 rel x208；其余控件/分隔线保持参考坐标 0 偏移。
- 测试：`app/src/tests/settings/vcs_confirmation_tests.rs` 4 条（默认值/下拉顺序与联动/禁用控件不可交互/discard、复选框/spinner 步进与边界/非法输入阻止 Apply/双作用域稀疏持久化/discard/重开、options_before 预置保留/schema 全表/Git 插件启停显隐、32 项布局几何断言含三组标题与折叠下 Gutter）；product-idea 页面单元测试 2 条（无 provider 隐藏选项、options_before canonical false-only）。

### 50.3 实拍/差异与未接线
- 实拍/差异：`.scratch/ui-parity-rework/settings/vcs.confirmation/{after,compare,after_bottom}.png`、`diff.json`：content **32019/339160 = 9.44%**（mean delta 7.479；sidebar 19.25%、header 9.51%、footer 2.63%）；两条分隔线/组标题/控件盒与参考逐像素坐标一致（探针核对 y94/y333 线长 494/519），残差主要为英文参考 vs 中文长文案（如只读解锁/最近更改/目录递归/两段工作区说明）的字形与宽度；折叠下方 Gutter 组已滚动实拍 `after_bottom.png` 核对。
- 运行时未接线：无 VCS 添加/删除确认弹窗、只读解锁流程、服务器冲突后台检查、最近更改内容标注、目录递归 dirty 高亮、补丁创建后资源管理器揭示、历史行数限制、Git drop commits 确认、Line Status Tracker gutter 刷新；本页仅真实控件/持久化，不伪造消费端行为。
- 代码提交：`6c8ef23 feat(vcs): vcs.confirmation 确认页逐页像素对齐`；新增页 +4 根测试 +2 product-idea 单测。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1221 passed / 5 ignored / 0 failed**（根 440、language-pack 21、platform 442+5 ignored、真实进程 3、cmake 7、product-idea 83、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。

## 51. 设置页逐页像素对齐 #38：`vcs.log`（日志）

### 51.1 参考与实现
- 参考：`.scratch/idea-ref/settings/vcs.log.png`（2026-12-22 补采真实 `Version Control › Log`，884×692，Git 工程、内容宽 582、纵向滚动）；机制/文案/行为参考 IDEA Community (Apache-2.0) `VcsLogConfigurable.kt`、`VcsLogApplicationSettings.kt`、`VcsLogSharedSettings.java`、`FileHistoryUiProperties.kt`、`VcsLogDefaultColumn.kt`、`VcsLogColumnUtil.kt`（见 `.scratch/specs/vcs-log.md`）。
- 实现：`plugins/vcs/src/settings/vcs_log_page.rs`（`SettingsPageModule` + `widgets`/`raw_keys`），根 `settings-vcs-log-page` 582×870（无 VCS 根时 582×540）；三组按参考与源码：View Options（5 复选 + issue preview 复选/66×28 延迟输入/毫秒 + diff preview 复选与 Location 单选、嵌套可见列 4 项）、Indexing（复选+注释）、File History（2 复选 + diff preview 复选与 Location 单选 + 嵌套可见列 4 项）；下拉式无，输入框/复选/单选均走主题控件，标题分隔线右缘统一 581（虚线宽 499/460/526/496/460）。
- 可见列：参考实测 4 项（作者 `Default.Author`、哈希 `Default.Hash`、日期 `Default.Date`、GPG 签名 `Git.GpgSignature`，中文取自本机 `GitBundle.column.name.commit.signature=GPG 签名`）；勾选/取消按 IDEA `addColumn/removeColumn` 语义维护 order 数组与 visibility 覆盖表（取消后重勾追加到 order 末尾）；View Options 与 File History 两套状态完全独立。
- 分组可见性：按真实工程 VCS 能力近似（`project.root()` + `vcs::detect` 的 provider `capabilities().history` 为 true，Git 工程需 `.git`），无 VCS 根时隐藏 Indexing/File History；延迟输入采用公开中文校验并阻止 Apply 写入非法/越界值（`请输入数字` / `请输入 0 到 2500 的数字`），比 IDEA 仅输入期提示更严格，已登记为有意差异。

### 51.2 持久化/行为/测试
- 持久化（raw key + schema 校验，前缀 `idea.settings.vcs.log`，共 18 键）：Application：`app_compact_references_view`(true)、`app_show_tag_names`(false)、`app_prefer_commit_date`(false)、`app_labels_left_aligned`(false)、`app_show_changes_from_parents`(false)、`app_show_issue_preview_on_hover`(true)、`app_show_issue_preview_on_hover_delay`(500，0..=2500)、`app_show_diff_preview`(false)、`app_diff_preview_vertical_split`(true=底部/false=右侧)、`app_column_order`（默认 `["Default.Root","Default.Subject","Default.Author","Default.Date"]`）、`app_column_visibility`（默认 {}）；Project：`indexing_enabled`(true)、`file_history_show_details`(false)、`file_history_show_root_names`(false)、`file_history_show_diff_preview`(true)、`file_history_diff_preview_vertical_split`(false=右侧)、`file_history_column_order`（默认 `["Default.Root","Default.Author","Default.Date","Default.Subject"]`）、`file_history_column_visibility`（默认 {}）。Apply 稀疏写变化键并在 Project/Application 作用域间严格隔离；schema 拒绝非数组/非字符串 order、非对象/非 bool visibility、越界/非整数/浮点 delay 与错误 bool 类型；discard/重开读回。
- 行为：复选框/单选/列开关真实切换，位置单选随对应 diff preview 复选启用并在禁用时保值；列取消后重勾移动至 order 末尾；两套 diff preview/列状态互不串扰；无 `.git` 时仅 View Options，创建 `.git` 后 Indexing/File History 出现；非法 delay 阻止 Apply 并显示精确中文错误。
- 测试：`app/src/tests/settings/vcs_log_tests.rs` 3 条（默认值/分组显隐/位置联动/列 order 语义/非法 delay 阻止 Apply/discard、全控件 Apply 双作用域稀疏持久化/schema 全表/恢复/discard/重开、19 项几何断言含两组标题/分隔线/输入/单选/列/注释）；product-idea 单元测试 2 条（delay 文案校验、列取消重勾追加到末尾）；`app/src/tests/settings/tests.rs` 旧 generic 断言改为新页根 id。

### 51.3 实拍/差异与未接线
- 实拍/差异：`.scratch/ui-parity-rework/settings/vcs.log/{after,compare,after_bottom}.png`、`diff.json`：content **23018/339160 = 6.79%**（mean delta 6.317；sidebar 17.35%、header 7.56%、footer 2.63%）；探针核对接线/复选/输入/单选与参考坐标一致，残差主要来自英文参考 vs 中文文案；底部 File History 组用 `after_bottom.png` 实拍核对（参考图仅含首屏）。
- 运行时未接线：keyide 无 VCS Log 视图/日志索引/File History 服务，页面仅真实控件与持久化，不伪造日志索引或历史效果；no-log-provider 时隐藏整页的 IDEA 目录行为暂保持静态可见（目录上下文不支持 Project 条件）并登记差异。
- 代码提交：`321cfec feat(vcs): vcs.log 日志页逐页像素对齐`；新增页 +3 根测试 +2 product-idea 单测。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1226 passed / 5 ignored / 0 failed**（根 443、language-pack 21、platform 442+5 ignored、真实进程 3、cmake 7、product-idea 85、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。

## 52. 公共地基加固与 confirmation/log 回改（2026-12-22，提交 `6e27f0e`）

- 按用户“地基先行”硬规则停止应用层页面堆叠，先扩展并验证公共层：
  - `form.rs`：`ControlKind::Spinner`（可编辑数值 + 9×5 三角步进/边界 clamp）、`ControlSpec::compact_combo`（精确 8×6 chevron 与 28px 盒，菜单最小宽/偏移）、`unit_at`（通用单位标签几何）；`RowKind::Label/Separator/CommentBlock/MapOptions/ColumnSet`；`FormRow::visible_when` 动态可见行、`FormPageSpec::height_when` 动态高度、`FormPageModule::debug_input`；`FormState` 增加 map 选项（缺省 true、只存 false 项）与列 order/visibility（取消后重勾追加末尾）语义。
  - `widgets.rs`：提升 `combo_at_compact`（8×6 chevron `#9FA3AA`）、`comment_block`（12px/15 顶对齐可换行固定槽位）、`spinner_at`（可编辑输入 + `{id}-up/-down` 三角）公共控件。
  - `support.rs`：新增 `field`/`label`/`exists`/`render`/`click`/`set_page_input`/`input_text`/`dirty`/`apply`/`discard` 统一测试动作，页面测试不再重复定义通用 helper。
- 两页回改结果（只保留本页 key schema、布局坐标、文案与 provider/插件/工程能力判断）：
  - `vcs.confirmation_page.rs` **1410 → 445 行**；`vcs_confirmation_tests.rs` **986 → 475 行**；4 条根行为/校验/几何测试 + 2 条页面单测保持。
  - `vcs_log_page.rs` **899 → 428 行**；`vcs_log_tests.rs` **797 → 463 行**；3 条根测试 + 1 条页面单测 + 框架 `form` 单测覆盖 map/列/spinner。
  - 两页实现+测试合计由 4092 行降至 1811 行（减 55.7%）；含公共层新增后本次改动 net **-968 行**（`git diff --stat`: +2265/-3233）。
- 视觉/行为回归：用同一隔离 Git 工程实拍 `after_foundation.png` 复核，`vcs.confirmation` content diff 9.44%（32024/339160，旧 32019）、`vcs.log` content diff 6.79%（23023/339160，旧 23018），控件/像素基线不回退；全部旧页测试保持通过。
- 地基第二批（提交 `52e8d31`）：
  - `widgets.rs`：新增 `primary_button_at`（accent 填充主按钮）、`DialogButtonSpec`、`dialog_footer`（标准对话框右下角 取消 76px + 确定 125px、间距 8、边距 16 + 错误消息行，供 shelf/mapping 弹层复用）。
  - `form.rs`：`FormState` 增加瞬态选择态 `selected/select`（不进入 dirty，reset 清空），`FormView::selected` 暴露给自定义槽位，`debug_value("@selected:<id>")` 观测；新增 `RowKind::SelectionList` + `ListRowItem/ListRowsResolver`（动态行、左/右文本列、选中态、空态，自动点击选择与渲染），供 mapping/commit 等列表页使用。
  - `path_support.rs`：目录访问检查 `DirectoryAccess`（空/不存在/可读/读拒绝/写拒绝/非目录）与 `ensure_directory`（存在校验/递归创建/错误分类），附真实临时目录测试。
  - 门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1227 passed / 5 ignored / 0 failed**（product-idea 86）；可见占位扫描 `TOTAL 5`（可见 0）。

## 53. 设置页逐页像素对齐 #39：`vcs.shelf`（搁置）

- 参考：补采真实 `.scratch/idea-ref/settings/vcs.shelf.png`（884×692，页面原点 (272,85)、596×540，无滚动条）；机制/文案/行为参考 IDEA Community (Apache-2.0) `ShelfProjectConfigurable.kt`、`ShelfStorageConfigurationDialog.java`、`ShelfStorageConfigurationUi.kt`、`ShelveChangesManager.kt`、`VcsConfiguration.java` 与 `.scratch/specs/vcs-shelf.md`；中文取自本机 `messages/VcsBundle`。
- 实现：`vcs_shelf_page.rs`（声明式 `FormPageSpec` + `widgets::dialog_shell`/`dialog_footer` + `path_support`），页面仅保留 5 个 Project raw key schema、布局/文案和位置弹层业务：`remove_files_from_shelf`(false)、`include_text_into_shelf`(true)、`use_custom_shelf_path`(false)、`custom_shelf_path`(null/string)、`move_shelves`(false)；复选 2 项 + 500K 注释 + 动态位置文本（`当前位置为<root>\.idea\shelf` / 默认工程 `默认位置为 <Project>/shelf`）+ 182×28「更改搁置位置…」按钮（`enabled_when` 工程根存在）+ 嵌入弹层。
- 弹层：525×236 嵌入面板（参考对话框为原生居中 525×221，keyide 为页内嵌入近似并登记）；单选 自定义目录/默认目录、321×28 路径输入（`dialog_path` 额外输入由框架托管）、默认路径裁剪显示、移动复选、`dialog_footer` 更改位置/取消按钮与错误/警告行；未修改或校验错误时禁用 OK；切回 Default 立即 modified；OK 时不存在目录 `ensure_directory` 递归创建、失败保留弹层并显示「找不到或创建新的搁置目录」；成功后以事务写 3 个位置键并刷新位置标签，不进入主页面 dirty（对应 IDEA 对话框直接落盘语义）；遮罩/Cancel 不写配置。
- 校验：空路径→「请输入目录路径」、文件路径→「目标路径不是目录」、读/写拒绝映射；`path_support` 单测覆盖空/缺失/可读/非目录/创建失败。
- 测试：`app/src/tests/settings/vcs_shelf_tests.rs` 3 条（默认值/复选 Apply 稀疏持久化/schema/discard/重开、位置弹层单选/校验/不存在目录创建/立即持久化/Default 切回/遮罩关闭/重开读回、页面与弹层几何断言）；页面 2 条单元测试（位置/校验 helper、默认工程 helper）。
- 实拍/差异：`.scratch/ui-parity-rework/settings/vcs.shelf/{after,compare,dialog}.png`、`diff.json`：content **11381/339160 = 3.36%**（mean delta 2.638；sidebar 17.38%、header 8.11%、footer 2.63%）；残差主要中文 vs 英文文案与临时工程路径长度；弹层另有实拍 `dialog.png` 核对。
- 运行时未接线：无 Shelf 文件读写/SchemeManager/迁移/trusted 状态；位置迁移与文件夹选择器仅做目录创建/校验和持久化，不伪造迁移进度或 Shelf 内容。
- 代码提交：`7d5f0a4 feat(vcs): vcs.shelf 搁置页与位置弹层逐页像素对齐`；新增页 +3 根测试 +2 product-idea 单测。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1231 passed / 5 ignored / 0 failed**（根 446、language-pack 21、platform 442+5 ignored、真实进程 3、cmake 7、product-idea 87、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。

## 54. 设置页逐页像素对齐 #40：`vcs.mapping`（目录映射）

- 参考：补采真实 `.scratch/idea-ref/settings/vcs.mapping.png`（884×692，页面原点 (272,85)、596×540，无滚动条；表格盒 596×472、工具栏 25px、表头 25px、行高 34、说明 comment rel (0,479,596,30)、自动检测复选 rel (0,523,16,16)）；机制/文案/行为参考 IDEA Community (Apache-2.0) `VcsMappingConfigurable.kt`、`VcsDirectoryConfigurationPanel.kt`、`VcsMappingConfigurationDialog.kt`、`SuggestedVcsComparator.kt`、`VcsDirectoryMapping.java`、`NewMappings.java`、`VcsSharedProjectSettings.kt` 与 `.scratch/specs/vcs-mapping.md`；中文取自本机 `messages/VcsBundle`/`messages/UIBundle`。
- 实现：`vcs_mapping_page.rs`（声明式 `FormPageSpec` + 新增 `FormPageHooks` 生命周期钩子 + `widgets::table_box`/`list_row`/`empty_state_at`/`icon_button`/`combo_at_compact`/`popup_menu`/`dialog_shell`/`dialog_footer`）；2 个 Project raw key：`directory_mappings`（JSON 数组 `{directory,vcs}`，默认 `[]`，schema 校验数组/对象/双字符串字段）、`detect_automatically`（bool，默认 true）；自动检测复选走框架声明式 key，表格/工具栏/弹层通过 hooks 接入统一 dirty/validate/updates/mark_saved/reset。
- 行为：真实 provider 来源 `keyide_platform::vcs::providers`/`detect`，下拉顺序 active VCS → Git → 其他按显示名 → `<无>`；未知 provider id 原样保留并显示 `<未知 VCS> (id)`；目录归一化 `\`→`/` 并折叠连续斜杠（保留 UNC `//` 与尾斜杠），同目录后写覆盖、按 directory 字符串排序；空目录显示 `<项目>`，项目根内显示 `rel (base)`、项目根显示 base、根外显示原路径（Windows 系统分隔符显示）；添加/编辑弹层含版本控制下拉、目录/项目单选、405×28 路径输入、保存映射/取消、菜单遮罩；移除/编辑随选中启用；说明文本与空态「没有要显示的内容」。
- 弹层：525×236 嵌入面板（复用 `dialog_shell`/`dialog_footer`），默认建议项目根路径 + 首个 provider（Git），项目单选保存 `directory=""`；取消/遮罩不改草稿；菜单打开时点遮罩仅关菜单，再点遮罩关闭弹层；编辑未知 VCS 回退 `<无>`；用户输入框 `dialog_directory` 由框架 `extra_input` 托管，打开弹层时回填当前值。
- 测试：`app/src/tests/settings/vcs_mapping_tests.rs` 3 条（默认值/复选 Apply 稀疏持久化/schema/目录归一化编辑/未知 VCS/归一化去重排序/discard/重开读回、弹层下拉/取消/项目映射/根内相对显示/后写覆盖/遮罩关闭、页面/表格/弹层/行几何断言）；页面 2 条单元测试（归一化/显示/校验、provider 显示与选项 helper）；`FormPageHooks` 已在 `form.rs` 单元测试覆盖模块生命周期钩子。
- 实拍/差异：`.scratch/ui-parity-rework/settings/vcs.mapping/{after,compare}.png`、`diff.json`：content **13953/339160 = 4.11%**（mean delta 2.438；sidebar 15.44%、header 11.28%、footer 2.63%）；实拍为全新配置空态（表格/工具栏/说明/复选与参考一致），残差主要来自参考图两条映射行（含具体工程路径）vs 空态文本以及中文界面文案。
- 运行时未接线：VCS root settings 配置区、未注册根后台检测、scope filter 行、非受信任工程告警条、目录浏览器（keyide 未建模对应平台能力；按规格不放置空壳控件）。
- 代码提交：`fc9dfa9 feat(vcs): vcs.mapping 目录映射页与弹层逐页像素对齐`；新增页 +3 根测试 +2 product-idea 单测。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1236 passed / 5 ignored / 0 failed**（根 449、language-pack 21、platform 442+5 ignored、真实进程 3、cmake 7、product-idea 89、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。

## 55. 设置页逐页像素对齐 #41：`vcs.commit`（提交）

- 参考：本机 IDEA Community 实时参考帧 `.scratch/specs/_tmp_vcscommit/idea-commit.png`（884×692，Islands Dark、English UI，实时帧页面原点 x244、内容宽 610；归一化标准帧原点 (272,85)、有效内容宽 582、自然高 579、壳纵向滚动 41px，见规格 §1.3/§4.3）；机制/文案/行为参考 IDEA Community (Apache-2.0) `CommitDialogConfigurable.kt`、`CommitMessageInspectionsPanel.kt`、`CommitMessageInspectionDetails.kt`、`SubjectBodySeparationInspection.java`、`BodyLimitInspection.kt`、`SubjectLimitInspection.kt`、`VcsConfiguration.java`、`CommitMessageInspectionProfile.java`、`RunConfigurationBeforeCommitHandlerFactory.kt`、`TodoCheckinHandler.kt` 与 `.scratch/specs/vcs-commit.md`；中文取自本机 `messages/VcsBundle`/`messages/UIBundle`/`messages/InspectionsBundle`/`messages/ApplicationBundle`/`messages/SmRunnerBundle`/`messages/CopyrightBundle`。
- 实现：`vcs_commit_page.rs`（声明式 `FormPageSpec` + `FormPageHooks`，整页复杂区块作为单个 Custom；`widgets::checkbox_row`/`label_box`/`table_box`/`spinner_at`/`popup_menu`/`popup_backdrop` + `controls::checkbox_box`/`Scrollbar`）；2 个 Project raw key：`configuration`（JSON 对象 19 字段：clear/reformat/rearrange/optimize/cleanup/profile/local/analyze/code_smells_profile/local/check_todo/todo_filter_name/run_configuration_enabled/id/name/use_commit_message_margin/wrap_when_typing/postpone_slow_checks/update_copyright；因平台当前仅挂 Application/Project store，原 `$WORKSPACE_FILE$` 语义以 Project scope 承载并登记偏差）、`inspection-profile`（version/inspections 三检查 enabled/severity/right_margin 0..=10000），schema 完备校验、稀疏 Apply、discard/reset、重开读回。
- 检查面板：标签「提交消息检查:」；左树 288×120 边框盒（3 行高 24，id `inspection-row-{0..2}`，启用复选框右对齐 x268，聚焦选中 `s.row_selected_bg` / 未聚焦 `#33353B`）；右详情 294..582（严重性组合 100×22 + 警告三角/chevron、`Right margin:` spinner 93×28、BodyLimit 的 `显示右边距`/`当输入到达右边距时换行` 复选），未启用时全部禁用；BodyLimit 内容 132px 在 120px 视口内原生纵向滚动并绘制 7px 滚动条；severity 菜单（错误/警告/弱警告）、步进 0..10000。
- 检查组与弹层：`Commit检查`（Reformat/Rearrange/Optimize/Cleanup+Choose profile/Update copyright）与 `高级 Commit 检查`（Analyze+Choose profile/Check TODO+Configure/Run Configuration+Choose configuration/分隔线/Run advanced checks + 注释）按实测 y=247..541 排列，行距 29，x24 复选/x48 文本；profile 与 TODO 真实数据源为空时弹层显示真实空态（有已存值时提供恢复默认/清除筛选器）；运行配置弹层实时读取 `Project::run_manager().configurations().configurations` 并写入 id/name/enabled；动态复选文案引用 profile/filter/config 名称。
- 运行时接线：`VcsRuntime::settings()` 暴露工程设置服务；`keyide-plugin-git::commit::CommitPanel` 提交成功后读取 `clear_initial_commit_message`（默认 false）决定清空或保留提交消息并保持焦点；检查规则/其余检查执行器（Reformat/Rearrange/Optimize/Cleanup/Analyze/TODO/Update copyright/Run advanced checks）仅真实持久化、未接入提交前执行引擎，已在页面测试与运行时测试覆盖默认保留语义。
- 测试：`app/src/tests/settings/vcs_commit_tests.rs` 3 条（默认值/三检查选择/详情禁用与启用/severity 菜单/spinner 输入与步进/复选/Apply 双 key 持久化/Project-Application 隔离/schema 非法值拒绝/discard/重开读回；真实 profile/TODO 空态与真实 RunManager 配置选择/预置已存值清除/Apply；页面/面板/详情/分组/弹层 27 项几何断言）；页面 1 条单元测试（config/profile schema/normalize）；提交面板既有集成测试更新默认保留消息 + 手动清空校验并通过。
- 实拍/核对：`.scratch/ui-parity-rework/settings/vcs.commit/{after,compare}.png`（isolated cfg，884×692，中文）；参考实时帧侧栏分隔线 x227、页面 x244/610 宽，keyide 标准帧 x272/582 宽，二者按规格归一化对照；像素探针核对树框 `#26282C` x272..559 y157..276（隐藏归一化 288×120）、组线 y312/506/613 `#33353B`、初始未聚焦选中行 `#33353B` 与规格一致；整图未做同帧 diff（侧栏/分栏宽度不同），残差以中文文案宽度（如严重性组合统一至 rel x378 避免与标签重叠）与本地数据为准。
- 代码提交：`361adb3 feat(vcs): vcs.commit 提交页与检查面板逐页像素对齐`；新增页 +3 根测试 +1 product-idea 单测。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1240 passed / 5 ignored / 0 failed**（根 452、language-pack 21、platform 442+5 ignored、真实进程 3、cmake 7、product-idea 90、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。


## 56. 设置页逐页像素对齐 #42：`vcs.file-status-colors`（文件状态颜色）

- 参考：本机实时补采真实 `.scratch/idea-ref/settings/vcs.file-status-colors.png`（884×692，Islands Dark、English UI，原错页备份 `_vcs_old/vcs.file-status-colors.png`；表格边框 x244..495 / y85..597、行高 22、`* Customized` 底部注释；归一化页面原点 (272,85)、表格 252×513）；机制/文案/行为参考 IDEA Community (Apache-2.0) `FileStatusColorsConfigurable.kt`、`FileStatusColorsTableModel.java`、`FileStatusColorsTable.java`、`FileStatusColorDescriptor.java`、`FileStatusFactory.java`、`FileStatusImpl.java`、`ColorPanel.java` 与 `.scratch/specs/vcs-file-status-colors.md`。
- 实现：`vcs_file_status_colors_page.rs`（声明式 `FormPageSpec` + `FormPageHooks` + `widgets::table_box`/`label_box`/`checkbox_row`/`outline_button_at`/`input_box`/`dialog_shell`/`dialog_footer`）；Application raw key `idea.settings.vcs.file-status-colors.colors`（默认 `{}`，schema 校验对象/null/`#RRGGBB`）；按 keyide 真实 6 状态（已修改/已删除/已合并，但存在冲突/已添加/已重命名/未知）按本地化名称排序，默认色来自 `current_ide_theme(cx).active.vcs`，不硬编码 IDEA 20 个假状态；缺省=主题默认、null=显式取消、hex 大写=覆盖，Apply 仅写有效覆盖对象、discard/重开读回、忽略未知状态 id。
- 交互：初始无选中右侧隐藏；选中行后 16×16 `文件状态颜色:` 复选、90×28 ColorPanel（6 位大写 hex、背景当前色、按源码亮度公式计算文字对比色）、132×28「还原为默认值」按钮（仅修改启用）；复选取消写 null、勾选恢复默认；点击色块打开 420×190「选择颜色」弹层（预填当前 #hex、非法输入显示「请输入有效的十六进制颜色（例如 #3574F0）。」并保持打开、合法输入归一化大写、取消/遮罩不改草稿）；底部 `* 自定义`。
- 测试：`app/src/tests/settings/vcs_file_status_colors_tests.rs` 2 条（默认 6 行/无选中隐藏/选中右面板/取消颜色与还原默认/复选恢复/颜色弹层非法与合法/取消与遮罩/added=null 与 modified 覆盖 Apply/Application-Project 隔离/schema 非法值拒绝/未知 id 忽略/重开读回/discard；页面/表格/6 行/标记/名称/复选/色块/还原按钮/弹层 24 项几何断言）；页面 1 条单元测试（hex 归一化/校验/draft 语义/状态排序/解析）。
- 实拍/差异：`.scratch/ui-parity-rework/settings/vcs.file-status-colors/{after,compare}.png`、`diff.json`：content **14301/339160 = 4.22%**（mean delta 2.81；sidebar 12.96%、header 10.40%、footer 2.63%；中文界面 + 6 真实状态 vs 参考 20 状态）；表格/行高/底部注释布局与参考一致。
- 运行时未接线：不修改 `CurrentTheme.active.vcs`/提交面板状态色（主题消费端覆盖未接线，仅页面渲染与真实持久化）；无 ColorChooserService 原生取色器（用真实 hex 输入弹层）；无 UI 主题锁定 `!` 分支。
- 代码提交：`099a797 feat(vcs): vcs.file-status-colors 文件状态颜色页逐页像素对齐`；新增页 +2 根测试 +1 product-idea 单测。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1243 passed / 5 ignored / 0 failed**（根 454、language-pack 21、platform 442+5 ignored、真实进程 3、cmake 7、product-idea 91、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。


## 57. 设置页逐页像素对齐 #43：`vcs.git`（Git）

- 参考：`.scratch/idea-ref/settings/vcs.git.png`（884×692，Islands Dark、English UI，页面内容横向/纵向溢出，实时内容原点 x279、面板宽约 611、高约 1030）；机制/行为/文案参考 `.scratch/specs/vcs-git.md`（IDEA Community Apache-2.0 反编译 `GitVcsPanel.java`/`GitVcsPanelKt.java`/`GitExecutableSelectorPanel.java`/`GitVcsOptions.java`/`GitVcsSettings.java`/`GitVcsApplicationSettings.java`/`GitSharedSettings.java`/`GpgSignConfigurableRow.java` 等）与中文语言包。
- 实现：`vcs_git_page.rs`（声明式 `FormPageSpec` + 单 Custom 覆盖区块 + `FormPageHooks`）；24 个 raw key（`idea.settings.vcs.git.*`，Project：路径/警告/大文件阈值 1..=100000/更新方法/清理策略/Fetch tags/incoming 策略/推送复选/Cherry-pick 后缀/受保护分支数组/同步规则/排除忽略目录/root_sync；Application：全局路径/staging/credential helper/stash 合并/stash 比较/空 cherry-pick 策略），schema 完备校验与稀疏 Apply。
- 控件/真实行为：自动检测 Git 路径（`KEYIDE_GIT` 或 PATH 扫描）并作路径输入占位；全局/项目覆盖路径输入（勾选覆盖写 project、取消覆盖写 project=null 并更新 global）；「测试」按钮真实执行 `git --version` 并显示内联「Git 版本为 …」或「无法识别 Git 可执行文件 … 的版本」；GPG 按钮禁用 + 无 `.git` 根时显示「项目中没有 Git 根」/有根显示「未配置使用 GPG 密钥签署提交」；受保护分支 `;` 拆分（丢空段、不 trim）、Rust 正则校验内联错误「跳过无效的受保护分支模式 '…': …」并阻止 Apply、Apply 规范数组、discard 经 `extra_text` 回填输入框；大文件 spinner 随复选启用/禁用；Protected-only 随 Show Push 启用/禁用；auto fetch/check remote 三态联动；Update 方法/清理策略/Stash 比较单选；Fetch tags 下拉 4 项。
- 框架地基：`FormPageSpec::content_width`（模块 `content_width` 透出，支持页面根窄于滚动内容宽的真实横向滚动）与 `FormPageHooks::extra_text`（`FormPageModule::discard` 回填 extra 输入框）；分别在页面几何/discard 测试与 `form.rs` 单测中覆盖；`keyide-plugin-git` 插件描述符 factory key 改为 `vcs.git`，旧 generic 3 选项删除。
- 测试：`app/src/tests/settings/vcs_git_tests.rs` 3 条（默认值/全部控件联动/large spinner 禁用与步进/受保护分支规范化/regex 错误阻止 Apply/discard 回填/重开读回/schema 非法值；路径 override 与真实 Test 成功/失败 + Application/Project 作用域隔离；页面/分组/控件/radio/复选/输入 46 项几何断言）；页面 1 条单元测试（路径/模式解析/regex 校验/schema/默认 baseline/检测与测试 helper）；提交面板与设置页相关既有测试全绿。
- 实拍/差异：`.scratch/ui-parity-rework/settings/vcs.git/{after,compare}.png`、`diff.json`：content **46075/339160 = 13.59%**（mean delta 11.78；sidebar 15.49%、header 7.41%、footer 2.63%）；实拍顶部路径/Commit/Push 区与参考布局一致，差异来自中文 vs 英文大量长文案字形、平台检测路径、3px 顶部系统差与折叠线下仅源码推导布局；旧通用页基线 12.97% 为错页语义不可比较（参考图为真实 Git 页）。
- 运行时未接线：GPG 配置弹层/私钥、文件选择器、Update 信息过滤行、Cherry-Pick 条件组、GitProtectedBranchProvider；merge/rebase/stash/fetch/credential helper/staging area 的 Git 行为仅持久化。
- 代码提交：`611a152 feat(vcs): vcs.git 页面与横向滚动/额外输入回填地基`；新增页 +3 根测试 +1 product-idea 单测 + 框架扩展。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1247 passed / 5 ignored / 0 failed**（根 457、language-pack 21、platform 442+5 ignored、真实进程 3、cmake 7、product-idea 92、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。


## 58. 设置页逐页像素对齐 #44/#45：`vcs.github`（GitHub）与 `vcs.gitlab`（GitLab）

- 参考：本机实时补采真实 `.scratch/idea-ref/settings/vcs.github.png`（原错页为重复 Git 页，备份 `_vcs_old/vcs.github.png`）与既有真实 `.scratch/idea-ref/settings/vcs.gitlab.png`（均 884×692，页面 596×540；表格盒 596×413、工具栏 25px、空态两行、底部复选框/超时/自定义服务器行）；账户列表来自 IDEA Community Apache-2.0 `GithubSettingsConfigurable` / `GitLabSettingsConfigurable` 页面结构（keyide 无 OAuth/账户/自定义服务器服务，保持真实空态）。
- 实现：共享 `vcs_account_pages.rs`（声明式 `FormPageSpec` + Custom 账户表格空态区块 + `RawKeySet` Application 作用域）；GitHub 4 键：`clone_using_ssh`(false)、`mark_opened_files_as_viewed`(false)、`unread_markers_on_pull_requests`(true)、`connection_timeout`(5，1..=3600 schema)；GitLab 2 键：`mark_opened_files_as_viewed`(false)、`clone_using_ssh`(false)。Account 表格 596×413 边框盒 + 25px 工具栏 + − ✓（禁用图标按钮，无账户后端）+ 空态「未添加任何账户」/「添加帐户… (Alt+Insert)」（链接文本仅作视觉/说明展示，登记未接线）；GitHub 底部复选 + 「连接超时:」52×28 输入 + 「秒」；GitLab 底部两复选 + 「› 自定义服务器」+ 分隔线。
- 插件接线：`keyide-plugin-vcs-github` factory key 改 `vcs.github`；`settings_builtin/plugin_pages.rs` GitLab 描述符改 `factory("vcs.gitlab")`；`mod.rs` 注册 `vcs_account_pages::{init_github_page,init_gitlab_page}`；删除 `spec.rs`/`fixture_specs.rs` 旧 GitHub/GitLab 假选项；更新 set4 插件页 factory 断言与静态目录测试。
- 测试：`app/src/tests/settings/vcs_account_pages_tests.rs` 3 条（GitHub 默认/复选/超时输入/Apply Application 持久化/schema 非法值/discard/重开；GitLab 默认/Apply/schema/discard/重开；两页表格/工具栏/图标/空态/复选/输入/自定义服务器 28 项几何断言）；页面 1 条单元测试（schema 超时校验/默认键/元素 id）。
- 实拍/差异：`.scratch/ui-parity-rework/settings/vcs.github/{after,compare}.png`、`diff.json`：content **10576/339160 = 3.12%**（mean delta 2.576；sidebar 11.68%、header 8.58%、footer 2.63%）；`.scratch/ui-parity-rework/settings/vcs.gitlab/{after,compare}.png`、`diff.json`：content **11697/339160 = 3.45%**（mean delta 2.02；sidebar 16.50%、header 8.47%、footer 2.63%）；残差主要中文文案 vs 英文参考与空态字体位置细微差。
- 运行时未接线：无 GitHub/GitLab OAuth 登录、账户存储/刷新、自定义服务器管理；工具栏按钮禁用、空态操作文本非交互，不伪造账户。
- 代码提交：`4e23f6f feat(vcs): vcs.github 与 vcs.gitlab 账户页逐页像素对齐`；新增页 +3 根测试 +1 product-idea 单测。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1251 passed / 5 ignored / 0 failed**（根 460、language-pack 21、platform 442+5 ignored、真实进程 3、cmake 7、product-idea 93、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0）。

## 59. 编辑器本体运行时收尾：查找/替换浮条、gutter 对齐、LSP 索引完成刷新（2026-12-22）

- 参考：本机实时补采同一 `main.rs`（184 行，3 位行号）在 IDEA Community 2026.3 的编辑器（`.scratch/idea-findbar.png`、`.scratch/idea-findbar-mod.png`、`.scratch/idea-replacebar.png`，1380×992 客户区）：gutter 分隔线 x455（相对内容左缘 70，#323438），代码墨迹 x458（相对 73）；Ctrl+F 浮条相对编辑内容区四边内缩 6px、单行高 44（内容 x391..1332 / y130..171），搜索框 294×30（x427..720，焦点蓝边 #3871E1）、底色 #212327（gray-20）、描边 #26282C（gray-30），计数 `6/67`，命中高亮底色 #114957、当前命中 #214283，滚动条刻度 #72D6D6；Ctrl+H 替换模式高 78（y130..205），替换框 294×28，按钮 24px。
- 实现：新增 `ui/core/src/panels/editor/find_bar.rs`，关闭 gpui-kit 内置搜索面板（`EditorState::searchable(false)`），Ctrl+F / Ctrl+H 经 `Search` / `Replace` 动作冒泡到 `EditorPanel`，以真实 `EditorState` 搜索会话驱动：`set_search_query`、`set_search_whole_word`、`next_search_match`、`previous_search_match`、`replace_current_search_match`、`replace_all_search_matches`、`close_search`；自绘浮条含 24×24 展开按钮、294×30 搜索框（查找图标/清除 ×/Cc 区分大小写/W 全字匹配）、`6/67` / `0 个结果` 计数、上一个/下一个、关闭、替换行 294×28 输入框 +「替换」「全部替换」按钮；命中同时以 `OverviewRulerDecoration` Center lane #72D6D6 写滚动条。切换标签自动把保留查询重绑到新标签并刷新刻度，Esc 关闭并收起高亮、焦点还给编辑器，全部标签关闭时自动收起。
- 主题令牌：新采集 `keyide.editor.find-bar-bg`(gray-20 #212326)、`find-bar-border`(gray-30 #26282C)、`find-match-mark`(#72D6D6)；gutter 令牌按实时参考更新 `gutter-width` 63→70、`gutter-gap` 34→28（同步 `tokens.rs`、`resolve.rs` 双回退表、`idea-islands-dark.json` 与主题断言）；gpui-kit 固定按三位数字预留，改后代码墨迹相对内容左缘 79→73（参考 73），分隔线后留白 16→3px（参考 3px）。
- LSP 运行时：平台 `LanguageEvent` 新增 `ProgressEnd { token }` / `WorkspaceDiagnosticsRefresh`；LSP incoming 处理 `$/progress` 的 `end` 与 `workspace/diagnostic/refresh` 服务器请求（应答 null 并发事件）；`LanguageRuntime::on_event` 收到后重拉诊断并调用 `EditorSession::refresh_language_features_for_language` → `EditorState::refresh`，使打开文件后 rust-analyzer 索引完成即可自动出现 inlay hints/语义 token，无需先编辑一次。实拍 `.scratch/ra-auto-hints.png`：全新打开 `ra-proj/src/main.rs` 自动显示 `let value: i32 = 42;` 与 `add(left: value, right: 1)`。
- 测试：`app/src/tests/dock/editor/tests.rs` 新增 2 条：查找条几何（内缩 6/高 44/框 294×30）+ 真实键入/Enter/上下步进/区分大小写/全字匹配计数/Esc 清高亮；替换条几何（高 78/替换框 294×28/按钮文案）+ 真实替换当前与全部/脏态/文档同步/切换标签重绑查询。`platform/src/language/lsp/client_tests.rs` 新增 1 条：`$/progress` begin/report/end 与 `workspace/diagnostic/refresh` 应答/事件。
- 残差与边界：gpui-kit 搜索引擎不支持正则/仅选区/排除，浮条不画这些未实现控件；查询锚点为视口起点（`1/67`），IDEA 锚定光标处（`6/67`）；overview ruler 刻度最小 6px，密集命中行会合并成比 IDEA 更粗的块；gpui-kit 固定按三位数字预留行号，少于 100 行的文件 gutter 比 IDEA 宽约 1 位数字（7px）；断点仍用 `GutterDecoration` 条（出现断点时代码起点右移 10px，后续若改图标栏再消除）；Rust 插件级 code vision/运行 gutter 图标不在本次基础编辑器运行时范围。
- 代码提交：`f84ed32 feat(editor): 编辑器本体运行时收尾：查找/替换浮条、gutter 对齐与 LSP 索引刷新`；新增根测试 +2、platform 测试 +1。门禁：fmt/clippy/check 全绿；`cargo test --workspace -j 2` **1254 passed / 5 ignored / 0 failed**（根 462、language-pack 21、platform 443+5 ignored、真实进程 3、cmake 7、product-idea 93、product-minimal 5、ui 220）；可见占位扫描 `TOTAL 5`（可见 0，与基线一致）。

## 60. SET-8B B1：恢复 Schemas and DTDs 四页（`language.default-xml-schemas` / `language.xml.catalog` / `language.json-schema.remote` / `language.json-schema`）与分组（2026-12-23）

- 参考：本机 IDEA Community OSS 实时窗口（2026-12-23 打开，884×692）重新采集四页参考帧 `.scratch/idea-ref/settings/{language.default-xml-schemas,language.xml.catalog,language.json-schema.remote,language.json-schema}.png`；以本地 jar XML 描述符与既有规格 `.scratch/specs/language-{default-xml-schemas,xml-catalog,json-schema-remote,json-schema}.md` 核对控件/默认值/作用域。当前实时 IDEA 外壳背景/侧栏宽与 keyide 标准壳不同（侧栏分隔线 x234 vs keyide x255），对比统一按内容页原点裁剪 596×540：live IDEA 内容原点 (250,85)，keyide (272,85)。
- 恢复范围：生产描述符恢复分组 `language.external-resources`（`preferences.externalResources`/`ExternalResourceConfigurable`，owner `xml`，parent `group.language`）及四页：`language.default-xml-schemas`（`xml.defaultSchemas`）、`language.json-schema`（`settings.json.schema`）、`language.json-schema.remote`（`settings.json.schema.catalog`）、`language.xml.catalog`（`xml.catalog`），子页顺序按实时 IDEA 侧栏 `默认 XML 架构 → JSON 架构映射 → 远程 JSON 架构 → XML 目录`（权重 4/3/2/1）；恢复 `BuiltinPageDescriptor::factory` 专用工厂，移除 catalog 的“生产缺席”断言，并从 `fixture_pages.rs` 移除四个生产页夹具（避免重复）。
- 实现：新增四个自持状态 `SettingsPageModule`：
  - `language_default_xml_schemas_page.rs`：Project 作用域 `html_doctype_mode`/`other_doctype`/`xml_schema_version` 三键；默认 HTML5 + XML 1.0；HTML4/HTML5/Other 单选与仅 Other 显示/启用的 doctype 输入；Other 禁用时保留草稿、Apply 写变化键、discard 重置；无校验/无假自动补全列表（keyide 无资源 URL 服务，按规格不伪造）。
  - `language_xml_catalog_page.rs`：Application 作用域 `idea.settings.xml-catalog.catalog_properties_file`；单行标签+输入框+内嵌浏览图标；`~`/`~/`/`~\` 按 HOME/USERPROFILE 展开比较与写入；浏览按钮打开应用内路径弹层（非死控件；原生文件选择器未建模，登记为运行时差异）。
  - `language_json_schema_remote_page.rs`：Project 作用域四布尔键；默认 true/true/true/false；关闭顶层立即清空并禁用三个缩进子项，重新开启只恢复可用不恢复值；第 1 条说明含可点击 `SchemaStore API` 链接（显示真实 URL 消息，未接浏览器打开服务）；Apply 写四键；真实联动/link/持久化测试覆盖。
  - `language_json_schema_page.rs`：Project 作用域 `idea.settings.language.json-schema.mappings`（JSON 数组，name/generated_name/schema_path/schema_version/application_defined/patterns）；Master-Details 空态（左 124px + 工具栏 +/− + 空态「没有要显示的内容」，右空态「请添加 JSON 架构文件并配置其用法」）；+ 新建唯一名 `新建架构`、删除、名称/路径输入、版本下拉 5 项、模式表添加 File/Pattern/Directory 与路径输入；Apply 校验空路径/无效 URL/文件不存在/空名/重名并定位页面；持久化/discard 真实测试。已实现路径自动改名联动（仅名称仍为 generated_name 时按文件名 stem 唯一化）与模式行移除按钮（`f2544a9`）。仍留细项：冲突映射告警、schema 文件浏览/远程 URL 菜单、JSON Schema 内容校验（运行时未接线）。
- 实时对比（内容区裁剪 596×540，`diff_gt24` 占比 / mean_abs）：`language.default-xml-schemas` **2.88% / 5.71**；`language.xml.catalog` **0.35% / 0.34**；`language.json-schema.remote` **6.81% / 7.84**；`language.json-schema` **1.58% / 1.93**。残差主要为中英文文案字宽/字体、实时参考窗口搜索高亮橙框与主题底色差；证物保存于 `.scratch/ui-parity-rework/settings/<page>/{after,compare,diff}.json` 及 `.scratch/keyide-<page>.png`。
- 测试：新增 `app/src/tests/settings/language_schema_pages_tests.rs` 4 条（四页默认/联动/Apply 持久化/discard/校验/弹层/几何断言）；四个页面模块内新增 5 条单元测试（其余页 module 自带）；全量门禁 **1285 passed / 5 ignored / 0 failed**（根 473 = 469+4；`keyide-ui` 237 = 232+5；其余计数不变）。
- 代码提交：`9a4b60b feat(settings): 恢复并实现 Schemas and DTDs 四页`；备份标签 `backup/pre-set8b-b1-2026-12-23`（f7a4087）、`backup/set8b-b1-complete-2026-12-23`。

## 61. SET-8B B2：Proofread 恢复（`group.editor.proofread` + `editor.spelling` + `editor.grazi`）（2026-12-23）

- 参考：本机 IDEA Community OSS 实时窗口重新采集 `.scratch/idea-ref/settings/editor.spelling.png` 与 `editor.grazi.png`（884×692）；与 `.scratch/specs/editor-{spelling,grazi}.md` 对照控件/默认值/作用域。当前实时参考侧栏分隔线 x262，内容原点 (279,85)，keyide 标准页面原点 (272,85)、596×540，对比统一裁内容区 596×540。
- 恢复：生产描述符新增 `group.editor.proofread`（`proofread`/`ProofreadConfigurable`，owner `grazi`，parent `group.editor`）、`editor.spelling`（Project，`reference.settings.ide.settings.spelling`）、`editor.grazi`（Application，`reference.settingsdialog.project.grazie`）；目录断言更新并移除测试夹具中的 Proofread 分组/两页及旧臆造通用规格。
- 实现：
  - `editor_spelling_page.rs`：Project 作用域 `use_single_dictionary`（false）/`dictionary_to_save`（application/project，默认 project）/`custom_dictionaries`/`project_words` + Application `application_words`；单字典复选与 combo 禁用联动/applyIfEnabled；自定义字典表（固定 2 默认内置行 + 自定义路径，行高 21）、工具栏 +/−/✎；添加自定义字典弹层校验 `.dic/.txt/无扩展名`；接受单词列表（空态、添加弹层、trim、重复警告、删除、Apply 写 project_words 且清理 application_words 交集）；配置拼写检查链接导航 `editor.inspections`；无拼写引擎/原生文件选择器（应用内弹层，运行时未接线）。
  - `editor_grazi_page.rs`：Application 作用域 `checking_context`/`suppressed`/`rule_changes`；Scope 页签 10 个文件类型勾选列表（180×230 裁剪盒）、检查位置 4 复选（字符串字面量默认关，注释/文档/提交消息默认开）；Rules 页签在无规则提供程序时显示真实空态（不伪造规则）；Exceptions 页签空态/已存例外列表与删除；Apply 持久化 checking_context/suppressed；无真实规则引擎/快速修复/添加例外（+ 按钮禁用，运行时未接线）。
- 实时对比（内容区裁剪 596×540，`diff_gt24` / mean_abs）：`editor.spelling` **3.40% / 5.99**；`editor.grazi` **3.88% / 3.66**。残差主要中英文文案字宽/字体、实时窗口搜索高亮橙框与主题底色；证物 `.scratch/ui-parity-rework/settings/{editor.spelling,editor.grazi}/{after,compare,diff}.json`。
- 测试：`app/src/tests/settings/proofread_pages_tests.rs` 2 条（Spelling 默认/combo 联动/applyIfEnabled/自定义字典弹层校验/单词去重与 Apply/链接导航；Grazi Scope 勾选/Apply/空态页签/几何）；全量门禁 **1287 passed / 5 ignored / 0 failed**（根 475 = 473+2；`keyide-ui` 237 不变；其余不变）。
- 代码提交：`29ac898 feat(settings): 恢复并实现 Proofread 拼写与语法和风格页`；备份标签 `backup/pre-set8b-b2-2026-12-23`（0d4c730）、`backup/set8b-b2-complete-2026-12-23`。

## 62. SET-8B B3：Smart Keys 四个语言子页恢复（`editor.code.smart-keys.{html-css,json,markdown,yaml}`）（2026-12-23）

- 参考：本机 IDEA Community OSS 实时窗口重新采集 `.scratch/idea-ref/settings/editor.code.smart-keys.{html-css,json,markdown,yaml}.png`（884×692），对照 `.scratch/specs/language-markdown.md` 中 Smart Keys > Markdown 实测与 jar 描述符（`editorSmartKeysConfigurable` 4 贡献）。实时参考侧栏分隔线 x262，内容原点 (279,85)，keyide 标准页面 (272,85) 596×540，统一裁内容区比较。
- 恢复：4 个 `BuiltinPageDescriptor::factory` 子页挂到既有 `editor.code.smart-keys`（slot `editorSmartKeysConfigurable`），owner 分别为 `xml`/`json`/`markdown`/`yaml`，保留 source_id/key/bundle；`catalog.rs` 断言 4 子页及顺序 `HTML/CSS → JSON → Markdown → YAML`；移除 `fixture_pages.rs` 中 4 页夹具与旧 set5 通用页断言。
- 实现：`smart_keys_pages.rs` 共享模块（每页独立 raw key 前缀 `idea.settings.editor.code.smart-keys.<lang>`，Application 作用域）：YAML 1 项；JSON 8 项（6 true/2 false 默认）；HTML/CSS 分组 XML/HTML 7 项 + CSS 1 项全默认 true；Markdown 表/列表/其他三组 8 复选 + 列表编号下拉（按顺序/使用 '1.'/使用之前的数字）+ 强调样式单选（星号/下划线）；真实复选/单选/下拉菜单切换、Apply 稀疏更新、discard 重置；无智能键运行时消费，仅真实配置持久化。
- 实时对比（内容区裁剪 596×540，`diff_gt24` / mean_abs）：YAML **0.80% / 3.97**；JSON **6.40% / 6.59**；Markdown **8.23% / 8.05**；HTML/CSS **5.37% / 5.16**。残差主要中英文长文案字宽（JSON/Markdown 文案长）与实时搜索高亮/主题底色；证物 `.scratch/ui-parity-rework/settings/editor.code.smart-keys.*/{after,compare,diff}.json`。
- 测试：`app/src/tests/settings/smart_keys_pages_tests.rs` 2 条（YAML/JSON 默认/勾选/Apply/持久化/discard；Markdown 复选/下拉/单选/Apply 持久化；HTML/CSS 分组/勾选/Apply）；全量门禁 **1289 passed / 5 ignored / 0 failed**（根 477 = 475+2；`keyide-ui` 237 不变）。
- 代码提交：`fe56aa8 feat(settings): 恢复并实现 Smart Keys 四个语言子页`；备份标签 `backup/pre-set8b-b3-2026-12-23`（7f56dd6）、`backup/set8b-b3-complete-2026-12-23`。

## 63. SET-8C C0：可访问性状态模块试跑（2026-12-23）

- `accessibility` 自持草稿、下拉框状态、Apply 与 Discard；旧 `CorePage` 条目和宿主字段移除，设置键沿用原名、默认值与 Application 作用域。生产修改净减 124 行。原测量见 §15。
- 实时窗口对照：IDEA Community OSS 的 Accessibility（886×693，英文）与 WSLg 的 keyide 可访问性（884×692，中文）。首屏三组控件、缩放、屏幕阅读器默认联动和声音子项可见；点选 125% 后 Apply 亮起，取消临时会话未保存。窗口边距、字体和文案不同，本轮未报告逐像素差异率。
- WSL 定向测试 2/2，覆盖控件、默认值、联动、持久化、Discard、重开及原有几何断言；首次测试构建 1 分 42 秒，运行 1.27 秒。Linux 门禁额外发现并调整路径夹具的主机分隔符/绝对路径，以及进程回收测试中阻塞 GPUI 测试调度器的问题；不修改生产路径与进程行为。
- WSL 全量门禁 fmt / Clippy（`-D warnings`）/ check / test 全绿，**1285 passed / 5 ignored / 0 failed**（组合根 475，`keyide-ui` 237，`keyide-platform` 370，`keyide-base` 43；既有 Windows 基线为 1287）。复用 ext4 `target`，测试构建 `CARGO_PROFILE_TEST_DEBUG=0`、Cargo 编译 `-j 2`、测试 `--test-threads=4`；最终增量测试构建 10.23 秒，组合根执行 38.08 秒。

## 64. SET-8C C1：外观与系统设置状态迁移

- 12 页的草稿、输入订阅、渲染和校验由各页持有，不再挂在 `SettingsPagesHost`。主题、通知、HTTP 代理凭据及语言更新继续在各页 `after_apply` 内执行。新增事务失败定位到「更新」页且保留草稿的回归测试。
- Windows `keyide` 原生实拍 12 页，使用临时工程和隔离配置；未修改 IDEA 参考配置。参考为 `.scratch/idea-ref/settings/` 的 IDEA Community OSS 存档实拍（884×692），本次 keyide 实拍为 879×693。对同一内容裁剪区 `[256,866) × [76,632)` 测量，任一 RGB 通道绝对差 > 8 即计入。数值包含字体、文案及内容差异，不是纯几何偏移，也不表示已经逐像素一致。首屏截图、拼图和明细在 `.scratch/set8c-c1-ery3HL/`。

| 页面 | 差异像素 | 占比 |
|---|---:|---:|
| `look-feel` | 33,626 | 9.91% |
| `menus-toolbars` | 29,639 | 8.74% |
| `file-colors` | 14,903 | 4.39% |
| `scopes` | 5,144 | 1.52% |
| `notifications` | 19,119 | 5.64% |
| `system-settings.updates` | 25,680 | 7.57% |
| `system-settings.privacy` | 51,717 | 15.25% |
| `system-settings.date-format` | 8,909 | 2.63% |
| `system-settings.certificates` | 5,119 | 1.51% |
| `system-settings.http-proxy` | 17,916 | 5.28% |
| `system-settings.passwords` | 10,483 | 3.09% |
| `system-settings.language-region` | 10,231 | 3.02% |

- 真实窗口验证在外观页选择 Islands Light 并点击 Apply，设置窗口切为亮色且显示「设置已应用」（`look-feel-light-applied.png`）。
- 定向格式检查、`cargo check -p keyide -p keyide-ui --all-targets -j 2`、原生 `cargo build -p keyide --bin keyide -j 2` 通过；`cargo test -p keyide -p keyide-ui -j 2 -- settings:: --test-threads=4` **197 passed / 0 failed**（组合根 151，UI 46）。
- 未收口：`cargo fmt --all -- --check` 在既有 C0 / i18n 改动处失败；定向 `clippy -D warnings` 在既有 `ui/core/src/design/appearance.rs` 的 `question_mark` 诊断处失败。C1 与尚未提交的 C0 在注册表、宿主和可访问性页接口处有依赖，未将既有改动并入 C1 提交。

## 65. SET-8C C2/C3：其余 18 个核心页状态迁移

- 18 页各自持有输入订阅、草稿、校验和 Apply/Discard；C0/C1 一并计入，共 31 页。删除 `core_modules.rs`（818 行）和宿主逐页草稿。对比施工前备份标签，C2/C3 的 18 个页面文件、宿主、旧适配器及共享 `OwnedPage` 合计 **31,053 → 30,401 行（−652）**，不含测试、目录、通用窗口壳和运行时消费者。各页共用 `OwnedPage` 生命周期与宿主设置事务；控制台字体和键位的副作用留在各自模块。
- 插件页：真实本地目录分「已安装」「内置」，名称/ID/运行时说明搜索，按启用状态筛选，列表与详情独立滚动。启用/禁用先修改草稿，再由 Apply 持久化和驱动运行时宿主；停止和重试仍是即时操作。内置插件的状态在后续装载时生效。
- 高级设置：IDEA 来源的「最近文件的最大数量」（默认 50，可设 0）与「允许通过拖动标题移动工具窗口」（默认开启）分别由编辑器会话和工具窗口拖动入口读取。页内搜索、仅已修改、恢复默认与整数校验均连接真实草稿；旧运维卡片移出设置树，保留凭据、遥测、更新、崩溃和远程服务测试。
- Windows 的 18 页实拍来自隔离临时工程和配置（879×693），参考为本机 IDEA Community OSS 存档截图（884×692），未修改 IDEA 配置。沿用 §64：裁剪 `[256,866) × [76,632)`，任一 RGB 通道绝对差 > 8 即计入。实拍、并排拼图 `comparison-contact.png` 和 `comparison.json` 位于 `.scratch/set8c-c23-ENL1Xl/`。插件页使用最终重建后实拍；以 `probe-plugins.png`、`idea-settings-advanced.png`、`idea-settings-keymap.png` 分别作为插件、高级设置和键位参考。

| 页面 | 差异像素 | 占比 |
|---|---:|---:|
| `editor.general.breadcrumbs` | 6,550 | 1.93% |
| `editor.general.console` | 24,277 | 7.16% |
| `editor.general.sticky-lines` | 7,600 | 2.24% |
| `editor.code.folding` | 17,615 | 5.19% |
| `editor.general.import` | 25,911 | 7.64% |
| `editor.live-templates` | 6,860 | 2.02% |
| `editor.console-font` | 43,833 | 12.92% |
| `tools.actions-on-save` | 23,023 | 6.79% |
| `tools.external-tools` | 4,873 | 1.44% |
| `plugins` | 39,075 | 11.52% |
| `advanced-settings` | 30,078 | 8.87% |
| `keymap` | 35,084 | 10.34% |
| `data-editors` | 31,379 | 9.25% |
| `quick-lists` | 10,805 | 3.19% |
| `required-plugins` | 7,990 | 2.36% |
| `trusted-locations` | 6,247 | 1.84% |
| `path-variables` | 6,586 | 1.94% |
| `presentation-assistant` | 11,915 | 3.51% |

- Windows 实拍验证：插件点禁用后 Apply 亮起，Apply 后显示「设置已应用」、筛选「已禁用」只剩该插件；高级设置关闭拖动并 Apply 显示「设置已应用」。定向回归：组合根/UI 的 `settings::` **197 通过**（152 + 45）；组合根 `p2_` **18 通过**（含运行时插件 Apply 才停启、禁用重开、非法整数不落盘、真实文件历史上限 2 和 0）；`project_session_restores` **1 通过**，`dock::` **68 通过**。定向 `cargo check` 和 Windows 可执行文件构建通过；定向 Clippy 仅豁免既有 `question_mark` 后通过。
- 残差：截图含语言、字体、配置与插件目录差异，不代表几何零偏移。插件页不模拟 Marketplace、建议列表、评论或未提供的插件元数据；详情以 KeyIDE 的真实状态/诊断为准，与 IDEA 的详情标签仍不同。高级设置目前只有上述两个运行时消费者，没有 IDEA 全量选项、插件选项扩展点或与设置树搜索联动；不把未接入的选项画成控件。
- 全仓门禁：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -j 2 -- -D warnings`、`cargo check --workspace --all-targets -j 2`、`cargo test --workspace -j 2 -- --test-threads=4` 均通过；**1295 passed / 5 ignored / 0 failed**。`keyide-ui` 236 项（退役 1 条绑定旧 `CorePage` 注册表及固定数量的测试），组合根 479 项。产品资源测试通过 `I18nService` 验证原始 bundle/key 在英文界面正确解析。代码 `ef606c9479`；施工前备份 `backup/set8c-remainder-before-2026-12-23`；完成备份 `backup/set8c-complete-2026-12-23`。

## 66. SET-8D D0：代码补全弹窗（`editor.code.completion.popup`）

- IDEA 来源：`editor.preferences.completion.popup` / `title.code.completion.popup`、`CodeCompletionConfigurable` 与本机 Community 实拍。页面使用专用模块、共享设置事务、Application 作用域的真实配置键；移除 `generic.page` 兜底。目录保留描述符来源和 slot，并恢复 Popup 在 Inline 之前的顺序。
- 行为：大小写复合单选保留关闭前的模式；自动弹出和命令补全的父项控制子项可用状态，不擦除子项原值；两个延时框只接受 0–5000 毫秒，上/下键每次加减 100。类排除链接进入实际自动导入页。编辑器 LSP 补全消费「键入时显示建议」和「按字母顺序排列建议」，关闭自动弹出不阻断显式补全请求。其他选项有真实默认值、联动和持久化；IDEA 专属的操作/HTML 补全、文档与形参弹窗时序等不伪装成 KeyIDE 已提供的运行时能力。未显示不可用的基本/类型匹配补全按键提示。
- Windows 最终构建实拍：隔离工程与配置，879×693，简体中文；对照 `.scratch/specs/_tmp_completionpopup/{popup_full,popup_bottom}.png` 的 884×692 英文 IDEA Community 存档。以绝对坐标裁剪 `[272,854) × [85,625)`（314,280 像素），任一 RGB 通道绝对差 > 8 即计入。

| 状态 | 差异像素 | 占比 |
|---|---:|---:|
| 顶部默认 | 33,918 | 10.79% |
| 滚动到底 | 40,981 | 13.04% |

- 可见残差包括中英文文案/字体宽度、快捷键注释未显示、窗口外壳的底部滚动距离约 10 px 的差异。Windows 实拍保留 `5001` 草稿并拒绝 Apply，改成 `5000` 后 Apply 成功；四位值完整可见。截图、`comparison.png` 与 `comparison.json` 在 `.scratch/set8d-d0-qE5o2Z/`，不随代码提交。
- 回归覆盖：目录实际 factory 与顺序、已禁用控件保留草稿、稀疏持久化/重开/放弃、上下界/空值/非数字/原始 schema、几何锚点、真实 LSP 触发与结果顺序。对该生产页的可见占位文案扫描无匹配。
- 最终门禁：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -j 2 -- -D warnings`、`cargo check --workspace --all-targets -j 2`、`cargo build -p keyide --bin keyide -j 2`、`cargo test --workspace -j 2 -- --test-threads=4` 全通过，**1297 passed / 5 ignored / 0 failed**。D0 代码 `714eb42404`，备份 `backup/pre-set8d-d0-2026-12-23` 与 `backup/set8d-d0-complete-2026-12-23`。

## 67. SET-8D D1a：编辑器基础七页

- 编辑器常规外观、编辑器标签页、装订区域图标、后缀补全、代码编辑、字体、代码样式已切换到专用工厂，删除各自的通用兜底。编辑器字号、字体族、行距和连字应用到打开的编辑器；未启用自定义字体的控制台继承编辑器设置。编辑器的行号、空白标记、断点图标，以及标签文件图标、排序和关闭按钮位置已接入运行时。
- 代码样式支持 IDE 与项目方案、方案复制/重命名/还原/删除、排除路径和格式化标记校验。尚未接入的 IDEA 专属行为仅保存设置，例如相对行号、标签摆放和超限关闭、格式化引擎消费方案。字距影响字体页的样本，不改变编辑器排版。没有注册的后缀模板和可单独配置的装订图标不填充假列表。
- Windows 实拍：KeyIDE 879×693、简体中文，IDEA Community 884×692 存档与 879×689 隔离实例、英文。按各页内容原点裁剪等大的 550×530 区域，避开侧栏宽度差；任一 RGB 通道绝对差 > 8 即计入。`comparison.png`、`comparison.json`（含各图裁剪坐标）与原图存于 `.scratch/set8d-d1a-iHokvc/`。

| 页面 / 状态 | 差异像素 | 占比 |
|---|---:|---:|
| 编辑器外观 · 顶部 | 23,540 | 8.08% |
| 标签页 · 顶部 | 34,897 | 11.97% |
| 标签页 · 底部 | 36,348 | 12.47% |
| 装订区域图标 | 32,069 | 11.00% |
| 后缀补全 | 40,796 | 14.00% |
| 代码编辑 · 顶部 | 33,585 | 11.52% |
| 编辑器字体 | 34,433 | 11.81% |
| 代码样式 · 格式化程序 | 20,887 | 7.17% |

- 可见差异包括语言和字体、滚动终点位置、IDEA 安装中的模板/图标提供者及字体样本文本。外观的平滑光标开关按源码初始值关闭，IDEA 的参考配置已执行新用户迁移。像素百分比不是零偏移验收。
- Windows 实拍确认：字号 `41` 被拒绝且保留草稿，改为 `20` 后 Apply 成功；打开的编辑器使用新字号，未启用自定义字体的控制台显示 `JetBrains Mono,20`。证据为 `font-invalid.png`、`font-applied.png`、`font-workbench-applied.png`、`font-console-inherited.png`。
- 最终检查：`cargo fmt --all -- --check`、三个相关包（`keyide`、`keyide-ui`、`keyide-product-idea`）的 `cargo clippy --all-targets -D warnings` 与 `cargo check --all-targets`、`cargo build -p keyide --bin keyide -j 2` 通过。`settings::` 219 项、`dock::editor::` 17 项通过；未执行全工作区门禁。代码 `ae24c3d5e6`，施工前备份 `backup/pre-set8d-d1a-2026-12-24`。

## 68. SET-8D D1b：编辑器进阶七页 Windows 实拍与差分

- 检查、文件和代码模板、文件编码、文件类型、嵌入提示、意图、语言注入均已移出 `generic.page`。检查配置控制语言提供者声明的真实 PSI 规则；Apply 会更新已打开编辑器的严重性和启用状态，不过滤语言服务器的独立诊断。文件名关联由实际文件类型注册表消费；嵌入提示按 LSP 参数名、类型和其他类别过滤，下次提示刷新生效。
- 文件模板定义、编码首选项和自定义语言注入规则支持相应设置层的持久化，目前分别不触发文件创建/模板执行、非 UTF-8 转码、自定义注入执行。HashBang 和忽略模式也是持久化配置，不触发内容类型检测或隐藏/索引排除。意图列表只显示声明了稳定 ID 的提供者，目前生产列表为空，不把临时 LSP 操作伪装成可配置条目。
- 文件编码、文件和代码模板、文件类型两标签共 4 个正确的 IDEA 参考状态（879×689）来自用户已有的 Settings 窗口，其余 4 个状态来自核对过的 IDEA 存档。KeyIDE 由新编译的 `target/debug/keyide.exe` 启动，用独立配置目录和临时工程实拍（879×693）。没有新开 IntelliJ IDEA，也没有更改其配置。
- `.scratch/set8d-d1b-FX9Djf/comparison.png` 按行对照 IDEA、KeyIDE 和 RGB 差分；`comparison.json` 记录每对原图、裁剪原点和像素数。各取内容区 550×530（291,500 像素），去掉设置树、标题栏和按钮栏；最大 RGB 通道绝对差大于 8 计为不同。参考主要为英文，KeyIDE 为中文；比例包含语言、控件和真实 provider 数据差异，不是验收分数。

| 页面／状态 | 差异像素 | 比例 | 残差 |
| --- | ---: | ---: | --- |
| 检查 | 40,398 | 13.86% | 仅列已注册的 PSI 检查；工具栏及右侧空态布局与参考不同。 |
| 文件和代码模板 | 59,533 | 20.42% | 未装载 IDEA 内置模板；右侧初始内容与说明区域不同。 |
| 文件编码 | 45,805 | 15.71% | 修正前为 72,233 / 24.78%；表格及控件位置已调整，保留运行时限制提示，文案和控件高度仍不同。 |
| 文件类型／识别 | 49,237 | 16.89% | 显示 KeyIDE 实际注册类型；没有 IDEA 的系统文件关联按钮，标签和表格位置不同。 |
| 文件类型／忽略 | 19,170 | 6.58% | 忽略模式数据和提示不同。 |
| 嵌入提示 | 5,847 | 2.01% | 显示 LSP 可过滤的提示，而不是 IDEA 的原生 provider 分组。 |
| 意图 | 41,622 | 14.28% | 没有稳定 ID 的生产条目，不伪造 IDEA 的意图及说明预览。 |
| 语言注入 | 26,754 | 9.18% | 没有 IDEA 的内置注入条目，不伪造执行能力。 |

- 真机交互：临时 Rust 文件保留语法错误，禁用语法检查并 Apply 后红色下划线消失；文件编码页选择全局 `UTF-16` 与「仅在 Windows 上写入 BOM」，Apply 后重开设置，两项选择均保留。不把配置持久化当作实际转码或写入 BOM。
- 初始定向验证（代码 `cca3a91d4a`）：设置 229 项、编辑器会话 16 项、文件类型注册表 4 项、嵌入提示 3 项，共 252 项通过；定向严格 Clippy、`cargo check --all-targets`、格式检查和 Windows 构建通过。编码修正 `7713edd087` 后重新通过 `cargo fmt --all -- --check`、`cargo build -p keyide --bin keyide -j 2`、41 项编辑器设置测试、1 项 IDEA 产品 i18n 测试及组合根、UI、IDEA 产品的 `cargo clippy --all-targets -D warnings`。未跑全工作区门禁；备份 `backup/pre-set8d-d1b-visual-fix-2026-12-24`。
- 本节比例为初次 Windows 基线。检查、文件模板、文件类型与意图修正后的实拍及差分见 §69。

## 69. SET-8D D1b：四页布局修正与 IDEA Community 参考复核

| 页面 | 已修正 | 保留的产品差异 |
| --- | --- | --- |
| 检查 | 搜索、筛选和展开工具栏；右栏固定分隔；搜索过滤或折叠后不再显示隐藏规则的严重性。 | 仅显示已注册检查，不提供 IDEA 特有的自定义检查按钮。 |
| 文件和代码模板 | 方案栏、圆角标签、列表和编辑区；目录为空时提示如何处理，不显示不可用的编辑字段。 | 不引入 IDEA 内置模板；保存定义不等于执行模板。 |
| 文件类型 | 圆角选中标签、列表缩进、文件名与 HashBang 表格比例、忽略标签布局。 | 移除不能创建或编辑文件类型的按钮；保留真实模式编辑及能力说明。 |
| 意图 | 区分没有意图提供者和搜索无匹配；真实示例的说明区及前后预览重新分配。 | 不用 IDEA 示例填充生产空目录。 |

- IDEA 参考来自用户现有 Community 进程的设置窗口（879×689），未另开 IDEA，未应用设置。图集在 `.scratch/set8d-d1b-FX9Djf/layout-closeout/community-reference.png`。KeyIDE 使用修正后 Windows 版在独立配置和临时工程中复拍（879×693）；原图、`comparison.png` 和 `comparison.json` 保存在同目录。
- 同一 Community 窗口还采集了 D2 的 Build Tools（本工程无关联构建工具，显示同步选项只在关联后出现）与 Debugger 主页。搜索 Run Targets、Run Toolbar 和 Clouds 未定位到独立设置页；未使用搜索落到的 Keymap 页面代替。
- 代码 `121ef2d5d6`：`cargo fmt --all -- --check`、`cargo test -p keyide -j 2 -- settings::editor_ --test-threads=4`（42 通过）、`cargo clippy -p keyide-ui -p keyide --all-targets -j 2 -- -D warnings`、`cargo build -p keyide --bin keyide -j 2` 均通过。未跑全工作区门禁。施工前备份 `backup/pre-set8d-d1b-layout-2026-12-24`。

按 §68 相同参考与裁剪范围复测，便于对比修正前后。百分比包含两端语言、真实 provider 列表和帮助文本差异，不是几何误差值。

| 状态 | 修正前 | 修正后 | 修正后差异像素 |
| --- | ---: | ---: | ---: |
| 检查 | 13.86% | 11.62% | 33,874 |
| 文件和代码模板 | 20.42% | 19.45% | 56,683 |
| 文件类型／识别 | 16.89% | 16.98% | 49,505 |
| 文件类型／忽略 | 6.58% | 6.42% | 18,728 |
| 意图 | 14.28% | 14.94% | 43,540 |

- 实拍确认检查页工具栏、分隔与展开规则，模板选项卡和空态，文件类型两标签与重分配的表格，以及意图的无提供者说明均可见。识别标签保留实际注册列表、没有系统关联按钮；意图空态不复制 IDEA 的 Java 预览。两页百分比略升，不把真实内容差异误报为零偏移。

## 70. SET-8D D2：构建工具与自动同步

- `build.tools` 使用专页，移除原 `generic.page` 的假开关、模式和超时。没有关联可监视构建脚本的构建系统时显示 Community 同型提示；CMake 项目提供关闭同步、任何更改、外部更改三种行为。默认仅外部更改；关闭时保留上次选择，Apply 后只保存到当前工程，不写入应用层。
- CMake 处理 `CMakeLists.txt` 和 `.cmake` 脚本；不因构建产物、工程元数据或无关源码改动重新导入。保留打开工程时的首次导入和手动重导入。连续变化合并；运行中的同步不被自动同步取代，后续改动在该次同步结束后处理。
- Windows 真机：默认设置下，从 KeyIDE 外部修改临时 `CMakeLists.txt`，目标面板从 `initial_target` 更新到 `external_target_renamed`；关闭自动同步并应用后，再改脚本，目标仍保持 `external_target_renamed`。界面显示关闭状态时仍保留「任何更改」选择。未打开新的 IDEA Community 实例。
- 未关联状态与已打开 Community 的参考以 §68 相同 550×530 内容区和 RGB 阈值 8 比较：**2,847 / 291,500 像素（0.98%）**，主要差异为中英文提示。参考图在 `.scratch/set8d-d1b-FX9Djf/layout-closeout/community-build-tools.png`，KeyIDE 实拍、CMake 交互及 `unlinked-comparison.png` 在 `.scratch/set8d-d1b-FX9Djf/d2-build-tools/`。现存 Community 工程无关联工具，不报告关联状态的像素差分。
- 代码 `f4af748e3d`：格式检查、`keyide`/`keyide-platform`/`keyide-ui`/`keyide-plugin-cmake` 的严格 Clippy、Windows 构建均通过。构建工具设置 2 项、导入 7 项、监听 2 项、目录 8 项、平台依赖边界 1 项、CMake 7 项，合计 27 项通过。未跑全工作区门禁。施工前备份 `backup/pre-set8d-d2-2026-12-25`。

## 71. SET-8D D2：调试器、运行微件与提供者可见性

| 条目 | 处理与依据 |
| --- | --- |
| `build.debugger` | `XDebuggerGeneralSettings` 与现有 Community 窗口实拍：七项应用级设置与默认值；显示窗口为焦点选项的父项，关闭父项不擦除子项。未引入 Java 专属节或已删除的 DAP 设置页。 |
| `build.run-widget` | `RunToolbarSettingsConfigurable`、`RunToolbarState` 和本机语言包：两项工程设置，默认均开启。关闭跟随时，选择配置不替换主位；工具栏运行使用主位，`Shift+F10` 使用当前所选配置；新进程顶置设置决定真实进程是否提升到主位。 |
| `build.clouds` | `RemoteServerListConfigurableProvider` 要求已纳入的真实云部署 `ServerType`。没有符合条件的提供者时从内置目录移除，保留插件贡献路径。 |
| `build.run-targets` | `RunTargetsEnabled` 要求 `com.intellij.modules.run.targets` 且未禁用 Ultimate；Community 不显示。移除内置项及旧的虚构目标、目录和运行前构建字段。 |

- 调试器用所属窗口处理断点停住、定位执行行和进程退出；运行到光标处使用不落盘的临时 DAP 断点，离开时恢复已有条件和日志配置。键盘、编辑器边栏与调试面板统一处理移除确认。自动打开或关闭调试面板不影响其他工程窗口。
- 原生截图及差分存于 `.scratch/set8d-d2-spec/evidence/`。仅使用用户已有的 IDEA Community 进程，未应用其设置；KeyIDE 用 Windows 构建、独立工程及配置。调试器只比较两端共有的非 Java 控件：从 IDEA `(269,85)` 和 KeyIDE `(273,85)` 各裁 550×250，任一 RGB 通道差大于 8 计入，结果 **19,958 / 137,500（14.51%）**，包含中英文、字体及行距差异，见 `debugger-comparison.png` 和 `debugger-comparison.json`。
- Community 的 `ExperimentalToolbarSettings.isAvailable()` 要求启用 `ide.widget.toolbar` 且未启用 New UI。现有实例没有 Run Widget 设置页，搜索只命中 Keymap 等非参考页面；未改注册表，不报告该页像素对照。KeyIDE 实拍确认两个选项默认勾选，关闭跟随并应用后选择第二配置仍保留第一配置在主位，`Shift+F10` 确实运行第二配置、输出 `second`、提升至主位并正常退出。两个移除项在设置中均无匹配。
- Windows 编辑器实拍确认左键在边栏添加及移除断点，不自动打开调试面板；设置上关闭显示窗口时，焦点选项保留勾选并变为禁用。暂停、退出及多窗口隔离由 DAP 事件集成测试验证；本机未用真实原生调试适配器复现暂停和运行到光标处。
- 最终门禁：`cargo fmt --all -- --check`、`keyide` / `keyide-ui` 的 `cargo clippy --all-targets -D warnings`、`keyide-platform` 的 `cargo clippy --lib -D warnings`、Windows `cargo build -p keyide --bin keyide -j 2` 均通过。组合根构建设置、标题栏、调试、运行、多窗口、设置搜索和断点边栏，UI 目录、generic 守卫、临时断点和停靠区，以及平台 DAP 共 **79 项不重复测试通过**；未跑全工作区。代码 `a621c37ffb`，施工前备份 `backup/pre-set8d-d2-rest-2026-12-25`。

## 72. SET-8D D3：语言与工具页，清除核心通用页兜底

| 页面 | 本机 Community 依据 | KeyIDE 实现与范围 |
| --- | --- | --- |
| 默认排除项 | `analysis.ignore.defaults`、`AnalysisIgnoreDefaultsConfigurable`、`AnalysisIgnoreDefaults` | 应用级默认模式；工程根 `.analysisignore` 优先。影响文件搜索索引和编辑器诊断，不删除文件，不改变语法高亮或本地历史。当前不读嵌套 `.analysisignore`。 |
| 模板数据语言 | `TemplateDataLanguageConfigurable`、`TemplateDataLanguageMappings` | 工程默认值及文件/目录规则；最近路径优先，语言须已注册。模板提供者可查询规则；不更改普通文件的语言识别，不新增模板解析器。 |
| 外部差异工具 | `diff.external`、`ExternalDiffSettingsConfigurable` | 应用级工具列表和文件类型关联，支持内置回退及使用真实 Git 内容调用外部 diff。三路合并可在设置中试运行，VCS 冲突解决仍走内置流程。 |
| 启动任务 | `ProjectStartupConfigurable` | 显式登记的私人运行配置，在工程就绪后每次打开运行一次；不会执行检出工程中的共享或外部配置。 |
| 实时预览 | `reference.settings.ide.settings.web.browsers.live.preview`、`LivePreviewAndBuiltInServerSettings`、`BuiltInServerConfigurableUi` | 浏览器与内置预览分别保存禁用、保存时、改动时三种策略，通过对应文件的文档事件通知预览提供者。KeyIDE 当前不自带预览渲染器或 HTTP 服务器，故不显示端口和服务器访问控制。 |

- 五页改用专用工厂。删除 `fixture_specs.rs`、`FALLBACK_GENERIC_PAGES` 和 `fallback_spec`；内置目录无 `generic.page`。显式注册的插件通用表单和 Extension Host 声明式页不受影响。
- Windows 实拍使用已打开的 IDEA Community，不启动第二个实例、不保存其设置；KeyIDE 使用隔离工程与配置。差分文件在 `.scratch/set8d-d3-reference/evidence/` 的 `*-comparison.png` 和 `comparisons.json`；任一 RGB 通道差大于 8 计为不同。百分比包含文本、字体、数据和尺寸差异，不等于几何误差。实时预览只比较共有的重载控件，不对 Community 服务器区域报差分。

| 页面 | IDEA / KeyIDE 裁剪原点 | 裁剪尺寸 | 差异像素 | 差异率 |
| --- | --- | ---: | ---: | ---: |
| 默认排除项 | `(269,78)` / `(272,85)` | 540×530 | 12,628 / 286,200 | 4.41% |
| 模板数据语言 | `(269,80)` / `(272,85)` | 540×530 | 26,936 / 286,200 | 9.41% |
| 外部差异工具 | `(269,85)` / `(272,85)` | 540×530 | 19,245 / 286,200 | 6.72% |
| 启动任务 | `(269,82)` / `(272,85)` | 540×530 | 10,211 / 286,200 | 3.57% |
| 实时预览：重载控件 | `(299,85)` / `(272,85)` | 540×110 | 7,771 / 59,400 | 13.08% |

- 真机行为：给 `broken.rs` 添加排除并应用后，诊断消失、文件内容不变，重启后诊断仍不出现。应用启动任务时未提前执行；重新打开工程实际生成 `startup-marker.txt`。两个预览下拉框分别保存 `on_change`、`disabled`，重启后仍可见；文档事件回调由集成测试验证。
- 最终门禁：`cargo fmt --all -- --check`、相关五包（`keyide`、`keyide-ui`、`keyide-platform`、`keyide-product-idea`、`keyide-plugin-git`）的 `cargo clippy --all-targets -- -D warnings`、Windows `cargo build -p keyide --bin keyide -j 2` 通过。**69 项不重复的定向测试通过**：五页行为 14 项，设置扩展/调用者/工作区与内置差异 26 项，平台匹配/冷启动索引/差异 21 项，UI 目录 8 项。2 项现有索引性能基准按默认配置忽略；未跑全工作区。代码 `a08998d851`，施工前备份 `backup/pre-set8d-d3-2026-12-25`。

## 73. SET-8E：统一设置入口与 Windows 全量验收

- 移除无人使用的 `SETTINGS_PAGE_EP`、`plugin.schema`、第二套渲染和目录投影；编译期插件与 Extension Host 使用统一配置页扩展点。终端继续使用自身插件工厂；声明式表单的文本和整数编辑现在参与 Apply、切换确认及外部刷新时的草稿保护。Reset 恢复已保存值，不立即写盘。
- 修复全量门禁发现的分层问题：产品注入分析排除、文件类型忽略模式、构建脚本元数据目录过滤和 XML 外观提供者；模板路径校验通过平台 VFS。启动任务与构建设置沿用原存储键。
- 把原 Mermaid/MCP 测试仿制页换成供应商命名的测试插件。退役 4 个仅检查旧 EP、投影或渲染器的单元测试；保留并迁移组归属、表单校验、编辑、持久化、Reset、禁用/撤回测试。新增真实生产窗口的目录验收：实际导航并渲染 65 个目标页及 2 个恢复分组；检查描述符来源、所有者、可见条件、工厂及 13 个排除项。
- 源码占位扫描：`python tools/settings_placeholder_scan.py`。保留了启动日志、真实绑定拒绝及传输错误、IDEA 查询文本四个已复核的候选，不将它们当作占位控件。Grazi 不再显示无动作的「添加例外」和无法使用的 Alt+Enter 提示；Rules 无提供者时显示真实空态。按键映射明确显示「IDEA 默认参考」，不把它显示为当前绑定。
- 原生证据在 `.scratch/set8e/evidence/`（不入库）。仅使用已打开的 IDEA Community，关闭设置时点 Cancel，未保存或更改插件。隔离 KeyIDE 中终端回滚行数从 2000 改成 3456，点击 Apply 后重开设置及冷启动都保留该值，独立配置中的实际持久化值一致；最终构建中的产品默认排除列表仍在（`keyide-default-exclusions-final.png`、`keyide-terminal-cold-start.png`）。最终构建复验模板数据语言路径：`missing.txt` 被拒绝并提示「请选择存在的本地文件或目录。」，工程内 `notes.txt` 可接受，取消弹层后未写入配置（`keyide-template-invalid-path.png`、`keyide-template-existing-path.png`）。Backup and Sync 与 B4 的 MCP 页面在 KeyIDE 搜索无匹配。Community 中 Mermaid 插件禁用，MCP 的两个入口可见而服务器未开启；B4 仍单独施工。

| 页面/状态 | IDEA / KeyIDE 裁剪原点 | 裁剪尺寸 | 差异像素 | 差异率 |
| --- | --- | ---: | ---: | ---: |
| Grazi 规则 | `(271,85)` / `(272,85)` | 545×530 | 43,406 / 288,850 | 15.03% |
| Grazi 例外 | `(271,85)` / `(272,85)` | 545×325 | 9,018 / 177,125 | 5.09% |
| 数据编辑器和查看器 | `(271,82)` / `(272,85)` | 545×320 | 32,570 / 174,400 | 18.68% |
| 按键映射 | `(275,85)` / `(272,85)` | 545×530 | 25,682 / 288,850 | 8.89% |
| 终端 | `(271,85)` / `(272,85)` | 545×530 | 61,493 / 288,850 | 21.29% |

使用 `tools/ui_regression.py`，任一 RGBA 通道差大于 8 计为不同。百分比包含实际内容和字体差异，不代表像素一致：Community 有规则引擎、例外快速修复和更多终端选项，预览表高度也不同。8E 未新增这些运行时能力；D2/D3 剩余差异仍见 §70–72。

- 最终门禁（代码 `7e7bc8b5ca`，施工前备份 `backup/pre-set8e-2026-12-25`）：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -j 2 -- -D warnings`、`cargo check --workspace --all-targets -j 2`、`cargo build -p keyide --bin keyide -j 2` 均通过；`cargo test --workspace -j 2` 为 **1354 passed / 5 ignored / 0 failed**（组合根 537、`keyide-base` 45、`keyide-tasks` 19、`keyide-settings` 18、`keyide-platform` 373 + 5 ignored、`keyide-language-pack-core` 13、`keyide-language-pack-ui` 9、`keyide-ui-model` 12、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-plugin-git` 1、`keyide-plugin-vcs` 8、`keyide-plugin-vcs-github` 1、`keyide-product-idea` 69、`keyide-product-minimal` 5、`keyide-ui` 234）。`python tools/settings_placeholder_scan.py` 输出 `0 unreviewed, 4 reviewed` 并退出 0；完成备份 `backup/set8e-complete-2026-12-25`。

## 74. SET-8B B4 阶段 1：Mermaid 主题设置页

- 范围：先恢复 `language.mermaid`（IDEA `Settings.Mermaid` / `com.intellij.mermaid`），并补齐下一阶段 MCP 两页规格。源码证据来自本机 Community `mermaid.jar`：`MermaidSettingsConfigurable` 只有一行 `Theme:`（中文 `主题:`）枚举下拉，6 项按声明顺序为 `Follow IDE / Default / Neutral / Dark / Forest / Base`，默认 `Follow IDE`，无启用开关、最大宽度或页面内重置按钮；中文语言包不翻译这 6 个英文选项。
- 实现：`ui/core/src/settings/builtin/descriptors.rs` 注册 `language.mermaid`，owner `mermaid`、source `Settings.Mermaid`/`mermaid.settings.name`/`messages.MermaidBundle`、Application scope、挂在 `group.language` 下；`ui/core/src/settings/pages/mermaid_page.rs` 提供真实下拉、6 项菜单、遮罩/Esc 关闭、草稿 dirty、Apply 与 discard。持久化应用级 raw key `idea.settings.language.mermaid.theme`，值采用源码 `Theme.value`（`follow-ide/default/neutral/dark/forest/base`）；非法旧中文值或未知值回退 `follow-ide`，旧 `enabled`/`max_width` 不再注册或读取。
- 参考限制：8E 复核时现有 IDEA Community 的 Mermaid 插件处于禁用状态（`.scratch/set8e/evidence/community-mermaid-plugin-disabled.png`、`community-mermaid-search.png`），按约束未更改其设置、未另开 IDEA，因此没有真实 Mermaid 页参考截图；布局按字节码 UI DSL 结构（`panel { row(label) { comboBox(...) } }`）与已测 Emmet 同类行推导，不报告像素差分。
- Windows 原生验证（KeyIDE 隔离工程/配置，`.scratch/b4-stage1/`）：设置搜索 Mermaid 定位到 `语言和框架 > Mermaid`，页面仅显示 `主题:` 下拉 `Follow IDE`；展开菜单 6 项顺序正确（`keyide-mermaid-search.png`、`keyide-mermaid-menu-open.png`）；选择 `Dark` 后页脏，点击「应用」页脚显示「设置已应用」（`keyide-mermaid-dark-draft.png`、`keyide-mermaid-dark-applied.png`），实际配置写入 `{"$version": 1, "value": "dark"}`；关闭并重开设置仍显示 `Dark`（`keyide-mermaid-reopened-dark.png`）。原生截图下拉框约 `(310,91) 116×28`（相对页原点 `(272,85)` 为 `(38,6,116,28)`），标签左缘与行顶按 UI DSL 对齐。
- 测试：`app/src/tests/settings/mermaid_tests.rs` 3 条通过（菜单/Apply/持久化/重开/discard/遮罩与 Esc；schema 拒绝非法类型/字符串并回退损坏保存值；源码推导布局与 6 项行序）；`set8e_catalog_tests` 的生产目录验收纳入 Mermaid（恢复页 11 页 + 2 分组）并通过；`keyide-ui` 目录测试 7 条通过。
- MCP 规格：`.scratch/specs/ai-mcp-server.md` 与 `.scratch/specs/ai-mcp-server-tools.md`。IDEA `ai.mcp-server` 包含 MCP 服务启用/端口/token/客户端探测/手动配置/命令执行/终端会话，`ai.mcp-server.tools` 依赖真实 MCP 工具注册表与运行中服务；keyide 当前无 MCP 运行时、token 存储、客户端探测或工具注册表，未加入空壳页。用户 2026-12-25 决定暂缓 MCP 两页，不纳入生产树；SET-8 设置页收口完成（MCP 暂缓），规格保留。下一项为 SET-9 `language.json-schema` 运行时接线。
- 最终门禁（代码 `0f9e5173e5`，施工前备份 `backup/pre-set8b-b4-2026-12-25`）：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -j 2 -- -D warnings`、`cargo check --workspace --all-targets -j 2`、`cargo build -p keyide --bin keyide -j 2` 均通过；`cargo test --workspace -j 2` 为 **1357 passed / 5 ignored / 0 failed**（组合根 540、其余同 §73 基线）；`python tools/settings_placeholder_scan.py` 输出 `0 unreviewed, 4 reviewed`（459 Rust files, 7 i18n bundles）。完成备份 `backup/b4-stage1-mermaid-2026-12-25`。

## 75. SET-9 第一阶段：`language.json-schema` 本地校验、冲突告警与路径浏览

- 范围：把现有 JSON Schema 映射设置接到真实运行时，并补齐页面的冲突告警与可用的本地路径浏览。不改动 IDEA 参考配置，不恢复假页面/假控件；远程 schema 下载与 SchemaStore 提供者目录按边界登记为后续项。
- 平台校验服务（`platform/src/language/json_schema.rs`、`platform/src/language/mod.rs`）：
  - `JsonSchemaLanguageService` 实现 `LanguageService`（`diagnostics` + `pull_diagnostics`，Full sync）；读取产品传入的映射 JSON，按 `File` 精确路径 / `Pattern` glob / `Directory` 目录前缀匹配当前 `.json` 文档；优先级为 File > Pattern > 目录（同优先级取更长模式）。schema_path 支持工程相对路径与绝对本地路径，`http://`/`https://` 跳过（不发起网络请求）。
  - 离线校验支持文档记录的 JSON Schema 关键字子集：布尔 schema、本地 `$ref`（`definitions`/`$defs`）、`type`、`enum`、`const`、数值边界/`multipleOf`、字符串长度/正则、`items`/`prefixItems`/`additionalItems`/`minItems`/`maxItems`/`uniqueItems`/`contains`、`properties`/`patternProperties`/`additionalProperties`/`required`/`minProperties`/`maxProperties`/`propertyNames`、`dependencies`、`allOf`/`anyOf`/`oneOf`/`not`/`if`/`then`/`else`；`format` 与未列出关键字按注解忽略，不声称完整支持所有 Draft。
  - 轻量 JSON 语法扫描器为违规值/数组项记录精确字节范围并转换为 UTF-16 `TextRange`；JSON 语法错误对所有 `.json` 文档报告，Schema 违规仅在有匹配映射时报告；诊断 `source = "JSON Schema"`，`code` 为关键字/`syntax`；schema 文件按路径 + mtime 缓存，文档文本缓存于服务内。
- 运行时接线：
  - `ui/core/src/runtime/language.rs` 的 `LanguageRuntimeOptions` 新增产品注入的 `builtin_language_service: Option<BuiltinLanguageServiceFactory>`；内置服务槽位 id 为 `builtin:<language_id>`，状态 Running，不启动外部进程；`reload_settings` 重装内置服务、重绑编辑器服务并重新拉取打开文档诊断。
  - `ui/core/src/editor/session/mod.rs` 对所有带语言描述符的文档统一经 host 请求语言服务（无服务时仍返回 None）；`schedule_pull_diagnostics` 统一打开文档与 120ms 文档同步后的 pull 诊断刷新，保留任务取消/陈旧结果保护。
  - `products/idea/src/language.rs` 为 `json` 注入 `JsonSchemaLanguageService`，从项目设置键 `idea.settings.language.json-schema.mappings` 读取映射；`ui/core/src/settings/schema.rs` 在应用启动 schema 注册阶段注册该 raw key（不再依赖打开设置页才注册）；`language_json_schema_page::after_apply` 成功后经 `SettingsHost::reload_language` 触发刷新。
- 页面补齐（`ui/core/src/settings/pages/language_json_schema_page.rs`）：
  - 冲突告警（非阻塞）：按 IDEA `JsonSchemaPatternComparator` 的本地近似实现检测 Pattern（相等/通配前后缀）/File 相等/Directory 祖先/空目录与 URL 相等冲突；在版本行下方显示 `警告: 冲突映射。显示详细信息`（红色告警链接），点击切换详情浮层，逐条显示 `对于架构 'A' 为 '...'，对于架构 'B' 为 '...'`；无冲突不显示；后续模式表坐标整体下移 18/24px 预留告警行。
  - 应用内路径浏览：Schema 字段右侧文件夹按钮打开 `选择架构文件` 文本路径弹层；File/Directory 映射行右侧打开 `选择映射路径` 弹层；Pattern 行隐藏浏览按钮；确认后写回主输入框并触发原有路径归一化/自动改名/脏态逻辑；取消或遮罩不改值。URL 输入字段保持原有真实输入与 Apply 校验（无提供者时不显示假远程列表）。
  - 修复自动改名时真实崩溃：`state.borrow().window` 的读取曾在 `if let` 临时借用跨越 `cx.update_window` 时仍存活，原生输入路径触发 `RefCell already borrowed`；改为先读取 `handle` 并结束借用再更新窗口。
- 测试：平台 `language::json_schema` 6 条（映射匹配/未映射静默/语法错误/缓存拉取/组合关键字与数组前缀/转义字符串 span）；`keyide-ui` 页面单元 1 条新增（冲突比较规则）；设置页集成 3 条新增（冲突告警与清除、Schema/映射路径浏览弹层含 Pattern 隐藏、页面 Apply 通过 `reload_language` 更新已打开文档诊断）；运行时集成 1 条（打开文档校验、文档修改 pull 刷新、映射更新 reload、清空映射）；既有 pull diagnostics 与页面回归测试保持通过。
- Windows 原生验证（`.scratch/set9/native-run2/`，不入库）：隔离 KeyIDE 设置搜索 `JSON 架构映射` 打开页面（`01-json-schema-page.png`）；应用内浏览填入 `schemas/user.json` 并自动改名（`03-schema-path-filled.png`）；映射类型菜单与 File 行（`04-kind-menu.png`、`05-pattern-row.png`、`06-pattern-typed.png`）；第二映射同模式触发告警与详情（`07-second-mapping-path.png`、`09-second-pattern-row.png`、`10-conflict-warning.png`、`11-conflict-details.png`）；Apply 页脚显示「设置已应用」且项目设置文件实际写入两条映射（`12-applied.png`、`persisted-mapping.json`）；打开项目 `data/user.json` 后编辑器在 `1` 上显示红色诊断波浪线（`15-open-json.png`、`15-editor-crop.png`）。首轮原生输入路径暴露上述 `RefCell already borrowed` 崩溃，修复重建后复验通过且 profile 无 crash 文件；未修改 IDEA 配置。
- 已登记边界：远程 schema URL 仍只做格式校验与持久化，不下载/不校验远程 schema；无 SchemaStore/已注册 schema 列表弹层；无原生文件选择器（以应用内路径弹层替代）；校验器为离线关键字子集，缺少完整 Draft/`format` 断言；冲突比较为本地近似规则（`UNSURE` 视作冲突，通配跨目录模式不判冲突）。
- 最终门禁（代码 `ecce648250`，施工前备份 `backup/set8-closed-mcp-deferred-2026-12-25`）：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -j 2 -- -D warnings`、`cargo check --workspace --all-targets -j 2`、`cargo build -p keyide --bin keyide -j 2` 均通过；`cargo test --workspace -j 2` 为 **1368 passed / 5 ignored / 0 failed**（组合根 544、`keyide-platform` 379 + 5 ignored、`keyide-ui` 235，其余同 §74 基线）；`python tools/settings_placeholder_scan.py` 输出 `0 unreviewed, 4 reviewed`（460 Rust files, 7 i18n bundles）。完成备份 `backup/set9-json-schema-2026-12-25`。

## 76. SET-9 第二阶段：`jsonschema` 完整校验与 Harper Grazi 运行时

- B1 JSON Schema：`platform/Cargo.toml` 引入 `jsonschema 0.67`（`default-features = false`，启用 `resolve-file`、`idna`）与 `ureq 3.6`（`native-tls`）。`platform/src/language/json_schema.rs` 删除手写关键字子集校验器，改用 `jsonschema` 编译/复用 validator：支持 Draft 4/6/7/2019-09/2020-12、`format` 断言（`should_validate_formats(true)`）、本地跨文件 `$ref` 与远程 `$ref`；通过 `instance_path` 映射回 `SpanTree` 精确范围，诊断 `source = "JSON Schema"`、`code` 为失败关键字/`syntax`。顶层远程 `schema_path` 通过 `ureq` 下载，仅允许 `http(s)`、拒绝 URL 用户信息、10 秒超时、最多 3 次重定向、2 MB 响应上限、进程内缓存 5 分钟；`language.json-schema.remote.remote_activity_enabled` 关闭时不发起远程请求；下载/编译失败静默降级，不产生伪造诊断。
- B2 Grazi：新增 `platform/src/language/grazi.rs`，引入 `harper-core 3.2`（`default-features = false`）离线英文引擎。平台层保持语言中立：语言 ID、注释语法、字符串/整文档提取配置由产品 `products/idea/src/language.rs` 注入（仅覆盖 `editor.grazi` Scope 声明的 JSON/TOML/YAML/Properties/XML/HTML/Java/Markdown/Plain text，不改变 Rust/C/C++/Shell 的 LSP 运行时语义）。服务消费 `editor.grazi.checking_context`（注释/文档/字符串/禁用语言）、`suppressed`（同时加入 Harper 词典并过滤 lint）与 `rule_changes`（用户启用/禁用规则）；`grazi_rule_catalog()` 暴露 Harper `LintGroup` 的真实规则清单。
- Grazi 设置页与快速修复：`editor.grazi` 三个 raw key 在启动 schema 注册阶段注册；Rules 页签显示可滚动的真实规则并持久化 `rule_changes`；Exceptions 页签支持输入添加、选择删除并持久化 `suppressed`；Apply 后经 `SettingsHost::reload_language` 重装服务。`LanguageService::code_actions` 返回替换/插入/删除建议和“添加到例外”动作，携带 `data` JSON；`language-packs/ui` 的编辑器 CodeAction provider 持久化例外、通知服务更新并重新拉取诊断；`CompositeLanguageService` 聚合多个子服务的 pull diagnostics 与 code actions，确保 JSON 同时运行 JSON Schema 与 Grazi。
- 测试：平台 `language::json_schema` 7 条（新增远程本地 TCP 下载/缓存/开关关闭覆盖，并验证 format/跨文件 `$ref`）；平台 `language::grazi` 5 条（真实 Harper 诊断、上下文开关/语言禁用/字符串、例外词典与快速修复、规则目录/禁用、替换/例外动作）；`app/src/tests/language/runtime.rs` 新增 Markdown Grazi 运行时 1 条并更新 JSON Schema 诊断断言与无服务语言断言；`app/src/tests/settings/proofread_pages_tests.rs` 更新为真实规则/例外添加与持久化；`app/src/tests/settings/language_schema_pages_tests.rs` 更新为新校验器断言。`keyide-ui`、`keyide-language-pack-ui`、`keyide-product-idea` 相关测试保持通过。
- 边界登记：SchemaStore/已注册提供者列表弹层仍未实现，`catalog_enabled`、`implicit_schemas_enabled`、`prefer_remote_schemas` 尚未完整消费（当前仅远程下载开关）；无原生文件选择器。Grazi 当前仅支持英文；提交消息检查、域级规则映射（`domain_enabled_rules`/`domain_disabled_rules`）、拼写页自定义字典/接受词与 Harper 词典的进一步合并仍待后续。本轮未新增桌面截图，页面行为由自动化 UI 测试覆盖，页面视觉沿 §75 已验收基础布局。
- 最终门禁（代码 `8b05241955` / `039eca2e8e`）：`cargo fmt --all -- --check`、`python tools/settings_placeholder_scan.py`（`0 unreviewed, 4 reviewed`，461 Rust files / 7 i18n bundles）、`cargo clippy --workspace --all-targets -j 2 -- -D warnings`、`cargo check --workspace --all-targets -j 2`、`cargo build -p keyide --bin keyide -j 2` 均通过；`cargo test --workspace -j 2` 为 **1375 passed / 5 ignored / 0 failed**（组合根 545、`keyide-platform` 385 + 5 ignored、`keyide-ui` 235，其余同 §74 基线）。

## 77. SET-9 后续差异：SchemaStore 目录、隐式 Schema 与远程架构 URL 弹层

- 范围：补齐上一阶段登记的 SchemaStore 提供者目录与四个远程 JSON Schema 开关消费，不在设置树新增假页/假控件；映射页增加与 IDEA `JsonSchemaMappingsViewUi.createUrlButton` 对应的远程架构 URL 选择入口。代码提交 `6082b21383`。
- SchemaStore 目录与匹配：新增 `platform/src/language/schema_store.rs`。解析 `https://schemastore.org/api/json/catalog.json` 的 `schemas` 数组（`url` 必填，`name`/`description` 可选，`fileMatch` 支持字符串或字符串数组），校验顶层结构和非空 URL；目录条目 `display_name` 按 `name` → `description` → URL 末段回落。目录与 Schema 共用受限 HTTP 下载（只允许 http(s)、拒绝 URL 用户信息、最多 3 次重定向、4 MB 目录上限 / 2 MB Schema 上限、30 秒总超时）、共享 ureq `Agent` 连接池与显式 `TlsProvider::NativeTls`；目录成功结果进程内缓存 5 分钟，失败不写缓存。
- `fileMatch` 匹配：按 IDEA `JsonSchemaCatalogEntryFileMatcher` 语义优先匹配工程相对路径（带 `/` 的模式）与文件名（无 `/` 的模式），实现 Java glob 风格 `**` 多级目录、`*`/`?` 不跨 `/`、`[abc]` 字符类与 `{a,b}` 展开；按目录顺序取首个匹配项。
- 运行时四开关：`products/idea/src/language.rs` 从 Project raw key 读取 `remote_activity_enabled`（默认 true）、`catalog_enabled`（true）、`implicit_schemas_enabled`（true）、`prefer_remote_schemas`（false），构造 `JsonSchemaRemoteSettings`。`remote_activity_enabled=false` 时不发任何目录/Schema HTTP 请求；Schema 解析优先级为用户映射 > 内置隐式目录（开关开启时）> SchemaStore 目录（开关开启时）。`prefer_remote_schemas=true` 在服务重装后强制刷新目录与远程 Schema，同一服务实例内仍复用 5 分钟缓存；默认跨服务复用已成功下载的远程内容缓存。
- 隐式 Schema 目录：`products/idea/resources/json_schema/implicit_schemas.json` 从 Apache-2.0 IntelliJ Community `intellij.json.backend.jar!/jsonSchema/implicitSchemas.json` 派生，保留 45 条 `name`/`fileMatch`/`url` 条目（不含本地 Schema 内容）；产品通过 `include_str!` 注入服务。用户映射覆盖隐式条目；目录匹配当前直接用于校验（KeyIDE 尚无 IDEA 式编辑器建议横幅）。
- 远程传输与校验健壮性：修复 ureq 3.6 在 `native-tls` 特性下必须显式设置 `TlsProvider::NativeTls` 的问题（此前 HTTPS 会因默认 Rustls provider 未启用而 panic，HTTP 本地测试未暴露）；超时由 10 秒调整为 30 秒以适应多 `$ref` SchemaStore 文档；构建 validator 前对 schema 内 http(s) 外部 `$ref` 做最多 8 路并发预热，无法获取的远程 `$ref` 记录 warning 后按宽松 `true` 分支降级，保留其它字段诊断；失败不覆盖已成功的共享 Schema 缓存。pull diagnostics 在 `ui/core/src/runtime/language.rs` 的后台执行器运行，避免远程获取阻塞 UI 线程。
- 设置页接线：`language.json-schema.remote` 四个 raw key 在启动 schema 注册阶段注册，Apply 后通过 `SettingsHost::reload_language` 重装语言服务并刷新打开文档（新增测试验证关闭远程下载后远程映射诊断被清空）。JSON 架构映射页 Schema 字段右侧新增地球按钮（`controls::web_icon`，IDEA `expui/codeInsight/inlayGlobe_dark.svg` 轮廓）打开「远程架构 URL」弹层：顶部筛选输入框，列表分为「已注册的架构」（当前映射目标按 URL 去重，按名称排序）与「SchemaStore.org 架构」（后台加载，遵守 `remote_activity_enabled && catalog_enabled`，显示加载/错误/空态）；最多渲染前 200 条匹配并提示继续输入筛选；选中条目写入路径并按 IDEA `force=true` 语义改名（无分隔符保留完整描述如 `package.json`，含分隔符取末段去扩展名并唯一化）。弹层支持遮罩关闭，与路径浏览/版本/类型菜单互斥。
- 测试：平台 `language::schema_store` 3 条（目录解析、glob 匹配、非法目录拒绝）；平台 `language::json_schema` 11 条（新增 SchemaStore 目录匹配与开关、用户映射优先于隐式 Schema、`prefer_remote_schemas` 跨服务刷新、不可达远程 `$ref` 降级不丢其它诊断）；`keyide-product-idea` 新增 1 条隐式目录资源解析；组合根设置集成 10 条（新增远程 URL 弹层真实加载/筛选/选择、目录禁用时不显示 SchemaStore、远程设置 Apply 重载运行时 3 条）；既有 13 条语言运行时测试、边界测试与 UI 页面测试保持通过。全量 35 suites **1386 passed / 5 ignored / 0 failed**。
- Windows 原生验证（`.scratch/set10/native/`，不入库）：使用隔离配置目录与最终构建的 KeyIDE on Windows。
  - 打开 `package.json`（内容 `{"name": 123}`）后，SchemaStore 目录自动匹配并下载 `package.json` Schema，编辑器中 `123` 显示红色校验波浪线；`prefetch-package.png` / `prefetch-package-crop.png` 为最终构建截图。`prefetch.log` 记录外部 `$ref` `nodemon.json` 因上游 TLS EOF 下载失败并降级，但顶层 `name` 类型诊断仍显示。
  - 设置 → 语言和框架 → JSON 架构映射，点击 Schema 字段右侧地球按钮：`final2-remote-dialog.png` 显示真实 SchemaStore 目录弹层；输入 `package.json` 筛选后仅显示匹配条目并选中，路径写入 `https://www.schemastore.org/package.json`，名称变为 `package.json`；`08-remote-url-dialog.png`、`09-filter-package.png`、`10-selected-package.png` 记录完整交互。
  - 未新增 IDEA 参考截图对比：本片为运行时消费补齐 + 功能弹层，弹层无既有 IDEA 参考帧；筛选输入框与 200 条上限是 KeyIDE 的可用性适配，不宣称像素对齐。
  - 上游网络提示：本机访问 `json.schemastore.org` 单次 TLS 握手约 10–20 秒且偶发 EOF；最终实现采用 30 秒超时、共享 Agent、并发 `$ref` 预热与失败降级，并在后台线程执行 pull diagnostics，因此原生验证中 UI 不被阻塞；该网络状况属外部环境，不影响离线映射与本地 Schema。
- 已登记边界：SchemaStore 匹配直接产生诊断而非 IDEA 编辑器通知建议；JSON Schema 服务仅对 `.json` 文档生效（YAML/TOML 的目录 `fileMatch` 未消费）；无原生文件选择器；映射弹层筛选/200 行上限为 KeyIDE 适配；`prefer_remote_schemas` 语义为服务重装后强制刷新（KeyIDE 未捆绑本地 Schema 内容）；Grazi 多语言/提交消息/域级规则/拼写词典合并与原生文件选择器继续后续。
- 最终门禁（代码 `6082b21383`，施工前基线 `backup/set9-jsonschema-harper-2026-12-26`）：`cargo fmt --all -- --check`、`python tools/settings_placeholder_scan.py`（`0 unreviewed, 4 reviewed`，462 Rust files / 7 i18n bundles）、`cargo clippy --workspace --all-targets -j 2 -- -D warnings`、`cargo check --workspace --all-targets -j 2`、`cargo build -p keyide --bin keyide -j 2` 均通过；`cargo test --workspace -j 2` 为 **1386 passed / 5 ignored / 0 failed**（组合根 548、`keyide-platform` 392 + 5 ignored、`keyide-product-idea` 70、`keyide-ui` 235，其余同 §74 基线）。施工前工作树含 3 个既有用户测试修改（`vcs_mapping_tests.rs`、`platform/src/execution/tests.rs`、`platform/src/execution/external_system/tests.rs`），未纳入本次提交。
- 后续修复（代码 `e2610f9a41`）：用户反馈 CLion 构建后使用 KeyIDE 打开 Markdown 文件明显卡顿。根因是 `EditorSession::schedule_pull_diagnostics` 在 UI 线程直接调用 `service.pull_diagnostics`；Markdown 没有 LSP、内置服务直接是 `GraziLanguageService`，其 `pull_diagnostics` 立即对整个 Markdown 文档做 `whole_document` Harper 校对，且 `finding_from_lint` 每条 lint 重建整篇 `Vec<char>` 并逐条全文扫描换算行列，debug 构建下阻塞 UI。修复：编辑器 pull diagnostics 整体在 `background_executor().spawn` 中执行后再回写 UI；`GraziLanguageService::pull_diagnostics` 改为惰性 future；`check_text` 每段预计算一次字符字节偏移表，每文档预计算一次行起点并用二分定位，移除每条 lint 的整篇字符收集与重复扫描。新增回归测试 `pull_diagnostics_are_scheduled_off_the_ui_thread` 验证打开/刷新路径不执行 pull。验证：`cargo fmt --all -- --check`、`cargo test -p keyide`（**549 passed**）、`cargo test -p keyide-platform`（**395 passed / 5 ignored**）、`cargo clippy -p keyide-platform -p keyide-ui -p keyide --all-targets -j 2 -- -D warnings` 均通过；未重跑全工作区聚合门禁。

## 78. 工作区 UI 像素对齐：CLion 2026.3 主窗口（1872×1080）

- 触发：用户对比本机 KeyIDE 与已打开的 CLion 2026.3 主工作区，反馈面板四周有细边框、侧栏/底栏尺寸及左右间隙与 CLion 不一致。参考为 CLion 活动窗口客户区原生抓帧 `.scratch/set10/ui-parity/clion-full.png`（1872×1080）；KeyIDE 同以 `PrintWindow` 客户区 1872×1080 抓取，改前 `keyide-full.png`、最终 `keyide-final.png`（均不入库）。
- 根因与修复：
  - **静止分隔线**：split 的静止线受 `DockSkin::set_split_divider_line_visible(false)` 控制，但外沿停靠区手柄在 `gpui-kit` 中走组件默认可视外观，始终画 1px `theme.border`（`#33353B`）。`Workspace::new` 关闭 split 静止线；新增 KeyIDE 侧 `ui/core/src/tool_windows/dock/skin/dock_edge.rs`，用 `gpui_base::resize_handle` 自建外沿手柄：Idle 不画线，Hovered/Pressed/Dragging 仍显示 20/28/44px pill，沿用 `DockContext::resize_to/end_resize` 与窗口鼠标跟踪完成拖拽。`KeyideDock` 持有 `DockResizeState`，`render_dock` 改由该模块渲染；命中带与调整停靠尺寸的行为保留。
  - **5px 通透缝**：`keyide.islands.gap` 4→5（暗主题 JSON、主题 resolve 夹具及断言同步，`_note.islands` 记录 CLion 实测：原 4px 空缝 + 原 1px 分隔线 = 去掉线后的 5px 通透缝）。`KeyideTabGroup::frame` 让 `placement_and_split` 返回 split 轴，第二组按轴加 5px leading margin（竖 split `mt`，横 split `ml`）。
  - **CLion 尺寸**：`dock_weight` 改为 CLion 1872×1080 实测比例：左 `0.1544`（289，含 5 缝 → 面板 284）、右 `0.27992`（524 → 面板 519）、底 `0.3593`（388 → 面板 383）。`tool_windows/dock/layout.rs` 新增 1872×1080 参考窗口断言。
  - **顶边与右竖条**：`Workspace::render` 仅给停靠区容器加 3px 顶边（标题栏工具条内容仍按 40px 居中，面板从 y=43 开始）；右竖条外框收 1px 到 40px，左竖条保持 41px，使中心区宽 978 且左右面板边界与 CLion 同 x。
  - **当前工程布局**：本机项目状态目录的 `dock-layout.json` 同步为参考值用于实机验收（不入库；原始备份 `.scratch/set10/ui-parity/dock-layout.before.json`，运行期调整后的备份 `dock-layout.user-adjusted.json`）；最终启动进程保持参考布局与最大化窗口。
- 几何对比（1872×1080 客户区，单位 px）：

| 项目 | CLion 2026.3 | KeyIDE 改前 | KeyIDE 最终 |
| --- | --- | --- | --- |
| 面板区顶部 y | 43 | 40 | 43 |
| 左竖条 | 41（x0..40） | 41 | 41 |
| 左面板 | 284（x41..324） | 326（x41..366） | 284（x41..324） |
| 左缝 | 5（x325..329） | 1px 线 x367 + 4px 缝 | 5（x325..329） |
| 中心区 | 978（x330..1307） | 1113（x372..1484） | 978（x330..1307） |
| 右缝 | 5（x1308..1312） | 1px 线 x1489 + 4px 缝 | 5（x1308..1312） |
| 右面板 | 519（x1313..1831） | 341（x1490..1830） | 519（x1313..1831） |
| 右竖条 | 40（x1832..1871） | 41（x1831..1871） | 40（x1832..1871） |
| 上方区域 y | 43..659（617） | 40..720（681） | 43..659（617） |
| 底栏缝 + 面板 | y660..664 缝 5；面板 y665..1047（383） | y721..724 缝 4 + y725 线；面板 y726..1047（322） | y660..664 缝 5；面板 y665..1047（383） |
| 左侧分栏 | 上 308 / 缝 5（y351..355）/ 下 304 | 246 / y286 1px 线 / 434 | 308 / 5（y351..355）/ 304 |
| 右侧分栏 | 上 306 / 缝 5（y349..353）/ 下 306 | 291 / 1px 线 / 201 | 306 / 5（y349..353）/ 306 |
| 状态栏 | y1048..1079（32） | 同 | 同 |
| 工作区内 `#33353B` 线像素 | 0 | 外沿 x367/x1489/y725、左 split y286 等 | **0** |

- 测试与门禁（代码提交 `8e927dd7e6`，施工前备份标签 `backup/pre-workspace-clion-parity-2026-12-26`）：
  - `cargo fmt --all -- --check` 通过；`python tools/settings_placeholder_scan.py` 输出 `0 unreviewed, 4 reviewed`（463 Rust files, 7 i18n bundles）。
  - `cargo test -p keyide -j 2` **550 passed**（加入拖拽断言前的完整套件）；随后把拖拽断言加入新增几何回归用例并定向重跑 `fresh_layout_matches_clion_reference_geometry_at_1872x1080`，**1 passed**。新用例覆盖 `dock_size` 289/524/388、`dock-area` 框 `(41,43,1791,1005)`、面板头矩形与左 split 5px 缝、三枚外沿手柄存在，以及 `window.drag` 后左停靠区宽度真实增长（289→>289）。
  - `cargo test -p keyide-ui -p keyide-product-idea -j 2` **306 passed**（4 suites，4.08s）；`cargo clippy -p keyide-ui -p keyide-product-idea -p keyide --all-targets -j 2 -- -D warnings` 通过；`cargo build -p keyide --bin keyide -j 2` 通过。未重跑全工作区聚合测试。
  - Windows 原生最终帧 `keyide-final.png`（1872×1080）逐点核对：x 边界 41/324/325/329/330/1307/1308/1312/1313/1831/1832，y 边界 43/350/351/355/356/348/349/353/354/659/660/664/665/1047/1048，以及面板/缝/状态栏颜色全部通过；工作区 y43..1047 内 `#33353B` 像素数为 0。面板头底线中心 y83、底栏 y705 与 CLion 相同；标题栏工具条内容仍位于 y11..30。
- 残余：竖条图标纵向比 CLion 约高 1px（此轮只调整停靠区顶边，不改竖条单元格）；面板圆角抗锯齿边缘与 CLion 存在约 1px 差；编辑器/文件树/数据库/目标/构建等面板内容及文案属于数据差异，未宣称内容逐像素一致。
