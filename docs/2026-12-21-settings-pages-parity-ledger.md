# 设置页逐页像素对齐总账（2026-12-21）

> 入口：`docs/2026-12-21-ui-pixel-parity-rework.md` R3-02/R3-03/R3-04。按 IDEA Community 2026.3 设置窗口左侧树深度优先显示顺序列出全部叶页（Java/Kotlin/Groovy/Maven/Gradle/Java 编译器/远程 Jar 仓库标“不做（非目标：Java 生态）”，跳过不实现）。
> 参考截图：`.scratch/idea-ref/settings/`；keyide 实拍：`.scratch/ui-parity-rework/settings/<page-id>/after.png`；测量表：`docs/2026-12-21-ui-pixel-parity-measurements.md`。
> 截图环境：Windows 1920×1080 @100%，IDEA Community 2026.3 Islands Dark（Settings 客户区 884×692），keyide 隔离配置 `%TEMP%\keyide-parity-cfg` + 临时工程，Settings 客户区 884×692。
> 执行口径（2026-12-21 更新）：暂停批量预采集；从 #4 起按树顺序逐页完成“读源码/规格 → 真实控件实现 → IDEA 参考 + keyide 实拍 → 自动 diff → 修最大差异复测 → 逐页测试 → 更新本账 → 代码/文档分开提交”，未完成前不写成待复验/完成、不跳页；Java 生态页保持不做。

## 状态汇总

- 总叶页：124；非 Java 页：109；Java 生态页：15（不做）。
- 状态口径：未开始 / 进行中 / 待复验 / 完成 / 不做 / 阻塞；“完成”必须同时具备 IDEA 参考截图、keyide 实拍、逐项差异表、测试与提交 hash。

## 逐页清单（按设置树显示顺序）

