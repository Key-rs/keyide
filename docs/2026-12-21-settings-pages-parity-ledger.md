# 设置页逐页像素对齐总账（2026-12-21）

> 入口：`docs/2026-12-21-ui-pixel-parity-rework.md` R3-02/R3-03/R3-04。按 IDEA Community 2026.3 设置窗口左侧树深度优先显示顺序列出全部叶页（Java/Kotlin/Groovy/Maven/Gradle/Java 编译器/远程 Jar 仓库标“不做（非目标：Java 生态）”，跳过不实现）。
> 参考截图：`.scratch/idea-ref/settings/`；keyide 实拍：`.scratch/ui-parity-rework/settings/<page-id>/after.png`；测量表：`docs/2026-12-21-ui-pixel-parity-measurements.md`。
> 截图环境：Windows 1920×1080 @100%，IDEA Community 2026.3 Islands Dark（Settings 客户区 884×692），keyide 隔离配置 `%TEMP%\keyide-parity-cfg` + 临时工程，Settings 客户区 884×692。

## 状态汇总

- 总叶页：124；非 Java 页：109；Java 生态页：15（不做）。
- 状态口径：未开始 / 进行中 / 待复验 / 完成 / 不做 / 阻塞；“完成”必须同时具备 IDEA 参考截图、keyide 实拍、逐项差异表、测试与提交 hash。

## 逐页清单（按设置树显示顺序）

