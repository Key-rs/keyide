# IDEA 像素级 UI 返工测量表（2026-12-21）

> 依据：`docs/2026-12-21-ui-pixel-parity-rework.md` R0/R1。全部数值来自真实截图像素与 IDEA Community
> 源码/主题 JSON；截图仅作本机证据保存在 `.scratch/`，不入库。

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
| 合计 | 314 顶层节点 | **552 叶子出现 / 512 唯一动作 id** + 19 条非菜单入口 = 静态 531 条 | 生成物 `crates/keyide-product-idea/src/menu_data.rs` |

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
