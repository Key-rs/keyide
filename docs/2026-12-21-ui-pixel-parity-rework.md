# IDEA 像素级 UI 返工总账（2026-12-21）

> **连续执行模式（不可违反）**：本文件是返工唯一入口。每完成一个切片（实现→实机截图/差异证据→测试→全量门禁→更新本账→代码/文档分开提交）后，立刻读取下一条“返工/未开始/进行中”条目继续，不得输出中间总结、不得询问是否继续。只有全部 P0/P1 完成（每条有参考截图+当前实拍+测量/像素差异+源码依据+测试）、或真正阻塞（缺参考源/许可证/计划冲突，写入本账后继续其他可做项）、或触及平台上下文上限（先把当前切片做到可提交边界并全绿、提交全部代码与文档、工作区干净、更新顶部检查点）时才允许结束回合。每次循环开头重新读取本文件，不依赖记忆。

> **设置页逐页总账**：非 Java 设置页按设置树顺序逐页像素对齐的逐页状态/截图/差异/测试/提交见 `docs/2026-12-21-settings-pages-parity-ledger.md`（124 叶页；15 个 Java 生态页标“不做（非目标：Java 生态）”，109 个非 Java 页逐页推进；本文件 R3-02 只负责分类树/元数据/范围图标/滚动条/关键词，页面内容逐页对齐归该总账）。