| # | 页面 id | 树路径 | 标题 | 作用域 | IDEA 参考截图 | keyide 实拍 | 像素/测量差异 | 状态 | 测试名 | 提交 hash |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `look-feel` | 外观与行为 > 外观 | 外观 | 应用 | `.scratch/idea-ref/settings/look-feel.png` | `.scratch/ui-parity-rework/settings/look-feel/{before,after,after-light,compare}.png` | 见测量表 §14：主题/配色/字体/字号/主菜单/按钮盒与双列复选框行位 0 差，横向 583px/纵向 302px 滚动条一致；1px 偏移、齿轮 CJK 宽度、中文单行说明为允许差。运行时未接线：同步系统/工具窗口背景/自定义字体/紧凑模式/完整路径/项目颜色/保持弹窗/主菜单模式/Alt 拖放/平滑滚动/助记符/菜单图标/树视图/工具窗口/演示缩放/抗锯齿/背景图像仅持久化；图标主题与语言经直接 API | 完成 | `appearance_page_switches_theme_icon_syntax_language_and_reflows_text`、`appearance_page_matches_measured_layout_geometry` | `ed1724a` |
| 2 | `accessibility` | 外观与行为 > 可访问性 | 可访问性 | 应用 | `.scratch/idea-ref/settings/{accessibility,accessibility-bottom,accessibility-bottom2}.png` | `.scratch/ui-parity-rework/settings/accessibility/{before,after,compare}.png` | 见测量表 §15：页宽 582、6 组 19 声音信号与可见控件坐标 0 差（列 296/320、扬声器列 530、组行/子行 454/483…行距 29）、纵向 289px 滑块一致；1px 纵向偏移/2px glyph/CJK 文案宽度为允许差；内容差 7.51%。运行时未接线：缩放/对比度/色觉校准/屏幕阅读器/播报/声音信号触发仅持久化 | 完成 | `accessibility_page_controls_defaults_linkage_apply_persist_and_reset`、`accessibility_page_matches_measured_layout_geometry` | `c58da85` |
| 3 | `menus-toolbars` | 外观与行为 > 菜单与工具栏 | 菜单与工具栏 | 应用 | `.scratch/idea-ref/settings/menus-toolbars.png`、`menus-toolbars-bottom.png` | `.scratch/ui-parity-rework/settings/menus-toolbars/{after,compare}.png`、`diff.json` | 见测量表 §16：工具栏 Add (275,88) 72×28、搜索框 (571,88) 294×28、列表盒 (272,124) 596×501、行高 24/选中条 (285,129) 570×24、内部 7px 滑块 x858..864 y128..546（长 419 vs 420）；content 差 7.90%（CJK 文案宽度+图标 glyph 近似）。运行时未接线：自定义菜单/工具栏尚未驱动主窗菜单与竖条 | 完成 | `menus_toolbars_page_tree_customize_apply_persist_and_restore`、`menus_toolbars_page_matches_measured_layout_geometry` | `b58f536` |
 4 | `system-settings.updates` | 外观与行为 > 系统设置 > 更新 | 更新 | 应用 | `.scratch/idea-ref/settings/system-settings.updates.png` | `.scratch/ui-parity-rework/settings/system-settings.updates/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 7.30%（自动 diff JSON 已存盘）；真实源码 fixture 5 复选项（标签/中文文案真值）；缺 IDEA 顶部当前版本行、Check for Updates 按钮与 JDK 选项，默认勾选态未从 UpdateSettings 解析，视觉差异：顶部说明/默认状态/按钮 | 待复验 | `fixture_page_system_settings_updates_defaults_match_spec` | `a039ac2` |
 5 | `system-settings.privacy` | 外观与行为 > 系统设置 > 数据共享 | 数据共享 | 应用 | `.scratch/idea-ref/settings/system-settings.privacy.png` | `.scratch/ui-parity-rework/settings/system-settings.privacy/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 13.54%（自动 diff JSON 已存盘）；IDEA 数据共享页含同意/发送统计选项；当前 fixture 回退旧规格 3 项，源 ConsentConfigurable 选项未解析 | 待复验 | `fixture_page_system_settings_privacy_defaults_match_spec` | `a039ac2` |
 6 | `system-settings.date-format` | 外观与行为 > 系统设置 > 日期格式 | 日期格式 | 应用 | `.scratch/idea-ref/settings/system-settings.date-format.png` | `.scratch/ui-parity-rework/settings/system-settings.date-format/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 5.37%（自动 diff JSON 已存盘）；源码 fixture 3 复选 + 未命名字段；缺日期格式禁用输入框/联动/预览文案与 Use 24-hour time 默认勾选禁用态 | 待复验 | `fixture_page_system_settings_date_format_defaults_match_spec` | `a039ac2` |
 7 | `system-settings.language-region` | 外观与行为 > 系统设置 > 语言和区域 | 语言和区域 | 应用 | `.scratch/idea-ref/settings/system-settings.language-region.png` | `.scratch/ui-parity-rework/settings/system-settings.language-region/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 5.97%（自动 diff JSON 已存盘）；源码 fixture 2 项；缺语言/区域下拉与重启提示布局 | 待复验 | `fixture_page_system_settings_language_region_defaults_match_spec` | `a039ac2` |
 8 | `system-settings.certificates` | 外观与行为 > 系统设置 > 服务器证书 | 服务器证书 | 应用 | `.scratch/idea-ref/settings/system-settings.certificates.png` | `.scratch/ui-parity-rework/settings/system-settings.certificates/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 5.54%（自动 diff JSON 已存盘）；IDEA 页含接受非信任证书复选 + 证书表格/详情；当前 fixture 回退旧规格 3 项，表格缺失 | 待复验 | `fixture_page_system_settings_certificates_defaults_match_spec` | `a039ac2` |
 9 | `system-settings.http-proxy` | 外观与行为 > 系统设置 > HTTP 代理 | HTTP 代理 | 应用 | `.scratch/idea-ref/settings/system-settings.http-proxy.png` | `.scratch/ui-parity-rework/settings/system-settings.http-proxy/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 11.96%（自动 diff JSON 已存盘）；IDEA 页含无代理/自动检测/手动单选、PAC URL、清空密码、HTTP/SOCKS、主机端口、No proxy、认证/Check Connection；当前 fixture 回退旧规格 4 项 | 待复验 | `fixture_page_system_settings_http_proxy_defaults_match_spec` | `a039ac2` |
 10 | `system-settings.passwords` | 外观与行为 > 系统设置 > 密码 | 密码 | 应用 | `.scratch/idea-ref/settings/system-settings.passwords.png` | `.scratch/ui-parity-rework/settings/system-settings.passwords/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 9.27%（自动 diff JSON 已存盘）；IDEA 密码页含存储后端/主密码/会话锁定等；当前 fixture 回退旧规格 3 项 | 待复验 | `fixture_page_system_settings_passwords_defaults_match_spec` | `a039ac2` |
 11 | `system-settings.elevation` | 外观与行为 > 系统设置 > 进程提升 | 进程提升 | 应用 | `.scratch/idea-ref/settings/system-settings.elevation.png` | `.scratch/ui-parity-rework/settings/system-settings.elevation/{after,compare}.png`、`diff.json` | IDEA Community 2026.3 设置树/搜索无该页，参考截图为空态（Select configuration element in the tree to edit its settings）；keyide 通用 fixture 页可渲染（不折算完成） | 阻塞 | `fixture_page_system_settings_elevation_defaults_match_spec` | `a039ac2` |
 12 | `system-settings.trusted-hosts` | 外观与行为 > 系统设置 > 可信主机 | 可信主机 | 应用 | `.scratch/idea-ref/settings/system-settings.trusted-hosts.png` | `.scratch/ui-parity-rework/settings/system-settings.trusted-hosts/{after,compare}.png`、`diff.json` | IDEA Community 2026.3 设置树/搜索无该页，参考截图为空态（Select configuration element in the tree to edit its settings）；keyide 通用 fixture 页可渲染（不折算完成） | 阻塞 | `fixture_page_system_settings_trusted_hosts_defaults_match_spec` | `a039ac2` |
 13 | `file-colors` | 外观与行为 > 文件颜色 | 文件颜色 | 应用 | `.scratch/idea-ref/settings/file-colors.png` | `.scratch/ui-parity-rework/settings/file-colors/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 7.66%（自动 diff JSON 已存盘）；源码 fixture 3 复选（启用/标签页/项目视图）；缺颜色表（Scope/Color/Share through VCS）、工具栏与说明/Manage scopes 链接 | 待复验 | `fixture_page_file_colors_defaults_match_spec` | `a039ac2` |
 14 | `scopes` | 外观与行为 > 作用域 | 作用域 | 应用 | `.scratch/idea-ref/settings/scopes.png` | `.scratch/ui-parity-rework/settings/scopes/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 11.65%（自动 diff JSON 已存盘）；IDEA 页为作用域列表/编辑表格；当前 fixture 回退旧规格 3 项，表格缺失 | 待复验 | `fixture_page_scopes_defaults_match_spec` | `a039ac2` |
 15 | `notifications` | 外观与行为 > 通知 | 通知 | 应用 | `.scratch/idea-ref/settings/notifications.png` | `.scratch/ui-parity-rework/settings/notifications/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 12.83%（自动 diff JSON 已存盘）；IDEA 页为通知组/监听器/气泡/声音/位置等复杂表格与选项；当前 fixture 回退旧规格 4 项 | 待复验 | `fixture_page_notifications_defaults_match_spec` | `a039ac2` |
 16 | `data-editors` | 外观与行为 > 数据编辑器和查看器 | 数据编辑器和查看器 | 应用 | `.scratch/idea-ref/settings/data-editors.png` | `.scratch/ui-parity-rework/settings/data-editors/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 22.03%（自动 diff JSON 已存盘）；IDEA 页为数据编辑器/查看器选项；当前 fixture 回退旧规格 3 项，diff 22.03% | 待复验 | `fixture_page_data_editors_defaults_match_spec` | `a039ac2` |
 17 | `quick-lists` | 外观与行为 > 快速列表 | 快速列表 | 应用 | `.scratch/idea-ref/settings/quick-lists.png` | `.scratch/ui-parity-rework/settings/quick-lists/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 8.54%（自动 diff JSON 已存盘）；IDEA 页为快速列表树/工具栏；当前 fixture 回退旧规格 3 项 | 待复验 | `fixture_page_quick_lists_defaults_match_spec` | `a039ac2` |
 18 | `required-plugins` | 外观与行为 > 必需插件 | 必需插件 | 应用 | `.scratch/idea-ref/settings/required-plugins.png` | `.scratch/ui-parity-rework/settings/required-plugins/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 6.10%（自动 diff JSON 已存盘）；IDEA 页为必需插件表格/按钮；当前 fixture 回退旧规格 3 项 | 待复验 | `fixture_page_required_plugins_defaults_match_spec` | `a039ac2` |
 19 | `trusted-locations` | 外观与行为 > 受信任的位置 | 受信任的位置 | 应用 | `.scratch/idea-ref/settings/trusted-locations.png` | `.scratch/ui-parity-rework/settings/trusted-locations/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 6.02%（自动 diff JSON 已存盘）；IDEA 页为受信任位置表格/按钮；当前 fixture 回退旧规格 3 项 | 待复验 | `fixture_page_trusted_locations_defaults_match_spec` | `a039ac2` |
 20 | `path-variables` | 外观与行为 > 路径变量 | 路径变量 | 应用 | `.scratch/idea-ref/settings/path-variables.png` | `.scratch/ui-parity-rework/settings/path-variables/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 6.28%（自动 diff JSON 已存盘）；IDEA 页为路径变量表格/按钮；当前 fixture 回退旧规格 3 项 | 待复验 | `fixture_page_path_variables_defaults_match_spec` | `a039ac2` |
 21 | `presentation-assistant` | 外观与行为 > Presentation Assistant | Presentation Assistant | 应用 | `.scratch/idea-ref/settings/presentation-assistant.png` | `.scratch/ui-parity-rework/settings/presentation-assistant/{after,compare}.png`、`diff.json` | 见测量表 §17：content diff 8.25%（自动 diff JSON 已存盘）；源码 fixture 3 项但缺 Popup size/Display for/Position/Keymaps 下拉与标签、默认值（复选框/下拉/秒数）；布局简化 | 待复验 | `fixture_page_presentation_assistant_defaults_match_spec` | `a039ac2` |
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
