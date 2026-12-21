//! Bundled-plugin 拥有的设置页描述符（按 Community plugin id 归属登记）。
//!
//! 这些页面的 owner 为 `BuiltinOwner::Plugin(plugin_id)`，不进入 IDE 自有内置表；
//! 随插件禁用/卸载按 owner 过滤；后续随对应插件 crate 实现拆到各插件 `contribute()`。
//! 现有 keyide-plugin-git/terminal/vcs-github 已改由各自插件 crate 贡献，不在此表。

use keyide_platform::settings::SettingScope;

use super::{BuiltinOwner, BuiltinPageDescriptor};

const APP: SettingScope = SettingScope::Application;
const PROJ: SettingScope = SettingScope::Project;

const fn plugin(plugin_id: &'static str) -> BuiltinOwner {
    BuiltinOwner::Plugin(plugin_id)
}

const SLOT_SMART_KEYS: &str = "editorSmartKeysConfigurable";

pub const BUNDLED_PLUGIN_PAGES: &[BuiltinPageDescriptor] = &[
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
        plugin("com.intellij.grid"),
        "data-editors",
    )
    .source(
        "database.data.views.appearance",
        "configurable.DatabaseSettingsConfigurable.DataViews.display.name",
        "messages.IdeBundle",
    )
    .under_group("group.appearance")
    .weight(100),
    BuiltinPageDescriptor::generic(
        "editor.code.smart-keys.html-css",
        "HTML/CSS",
        "配置 HTML/CSS 智能键选项。",
        &["html", "css", "智能键", "HTML/CSS"],
        APP,
        plugin("com.intellij.xml"),
    )
    .source(
        "editor.preferences.webOptions",
        "web.editor.configuration.title",
        "messages.XmlBundle",
    )
    .parent("editor.code.smart-keys")
    .slot(SLOT_SMART_KEYS),
    BuiltinPageDescriptor::generic(
        "editor.code.smart-keys.json",
        "JSON",
        "配置 JSON 智能键选项。",
        &["json", "智能键"],
        APP,
        plugin("com.intellij.modules.json"),
    )
    .source(
        "editor.preferences.jsonOptions",
        "configurable.JsonSmartKeysConfigurable.display.name",
        "messages.JsonBundle",
    )
    .parent("editor.code.smart-keys")
    .slot(SLOT_SMART_KEYS),
    BuiltinPageDescriptor::generic(
        "editor.code.smart-keys.markdown",
        "Markdown",
        "配置 Markdown 智能键选项。",
        &["markdown", "智能键"],
        APP,
        plugin("org.intellij.plugins.markdown"),
    )
    .source(
        "Settings.Markdown.SmartKeys",
        "markdown.smart.keys.configurable.name",
        "messages.MarkdownBundle",
    )
    .parent("editor.code.smart-keys")
    .slot(SLOT_SMART_KEYS),
    BuiltinPageDescriptor::generic(
        "editor.code.smart-keys.yaml",
        "YAML",
        "配置 YAML 智能键选项。",
        &["yaml", "智能键"],
        APP,
        plugin("org.jetbrains.plugins.yaml"),
    )
    .source(
        "editor.preferences.yamlOptions",
        "yaml.smartkeys.option.title",
        "messages.YAMLBundle",
    )
    .parent("editor.code.smart-keys")
    .slot(SLOT_SMART_KEYS),
    BuiltinPageDescriptor::generic(
        "editor.copyright",
        "版权",
        "配置版权声明模板与作用范围。",
        &["copyright", "版权", "声明", "许可证"],
        PROJ,
        plugin("com.intellij.copyright"),
    )
    .source(
        "copyright",
        "configurable.CopyrightProjectConfigurable.display.name",
        "messages.CopyrightBundle",
    )
    .dynamic()
    .under_group("group.editor")
    .weight(110),
    BuiltinPageDescriptor::generic(
        "editor.emmet",
        "Emmet",
        "配置 Emmet 缩写展开选项。",
        &["emmet", "缩写", "html", "css"],
        APP,
        plugin("com.intellij.xml"),
    )
    .source(
        "reference.idesettings.emmet",
        "emmet.configuration.title",
        "messages.XmlEmmetBundle",
    )
    .dynamic()
    .provider("com.intellij.xml.emmet.EmmetConfigurableProvider")
    .under_group("group.editor"),
    BuiltinPageDescriptor::group_page(
        "group.editor.proofread",
        "自然语言",
        "为在 IDE 中写入的文本配置拼写和语法检查",
        &[
            "natural",
            "language",
            "自然语言",
            "拼写",
            "语法",
            "proofread",
            "spelling",
            "grammar",
        ],
        APP,
        plugin("tanvd.grazi"),
    )
    .source(
        "proofread",
        "configurable.group.proofread.settings.display.name",
        "messages.OptionsBundle",
    )
    .parent("group.editor"),
    BuiltinPageDescriptor::generic(
        "editor.spelling",
        "拼写",
        "配置拼写检查词典与规则。",
        &["spelling", "拼写", "词典", "检查"],
        PROJ,
        plugin("tanvd.grazi"),
    )
    .source(
        "reference.settings.ide.settings.spelling",
        "spelling",
        "messages.SpellCheckerBundle",
    )
    .parent("group.editor.proofread"),
    BuiltinPageDescriptor::generic(
        "editor.grazi",
        "语法和风格",
        "配置语法与风格检查。",
        &["grammar", "style", "语法", "风格", "grazie"],
        APP,
        plugin("tanvd.grazi"),
    )
    .source(
        "reference.settingsdialog.project.grazie",
        "grazie.settings.page.name",
        "messages.GrazieBundle",
    )
    .parent("group.editor.proofread"),
    BuiltinPageDescriptor::generic(
        "editor.textmate",
        "TextMate 捆绑包",
        "配置 TextMate 语法捆绑包。",
        &["textmate", "bundles", "捆绑包", "语法"],
        APP,
        plugin("org.jetbrains.plugins.textmate"),
    )
    .source(
        "reference.settingsdialog.textmate.bundles",
        "configurable.TextMateConfigurableProvider.display.name",
        "messages.IdeBundle",
    )
    .provider("com.intellij.plugins.textmate.TextMateConfigurableProvider")
    .under_group("group.editor"),
    BuiltinPageDescriptor::generic(
        "editor.todo",
        "TODO",
        "配置 TODO 模式与过滤器。",
        &["todo", "待办", "模式", "过滤器"],
        APP,
        plugin("com.intellij.todo"),
    )
    .source(
        "preferences.toDoOptions",
        "title.todo",
        "messages.IdeBundle",
    )
    .under_group("group.editor"),
    BuiltinPageDescriptor::factory(
        "vcs.gitlab",
        "GitLab",
        "配置 GitLab 账户与集成设置。",
        &["gitlab", "版本控制", "账户"],
        PROJ,
        plugin("org.jetbrains.plugins.gitlab"),
        "vcs.gitlab",
    )
    .source_id("org.jetbrains.plugins.gitlab.GitLabSettingsConfigurable")
    .parent("vcs")
    .weight(-500),
    BuiltinPageDescriptor::generic(
        "build.coverage",
        "覆盖率",
        "配置覆盖率运行与报告选项。",
        &["coverage", "覆盖率", "测试", "报告"],
        PROJ,
        plugin("com.intellij.platform.coverage"),
    )
    .source(
        "coverage",
        "configurable.CoverageOptionsConfigurable.display.name",
        "messages.CoverageBundle",
    )
    .under_group("group.build"),
    BuiltinPageDescriptor::generic(
        "language.markdown",
        "Markdown",
        "配置 Markdown 预览与格式化。",
        &["markdown", "语言", "预览", "格式化"],
        PROJ,
        plugin("org.intellij.plugins.markdown"),
    )
    .source(
        "Settings.Markdown",
        "markdown.settings.name",
        "messages.MarkdownBundle",
    )
    .under_group("group.language"),
    BuiltinPageDescriptor::generic(
        "language.mermaid",
        "Mermaid",
        "配置 Mermaid 图表预览。",
        &["mermaid", "图表", "预览", "语言"],
        APP,
        plugin("com.intellij.mermaid"),
    )
    .source(
        "Settings.Mermaid",
        "mermaid.settings.name",
        "messages.MermaidBundle",
    )
    .under_group("group.language"),
    BuiltinPageDescriptor::group_page(
        "language.external-resources",
        "架构和 DTD",
        "配置 XML/JSON 架构映射与 DTD 资源。",
        &["schemas", "dtd", "架构", "DTD", "XML", "JSON", "架构映射"],
        PROJ,
        plugin("com.intellij.xml"),
    )
    .source(
        "preferences.externalResources",
        "xml.external.resource.display.name",
        "messages.XmlBundle",
    )
    .under_group("group.language"),
    BuiltinPageDescriptor::generic(
        "language.default-xml-schemas",
        "默认 XML 架构",
        "配置默认 XML 架构映射。",
        &["xml", "schema", "默认 XML 架构", "架构", "dtd"],
        PROJ,
        plugin("com.intellij.xml"),
    )
    .source(
        "xml.defaultSchemas",
        "configurable.DefaultSchemasConfigurable.display.name",
        "messages.XmlBundle",
    )
    .parent("language.external-resources"),
    BuiltinPageDescriptor::generic(
        "language.xml.catalog",
        "XML 目录",
        "配置 XML 目录与 DTD 解析。",
        &["xml", "catalog", "XML 目录", "目录", "dtd"],
        PROJ,
        plugin("com.intellij.xml"),
    )
    .source(
        "xml.catalog",
        "configurable.XMLCatalogConfigurable.display.name",
        "messages.XmlBundle",
    )
    .parent("language.external-resources"),
    BuiltinPageDescriptor::generic(
        "language.json-schema",
        "JSON 架构映射",
        "配置 JSON 架构映射规则。",
        &["json", "schema", "JSON 架构映射", "架构", "映射"],
        PROJ,
        plugin("com.intellij.modules.json"),
    )
    .source(
        "settings.json.schema",
        "configurable.JsonSchemaMappingsConfigurable.display.name",
        "messages.JsonBundle",
    )
    .non_default_project()
    .parent("language.external-resources"),
    BuiltinPageDescriptor::generic(
        "language.json-schema.remote",
        "远程 JSON 架构",
        "配置远程 JSON 架构目录。",
        &["json", "schema", "remote", "远程 JSON 架构", "远程", "架构"],
        PROJ,
        plugin("com.intellij.modules.json"),
    )
    .source(
        "settings.json.schema.catalog",
        "configurable.JsonSchemaCatalogConfigurable.display.name",
        "messages.JsonBundle",
    )
    .non_default_project()
    .parent("language.external-resources"),
    // -------------------------------------------------------------------- ai group
    BuiltinPageDescriptor::group_page(
        "ai.mcp-server",
        "MCP 服务器",
        "配置 IDE 作为 MCP 服务器对外暴露的能力。",
        &["ai", "mcp", "server", "MCP 服务器", "服务器", "工具"],
        APP,
        plugin("com.intellij.mcpServer"),
    )
    .source(
        "com.intellij.mcpserver.settings",
        "mcp.server.configurable.name",
        "messages.McpServerBundle",
    )
    .under_group("group.ai"),
    BuiltinPageDescriptor::generic(
        "ai.mcp-server.tools",
        "公开的工具",
        "选择通过 MCP 服务器公开的工具。",
        &["mcp", "tools", "公开的工具", "工具", "服务器"],
        APP,
        plugin("com.intellij.mcpServer"),
    )
    .source(
        "com.intellij.mcpserver.settings.filter",
        "configurable.mcp.tool.filter",
        "messages.McpServerBundle",
    )
    .parent("ai.mcp-server"),
    BuiltinPageDescriptor::generic(
        "tools.csv-formats",
        "CSV 格式",
        "配置 CSV 文件的格式与分隔符。",
        &["csv", "格式", "分隔符", "表格"],
        APP,
        plugin("com.intellij.grid"),
    )
    .source(
        "database.data.csv.formats",
        "configurable.DatabaseSettingsConfigurable.CsvFormats.display.name",
        "messages.DataGridBundle",
    )
    .under_group("group.tools"),
    BuiltinPageDescriptor::generic(
        "tools.features-trainer",
        "Features Trainer",
        "配置 Features Trainer 学习提示。",
        &[
            "features",
            "trainer",
            "Features Trainer",
            "功能训练",
            "学习",
        ],
        APP,
        plugin("training"),
    )
    .source(
        "FeaturesTrainerSettingsPanel",
        "learn.options.panel.name",
        "messages.LearnBundle",
    )
    .under_group("group.tools"),
];