> **检查点（2026-12-21，设置逐页从 #4 起逐页清零；#4–#10 完成）**
> `HEAD=8e35198`（#10 `system-settings.passwords` 专用页；前序 `e5b3045` 文档、`d929c0c` #9 HTTP 代理、`ed1abb9` 文档、`a8c6e34` #8 服务器证书、`82aa8b0` 文档、`57be612` #7 语言和区域、`75b7730` 文档、`8725bee` #6 日期格式、`c0b4aca` 文档、`301a692` #5 数据共享、`39088a3` #4 更新、`a039ac2` 源码规格 fixture 流水线、`18f9c06` 总账重置与暂停批量预采集、`b58f536` #3 菜单与工具栏、`c58da85` #2 可访问性、`ed1724a` #1 外观、`c1db3d0` R3-02 余项）。进度：逐页总账 124 叶页 = 15 Java 不做 + 109 非 Java：**完成 10**（`look-feel`、`accessibility`、`menus-toolbars`、`system-settings.updates`、`system-settings.privacy`、`system-settings.date-format`、`system-settings.language-region`、`system-settings.certificates`、`system-settings.http-proxy`、`system-settings.passwords`）、**阻塞 2**（`system-settings.elevation`、`system-settings.trusted-hosts`：本机 IDEA Community 2026.3 树/搜索无对应页，参考为空态证据）、**未开始 97**（#11/#12 阻塞跳过，从 #13 `file-colors` 继续逐页按“源码规格 → 真实控件/默认值/联动 → IDEA 参考 + keyide 实拍 → 自动 diff → 修复 → 逐页测试 → 更新总账 → 代码/文档分开提交”推进）。#10 实拍：重采 IDEA 密码页参考（旧批次误为 HTTP 代理图），圆钮/数据库框/文件夹/齿轮/菜单/下拉/复选框/箭头全部 0 偏移，content 差 2.81%。测试基线 **1203 passed / 5 ignored / 0 failed**（根 461）；通用页 107 页/320 选项 + 9 个专用占位页。下一入口：跳过阻塞 #11/#12，总账 #13 `file-colors` 文件颜色；工作区干净。
> 已完成：**G-1 组件/UI DSL/视觉回归基建**（Spinner/Slider/SegmentedButton/CollapsibleRow/Details/PathField/ColorField/KeymapRecorder、Table/List/Tree 虚拟化模型、FormBuilder/UiDsl 联动布局、gallery 9 态×暗亮 fixture、RgbaImage 差异、`tools/ui_regression.py`）；**G-2 Settings 模型**（选项级 Descriptor/Value/Control + `SettingsOptionsModel` 全生命周期/事务/搜索 + `ConfigurableProviderRegistry` 懒创建/释放 + Composite/Bound/Bean/Tabbed/SettingsEditorGroup + 目录嵌套 EP 子页/选项搜索/帮助链接/图标，产品通用设置页真实消费模型）；**G-3 Action/Menu**（hidden/override_existing、动态组/动态成员、相对锚点/多 place、工具栏溢出/更多/自定义按钮、ShortcutSet 归一化/冲突、助记符/录制校验/Keymap 冲突、搜索索引共用、负向菜单 fixture）；**G-4 主题原语**（UiColor/ColorUtil 合成/对比度/hex/DarculaUIUtil 焦点环/阴影/渐变/选中/禁用、UiMetrics DPI/行高、SystemAppearanceProvider 注入、主题/图标主题元数据校验、暗亮令牌九态矩阵）；**G-5 Dialog/Popup/Notifications**（ModalityState/TransactionGuard、ModalityStack 焦点归还/输入拦截、DialogWrapper Enter/Esc/默认按钮/帮助/尺寸/焦点、PopupPlacement 翻转/限高、PopupStack 堆栈/外点/输入路由、ListPopup 搜索/键盘/多选、BalloonStack/通知中心堆叠）；**G-6 窗口/工具窗/编辑器契约/横切**（ToolWindowState floating/windowed/auto_hide/compact/rect 序列化与呈现模式、WindowFrameState 多显示器/DPI 恢复、FindReplaceBar/EditorPopupModel/RenameBubble/GutterMark/BannerStack/DiffEditorView/TabStrip 溢出、NlsString/DynamicBundle、ClientProperties/UiThreadGuard/UiDisposeScope/AccessibleTree）；**R3-02/03/05 代码与测试**（Community 缺失 Java/Kotlin/Groovy/HTML/XML/JSON/YAML/TOML、Maven/Gradle/编译器/远程 Jar 仓库、Editor General 标签页与 Editor Code 子页；目录 144 节点/124 叶/20 组，Placeholder 85→116、选项 256→355；删除 spec.rs 88 个已裁剪页残留臂并新增 33 页真实选项；范围徽标 `settings-scope-*`；BHV 搜索/选项模型/脏标记/重置/离开确认/范围图标测试）。
> 进行中/待复验：**R3-02 余项**（本轮代码/测试补齐后尚未重新截取桌面实拍，范围徽标像素/新页树滚动/标题关键词需实拍复核）；**R3-03 余项**（新增 33 页已真实控件，既有 85 页逐页对照 IDEA 选项全集/帮助/校验与既有实拍页选项细化仍未完成）；R3-04 已接通页逐页实拍对齐（沿用现有测试，未新增实拍）；R3-05 自动化 BHV 测试已覆盖，桌面实拍待补；R2-04 Home 桌面实拍待补；R4-01..06 与 R5-01 桌面实拍/像素审计未开始（G 系列框架为其提供组件/模型/差异工具）。
> 下一入口：**`docs/2026-12-21-settings-pages-parity-ledger.md` 跳过阻塞 #11/#12 后第 13 页 `file-colors` 文件颜色 → 按树顺序逐页完成 109 个非 Java 页 → R3-05 实拍 → R2-04 → R4-01..06 → R5-01**。
> 剩余/阻塞：#11 `system-settings.elevation` 与 #12 `system-settings.trusted-hosts` 在本机 IDEA Community 2026.3 设置树/搜索无对应页（参考为空态，已留证据标阻塞，不折算完成）；其余非 Java 页待逐页推进；`cargo test --workspace` 继续加 `-j 2`。
> 测试基线：**1203 passed / 5 ignored / 0 failed**（根包 461、`keyide-language-pack-core` 21、`keyide-platform` 429 + 5 ignored、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-product-idea` 66、`keyide-product-minimal` 5、`keyide-ui` 211）。可见占位扫描 `TOTAL 5`（内部日志/expect 3 + 测试断言 2，可见=0）。G 系列计划见 `docs/2026-12-21-ui-framework-hardening-plan.md`。

---

## 0. R0 审计：上一轮总账「完成」全部打回（2026-12-21）

打回规则：无真实运行窗截图对拍 / 仅自写几何断言或自证测试 / 未验证实际像素结果 → 降级为 `返工`；存在占位文字、占位页、空壳、缺选项、假按钮 → 降级为 `未开始/返工`。上一轮总账 `docs/2026-12-20-idea-community-ui-parity-ledger.md` 的「完成」结论本轮不采信。

R0 实机取证（隔离配置 `%TEMP%\keyide-rework-cfg`，隔离工程 `%TEMP%\keyide-rework-project`，窗口 1384×992、客户区 1368×984，Islands Dark）：
- `.scratch/ui-parity-rework/R0-main.png`（汉堡态主窗）
- `.scratch/ui-parity-rework/R0-hamburger.png`（点汉堡后：11 组占位菜单、文件菜单 175 宽被截断到 487）
- `.scratch/ui-parity-rework/R0-settings-entry.png`（设置入口弹层，含「Backup and Sync… 关闭」）
- `.scratch/ui-parity-rework/R0-settings.png`（设置窗口 1040×700，运行配置页 + 171 占位页框架）
- `.scratch/ui-parity-rework/R0-gear.png`（搜索面板可打开）
- 参考：`.scratch/idea-ref/user-idea-home-20261220.png`（用户本机运行中的 IDEA Community 2026.3 Home 实拍，1379×992）、`.scratch/user-exp-native.png`（IDEA 2026.3.1 中文汉堡展开+文件菜单实拍，1384×991）
- 测量表：`docs/2026-12-21-ui-pixel-parity-measurements.md`

R0 扫描（`rg` 同口径脚本 `.scratch/ui-parity-rework/_tools/scan_placeholders.py`）：生产源码用户可见占位词命中 **26 处**（菜单 `unverified:整组待抄`/「（成员待抄）」、标题栏下拉与设置入口菜单 `尚未接入（占位）`、状态栏/标题栏占位通知、设置占位页「此页面尚未实现 / 已在分类树中占位 / （尚未实现）」、设置帮助「设置文档尚未接入（占位）」、Database/Python/Rust/CMake/GitHub/工程树面板占位 hint、编辑器空态提示「编辑器占位…」）。本轮第一片后降至 **24 处**（菜单占位行 2 处已清）。

### 0.1 旧总账逐项判决

| 旧条目 | 旧状态 | 返工判决 | 打回原因（实拍/扫描证据） | 参考证据 | 验收标准 |
| --- | --- | --- | --- | --- | --- |
| IDEA-THM-01 暗色令牌 | 完成 | **返工** | 仅单元令牌断言，无实拍；Home 渐变中心色实拍不符（`#365439` vs 实测 `#48314A`，已修部分） | `user-idea-home-20261220.png`、ManyIslandsDark 2026.3.3 JSON | 主窗/Home/设置/各面板暗色逐区取色 = 主题值；已修 Home 中心色并重钉测试 |
| IDEA-THM-02 亮色令牌 | 完成 | **返工** | 无亮色桌面实拍，未与 IDEA 亮色主题对照 | `ManyIslandsLight.theme.json` + 实机切换截图 | 亮色实拍逐区取色 |
| IDEA-THM-03 图标主题 | 完成 | **返工** | 仅断言暗/亮字节不同；菜单/面板实际图标缺项（文件菜单原先无图标） | expui 资产表、native 截图 | 可见区域图标齐备且与主题/实拍一致 |
| IDEA-THM-04 组件九态 | 完成 | **返工** | 令牌解析断言，无实拍状态证据 | IDEA 组件截图/主题 | 九态实拍/交互证据 |
| IDEA-THM-05 字体/字号 | 完成 | **返工** | 仅断言字体名/常量，未验实拍墨迹尺寸 | native 菜单/标题栏测量 | 字号/基线/行高逐区实测 |
| IDEA-SHELL-01 标题栏汉堡态 | 完成 | **返工** | 旧截图与实拍有偏差；占位通知/下拉占位项仍在（`dropdown.rs` 2 处、`host/root.rs` 5 处、`ide_frame` 1 处） | `user-9c8b5e67.png`、`R0-main.png` | 控件/背景/状态逐项实拍，零占位文案 |
| IDEA-SHELL-02 标题栏合并态 | 完成 | **未开始（打回）** | 视图模式入口是占位 toast「视图模式尚未接入（占位）」，合并态用户不可达；无实拍 | IDEA `MainMenuWithButton.kt`/`IdeJMenuBar.kt` | 真实入口切换 + 合并态实拍对照 |
| IDEA-SHELL-03 Home 态 | 完成 | **返工** | 仅有几何断言；Home 渐变/标题栏高度（43 vs 40）未对照 2026.3 实机 | `user-idea-home-20261220.png` | Home 可启动实拍逐像素对照 |
| IDEA-SHELL-04 汉堡展开菜单 | 完成 | **返工 → 部分完成** | R0 实拍：11 组只显示「（成员待抄）」占位行；展开态保留新建会话把 `dev` 截成 `v`；弹出菜单 175 宽/截断/无图标快捷键 | `user-exp-native.png` | 见 R2-01/R2-02/R2-03（已完成主缺陷；动态子菜单/未接线动作仍需继续） |
| IDEA-SHELL-05 竖条 | 完成 | **返工** | 仅几何断言；R0 实拍右竖条图标贴右缘被裁切，溢出/禁用无实拍 | IDEA 竖条实拍 | 逐按钮实拍与更多菜单 |
| IDEA-SHELL-06 工具窗外框 | 完成 | **返工** | 面板内仍为占位 hint（Database/Python/Rust/CMake/GitHub/工程树）且无实拍逐窗核对 | IDEA 各工具窗实拍 | 全部工具窗实拍、无占位文案 |
| IDEA-SHELL-07 工具窗标题/标签 | 完成 | **返工** | 仅交互断言，无实拍；⋮ 更多菜单未验证（R0 点击无弹层/或受焦点影响，待复验） | IDEA ToolWindowHeader 实拍/源码 | 标题/标签/更多/隐藏逐项实拍 |
| IDEA-SHELL-08 编辑器外框 | 完成 | **返工** | 无固定/预览/溢出/通知横幅实拍；空态提示含「编辑器占位」 | IDEA 编辑器实拍 | 标签/外框/横幅实拍 |
| IDEA-SHELL-09 状态栏 | 完成 | **返工** | 无实拍对照；点击项走「占位通知」；右侧产品项/任务区需实测 | IDEA 状态栏实拍 | 左右项/交互/颜色实拍 |
| IDEA-SHELL-10 窗口三键 | 完成 | **返工** | 无实拍；窗口按钮与 native 位置差（本片已确认相对右缘一致，但仍需 hover/最大化实拍） | `user-exp-native.png` | 三态实拍 |
| IDEA-SHELL-11~14 对话框/通知/右键/命令面板 | 完成 | **返工** | 无实拍证据；仅测试断言 | IDEA Dialog/Notification/Popup 实拍 | 逐状态实拍与像素对照 |
| IDEA-SHELL-15 设置窗口外观 | 完成 | **返工** | R0 实拍：1040×700 可开，但无 IDEA 设置实拍对照；整体圆角/标题栏/侧栏/页脚未逐像素复核；内部页面大面积占位 | IDEA 设置实拍 + 2026.3 主题 | R3 全面返工 |
| IDEA-INT-01~06 基础交互 | 完成 | **返工** | 多处点击落到占位通知（ide_frame/status_bar/entry_menu）；需要按真实动作/禁用态逐项复验 | 源码 + 实拍 | 无假按钮/占位通知 |
| IDEA-SET-run/debug/test/appearance/keymap/plugins/advanced 等已接通页 | 完成 | **返工** | 仅 1 页（运行配置）有旧桌面截图；其余无实拍；未对照 IDEA 选项全集；help 为占位 toast | IDEA 设置实拍/Configurable 源码 | 每页选项/控件/校验/持久化 + 实拍 |
| IDEA-SET-* 171 个占位叶页（含 backup-sync） | 完成 | **未开始（打回）** | 页面正文为「此页面尚未实现 / 已在分类树中占位」+ 禁用按钮，属占位页；用户要求真实选项/控件/持久化 | IDEA 设置各页实拍/Configurable 源码 | 禁止占位页；逐页真实控件与持久化 |
| IDEA-SET-group.* / 目录节点 | 完成 | **返工** | 目录 213 节点来自 IU/OSS 混合抓取，需按 Community 2026.3 实机树复核（含重复/不属 Community 的项） | IDEA 设置窗实拍 + jar 目录 | 目录树逐项实拍一致 |
| IDEA-SET-BHV-01~09 通用行为 | 完成 | **返工** | 仅单测断言；无桌面实拍/像素证据；帮助占位、占位页空态不符合要求 | IDEA 设置行为实拍 | 每行为实拍 + 测试 |
| 旧 P2 深耦合项 | 不做 | **不做（维持）** | 编辑器文本内核/LSP/DAP/Diff/VCS 算法/Extension Host 协议不改；但外层 UI 不得缺项或显示占位文字 | — | 见 §5 |