| # | 页面 id | 树路径 | 标题 | 作用域 | IDEA 参考截图 | keyide 实拍 | 像素/测量差异 | 状态 | 测试名 | 提交 hash |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `look-feel` | 外观与行为 > 外观 | 外观 | 应用 | `.scratch/idea-ref/settings/look-feel.png` | `.scratch/ui-parity-rework/settings/look-feel/{before,after,after-light,compare}.png` | 见测量表 §14：主题/配色/字体/字号/主菜单/按钮盒与双列复选框行位 0 差，横向 583px/纵向 302px 滚动条一致；1px 偏移、齿轮 CJK 宽度、中文单行说明为允许差。运行时未接线：同步系统/工具窗口背景/自定义字体/紧凑模式/完整路径/项目颜色/保持弹窗/主菜单模式/Alt 拖放/平滑滚动/助记符/菜单图标/树视图/工具窗口/演示缩放/抗锯齿/背景图像仅持久化；图标主题与语言经直接 API | 完成 | `appearance_page_switches_theme_icon_syntax_language_and_reflows_text`、`appearance_page_matches_measured_layout_geometry` | `ed1724a` |
| 2 | `accessibility` | 外观与行为 > 可访问性 | 可访问性 | 应用 | `.scratch/idea-ref/settings/{accessibility,accessibility-bottom,accessibility-bottom2}.png` | `.scratch/ui-parity-rework/settings/accessibility/{before,after,compare}.png` | 见测量表 §15：页宽 582、6 组 19 声音信号与可见控件坐标 0 差（列 296/320、扬声器列 530、组行/子行 454/483…行距 29）、纵向 289px 滑块一致；1px 纵向偏移/2px glyph/CJK 文案宽度为允许差；内容差 7.51%。运行时未接线：缩放/对比度/色觉校准/屏幕阅读器/播报/声音信号触发仅持久化 | 完成 | `accessibility_page_controls_defaults_linkage_apply_persist_and_reset`、`accessibility_page_matches_measured_layout_geometry` | `c58da85` |
| 3 | `menus-toolbars` | 外观与行为 > 菜单与工具栏 | 菜单与工具栏 | 应用 | `.scratch/idea-ref/settings/menus-toolbars.png`、`menus-toolbars-bottom.png` | `.scratch/ui-parity-rework/settings/menus-toolbars/{after,compare}.png`、`diff.json` | 见测量表 §16：工具栏 Add (275,88) 72×28、搜索框 (571,88) 294×28、列表盒 (272,124) 596×501、行高 24/选中条 (285,129) 570×24、内部 7px 滑块 x858..864 y128..546（长 419 vs 420）；content 差 7.90%（CJK 文案宽度+图标 glyph 近似）。运行时未接线：自定义菜单/工具栏尚未驱动主窗菜单与竖条 | 完成 | `menus_toolbars_page_tree_customize_apply_persist_and_restore`、`menus_toolbars_page_matches_measured_layout_geometry` | `b58f536` |
| 4 | `system-settings.updates` | 外观与行为 > 系统设置 > 更新 | 更新 | 应用 | `.scratch/idea-ref/settings/system-settings.updates.png` | `.scratch/ui-parity-rework/settings/system-settings.updates/{after,compare}.png`、`diff.json` | 见测量表 §18：版本行 y88、6 复选框 x272/x296 行位 y122/151/180/303/332/361、说明 x320、按钮 (272,255) 147×28 + 上次检查 x436、分隔线 y404 x272..867 #33353B、推荐图标 (272,417) 40×40 + 三行文案 y420/440/457 全部 0 差；content 差 7.29%，剩余为英文参考 vs 中文文案字形/宽度与动态版本/时间文本。运行时：检查更新已接 `UpdaterService::check_now`；频道选择（EAP 锁定态）、忽略更新管理、JDK 自动清理尚未接线 | 完成 | `updates_page_controls_defaults_apply_persist_and_reset`、`updates_page_matches_measured_layout_geometry` | `39088a3` |
| 5 | `system-settings.privacy` | 外观与行为 > 系统设置 > 数据共享 | 数据共享 | 应用 | `.scratch/idea-ref/settings/system-settings.privacy.png` | `.scratch/ui-parity-rework/settings/system-settings.privacy/{after,compare}.png`、`diff.json` | 见测量表 §19：说明 2 行槽位 y94/109、分组标题线 y164 x..867、三项同意复选盒 (296,y) y184/399/483、注释列 x320 宽 420 行高 15 与 3 段/1 段/2 段段落 13px 间隔、4 处可点击真实链接全部 0 偏移；content 差 14.35%（文本密集页 24 行正文：IDEA ClearType 子像素 AA vs keyide 灰度 AA 的逐字形栅格差 + consents.json 英文原文/Segoe UI 与中文 IdeBundle 说明；控件/段落/行位 0 差）。运行时：仅持久化三项同意（ai_data_collection/eap_feedback/eap_usage_statistics），未上报遥测 | 完成 | `privacy_page_controls_defaults_links_apply_persist_and_reset`、`privacy_page_matches_measured_layout_geometry` | `301a692` |
| 6 | `system-settings.date-format` | 外观与行为 > 系统设置 > 日期格式 | 日期格式 | 应用 | `.scratch/idea-ref/settings/system-settings.date-format.png` | `.scratch/ui-parity-rework/settings/system-settings.date-format/{after,compare}.png`、`diff.json` | 见测量表 §20：覆盖复选框 (272,85)、日期文本框 (375,114) 176×28 禁用态边 #33353B/字 #4C4F56、24 小时禁用已选 (296,154) #393B40/#6F737A、预览 x296 y183（31 12月 2100 23:59）、美化复选框 (272,218)、斜体说明 x296 y241 全部 0 偏移；content 差 2.39%。运行时：模式/24 小时/美化/覆盖仅持久化并驱动本页预览，未接入全局日期渲染 | 完成 | `date_format_page_controls_defaults_linkage_validation_apply_persist_and_reset`、`date_format_page_matches_measured_layout_geometry` | `8725bee` |
| 7 | `system-settings.language-region` | 外观与行为 > 系统设置 > 语言和区域 | 语言和区域 | 应用 | `.scratch/idea-ref/settings/system-settings.language-region.png` | `.scratch/ui-parity-rework/settings/system-settings.language-region/{after,compare}.png`、`diff.json` | 见测量表 §21：两行 213×28 下拉 (338,85)/(338,125) 背景 #26282C/边 #40434A/chevron、标签 x272、重启提示 x565 y95、区域 3 行注释 x338 y162/177/192 + 蓝色文档外链全部 0 偏移；content 差 2.83%。运行时：语言经 appearance API 立即生效并持久化，区域 raw key 持久化；未接入区域级 URL/许可映射与重启对话框 | 完成 | `language_region_page_controls_dropdowns_apply_persist_and_reset`、`language_region_page_matches_measured_layout_geometry` | `57be612` |
| 8 | `system-settings.certificates` | 外观与行为 > 系统设置 > 服务器证书 | 服务器证书 | 应用 | `.scratch/idea-ref/settings/system-settings.certificates.png` | `.scratch/ui-parity-rework/settings/system-settings.certificates/{after,compare}.png`、`diff.json` | 见测量表 §22：接受非可信证书复选框 (272,85)、接受的证书标签 x272 y117、边框盒 (272,137) 596×120 边框/分隔线 y162 #26282C、+ 图标 (285,149) #C3C5CB、− 图标 (311,149) #5A5A5A、空态「无证书」y192、详情空态「未选择任何证书」y445 全部 0 偏移；content 差 1.25%。运行时：添加对话框用路径输入替代原生文件选择器，仅校验扩展名/文件存在/可读非空/重复，未解析 X.509 主体/CN 与真实信任库 | 完成 | `certificates_page_controls_dialog_add_remove_apply_persist_and_reset`、`certificates_page_matches_measured_layout_geometry` | `a8c6e34` |
| 9 | `system-settings.http-proxy` | 外观与行为 > 系统设置 > HTTP 代理 | HTTP 代理 | 应用 | `.scratch/idea-ref/settings/system-settings.http-proxy.png` | `.scratch/ui-parity-rework/settings/system-settings.http-proxy/{after,manual-dialog,compare}.png`、`diff.json` | 见测量表 §23：10 条默认/模式单选/18px 圆钮、PAC 复选 (296,154) 16×16、PAC URL 框 (532,149) 322×28、清除密码按钮 (296,212) 124×28、手动 HTTP/SOCKS、例外主机展开箭头 (831,397) 14×14、登录/密码/记住框、检查连接 (272,589) 132×28 均与参考 0 偏移；中文最长标签列宽自适应 130 使主机/端口/例外字段列整体右移 45px（x=426，宽 428，右边仍 x=854，避免字标被遮挡），端口 spinner 文本/实心三角 (500,358)/(500,366) 与参考 +45 对齐；content 差 4.85%（CJK 文案宽度/字体栅格 + 字段列右移）。运行时未接线：系统代理设置链接仅提示 URI、检查连接为同步 TCP 可达性探测（无 URL 输入/HTTP 请求）、记住密码仅控制 CredentialStore 落库、代理配置未注入网络客户端 | 完成 | `http_proxy_page_controls_modes_validation_apply_persist_and_reset`、`http_proxy_exceptions_dialog_remember_credentials_and_edge_validation`、`http_proxy_page_matches_measured_layout_geometry` | `d929c0c` |
| 10 | `system-settings.passwords` | 外观与行为 > 系统设置 > 密码 | 密码 | 应用 | `.scratch/idea-ref/settings/system-settings.passwords.png`（重采；旧批次误存为 HTTP 代理图） | `.scratch/ui-parity-rework/settings/system-settings.passwords/{after,menu,browse-dialog,compare}.png`、`diff.json` | 见测量表 §24：保存密码标签 x272 y88；两枚 18px 圆钮中心 (303.5,117.5)/(303.5,226.5)、Visual 与参考 0 偏移；数据库框 (384,139) 456×28、文件夹图标墨迹 (817,147)-(830,158)、齿轮+角标墨迹 (850,146)-(865,161)、PGP 复选框 (320,185) 16×16、下拉框 (709,179) 159×28 + chevron 墨迹 (850,192)-(857,195) 全部 0 偏移；content 差 2.81%（中文文案与动态配置路径文本差异）。运行时未接线：KeePass 数据库未读写/加解密，齿轮菜单三项提示后端不可用；PGP 密钥列表为空仅提示；不保存模式仅持久化 provider | 完成 | `passwords_page_controls_providers_linkage_validation_apply_persist_and_reset`、`passwords_page_matches_measured_layout_geometry` | `8e35198` |
| 11 | `system-settings.elevation` | 外观与行为 > 系统设置 > 进程提升 | 进程提升 | 应用 | `.scratch/idea-ref/settings/system-settings.elevation.png`（空态证据） | `.scratch/ui-parity-rework/settings/system-settings.elevation/after.png` | 阻塞：本机 IDEA Community 2026.3 设置树/搜索无该页，参考截图为空态 Select configuration element in the tree to edit its settings（内容密度 412）；keyide 通用页可渲染但不折算完成 | 阻塞 | — | — |
| 12 | `system-settings.trusted-hosts` | 外观与行为 > 系统设置 > 可信主机 | 可信主机 | 应用 | `.scratch/idea-ref/settings/system-settings.trusted-hosts.png`（空态证据） | `.scratch/ui-parity-rework/settings/system-settings.trusted-hosts/after.png` | 阻塞：本机 IDEA Community 2026.3 设置树/搜索无该页，参考截图为空态 Select configuration element in the tree to edit its settings（内容密度 412）；keyide 通用页可渲染但不折算完成 | 阻塞 | — | — |
| 13 | `file-colors` | 外观与行为 > 文件颜色 | 文件颜色 | 应用 | `.scratch/idea-ref/settings/file-colors.png` | `.scratch/ui-parity-rework/settings/file-colors/{after,color-menu,compare}.png`、`diff.json` | 见测量表 §25：三复选框 y85（中文流式布局第 2/3 项右移防重叠）、表格 (272,114) 596×444 边框/工具栏分隔/表头列分隔 #26282C 0 偏移；工具栏 +/−/↑/↓ 图标与参考同高宽；颜色单元格 (471,165)/(471,193) 198×28 底色 #291F1C/#1C261C 与参考一致；表头作用域/颜色/通过 VCS 共享与 ? 图标 (787,145)-(800,158) 0 偏移；VCS 复选 (674,171)/(674,199) 16×16 0 偏移；说明 (272,567) 与链接 (273,612) 行位 0 偏移；content 差 3.82%。偏差：源码 `_isEnabled` 默认 true，参考实机为未启用状态（false,true,true），为像素对齐按参考值设默认并在测量表记录；颜色硬编码暗色 ManyIslandsDark 值（未加亮色令牌）。运行时未接线：仅持久化，不驱动编辑器标签页/项目视图真实着色；VCS 共享仅本页分组未写 .idea；添加重复作用域简化为更新颜色 | 完成 | `file_colors_page_controls_colors_order_vcs_custom_apply_persist_and_reset`、`file_colors_page_matches_measured_layout_geometry` | `096260f` |
| 14 | `scopes` | 外观与行为 > 作用域 | 作用域 | 应用 | `.scratch/idea-ref/settings/scopes.png`（重采；旧批次误存为文件颜色图） | `.scratch/ui-parity-rework/settings/scopes/{after,compare}.png`、`diff.json` | 见测量表 §26：全出血 MasterDetails：左栏 (256,76) 125×565、分隔线 (381,76) 1×565 #26282C（滚动区底 y632 裁切致底部少 8px）、右栏 (382,76) 502×565；工具栏底边 y98；左空态「未添加作用域。」x256..381 居中 y275 盒、右空态「在此处选择作用域以查看或编辑其详细信息」在右栏居中 y350 盒；图标 + (262,79)-(276,93)、− (288,85) 13px、复制/另存为/› 与参考 ±1-2px；content 差 1.04%。运行时未接线：作用域仅持久化列表（名称/共享/模式字符串），未接入 PSI 模式语法校验与项目索引/检查作用域；共享仅本地标志未写 .idea | 完成 | `scopes_page_controls_add_validate_copy_save_move_apply_persist_and_reset`、`scopes_page_matches_measured_layout_geometry` | `d7ef019` |
| 15 | `notifications` | 外观与行为 > 通知 | 通知 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 16 | `data-editors` | 外观与行为 > 数据编辑器和查看器 | 数据编辑器和查看器 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 17 | `quick-lists` | 外观与行为 > 快速列表 | 快速列表 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 18 | `required-plugins` | 外观与行为 > 必需插件 | 必需插件 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 19 | `trusted-locations` | 外观与行为 > 受信任的位置 | 受信任的位置 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 20 | `path-variables` | 外观与行为 > 路径变量 | 路径变量 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 21 | `presentation-assistant` | 外观与行为 > Presentation Assistant | Presentation Assistant | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 22 | `keymap` | 按键映射 | 按键映射 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 23 | `editor.general.console` | 编辑器 > 常规 > 控制台 | 控制台 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 24 | `editor.general.import` | 编辑器 > 常规 > 自动导入 | 自动导入 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 25 | `editor.general.breadcrumbs` | 编辑器 > 常规 > 路径导航 | 路径导航 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 26 | `editor.general.sticky-lines` | 编辑器 > 常规 > 粘性行 | 粘性行 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 27 | `editor.general.tabs.appearance` | 编辑器 > 编辑器标签页 > 外观 | 外观 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 28 | `editor.general.tabs.closing` | 编辑器 > 编辑器标签页 > 关闭策略 | 关闭策略 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 29 | `editor.general.tabs.management` | 编辑器 > 编辑器标签页 > 标签页管理 | 标签页管理 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 30 | `editor.code.smart-keys` | 编辑器 > 代码编辑 > 智能键 | 智能键 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 31 | `editor.code.completion` | 编辑器 > 代码编辑 > 代码补全 | 代码补全 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 32 | `editor.code.mouse` | 编辑器 > 代码编辑 > 鼠标控制 | 鼠标控制 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 33 | `editor.code.virtual-space` | 编辑器 > 代码编辑 > 虚拟空间 | 虚拟空间 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 34 | `editor.code.soft-wraps` | 编辑器 > 代码编辑 > 自动换行 | 自动换行 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 35 | `editor.code.scrolling` | 编辑器 > 代码编辑 > 滚动 | 滚动 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 36 | `editor.code.folding` | 编辑器 > 代码编辑 > 折叠 | 折叠 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 37 | `editor.code.postfix` | 编辑器 > 代码编辑 > 后缀补全 | 后缀补全 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 38 | `editor.console-font` | 编辑器 > 字体 > 控制台字体 | 控制台字体 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 39 | `editor.colors` | 编辑器 > 配色方案 | 配色方案 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 40 | `editor.code-style` | 编辑器 > 代码样式 | 代码样式 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 41 | `editor.inspections` | 编辑器 > 检查 | 检查 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 42 | `editor.templates` | 编辑器 > 文件和代码模板 | 文件和代码模板 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 43 | `editor.encoding` | 编辑器 > 文件编码 | 文件编码 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 44 | `editor.live-templates` | 编辑器 > 实时模板 | 实时模板 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 45 | `editor.file-types` | 编辑器 > 文件类型 | 文件类型 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 46 | `editor.copyright` | 编辑器 > 版权 | 版权 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 47 | `editor.inlay-hints.cpp` | 编辑器 > 嵌入提示 > C/C++ | C/C++ | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 48 | `editor.emmet` | 编辑器 > Emmet | Emmet | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 49 | `editor.todo` | 编辑器 > TODO | TODO | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 50 | `editor.textmate` | 编辑器 > TextMate 捆绑包 | TextMate 捆绑包 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 51 | `editor.intentions` | 编辑器 > 意图 | 意图 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 52 | `editor.spelling` | 编辑器 > 自然语言 > 拼写 | 拼写 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 53 | `editor.grazi` | 编辑器 > 自然语言 > 语法和风格 | 语法和风格 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 54 | `editor.language-injection` | 编辑器 > 语言注入 | 语言注入 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 55 | `editor.duplicates` | 编辑器 > 重复项 | 重复项 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 56 | `editor.reader-mode` | 编辑器 > 阅读器模式 | 阅读器模式 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 57 | `plugins` | 插件 | 插件 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 58 | `vcs.commit` | 版本控制 > 提交 | 提交 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 59 | `vcs.shelf` | 版本控制 > 搁置 | 搁置 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 60 | `vcs.file-status-colors` | 版本控制 > 文件状态颜色 | 文件状态颜色 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 61 | `vcs.log` | 版本控制 > 日志 | 日志 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 62 | `vcs.changelist` | 版本控制 > 更改列表 | 更改列表 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 63 | `vcs.mapping` | 版本控制 > 目录映射 | 目录映射 | 工程 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 64 | `vcs.confirmation` | 版本控制 > 确认 | 确认 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 65 | `vcs.issue-navigation` | 版本控制 > 问题导航 | 问题导航 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 66 | `vcs.git` | 版本控制 > Git | Git | 工程 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 67 | `vcs.github` | 版本控制 > GitHub | GitHub | 工程 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 68 | `vcs.gitlab` | 版本控制 > GitLab | GitLab | 工程 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 69 | `run` | 构建、执行、部署 > 运行配置 | 运行配置 | 工程 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 70 | `debug` | 构建、执行、部署 > 调试适配器 | 调试适配器 | 工程 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 71 | `test` | 构建、执行、部署 > 测试命令 | 测试命令 | 工程 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 72 | `build.maven.importing` | 构建、执行、部署 > Maven > 导入 | 导入 | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 73 | `build.maven.ignored-files` | 构建、执行、部署 > Maven > 已忽略的文件 | 已忽略的文件 | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 74 | `build.maven.runner` | 构建、执行、部署 > Maven > 运行程序 | 运行程序 | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 75 | `build.maven.test-running` | 构建、执行、部署 > Maven > 运行测试 | 运行测试 | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 76 | `build.gradle.xdl` | 构建、执行、部署 > Gradle > XDL | XDL | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 77 | `build.compiler.java` | 构建、执行、部署 > 编译器 > Java 编译器 | Java 编译器 | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 78 | `build.compiler.excludes` | 构建、执行、部署 > 编译器 > 排除 | 排除 | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 79 | `build.compiler.annotation-processors` | 构建、执行、部署 > 编译器 > 注解处理器 | 注解处理器 | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 80 | `build.compiler.validation` | 构建、执行、部署 > 编译器 > 验证 | 验证 | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 81 | `build.compiler.rmi` | 构建、执行、部署 > 编译器 > RMI 编译器 | RMI 编译器 | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 82 | `build.compiler.kotlin` | 构建、执行、部署 > 编译器 > Kotlin 编译器 | Kotlin 编译器 | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 83 | `build.remote-jar-repositories` | 构建、执行、部署 > 远程 Jar 仓库 | 远程 Jar 仓库 | 工程 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 84 | `build.debugger.dap` | 构建、执行、部署 > 调试器 > DAP 调试器 | DAP 调试器 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 85 | `build.debugger.server` | 构建、执行、部署 > 调试器 > 调试服务器 | 调试服务器 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 86 | `build.debugger.profiles` | 构建、执行、部署 > 调试器 > 调试配置文件 | 调试配置文件 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 87 | `build.coverage` | 构建、执行、部署 > 覆盖率 | 覆盖率 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 88 | `build.run-targets` | 构建、执行、部署 > 运行目标 | 运行目标 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 89 | `language.servers` | 语言和框架 > 语言服务器 | 语言服务器 | 工程 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 90 | `language.java.jvm-logging` | 语言和框架 > Java > JVM 日志记录 | JVM 日志记录 | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 91 | `language.kotlin.scripting` | 语言和框架 > Kotlin > Kotlin 脚本 | Kotlin 脚本 | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 92 | `language.groovy` | 语言和框架 > Groovy | Groovy | 应用 | — | — | — | 不做（非目标：Java 生态） | — | — |
| 93 | `language.html` | 语言和框架 > HTML | HTML | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 94 | `language.xml` | 语言和框架 > XML | XML | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 95 | `language.json` | 语言和框架 > JSON | JSON | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 96 | `language.yaml` | 语言和框架 > YAML | YAML | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 97 | `language.toml` | 语言和框架 > TOML | TOML | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 98 | `language.markdown` | 语言和框架 > Markdown | Markdown | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 99 | `language.mermaid` | 语言和框架 > Mermaid | Mermaid | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 100 | `language.json-schema` | 语言和框架 > 架构和 DTD > JSON 架构映射 | JSON 架构映射 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 101 | `language.json-schema.remote` | 语言和框架 > 架构和 DTD > 远程 JSON 架构 | 远程 JSON 架构 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 102 | `language.default-xml-schemas` | 语言和框架 > 架构和 DTD > 默认 XML 架构 | 默认 XML 架构 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 103 | `language.xml.catalog` | 语言和框架 > 架构和 DTD > XML 目录 | XML 目录 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 104 | `tools.trusted-domains` | 工具 > 受信任的域 | 受信任的域 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 105 | `tools.screen-forwarding` | 工具 > 屏幕转发 | 屏幕转发 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 106 | `tools.ssh-agent-forwarding` | 工具 > SSH 代理转发 | SSH 代理转发 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 107 | `tools.csv-formats` | 工具 > CSV 格式 | CSV 格式 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 108 | `tools.features-trainer` | 工具 > Features Trainer | Features Trainer | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 109 | `tools.http-client` | 工具 > HTTP 客户端 | HTTP 客户端 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 110 | `tools.rsync` | 工具 > Rsync | Rsync | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 111 | `tools.ssh-console` | 工具 > SSH 终端 | SSH 终端 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 112 | `tools.ssh-config` | 工具 > SSH 配置 | SSH 配置 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 113 | `tools.web-browsers` | 工具 > Web 浏览器和预览 | Web 浏览器和预览 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 114 | `tools.xpath` | 工具 > XPath 查看器 | XPath 查看器 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 115 | `tools.actions-on-save` | 工具 > 保存时的操作 | 保存时的操作 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 116 | `tools.feature-suggester` | 工具 > 功能建议程序 | 功能建议程序 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 117 | `tools.startup-tasks` | 工具 > 启动任务 | 启动任务 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 118 | `tools.diagrams` | 工具 > 图表 | 图表 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 119 | `tools.external-tools` | 工具 > 外部工具 | 外部工具 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 120 | `tools.diff-merge` | 工具 > 差异与合并 | 差异与合并 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 121 | `tools.terminal` | 工具 > 终端 | 终端 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 122 | `tools.remote-external-tools` | 工具 > 远程 SSH 外部工具 | 远程 SSH 外部工具 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 123 | `backup-sync` | Backup and Sync | Backup and Sync | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
| 124 | `advanced-settings` | 高级设置 | 高级设置 | 应用 | 待采集 | 待采集 | 待采集 | 未开始 | — | — |
