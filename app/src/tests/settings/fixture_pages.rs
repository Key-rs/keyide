//! 已移除的 IDEA bundled-plugin 占位页的测试夹具：只用于保留页面/层级/通用表单单测覆盖；
//! 生产目录不再内置这些未实现插件页。

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::settings::SettingScope;
use keyide_platform::ui::settings::{
    ConfigurableEP, contribute_application_configurable, contribute_project_configurable,
};

fn app_page(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    keywords: &[&'static str],
    parent: Option<&'static str>,
    group: Option<&'static str>,
) -> ConfigurableEP {
    let mut ep = ConfigurableEP::new(id, title)
        .with_description(description)
        .with_keywords(keywords.iter().copied())
        .in_scope(SettingScope::Application)
        .with_factory_key("generic.page");
    if let Some(parent) = parent {
        ep = ep.with_parent(parent);
    }
    if let Some(group) = group {
        ep = ep.with_group(group);
    }
    ep
}

fn project_page(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    keywords: &[&'static str],
    parent: Option<&'static str>,
    group: Option<&'static str>,
) -> ConfigurableEP {
    app_page(id, title, description, keywords, parent, group).in_scope(SettingScope::Project)
}

pub struct GenericPageFixturePlugin;

impl Plugin for GenericPageFixturePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("test.generic-pages", "Generic Page Fixture", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        // Smart Keys 子页
        for (id, title, desc, kw) in [
            (
                "editor.code.smart-keys.html-css",
                "HTML/CSS",
                "配置 HTML/CSS 智能键选项。",
                &["html", "css", "智能键"][..],
            ),
            (
                "editor.code.smart-keys.json",
                "JSON",
                "配置 JSON 智能键选项。",
                &["json", "智能键"][..],
            ),
            (
                "editor.code.smart-keys.markdown",
                "Markdown",
                "配置 Markdown 智能键选项。",
                &["markdown", "智能键"][..],
            ),
            (
                "editor.code.smart-keys.yaml",
                "YAML",
                "配置 YAML 智能键选项。",
                &["yaml", "智能键"][..],
            ),
        ] {
            let ep = app_page(id, title, desc, kw, Some("editor.code.smart-keys"), None)
                .with_slot("editorSmartKeysConfigurable");
            contribute_application_configurable(host, ep);
        }
        // 自然语言
        let mut proofread = app_page(
            "group.editor.proofread",
            "自然语言",
            "为在 IDE 中写入的文本配置拼写和语法检查",
            &["natural", "language", "自然语言", "拼写", "语法"],
            Some("group.editor"),
            None,
        );
        proofread = proofread.as_group();
        contribute_application_configurable(host, proofread);
        contribute_project_configurable(
            host,
            project_page(
                "editor.spelling",
                "拼写",
                "配置拼写检查词典与规则。",
                &["spelling", "拼写"],
                Some("group.editor.proofread"),
                None,
            ),
        );
        contribute_application_configurable(
            host,
            app_page(
                "editor.grazi",
                "语法和风格",
                "配置语法与风格检查。",
                &["grammar", "style", "语法"],
                Some("group.editor.proofread"),
                None,
            ),
        );
        // 语言/架构
        let mut external = app_page(
            "language.external-resources",
            "架构和 DTD",
            "配置 XML/JSON 架构映射与 DTD 资源。",
            &["schemas", "dtd", "架构", "XML", "JSON"],
            None,
            Some("group.language"),
        );
        external = external.as_group();
        contribute_project_configurable(host, external);
        for (id, title, desc, kw) in [
            (
                "language.default-xml-schemas",
                "默认 XML 架构",
                "配置默认 XML 架构映射。",
                &["xml", "schema", "架构"][..],
            ),
            (
                "language.xml.catalog",
                "XML 目录",
                "配置 XML 目录与 DTD 解析。",
                &["xml", "catalog", "XML 目录"][..],
            ),
            (
                "language.json-schema",
                "JSON 架构映射",
                "配置 JSON 架构映射规则。",
                &["json", "schema", "映射"][..],
            ),
            (
                "language.json-schema.remote",
                "远程 JSON 架构",
                "配置远程 JSON 架构目录。",
                &["json", "schema", "远程"][..],
            ),
        ] {
            contribute_project_configurable(
                host,
                project_page(
                    id,
                    title,
                    desc,
                    kw,
                    Some("language.external-resources"),
                    None,
                ),
            );
        }
        contribute_application_configurable(
            host,
            app_page(
                "language.mermaid",
                "Mermaid",
                "配置 Mermaid 图表预览。",
                &["mermaid", "图表", "预览"],
                None,
                Some("group.language"),
            ),
        );
        // AI / MCP
        let mut mcp = app_page(
            "ai.mcp-server",
            "MCP 服务器",
            "配置 IDE 作为 MCP 服务器对外暴露的能力。",
            &["ai", "mcp", "server", "MCP 服务器"],
            None,
            Some("group.ai"),
        );
        mcp = mcp.as_group();
        contribute_application_configurable(host, mcp);
        contribute_application_configurable(
            host,
            app_page(
                "ai.mcp-server.tools",
                "公开的工具",
                "选择通过 MCP 服务器公开的工具。",
                &["mcp", "tools", "工具"],
                Some("ai.mcp-server"),
                None,
            ),
        );
    }
}