---

## 1. 返工条目（R 系列）

| ID | 区域/状态 | 优先级 | 当前状态 | 参考证据 | 修改文件/提交 | 验收证据与结论 |
| --- | --- | --- | --- | --- | --- | --- |
| **R2-01** | 12 组顶部菜单按 IDEA Community 真实目录补齐；清除「（成员待抄）」与 `unverified:` 占位行 | P0 | **完成** | `.scratch/user-exp-native.png`、IDEA OSS jars action XML + `keymaps/$default.xml` + zh 语言包 | `crates/keyide-product-idea/src/menu_data.rs`（新，1181 行生成数据 512 唯一动作/552 出现）、`action_catalog.rs`、`lib.rs`、`icon_table.rs` + 13 个 expui 图标、`tools/extract-menu-icons.py`、`crates/keyide-ui/src/actions/{expanded_menu,kernel,tree,carrier}.rs`、测试 8 个文件；提交 `d93ac6f` | 实拍 `.scratch/ui-parity-rework/R2-01-after.png`（12 组齐全：Git(G) 恢复显示；零「待抄」）；测量表 §3.4；测试：`every_file_menu_row_carries_its_measured_text` 改钉 native 20 行文案（含「关闭项目(J)」「设置(T)…」「本地历史记录(H)」「修复 IDE\n使缓存失效…」）、`ids_are_unique_across_the_whole_table` 531/546、`file_menu_groups_are_all_popup_submenus`、`candidates_flatten...` 531 候选；全量 1014 passed |
| **R2-02** | 汉堡展开态菜单条/右簇：隐藏新建会话、让出菜单条、修复 `dev` 被截断 | P0 | **完成** | native 实拍右簇相对客户区位置（§3.2） | `crates/keyide-ui/src/chrome/title_bar.rs`（`right_cluster(..., expanded)`）；`d93ac6f` | 实拍 `R2-01-after.png`：`dev ▾ / Run keyide ▾ / 图标 / ⋮` 在 60% 遮罩下完整可见，无 `v` 残片，搜索/设置/窗口三键相对右缘与 native 一致；单测 `expanded_menu_overlay_geometry_and_escape_close_restores_toolbar` 通过 |
| **R2-03** | 顶部弹出菜单像素级自绘（宽 257、顶 39、底 626、行高 26、分隔 3、上下 5、文本 77、图标槽 16+gap 5、右距 16、快捷键/子菜单箭头、两行项、二级子菜单、Esc/外点/点击外部关闭、键盘导航） | P0 | **完成（余项并入 R2-07）** | `user-exp-native.png` 测量表 §3.3；IDEA `ActionMenu.kt`/`DarculaMenuItemBorder.java` | `crates/keyide-ui/src/actions/expanded_menu.rs`（重写）；`src/tests/action/expanded_menu_tests.rs`；`179731d` | 实拍 `R2-01-after.png` + 几何测试；余项动态子菜单（文件菜单新建/最近项目/新建项目设置/另存为模板/行分隔符均有真实子项；外观主菜单模式子菜单 live ToggleViewMode）、键盘自动化（Down/Up/Right/Left/Enter/Space/Esc 多级路径）、禁用态（点击不关闭不派发）全部并入 R2-07 测试与实拍 |
| **R2-04** | Home 标题栏渐变中心色对齐 IDEA 2026.3 实机 | P0 | **返工（待桌面复验）** | `user-idea-home-20261220.png` 逐像素拟合（center `#48314A`, left 96/97, right 600, fade 300, v 0.85；平均误差 ≈1.0/255） | `assets/themes/idea-islands-dark.json`（gradient-9/注释）、`src/gradient.rs`、`src/theme/{mod,resolve}.rs`；提交 `7fffd44` | 单元像素测试 `the_home_gradient_lands_on_the_measured_pixels` 用实拍逐点值并通过；主题解析断言 0x48_31_4a；keyide Home 态桌面实拍未取得（待可达后补），故不标完成 |
| **R2-05** | 清除非设置类用户可见占位文案：标题栏下拉 2 处、host/root 5 处、ide_frame 占位通知、状态栏占位点击、设置入口菜单「视图模式…（占位）」/「自定义主工具栏」、Database/Python/Rust/CMake/GitHub/工程树面板占位 hint、编辑器空态「编辑器占位」 | P0 | **完成（非设置部分）** | 扫描命中（R0 26 处 → R2-01 后 24 → 本片后 9，其中 5 处在设置 UI 归 R3）；IDEA 原生空态/禁用态规范 | `crates/keyide-ui/src/chrome/title_bar/{widgets,dropdown}.rs`、`host/root.rs`、`chrome/status_bar.rs`、`actions/builtin.rs`、`workbench/ide_frame/mod.rs`、`panels/{placeholder,editor/mod}.rs`、`crates/keyide-product-idea/src/{placeholders,settings_entry_menu/mod}.rs`、插件 `keyide-plugin-{cmake,platform,vcs-github}`；提交 `e91e302` | 实拍 `R2-05-main.png`（新建会话整组 0.4 禁用态、不派发占位通知）、`R2-05-settings-entry.png`（7 项全真实路由，无自定义主工具栏）；单测改写：`hamburger_controls_dispatch_real_actions_and_new_chat_is_inert`、`status_bar_items_dispatch_real_toolwindow_and_build_actions`（构建状态+Cargo Check 两处 focus:build）、`settings_entry_menu_view_mode_item_dispatches_and_closes_menu`、`product_placeholder_tool_windows_keep_idea_copy_icons_and_right_rail_orders`（hint=未配置数据源/未配置 Python 解释器/未找到 Cargo 项目，禁含占位/尚未接入）；工具窗空态改居中 13 半粗标题+12 弱化说明。注：面板空态实拍待 R4-02 逐窗确认 |
| **R2-06** | 视图模式入口真实化（汉堡态 ↔ 合并到主工具栏）与合并态菜单条/弹出菜单实拍复核 | P0 | **完成** | IDEA `ShowMode.kt`/`MainMenuWithButton.kt`；旧账 SHELL-02 无实拍；历史合并态实拍 `.scratch/user-a8587ef0.png`（1869 宽 strip） | `actions/builtin.rs`（`ToggleViewModeAction`）、`actions/expanded_menu.rs`（`MenuBarVariant::{Overlay,Merged}` + `new_merged` 常驻菜单条）、`chrome/title_bar.rs`（合并态挂自绘菜单条；展开/合并态隐藏新建会话让出宽度）、`workbench/ide_frame/mod.rs`（`view_mode` 字段 + `view-mode` SettingsStore 持久化）、`settings_entry_menu/mod.rs`；测试 `view_mode_toggles_between_hamburger_and_merged_and_persists`；`e91e302` | 实拍 `R2-05-settings-entry.png`（入口菜单 7 项）、`R2-06-merged.png`（旧 gpui-kit AppMenuBar 缺陷：窗口/帮助被裁、dev 紧贴 Git(G)）→ `R2-06-merged-after.png`（12 组标题完整 + dev/Run keyide/图标/搜索/设置/窗口三键，无挤压）、`R2-06-merged-edit-popup.png`（合并态点编辑(E) 弹自绘 257 宽菜单，编辑菜单 30+ 行可滚动）、`R2-06-back-hamburger.png`（再切回汉堡态，☰ 恢复）；持久化单测通过。注：合并态窄窗隐藏新建会话（原生 1869 宽 strip 可见），未实现 MainMenuWithButton 的“溢出标题收进 › 按钮” |
| **R2-07** | 顶部菜单层级/二级多级子菜单/去扁平返工（View/Git 对齐参考 + 任意层级递归子菜单 + 翻转/限高滚动） | P0 | **完成** | `.scratch/idea-ref/git-menu-clion.png`（CLion Git 菜单 22 行一级/分隔线 y=176,231,338,393,500,607/行高 26）、`.scratch/idea-ref/view-menu-idea-vs-keyide.png` 右（IDEA Community 2026.3 View 一级 12 行省略 Home 态）、`_ref/intellij-community` `PlatformActions.xml`、OSS `vcs-git.jar!/META-INF/plugin.xml` `Git.MainMenu` 等组 | `crates/keyide-product-idea/src/menu_data.rs`（新递归树：View 16 行可选行+5 分隔；Git 23 行+6 分隔；全 12 组 512 item 出现/507 唯一/54 子菜单/107 分隔；子菜单带 `icon`/`dynamic`）、`action_catalog.rs`（`ToolWindowsGroup` 运行期注入、`ToggleViewMode` live、子菜单 icon 透传）、`icon_table.rs` + 18 个 Git expui 图标（`tools/extract-menu-icons.py` 扩展读 OSS `intellij.vcs.*.jar`）、`crates/keyide-ui/src/actions/{expanded_menu,kernel,tree}.rs`（path 栈递归多级子菜单、右侧翻转/底部上移/限高滚动、Left/Esc 逐级返回、Up/Down/Right/Enter/Space、禁用行不关闭、关闭归还焦点）；提交 `179731d` | 实拍：`R2-07-file.png`、`R2-07-view.png`（popup x146..402 w257 / y39..481 h443 / 分隔 98,283,390,419,448）、`R2-07-view-toolwindows-sub.png`（子菜单 x401..657 w257 / y45..475 h431 = 14 工具窗+分隔+恢复默认布局，来自运行期注册表）、`R2-07-view-appearance-sub.png`（21 行外观子菜单）、`R2-07-git.png`（popup x514..770 w257 / y39..666 h628 / 分隔 176,231,338,393,500,633，前 5 条与 CLion 参考逐像素一致；末段多一行必需的「浏览 VCS 仓库」+26px；宽 257 沿用 IDEA native 实测而 CLion 图为 225）、`R2-07-git-github-sub.png`（x769..1025 w257 / y528 起，锚定父项右缘-2）、`R2-07-git-branches-sub.png`（y233）、`R2-07-git-patch-sub.png`（y421）、`R2-07-git-selected-sub.png`（y473，10 行全列）、`R2-07-settings-entry.png`、`R2-07-merged.png`、`R2-07-merged-git.png`、`R2-07-merged-edit.png`、`R2-07-merged-navigate.png`（在文件中导航 ›）、`R2-07-merged-code.png`（代码补全/分析代码/折叠 › 三级数据）；命令面板可见 `切换主菜单视图模式 视图(V) | 外观(A) | 主菜单模式(M)` 证明层级进入搜索。测试：`menu_tree_tests.rs` 5 条（View 紧凑结构/Git 标准结构/12 组递归无空静态子菜单与计数/负向平铺 fixture/运行期工具窗口子菜单填充）；`expanded_menu_tests.rs` 新增 4 条（三级 fixture hover/禁用/外点关闭、键盘 Down/Right/Up/Enter/Space/Esc/Left 逐级、40 行长菜单限高 653 滚动、关闭后焦点归还重开汉堡）；`expanded_menu.rs` 3 条布局几何单测（根限高/子菜单翻转上移/三级锚定）。全量 1028 passed / 5 ignored / 0 failed。注：Git/View 中未接线动作仍按 IDEA 一致禁用态 Stub（真亮色需深层后端接通） |
| **R3-01** | 设置窗口外观：按 IDEA 2026.3 Settings 实拍逐像素对齐窗口尺寸、标题栏、侧栏树、搜索、页头面包屑与后退/前进/pin、页脚按钮/帮助/字体/颜色/间距 | P0 | **完成（外壳；残余：隐藏式滚动条/行右项目范围图标/pin 默认态底色；页面内容对齐归 R3-04）** | IDEA Community 2026.3 Settings 实拍 `.scratch/idea-ref/settings/{idea-settings-overview,idea-settings-search-http,idea-settings-keymap,idea-settings-editor-general,probe-git,probe-plugins,probe-backup,idea-settings-advanced,idea-settings-notifications,idea-settings-cmake,idea-settings-pin-state,idea-settings-repinned2}.png`（外框 900×700 @486,190，客户区 884×692，pinned 态 40px 标题栏仅 X） | `crates/keyide-ui/src/settings/ui/{chrome,sidebar,render,mod,actions,icons}.rs`、`crates/keyide-ui/src/design/tokens.rs`、`crates/keyide-product-idea/assets/themes/idea-islands-{dark,light}.json`、`crates/keyide-product-idea/src/theme/{mod,resolve}.rs`、`src/tests/settings/tests.rs`；提交 `74d76a1` | 实拍 `.scratch/ui-parity-rework/R3-01-settings-after.png`、`R3-01-compare.png`（左 IDEA/右 keyide）；测量表 §10：客户区 884×692 一致；搜索框 (8,50)-(246,77) 逐像素一致；侧栏分隔 x255、页脚顶线 y641、OK 盒 (629,653)-(700,680) 逐像素一致；树行高 25、选中条 x0..254 #2A4371、根文本 x40/子 x50；帮助圆环 (15,656)-(36,677) vs (15,656)-(37,678)；1px 级差异为字形/CJK 字体度量；新增 `the_shipped_theme_lands_on_the_measured_settings_window` 钉死 884×692/256/#191A1C/#2A4371/#3871E1/#D1D3D9/#4C4F56；全量 1030 passed / 5 ignored |
| **R3-02** | 设置分类树按 IDEA Community 2026.3 实机全量复核（去伪/去重/剔除 Ultimate 独有，补齐缺失分组/页面/图标/顺序/标题/搜索关键词） | P0 | **完成（余项 `c1db3d0`）** | IDEA Settings 实拍 `.scratch/idea-ref/settings/{idea-settings-overview,probe-git,probe-plugins,idea-settings-search-http,idea-settings-cmake}.png`、OSS 插件目录与 `idea-configurables.json` | `crates/keyide-product-idea/src/settings_catalog/{mod,catalog_ide,catalog_build,catalog_language,catalog_tools}.rs`、`crates/keyide-ui/src/design/tokens.rs`、`crates/keyide-ui/src/settings/ui/{mod,sidebar}.rs`、`crates/keyide-product-idea/assets/themes/idea-islands-{dark,light}.json`、`crates/keyide-product-idea/src/theme/{mod,resolve}.rs`、`src/tests/settings/{mod,tests,r3_05_tests}.rs`；提交 `029c072`、`e4fd18e`、`c1db3d0` | 实拍 `.scratch/ui-parity-rework/R3-02-after.png`（行右范围图标 9×9 @ x229..237、#6F737A）与 `R3-02-after-expanded.png`（展开外观与行为后 33 行溢出：滑块 x246..252 y90..456、实拍色 #3D3E3F = #80808059 叠 #191A1C）；测量表 §12/§13：目录 144 节点/124 叶/20 组（其中 15 叶为 Java 生态，逐页总账标不做），顺序与 Community 实机一致；测试 `community_tree_prunes_unbundled_pages_and_keeps_observed_order`、改钉 `r3_05_scope_icons_keywords_dirty_markers_option_model_and_leave_confirm` 9×9 断言、`the_shipped_theme_lands_on_the_measured_settings_window` 增钉 scope_icon/scrollbar_thumb；全量 1091 passed / 5 ignored。页面内容逐页对齐不再挂在 R3-02，转入 `docs/2026-12-21-settings-pages-parity-ledger.md` |
| **R3-03** | 全部 171 个占位叶页替换为真实选项控件（复选框/单选/下拉/文本/数字/路径/表格/按钮/链接）与默认值/说明/校验/启用禁用/持久化；禁止「尚未实现」占位 | P0 | **进行中（代码/测试：占位页清零 + `e4fd18e` 清理 `spec.rs` 88 个已裁剪页残臂、新增 33 页真实选项；目录 116 个通用叶页 355 选项；余项：既有 85 页逐页对照 IDEA 原选项全集与已有实拍页细化、桌面实拍）** | IDEA Configurable 源码 + .properties + 实机页面（未取得 IDEA Settings 实机参考截图） | `crates/keyide-product-idea/src/settings_pages/{spec,generic}.rs`（新）、`settings_pages/mod.rs`（注册 raw schema/Apply/Reset/Discard/事件刷新）、`crates/keyide-ui/src/settings/ui/{content,actions}.rs`（删占位页/帮助真实说明）、`src/tests/settings/tests.rs`；提交 `c3f1517` | 实拍 `R3-settings-search.png`（HTTP 代理真实页：分类路径/标题/说明 + 单选组/文本/数字/复选 + 恢复已保存的值）、`R3-settings-run.png`；扫描 `TOTAL 5`（可见占位 0：5 处=内部日志/expect 3 + 测试断言 2）。测试 `every_leaf_page_renders_real_generic_controls_without_placeholder`：172 个 Placeholder 叶页全部由通用真实页渲染、每页 >=1 分组/>=2 选项、总计 500 个选项，逐页断言每个选项都有 bool/choice/input 控件；`generic_leaf_page_bool_choice_input_validate_apply_persist_and_reset`：越界输入校验拒绝并定位页、修正+切换单选/复选后 Apply 写盘 `idea.settings.*`、恢复已保存值清脏、重开窗口读回持久化值；帮助按钮返回当前页真实说明。余项：部分语言/工具/构建页采用分组合规模板而非逐页 IDEA 原选项全集；逐页对照 IDEA Configurable 源码清单与控件类型/默认值/校验规则仍待逐页复核；172 叶页比旧账 171 多 backup-sync 等（旧账数字口径待 R3-02 复核） |
| **R3-04** | 已接通页（外观/键位/插件/高级设置/运行配置/调试适配器/测试命令/语言服务器/插件 schema）控件与选项对齐 IDEA 并逐页实拍 | P0 | **未开始** | IDEA 设置实机/源码 | `settings_pages/{appearance,keymap,plugins_page,operations_page,plugin_page,language_servers,forms,drafts}.rs` | 每页实拍 + 校验/Apply/Reset/Cancel |
| **R3-05** | 设置通用行为 BHV-01~09 实拍复验（加载/搜索/脏标记/校验/作用域/离开确认/取消/导航/亮暗） | P1 | **进行中（自动化 BHV 测试 `e4fd18e`：关键词搜索/选项模型/范围图标/脏标记/重置/离开确认取消与放弃；余项：逐项实拍）** | IDEA 设置行为 | `settings/ui` + 测试 | 每项实拍+测试 |
| **R4-01** | 右竖条图标裁剪、左/右/底竖条按钮顺序/溢出菜单/禁用态实拍复核 | P0 | **未开始** | IDEA 竖条实拍 | `chrome/rail/*` | 实拍逐按钮 |
| **R4-02** | 工具窗标题/更多/隐藏/标签 + Database/Python/Rust/CMake/GitHub/工程树面板占位内容替换为 IDEA 原生空态/真实控件；⋮ 菜单弹出复验 | P0 | **未开始** | IDEA 工具窗实拍 | `panels/*`、插件面板 | 无占位文案，实拍 |
| **R4-03** | 编辑器外框（标签/固定/预览/溢出/分屏/空态/通知横幅）实拍 | P0 | **未开始** | IDEA 编辑器实拍 | `editor/*`、`panels/editor` | 实拍 |
| **R4-04** | 状态栏左右项/交互/颜色实拍与真实动作（去掉占位通知） | P0 | **未开始** | IDEA 状态栏实拍 | `chrome/status_bar.rs`、`host/root.rs` | 实拍 + 交互 |
| **R4-05** | 通知气泡/通知中心/Alert/确认/右键菜单/tooltip/命令面板实拍与像素核对 | P0 | **未开始** | IDEA 实拍 | 对应模块 | 实拍 |
| **R4-06** | 浅色主题全区域实拍（THM-02） | P0 | **未开始** | ManyIslandsLight + 实机 | 主题 JSON/组件 | 实拍 |
| **R5-01** | 最终截图审计索引、零可见占位扫描、全量门禁、总账/PLAN/checklist/NOTICE 收尾 | P0 | **未开始** | — | docs | 全部 P0/P1 完成或标 P2 |

