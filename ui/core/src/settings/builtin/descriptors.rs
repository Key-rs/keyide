//! 本机 IDEA Community（IC-271.SNAPSHOT）真实设置描述符表。
//!
//! 数据依据：`docs` 外研究记录（本机安装 jar 描述符 + `localization-zh` 标题 +
//! `_ref/intellij-community` 树语义）；仅含语言中立 IDE 自有页与 bundled plugin 页，
//! Java 生态插件页与 Ultimate/promo 页按范围边界排除。`source_id`/`key`/`bundle`
//! 记录真实描述符来源，`id` 为 keyide 稳定目录 id（PLAN §4.2）。
//!
//! 权重：根/同级按描述符 `groupWeight`/`weight`；分组权重按 Community 根顺序实测
//! 权重（appearance 70、editor 60、build 30、language 20、ai 15、tools 10、other -10）。

use keyide_platform::settings::SettingScope;

use super::{BuiltinGroupDescriptor, BuiltinOwner, BuiltinPageDescriptor};

const APP: SettingScope = SettingScope::Application;
const PROJ: SettingScope = SettingScope::Project;

const fn ide(module: &'static str) -> BuiltinOwner {
    BuiltinOwner::Ide(module)
}

const fn plugin(plugin_id: &'static str) -> BuiltinOwner {
    BuiltinOwner::Plugin(plugin_id)
}

const SLOT_EDITOR_OPTIONS: &str = "platform.editorOptionsProvider";
const SLOT_COMPLETION: &str = "editorCompletionConfigurable";
const SLOT_SMART_KEYS: &str = "editorSmartKeysConfigurable";

pub const BUILTIN_GROUPS: &[BuiltinGroupDescriptor] = &[
    BuiltinGroupDescriptor::new(
        "group.appearance",
        "外观与行为",
        "自定义 IDE 外观与行为: 更改主题和字体大小，调整按键映射，配置插件和系统设置(例如密码策略、HTTP 代理和更新)。",
        &["appearance", "外观", "外观与行为", "behavior"],
        70,
        ide("platform.ide.impl"),
    ),
    BuiltinGroupDescriptor::new(
        "group.editor",
        "编辑器",
        "通过更改字体、高亮显示样式、缩进等个性化源代码的外观。自定义编辑器，从行号、文本光标位置和标签页到源代码检查、设置模板和文件编码。",
        &["editor", "编辑器", "代码编辑"],
        60,
        ide("platform.ide.impl"),
    ),
    BuiltinGroupDescriptor::new(
        "group.build",
        "构建、执行、部署",
        "配置项目执行设置，设置部署选项并自定义调试器行为",
        &["build", "构建", "执行", "部署", "debugger", "调试器"],
        30,
        ide("platform.ide.impl"),
    ),
    BuiltinGroupDescriptor::new(
        "group.language",
        "语言和框架",
        "配置与项目中使用的特定框架和技术相关的设置",
        &["language", "framework", "语言", "框架"],
        20,
        ide("platform.ide.impl"),
    ),
    BuiltinGroupDescriptor::new(
        "group.ai",
        "AI",
        "配置 AI 与 MCP 服务器相关设置。",
        &["ai", "mcp", "服务器", "mcp 服务器"],
        15,
        ide("platform.ide.impl"),
    ),
    BuiltinGroupDescriptor::new(
        "group.tools",
        "工具",
        "配置与第三方应用程序的集成，指定 SSH 终端连接设置，管理服务器证书和任务，配置图表布局等",
        &["tools", "工具", "外部工具", "终端"],
        10,
        ide("platform.ide.impl"),
    ),
    BuiltinGroupDescriptor::new(
        "group.other",
        "其他设置",
        "与非捆绑的自定义插件相关并且未被分配给任何其他类别的设置",
        &["other", "其他", "插件", "设置"],
        -10,
        ide("platform.ide.impl"),
    ),
];