---

## 2. 已修复缺陷对照（用户点名 → 本轮状态）

| 用户点名缺陷 | 现状 |
| --- | --- |
| 顶部菜单栏文字挤压/重叠（代码(C) 重构(R) 等） | 展开态 12 组标题墨迹位置与 native ±1px（测量表 §3.1）；主要可见错位来自「新建会话」把右簇挤入菜单条，已在 R2-02 修复（`dev` 不再被截断）。Merged 态与标题间隙 12→13 微调见 R2-06 |
| 工具窗出现「(成员待抄)」占位文字 | 菜单分支 `unverified:整组待抄` /「（成员待抄）」已删除（R2-01，扫描由 26→24，其余占位见 R2-05/R3-03/R4-02） |
| 窗口/菜单栏背景颜色不对 | Home 渐变中心色按 2026.3 实机改为 `#48314A`（R2-04，待桌面复验）；弹层底色/描边/文字/图标/快捷键色与主题一致（§4）；标题栏打开工程渐变仍为 `#664832`（与旧实拍一致，待 2026.3 打开工程态实拍复核） |
| 设置选项缺失/占位页 | 尚未修复：171 占位页仍在（R3-03 未开始）；R0 设置截图留档 |
| 其他漏抄/占位元素 | 24 处占位词待清（R2-05/R4），竖条裁剪/编辑器/状态栏等实拍待做（R4） |

---

## 3. 可见占位文字扫描（`scan_placeholders.py`）

- 2026-12-21 基线：**26 处**；R2-01 后：**24 处**；R2-05/06 后：**9 处**；R3-03 后：**5 处（可见占位 = 0）**（`TOTAL 5`）。
- 5 处构成（全部为非用户可见：内部日志/内部错误/测试断言）：
  - `src/app.rs:406`（`产品占位工具窗注册失败` 内部错误日志）、`src/plugins/mod.rs:89`（内部 expect 文案）、`crates/keyide-ui/src/actions/keymap.rs:236`（键位指向未实现动作错误日志）、`crates/keyide-product-idea/src/placeholders.rs:75-76`（测试断言）。
  - 原 5 处设置 UI 可见占位（`settings/ui/actions.rs` 帮助 toast、`settings/ui/content.rs` 占位页/禁用按钮）已在 R3-03 提交 `c3f1517` 删除；限制在 R3 结束时可见占位为 0 已提前达成。

## 4. 证据路径索引

- 参考：`.scratch/idea-ref/user-idea-home-20261220.png`（IDEA 2026.3 Home 实拍）、`.scratch/idea-ref/idea-home-20261221.png`（IDEA Home 2026-12-21 复采，1379×992）、`.scratch/idea-ref/ManyIslandsDark-from-idea-2026.3.theme.json`（本机 IDEA 主题真值）、`.scratch/user-exp-native.png`（IDEA 2026.3.1 中文汉堡展开+文件菜单实拍）、`.scratch/user-a8587ef0.png`（历史合并态标题栏 1869 宽 strip）
- R3 设置参考（2026-12-21 授权只读采集，`.scratch/idea-ref/settings/`）：`idea-settings-overview.png`（Appearance & Behavior > Appearance，884×692）、`idea-settings-search-http.png`（HTTP Proxy）、`idea-settings-keymap.png`、`idea-settings-editor-general.png`（Editor > General）、`probe-git.png`（Version Control > Git）、`probe-plugins.png`（Plugins）、`probe-backup.png`（Backup and Sync）、`idea-settings-advanced.png`（Advanced Settings）、`idea-settings-notifications.png`（Notifications）、`idea-settings-cmake.png`（搜索 CMake 无结果空态）、`idea-settings-terminal-page.png`、`idea-settings-pin-state.png`（unpinned 原生标题栏态）、`idea-settings-repinned2.png`、`crop-{sidebar-top,header,footer}.png`
- 采集工具（不入库）：`.scratch/ui-parity-rework/_tools/{idea_ref,hotkey}.py`（只读/键盘导航 IDEA 窗口，PrintWindow 抓客户区）
- R0 当前缺陷：`.scratch/ui-parity-rework/R0-main.png`、`R0-hamburger.png`、`R0-settings-entry.png`、`R0-settings.png`、`R0-gear.png`
- R2-01..03 实拍：`.scratch/ui-parity-rework/R2-01-after.png`、`R2-01-before-open.png`
- R2-05/06 实拍：`.scratch/ui-parity-rework/R2-05-main.png`、`R2-05-settings-entry.png`、`R2-06-merged.png`（旧合并态缺陷）、`R2-06-merged-after.png`、`R2-06-merged-edit-popup.png`、`R2-06-back-hamburger.png`、`R2-rail-right-zoom.png`（右竖条 5 枚图标完整，无裁剪）
- 量表/分析脚本 `.scratch/ui-parity-rework/_tools/{analyze_popup.py,extract_menus.py,gen_menu_data.py,count_entries.py,fit_home_gradient.py,scan_placeholders.py}`（不入库）
- 文档：`docs/2026-12-21-ui-pixel-parity-measurements.md`（本文件同目录）、`docs/2026-12-21-settings-pages-parity-ledger.md`（设置页逐页总账）
- R3-02 余项实拍：`.scratch/ui-parity-rework/R3-02-after.png`、`R3-02-after-expanded.png`

## 5. P2 深耦合边界（维持不改，仍要求外层 UI 真实/禁用/空态，无占位文案）

编辑器文本渲染内核；补全/重命名/重构算法内部；LSP/DAP/PSI 语义分析内部；Diff/Merge 算法；VCS/Git/CMake/构建执行/索引/搜索后端；Extension Host/进程协议；各语言领域运行时内部。外层以真实服务接口薄适配或 IDEA 一致禁用态+真实原因呈现；本账余项必须继续逐条消化。