pub const BUILTIN_PAGES: &[BuiltinPageDescriptor] = &[
    BuiltinPageDescriptor::factory(
        "data-editors",
        "数据编辑器和查看器",
        "配置数据编辑器和查看器的显示与编辑行为。",
        &[
            "data",
            "editor",
            "viewer",
            "数据编辑器",
            "查看器",
            "表格",
            "grid",
        ],
        APP,
        ide("platform.ide"),
        "data-editors",
    )
    .under_group("group.appearance")
    .weight(100)
    .source(
        "database.data.views.appearance",
        "configurable.DatabaseSettingsConfigurable.DataViews.display.name",
        "messages.IdeBundle",
    ),
// ---------------------------------------------------------------- root pages
    BuiltinPageDescriptor::factory(
        "keymap",
        "按键映射",
        "配置键盘快捷键和按键映射方案。",
        &["keymap", "快捷键", "键盘", "动作", "按键", "映射"],
        APP,
        ide("platform.ide.impl"),
        "keymap",
    )
    .source("preferences.keymap", "keymap.display.name", "messages.KeyMapBundle")
    .weight(65)
,
BuiltinPageDescriptor::factory(
        "plugins",
        "插件",
        "管理已安装和捆绑的插件。",
        &["plugin", "插件", "扩展", "宿主"],
        APP,
        ide("platform.ide.impl"),
        "plugins",
    )
    .source("preferences.pluginManager", "title.plugins", "messages.IdeBundle")
    .weight(55)
,
BuiltinPageDescriptor::factory(
        "advanced-settings",
        "高级设置",
        "配置 IDE 的高级选项。",
        &["advanced", "高级", "最近文件", "recent files", "工具窗口", "tool windows"],
        APP,
        ide("platform.ide.impl"),
        "advanced-settings",
    )
    .source(
        "advanced.settings",
        "title.advanced.settings",
        "messages.ApplicationBundle",
    )
    .weight(0)
,
// ------------------------------------------------------------ appearance group
    BuiltinPageDescriptor::factory(
        "look-feel",
        "外观",
        "自定义界面主题、编辑器语法配色方案、图标主题与界面语言。",
        &[
            "外观",
            "主题",
            "theme",
            "语法配色",
            "syntax",
            "图标主题",
            "icon",
            "i18n",
            "语言",
            "language",
        ],
        APP,
        ide("platform.ide.impl"),
        "look-feel",
    )
    .source("preferences.lookFeel", "title.appearance", "messages.IdeBundle")
    .under_group("group.appearance")
    .weight(150)
,
BuiltinPageDescriptor::factory(
        "accessibility",
        "可访问性",
        "配置屏幕阅读器、对比度、字体大小与辅助功能选项。",
        &["accessibility", "可访问性", "辅助功能", "屏幕阅读", "对比度"],
        APP,
        ide("platform.ide.impl"),
        "accessibility",
    )
    .source(
        "preferences.accessibility",
        "configurable.AccessibilityConfigurable.display.name",
        "messages.IdeBundle",
    )
    .under_group("group.appearance")
    .weight(140)
,
BuiltinPageDescriptor::factory(
        "menus-toolbars",
        "菜单与工具栏",
        "自定义主菜单、工具栏与上下文菜单。",
        &["menus", "toolbars", "菜单", "工具栏", "自定义"],
        APP,
        ide("platform.ide.impl"),
        "menus-toolbars",
    )
    .source(
        "preferences.customizations",
        "title.customizations",
        "messages.IdeBundle",
    )
    .under_group("group.appearance")
    .weight(130)
,
BuiltinPageDescriptor::group_page(
        "system-settings",
        "系统设置",
        "配置更新、数据共享、日期格式、语言和区域、代理、证书与密码。",
        &[
            "system",
            "settings",
            "系统设置",
            "更新",
            "数据共享",
            "日期格式",
            "语言和区域",
            "证书",
            "代理",
            "密码",
        ],
        PROJ,
        ide("platform.ide.impl"),
    )
    .source("preferences.general", "title.general", "messages.IdeBundle")
    .under_group("group.appearance")
    .weight(120)
,
BuiltinPageDescriptor::factory(
        "system-settings.updates",
        "更新",
        "配置 IDE 与插件更新检查及更新策略。",
        &["updates", "更新", "自动更新", "检查更新"],
        APP,
        ide("platform.ide.updateChecker"),
        "system-settings.updates",
    )
    .source("preferences.updates", "updates.settings.title", "messages.IdeBundle")
    .parent("system-settings")
,
BuiltinPageDescriptor::factory(
        "system-settings.privacy",
        "数据共享",
        "控制是否与产品提供方共享使用数据。",
        &["privacy", "数据共享", "隐私", "遥测", "统计"],
        APP,
        ide("platform.ide.impl"),
        "system-settings.privacy",
    )
    .source("consents", "consent.configurable", "messages.IdeBundle")
    .parent("system-settings")
,
BuiltinPageDescriptor::factory(
        "system-settings.date-format",
        "日期格式",
        "配置日期与时间格式。",
        &["date", "format", "日期格式", "时间"],
        APP,
        ide("platform.ide.impl"),
        "system-settings.date-format",
    )
    .source(
        "ide.date.format",
        "date.time.format.configurable",
        "messages.IdeBundle",
    )
    .parent("system-settings")
,
BuiltinPageDescriptor::factory(
        "system-settings.language-region",
        "语言和区域",
        "配置界面语言和区域格式。",
        &["language", "region", "语言和区域", "区域", "语言"],
        APP,
        ide("platform.ide.impl"),
        "system-settings.language-region",
    )
    .source(
        "preferences.language.and.region",
        "title.language.and.region",
        "messages.IdeBundle",
    )
    .parent("system-settings")
,
BuiltinPageDescriptor::factory(
        "system-settings.certificates",
        "服务器证书",
        "管理用于 HTTPS 连接的服务器证书。",
        &["certificates", "服务器证书", "证书", "https"],
        APP,
        ide("platform.ide.impl"),
        "system-settings.certificates",
    )
    .source(
        "http.certificates",
        "configurable.CertificateConfigurable.display.name",
        "messages.UIBundle",
    )
    .parent("system-settings")
,
BuiltinPageDescriptor::factory(
        "system-settings.http-proxy",
        "HTTP 代理",
        "配置 HTTP 代理服务器与认证。",
        &["http", "proxy", "HTTP 代理", "代理"],
        APP,
        ide("platform.ide"),
        "system-settings.http-proxy",
    )
    .source("http.proxy", "http.proxy.configurable", "messages.IdeBundle")
    .parent("system-settings")
,
BuiltinPageDescriptor::factory(
        "system-settings.passwords",
        "密码",
        "管理保存的凭据与密码库。",
        &["passwords", "密码", "凭据", "密码库"],
        APP,
        ide("platform.credentialStore.ui"),
        "system-settings.passwords",
    )
    .source(
        "application.passwordSafe",
        "password.safe.configurable",
        "messages.CredentialStoreBundle",
    )
    .parent("system-settings")
,
BuiltinPageDescriptor::factory(
        "file-colors",
        "文件颜色",
        "为不同作用域的文件在编辑器标签页、项目视图和搜索结果中着色。",
        &["file", "colors", "文件颜色", "作用域", "颜色"],
        PROJ,
        ide("platform.lang.impl"),
        "file-colors",
    )
    .source(
        "reference.settings.ide.settings.file-colors",
        "configurable.file.colors",
        "messages.IdeBundle",
    )
    .under_group("group.appearance")
    .weight(112)
,
BuiltinPageDescriptor::factory(
        "scopes",
        "作用域",
        "管理用于搜索、检查和分析的文件作用域模式。",
        &["scopes", "作用域", "模式"],
        PROJ,
        ide("platform.lang.impl"),
        "scopes",
    )
    .source("project.scopes", "scopes.display.name", "messages.IdeBundle")
    .under_group("group.appearance")
    .weight(111)
,
BuiltinPageDescriptor::factory(
        "notifications",
        "通知",
        "配置通知显示方式、事件与工具窗口通知。",
        &["notifications", "通知", "气泡", "提醒", "事件"],
        APP,
        ide("platform.ide.impl"),
        "notifications",
    )
    .source(
        "reference.settings.ide.settings.notifications",
        "configurable.notifications.name",
        "messages.IdeBundle",
    )
    .provider("platform.settings.available")
    .under_group("group.appearance")
    .weight(110)
,
BuiltinPageDescriptor::factory(
        "quick-lists",
        "快速列表",
        "配置可分配快捷键的常用操作组。",
        &["quick", "lists", "快速列表", "操作"],
        APP,
        ide("platform.ide.impl"),
        "quick-lists",
    )
    .source(
        "reference.idesettings.quicklists",
        "configurable.quick.lists.name",
        "messages.IdeBundle",
    )
    .under_group("group.appearance")
    .weight(3)
,
BuiltinPageDescriptor::factory(
        "required-plugins",
        "必需插件",
        "指定项目运行所需的插件。",
        &["required", "plugins", "必需插件", "依赖", "插件"],
        PROJ,
        ide("platform.ide.impl"),
        "required-plugins",
    )
    .source(
        "preferences.externalDependencies",
        "configurable.ExternalDependenciesConfigurable.display.name",
        "messages.IdeBundle",
    )
    .provider("platform.settings.available")
    .under_group("group.appearance")
    .weight(2)
,
BuiltinPageDescriptor::factory(
        "trusted-locations",
        "受信任的位置",
        "配置被视为受信任的本地目录。",
        &["trusted", "locations", "受信任的位置", "信任", "目录", "路径"],
        APP,
        ide("platform.ide.impl"),
        "trusted-locations",
    )
    .source(
        "trusted.hosts",
        "configurable.trusted.hosts.display.name",
        "messages.IdeBundle",
    )
    .under_group("group.appearance")
    .weight(1)
,
BuiltinPageDescriptor::factory(
        "path-variables",
        "路径变量",
        "配置可在配置文件和工具中引用的路径变量与忽略的变量。",
        &["path", "variables", "路径变量", "宏", "变量"],
        PROJ,
        ide("platform.ide.impl"),
        "path-variables",
    )
    .source(
        "preferences.pathVariables",
        "title.path.variables",
        "messages.ApplicationBundle",
    )
    .under_group("group.appearance")
    .weight(-10)
,
BuiltinPageDescriptor::factory(
        "presentation-assistant",
        "Presentation Assistant",
        "配置操作名称与快捷键的屏幕提示。",
        &[
            "presentation",
            "assistant",
            "演示",
            "助手",
            "快捷键提示",
            "keymap",
            "按键映射",
        ],
        APP,
        ide("platform.ide.presentationAssistant"),
        "presentation-assistant",
    )
    .source(
        "platform.platform.ide.impl.presentationAssistant.PresentationAssistantConfigurable",
        "presentation.assistant.settings",
        "messages.IdeBundle",
    )
    .under_group("group.appearance")
    .weight(-15)
,
// ---------------------------------------------------------------- editor group
    BuiltinPageDescriptor::group_page(
        "editor.general",
        "常规",
        "配置编辑器常规行为、控制台、自动导入、路径导航与粘性行。",
        &[
            "editor", "general", "常规", "编辑器", "自动导入", "控制台", "路径导航", "粘性行",
            "智能键", "代码补全", "标签页",
        ],
        APP,
        ide("platform.lang.impl"),
    )
    .source("preferences.editor", "title.editor", "messages.ApplicationBundle")
    .under_group("group.editor")
    .children_ep(SLOT_EDITOR_OPTIONS)
    .weight(190)
,
BuiltinPageDescriptor::factory(
        "editor.general.import",
        "自动导入",
        "配置自动导入弹出窗口与候选项行为。",
        &["auto", "import", "自动导入", "导入"],
        PROJ,
        ide("platform.lang.impl"),
        "editor.general.import",
    )
    .source(
        "editor.preferences.import",
        "auto.import",
        "messages.ApplicationBundle",
    )
    .parent("editor.general")
    .weight(1)
,
BuiltinPageDescriptor::factory(
        "editor.general.appearance",
        "外观",
        "配置编辑器光标、行号、空白与视觉辅助。",
        &["editor", "appearance", "外观", "编辑器外观", "光标", "行号", "空白"],
        APP,
        ide("platform.lang.impl"),
        "editor.general.appearance",
    )
    .source(
        "editor.preferences.appearance",
        "tab.editor.settings.appearance",
        "messages.ApplicationBundle",
    )
    .parent("editor.general")
    .slot(SLOT_EDITOR_OPTIONS)
,
BuiltinPageDescriptor::factory(
        "editor.general.breadcrumbs",
        "路径导航",
        "配置编辑器顶部的路径导航栏。",
        &["breadcrumbs", "路径导航", "导航"],
        APP,
        ide("platform.ide.impl"),
        "editor.general.breadcrumbs",
    )
    .source(
        "editor.breadcrumbs",
        "configurable.breadcrumbs",
        "messages.ApplicationBundle",
    )
    .parent("editor.general")
,
BuiltinPageDescriptor::group_page(
        "editor.code.completion",
        "代码补全",
        "配置代码补全的触发、排序与内联补全。",
        &[
            "code",
            "completion",
            "代码补全",
            "补全",
            "弹出窗口",
            "内联",
        ],
        APP,
        ide("platform.lang.impl"),
    )
    .source(
        "editor.preferences.completion",
        "title.code.completion",
        "messages.ApplicationBundle",
    )
    .parent("editor.general")
    .slot(SLOT_EDITOR_OPTIONS)
    .dynamic()
    .children_ep(SLOT_COMPLETION)
,
BuiltinPageDescriptor::factory(
        "editor.code.completion.popup",
        "弹出窗口",
        "配置代码补全弹出窗口的显示与排序。",
        &["popup", "弹出窗口", "代码补全", "排序", "文档弹窗", "形参信息"],
        APP,
        ide("platform.lang.impl"),
        "editor.code.completion.popup",
    )
    .source(
        "editor.preferences.completion.popup",
        "title.code.completion.popup",
        "messages.ApplicationBundle",
    )
    .parent("editor.code.completion")
    .slot(SLOT_COMPLETION)
    .weight(1)
,
BuiltinPageDescriptor::factory(
        "editor.code.completion.inline",
        "内联",
        "配置内联代码补全插件。",
        &["inline", "内联", "代码补全"],
        APP,
        ide("platform.lang.impl"),
        "editor.code.completion.inline",
    )
    .source(
        "editor.preferences.completion.inline",
        "title.code.completion.inline",
        "messages.ApplicationBundle",
    )
    .parent("editor.code.completion")
    .slot(SLOT_COMPLETION)
,
BuiltinPageDescriptor::factory(
        "editor.code.folding",
        "代码折叠",
        "配置代码折叠区域与默认折叠行为。",
        &["folding", "折叠", "代码折叠"],
        APP,
        ide("platform.lang.impl"),
        "editor.code.folding",
    )
    .source(
        "editor.preferences.folding",
        "group.code.folding",
        "messages.ApplicationBundle",
    )
    .parent("editor.general")
    .slot(SLOT_EDITOR_OPTIONS)
,
BuiltinPageDescriptor::factory(
        "editor.general.console",
        "控制台",
        "配置控制台输出与命令执行行为。",
        &["console", "控制台", "输出"],
        APP,
        ide("platform.lang.impl"),
        "editor.general.console",
    )
    .source("Console", "configurable.Console.display.name", "messages.IdeBundle")
    .parent("editor.general")
,
BuiltinPageDescriptor::factory(
        "editor.general.tabs",
        "编辑器标签页",
        "配置编辑器标签页的显示、关闭策略与数量上限。",
        &[
            "editor", "tabs", "标签页", "标签", "关闭策略", "标签页管理",
        ],
        APP,
        ide("platform.lang.impl"),
        "editor.general.tabs",
    )
    .source(
        "editor.preferences.tabs",
        "configurable.editor.tabs.display.name",
        "messages.ApplicationBundle",
    )
    .parent("editor.general")
    .slot(SLOT_EDITOR_OPTIONS)
,
BuiltinPageDescriptor::factory(
        "editor.general.gutter-icons",
        "装订区域图标",
        "配置装订区域（gutter）显示的图标。",
        &["gutter", "icons", "装订区域图标", "图标"],
        APP,
        ide("platform.lang.impl"),
        "editor.general.gutter-icons",
    )
    .source(
        "editor.preferences.gutterIcons",
        "configurable.GutterIconsConfigurable.display.name",
        "messages.IdeBundle",
    )
    .parent("editor.general")
    .slot(SLOT_EDITOR_OPTIONS)
,
BuiltinPageDescriptor::factory(
        "editor.code.postfix",
        "后缀补全",
        "配置后缀补全模板。",
        &["postfix", "后缀补全", "模板"],
        APP,
        ide("platform.lang.impl"),
        "editor.code.postfix",
    )
    .source(
        "reference.settingsdialog.IDE.editor.postfix.templates",
        "configurable.Postfix.Completion.display.name",
        "messages.IdeBundle",
    )
    .parent("editor.general")
    .slot(SLOT_EDITOR_OPTIONS)
,
BuiltinPageDescriptor::group_page(
        "editor.code.smart-keys",
        "智能键",
        "配置智能键行为，包括引号、括号和语言特定选项。",
        &[
            "smart", "keys", "智能键", "引号", "括号", "HTML/CSS", "JSON", "YAML", "Markdown",
        ],
        APP,
        ide("platform.lang.impl"),
    )
    .source_id("editor.preferences.smartKeys")
    .parent("editor.general")
    .slot(SLOT_EDITOR_OPTIONS)
    .dynamic()
    .children_ep(SLOT_SMART_KEYS)
,
BuiltinPageDescriptor::factory(
        "editor.code.smart-keys.html-css",
        "HTML/CSS",
        "配置 HTML/CSS 智能键选项。",
        &["html", "css", "智能键", "smart keys"],
        APP,
        plugin("xml"),
        "editor.code.smart-keys.html-css",
    )
    .source(
        "editor.preferences.webOptions",
        "web.editor.configuration.title",
        "messages.XmlBundle",
    )
    .parent("editor.code.smart-keys")
    .slot(SLOT_SMART_KEYS)
,
BuiltinPageDescriptor::factory(
        "editor.code.smart-keys.json",
        "JSON",
        "配置 JSON 智能键选项。",
        &["json", "智能键", "smart keys"],
        APP,
        plugin("json"),
        "editor.code.smart-keys.json",
    )
    .source(
        "editor.preferences.jsonOptions",
        "configurable.JsonSmartKeysConfigurable.display.name",
        "messages.JsonBundle",
    )
    .parent("editor.code.smart-keys")
    .slot(SLOT_SMART_KEYS)
,
BuiltinPageDescriptor::factory(
        "editor.code.smart-keys.markdown",
        "Markdown",
        "配置 Markdown 智能键选项。",
        &["markdown", "智能键", "smart keys"],
        APP,
        plugin("markdown"),
        "editor.code.smart-keys.markdown",
    )
    .source(
        "Settings.Markdown.SmartKeys",
        "markdown.smart.keys.configurable.name",
        "messages.MarkdownBundle",
    )
    .parent("editor.code.smart-keys")
    .slot(SLOT_SMART_KEYS)
,
BuiltinPageDescriptor::factory(
        "editor.code.smart-keys.yaml",
        "YAML",
        "配置 YAML 智能键选项。",
        &["yaml", "智能键", "smart keys"],
        APP,
        plugin("yaml"),
        "editor.code.smart-keys.yaml",
    )
    .source(
        "editor.preferences.yamlOptions",
        "yaml.smartkeys.option.title",
        "messages.YAMLBundle",
    )
    .parent("editor.code.smart-keys")
    .slot(SLOT_SMART_KEYS)
,
BuiltinPageDescriptor::factory(
        "editor.general.sticky-lines",
        "粘性行",
        "配置编辑器粘性行（Sticky Lines）显示范围。",
        &["sticky", "lines", "粘性行"],
        APP,
        ide("platform.ide.impl"),
        "sticky-lines",
    )
    .source(
        "editor.stickyLines",
        "configurable.sticky.lines",
        "messages.ApplicationBundle",
    )
    .parent("editor.general")
,
BuiltinPageDescriptor::factory(
        "editor.code-editing",
        "代码编辑",
        "配置编辑器代码编辑相关选项。",
        &["code", "editing", "代码编辑", "编辑器"],
        APP,
        ide("platform.lang.impl"),
        "editor.code-editing",
    )
    .source(
        "preferences.editor.code.editing",
        "title.code.editing",
        "messages.ApplicationBundle",
    )
    .under_group("group.editor")
    .weight(189)
,
BuiltinPageDescriptor::factory(
        "editor.font",
        "字体",
        "配置编辑器字体、字号、行距及连字。",
        &["font", "字体", "字号", "行距", "控制台字体", "连字"],
        APP,
        ide("platform.ide.impl"),
        "editor.font",
    )
    .source(
        "editor.preferences.fonts.default",
        "configurable.font.name",
        "messages.IdeBundle",
    )
    .under_group("group.editor")
    .weight(188)
,
BuiltinPageDescriptor::factory(
        "editor.console-font",
        "控制台字体",
        "配置控制台字体与字号。",
        &["console", "font", "控制台字体", "字体"],
        APP,
        ide("platform.ide.impl"),
        "editor.console-font",
    )
    .source(
        "reference.settingsdialog.IDE.editor.colors.ConsoleFont",
        "title.console.font",
        "messages.ApplicationBundle",
    )
    .parent("editor.colors")
    .weight(188)
,
BuiltinPageDescriptor::group_page(
        "editor.colors",
        "配色方案",
        "配置编辑器颜色与字体方案。",
        &[
            "color", "scheme", "配色方案", "主题", "高亮", "字体",
        ],
        APP,
        ide("platform.ide.impl"),
    )
    .source(
        "reference.settingsdialog.IDE.editor.colors",
        "title.colors.and.fonts",
        "messages.ApplicationBundle",
    )
    .dynamic()
    .under_group("group.editor")
    .weight(180)
,
BuiltinPageDescriptor::factory(
        "editor.code-style",
        "代码样式",
        "配置代码样式方案、换行与格式化设置。",
        &["code", "style", "代码样式", "格式化", "缩进"],
        PROJ,
        ide("platform.lang.impl"),
        "editor.code-style",
    )
    .source(
        "preferences.sourceCode",
        "configurable.CodeStyle.display.name",
        "messages.IdeBundle",
    )
    .dynamic()
    .under_group("group.editor")
    .weight(170)
,
BuiltinPageDescriptor::factory(
        "editor.inspections",
        "检查",
        "配置代码检查工具与检查配置文件。",
        &["inspections", "检查", "代码检查", "profile"],
        PROJ,
        ide("platform.lang.impl"),
        "editor.inspections",
    )
    .source(
        "Errors",
        "configurable.InspectionToolsConfigurable.display.name",
        "messages.CodeInsightBundle",
    )
    .provider("platform.settings.available")
    .under_group("group.editor")
    .weight(160)
,
BuiltinPageDescriptor::factory(
        "editor.templates",
        "文件和代码模板",
        "配置文件和代码模板。",
        &["file", "templates", "文件和代码模板", "模板"],
        PROJ,
        ide("platform.lang.impl"),
        "editor.templates",
    )
    .source(
        "fileTemplates",
        "title.file.templates",
        "messages.IdeBundle",
    )
    .provider("platform.settings.available")
    .under_group("group.editor")
    .weight(150)
,
BuiltinPageDescriptor::factory(
        "editor.encoding",
        "文件编码",
        "配置全局、项目和单个路径的文件编码。",
        &["file", "encoding", "文件编码", "编码", "utf"],
        PROJ,
        ide("platform.lang.impl"),
        "editor.encoding",
    )
    .source(
        "File.Encoding",
        "file.encodings.configurable",
        "messages.IdeBundle",
    )
    .provider("platform.settings.available")
    .under_group("group.editor")
    .weight(140)
,
BuiltinPageDescriptor::factory(
        "editor.live-templates",
        "实时模板",
        "管理实时模板与模板上下文。",
        &["live", "templates", "实时模板", "模板"],
        APP,
        ide("platform.lang.impl"),
        "editor.live-templates",
    )
    .source(
        "editing.templates",
        "templates.settings.page.title",
        "messages.CodeInsightBundle",
    )
    .under_group("group.editor")
    .weight(130)
,
BuiltinPageDescriptor::factory(
        "editor.file-types",
        "文件类型",
        "配置文件类型、扩展名与语法关联。",
        &["file", "types", "文件类型", "扩展名", "语法"],
        APP,
        ide("platform.lang.impl"),
        "editor.file-types",
    )
    .source(
        "preferences.fileTypes",
        "filetype.settings.title",
        "messages.FileTypesBundle",
    )
    .under_group("group.editor")
    .weight(120)
,
BuiltinPageDescriptor::factory(
        "editor.inlay-hints",
        "嵌入提示",
        "配置编辑器嵌入提示（Inlay Hints）显示。",
        &["inlay", "hints", "嵌入提示", "提示", "内联提示"],
        PROJ,
        ide("platform.lang.impl"),
        "editor.inlay-hints",
    )
    .source("inlay.hints", "settings.hints", "messages.ApplicationBundle")
    .provider("platform.settings.available")
    .parent("group.editor")
    .weight(1)
,
BuiltinPageDescriptor::factory(
        "editor.intentions",
        "意图",
        "配置可用的意图操作。",
        &["intentions", "意图", "操作"],
        APP,
        ide("platform.lang.impl"),
        "editor.intentions",
    )
    .source(
        "preferences.intentionPowerPack",
        "intention.settings",
        "messages.CodeInsightBundle",
    )
    .provider("platform.settings.available")
    .under_group("group.editor")
,
BuiltinPageDescriptor::factory(
        "editor.language-injection",
        "语言注入",
        "管理项目或 IDE 范围的语言注入规则。",
        &["language", "injection", "语言注入", "intellilang"],
        PROJ,
        ide("platform.langInjection.backend"),
        "editor.language-injection",
    )
    .source(
        "IntelliLang.Configuration",
        "configurable.InjectionsSettingsUI.display.name",
        "messages.IntelliLangBundle",
    )
    .non_default_project()
    .under_group("group.editor")
,
BuiltinPageDescriptor::group_page(
        "group.editor.proofread",
        "自然语言",
        "为在 IDE 中写入的文本配置拼写和语法检查。",
        &["natural", "language", "自然语言", "拼写", "语法", "proofread"],
        PROJ,
        plugin("grazi"),
    )
    .source(
        "proofread",
        "configurable.group.proofread.settings.display.name",
        "messages.OptionsBundle",
    )
    .under_group("group.editor")
,
BuiltinPageDescriptor::factory(
        "editor.spelling",
        "拼写",
        "配置拼写检查的保存字典、自定义字典与接受的单词。",
        &[
            "spelling", "拼写", "词典", "检查", "dictionary", "hunspell", "自定义字典",
            "接受的单词",
        ],
        PROJ,
        plugin("grazi"),
        "editor.spelling",
    )
    .source(
        "reference.settings.ide.settings.spelling",
        "spelling",
        "messages.SpellCheckerBundle",
    )
    .parent("group.editor.proofread")
,
BuiltinPageDescriptor::factory(
        "editor.grazi",
        "语法和风格",
        "配置语法和风格检查的文件类型、检查位置、规则与例外。",
        &["grammar", "style", "语法", "风格", "grazi"],
        APP,
        plugin("grazi"),
        "editor.grazi",
    )
    .source(
        "reference.settingsdialog.project.grazie",
        "grazie.settings.page.name",
        "messages.GrazieBundle",
    )
    .parent("group.editor.proofread")
,
BuiltinPageDescriptor::factory(
        "editor.reader-mode",
        "阅读器模式",
        "配置阅读器模式的显示选项与视觉格式。",
        &[
            "reader", "mode", "阅读器模式", "阅读器", "连字", "代码视觉提示", "格式",
        ],
        PROJ,
        ide("platform.lang.impl"),
        "editor.reader-mode",
    )
    .source(
        "editor.reader.mode",
        "title.reader.mode",
        "messages.LangBundle",
    )
    .provider("platform.settings.available")
    .under_group("group.editor")
,
    // ---------------------------------------------------------------- build group
    BuiltinPageDescriptor::factory(
        "build.tools",
        "构建工具",
        "构建脚本更改时自动同步已关联的外部项目。",
        &["build", "tools", "sync", "reload", "构建工具", "自动同步项目"],
        PROJ,
        ide("platform.externalSystem.impl"),
        "build.tools",
    )
    .source(
        "build.tools",
        "settings.build.tools.display.name",
        "messages.ExternalSystemBundle",
    )
    .under_group("group.build")
,
BuiltinPageDescriptor::factory(
        "build.debugger",
        "调试器",
        "配置调试窗口、执行位置和断点交互。",
        &["debugger", "调试器", "调试", "断点"],
        APP,
        ide("platform.debugger.impl.ui"),
        "build.debugger",
    )
    .source(
        "project.propDebugger",
        "debugger.configurable.display.name",
        "messages.XDebuggerBundle",
    )
    .dynamic()
    .provider("platform.settings.available")
    .under_group("group.build")
,
// RemoteServers requires an included ServerType; Runtime.Targets.Configurable checks
// RunTargetsEnabled. Plugins must contribute their own configurable with a real backend.
BuiltinPageDescriptor::factory(
        "build.run-widget",
        "运行微件",
        "配置运行工具栏的新进程排序和主配置切换。",
        &["run", "widget", "运行微件", "工具栏", "运行工具栏"],
        PROJ,
        ide("platform.execution.impl"),
        "build.run-widget",
    )
    .source_id("run.toolbar.configurable.title")
    .provider("platform.settings.available")
    .under_group("group.build")
,
// ------------------------------------------------------------- language group
BuiltinPageDescriptor::factory(
        "language.default-exclusions",
        "Default Exclusions",
        "配置分析时默认排除的文件与目录。",
        &["default", "exclusions", "默认排除", "排除", "忽略"],
        APP,
        ide("platform.lang.impl"),
        "language.default-exclusions",
    )
    .source(
        "analysis.ignore.defaults",
        "analysis.ignore.settings.defaults.display.name",
        "messages.LangBundle",
    )
    .provider("platform.settings.available")
    .parent("group.language")
,
BuiltinPageDescriptor::factory(
        "language.template-data-languages",
        "模板数据语言",
        "配置模板文件的数据语言映射。",
        &[
            "template", "data", "languages", "模板数据语言", "模板", "语言",
        ],
        PROJ,
        ide("platform.customization.min"),
        "language.template-data-languages",
    )
    .source(
        "Template Data Languages",
        "template.data.language.configurable",
        "messages.LangBundle",
    )
    .non_default_project()
    .under_group("group.language")
,
// ----------------------------------------------------------- Mermaid (bundled)
BuiltinPageDescriptor::factory(
    "language.mermaid",
    "Mermaid",
    "配置 Mermaid 图表主题。",
    &["mermaid", "diagram", "图表", "主题", "语言和框架"],
    APP,
    plugin("mermaid"),
    "language.mermaid",
)
.source(
    "Settings.Mermaid",
    "mermaid.settings.name",
    "messages.MermaidBundle",
)
.under_group("group.language")
,
// ------------------------------------------------- Schemas and DTDs (bundled xml/json)
    BuiltinPageDescriptor::group_page(
        "language.external-resources",
        "架构和 DTD",
        "配置外部资源、XML/JSON 架构映射与 XML 目录。",
        &[
            "schemas", "dtd", "架构", "DTD", "XML", "JSON", "架构映射", "catalog",
        ],
        PROJ,
        plugin("xml"),
    )
    .source(
        "preferences.externalResources",
        "xml.external.resource.display.name",
        "messages.XmlBundle",
    )
    .under_group("group.language")
,
BuiltinPageDescriptor::factory(
        "language.default-xml-schemas",
        "默认 XML 架构",
        "配置默认 HTML 文档类型与 XML Schema 版本。",
        &[
            "xml", "schema", "html", "doctype", "默认 XML 架构", "架构", "dtd", "文档类型",
        ],
        PROJ,
        plugin("xml"),
        "language.default-xml-schemas",
    )
    .source(
        "xml.defaultSchemas",
        "configurable.DefaultSchemasConfigurable.display.name",
        "messages.XmlBundle",
    )
    .parent("language.external-resources")
    .weight(4)
,
BuiltinPageDescriptor::factory(
        "language.json-schema",
        "JSON 架构映射",
        "配置 JSON 架构文件与文件映射。",
        &[
            "json", "schema", "JSON 架构映射", "架构", "映射", "json schema",
        ],
        PROJ,
        plugin("json"),
        "language.json-schema",
    )
    .source(
        "settings.json.schema",
        "configurable.JsonSchemaMappingsConfigurable.display.name",
        "messages.JsonBundle",
    )
    .non_default_project()
    .parent("language.external-resources")
    .weight(3)
,
BuiltinPageDescriptor::factory(
        "language.json-schema.remote",
        "远程 JSON 架构",
        "配置从远程源下载与自动应用 JSON 架构。",
        &[
            "json", "schema", "remote", "远程 JSON 架构", "远程", "架构", "schemastore",
        ],
        PROJ,
        plugin("json"),
        "language.json-schema.remote",
    )
    .source(
        "settings.json.schema.catalog",
        "configurable.JsonSchemaCatalogConfigurable.display.name",
        "messages.JsonBundle",
    )
    .non_default_project()
    .parent("language.external-resources")
    .weight(2)
,
BuiltinPageDescriptor::factory(
        "language.xml.catalog",
        "XML 目录",
        "指定 XML Catalog 属性文件路径。",
        &["xml", "catalog", "XML 目录", "目录", "dtd"],
        PROJ,
        plugin("xml"),
        "language.xml.catalog",
    )
    .source(
        "xml.catalog",
        "configurable.XMLCatalogConfigurable.display.name",
        "messages.XmlBundle",
    )
    .parent("language.external-resources")
    .weight(1)
,
// ----------------------------------------------------------------- tools group
    BuiltinPageDescriptor::factory(
        "tools.actions-on-save",
        "保存时的操作",
        "配置保存文件时自动执行的操作。",
        &[
            "actions", "save", "保存时的操作", "保存", "格式化",
        ],
        PROJ,
        ide("platform.ide.impl"),
        "tools.actions-on-save",
    )
    .source(
        "actions.on.save",
        "actions.on.save.page.title",
        "messages.IdeBundle",
    )
    .provider(
        "platform.ide.actionsOnSave.impl.ActionsOnSaveConfigurable$ActionsOnSaveConfigurableProvider",
    )
    .under_group("group.tools")
,
BuiltinPageDescriptor::group_page(
        "tools.diff-merge",
        "差异与合并",
        "配置差异查看与合并工具。",
        &["diff", "merge", "差异", "合并", "外部差异工具"],
        APP,
        ide("platform.diff.impl"),
    )
    .source(
        "diff.base",
        "configurable.DiffSettingsConfigurable.display.name",
        "messages.DiffBundle",
    )
    .under_group("group.tools")
,
BuiltinPageDescriptor::factory(
        "tools.external-diff-tools",
        "外部差异工具",
        "配置外部差异与合并工具。",
        &["external", "diff", "外部差异工具", "差异", "合并"],
        APP,
        ide("platform.diff.impl"),
        "tools.external-diff-tools",
    )
    .source(
        "diff.external",
        "configurable.ExternalDiffSettingsConfigurable.display.name",
        "messages.DiffBundle",
    )
    .parent("tools.diff-merge")
,
BuiltinPageDescriptor::factory(
        "tools.external-tools",
        "外部工具",
        "配置外部工具与命令。",
        &["external", "tools", "外部工具", "命令"],
        APP,
        ide("platform.execution.impl"),
        "tools.external-tools",
    )
    .source("preferences.externalTools", "tools.settings.title", "messages.ToolsBundle")
    .under_group("group.tools")
,
BuiltinPageDescriptor::factory(
        "tools.startup-tasks",
        "启动任务",
        "配置项目打开时执行的启动任务。",
        &["startup", "tasks", "启动任务", "启动"],
        PROJ,
        ide("platform.execution.impl"),
        "tools.startup-tasks",
    )
    .source(
        "preferences.startup.tasks",
        "configurable.ProjectStartupConfigurable.display.name",
        "messages.ExecutionBundle",
    )
    .non_default_project()
    .provider(
        "platform.execution.startup.ProjectStartupConfigurable$ProjectStartupConfigurableProvider",
    )
    .under_group("group.tools")
,
BuiltinPageDescriptor::group_page(
        "tools.web-browsers",
        "Web 浏览器和预览",
        "配置 Web 浏览器与预览设置。",
        &["web", "browsers", "浏览器", "预览", "live preview"],
        APP,
        ide("platform.ide.impl"),
    )
    .source(
        "reference.settings.ide.settings.web.browsers",
        "browsers.settings",
        "messages.IdeBundle",
    )
    .under_group("group.tools")
,
BuiltinPageDescriptor::factory(
        "tools.web-browsers.live-preview",
        "Live Preview and Built-in Server",
        "配置在浏览器和内置预览中重新加载页面的时机。",
        &[
            "live",
            "preview",
            "内置服务器",
            "预览",
            "server",
        ],
        APP,
        ide("platform.ide.impl"),
        "tools.web-browsers.live-preview",
    )
    .source(
        "reference.settings.ide.settings.web.browsers.live.preview",
        "browsers.live.preview.settings",
        "messages.IdeBundle",
    )
    .parent("tools.web-browsers")
,
];
