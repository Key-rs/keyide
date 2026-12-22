//! 已移除的 IDEA bundled-plugin 占位页的测试夹具：只用于保留页面/层级/通用表单单测覆盖；
//! 生产目录不再内置这些未实现插件页。

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::settings::SettingScope;
use keyide_platform::ui::settings::{
    ConfigurableEP, contribute_application_configurable, contribute_project_configurable,
};
use keyide_ui::api::settings::pages::{
    OptionKind, OptionSpec, SectionSpec, register_generic_page_spec,
};

/// 已移除的 bundled-plugin 页面仅为测试夹具保留的最小通用表单规格；
/// 生产目录不再包含这些页面的规格数据。
fn fixture_generic_spec(page_id: &str) -> Option<Vec<SectionSpec>> {
    match page_id {
        "editor.spelling" => Some(vec![SectionSpec {
            title: "",
            description: "",
            options: vec![
                OptionSpec {
                    key: "enabled",
                    label: "启用拼写检查",
                    help: "检查注释与字符串中的拼写。",
                    kind: OptionKind::Bool { default: true },
                },
                OptionSpec {
                    key: "language",
                    label: "语言",
                    help: "选择拼写检查词典语言。",
                    kind: OptionKind::Choice {
                        default: "美国英语",
                        choices: &["美国英语", "英国英语", "简体中文"],
                    },
                },
                OptionSpec {
                    key: "dictionary",
                    label: "自定义词典",
                    help: "每行一个单词的词典文件。",
                    kind: OptionKind::Path {
                        default: "",
                        placeholder: "例如 D:\\dict\\project.dic",
                        required: false,
                    },
                },
                OptionSpec {
                    key: "max_file_size_kb",
                    label: "最大文件大小（KB）",
                    help: "超过该大小的文件跳过检查，范围 10–10240。",
                    kind: OptionKind::Int {
                        default: 500,
                        min: 10,
                        max: 10240,
                    },
                },
            ],
        }]),

        "editor.grazi" => Some(vec![SectionSpec {
            title: "",
            description: "",
            options: vec![
                OptionSpec {
                    key: "enabled",
                    label: "启用语法和风格检查",
                    help: "检查注释与文档中的语法问题。",
                    kind: OptionKind::Bool { default: true },
                },
                OptionSpec {
                    key: "ruleset",
                    label: "规则集",
                    help: "选择检查严格程度。",
                    kind: OptionKind::Choice {
                        default: "默认",
                        choices: &["默认", "严格", "宽松"],
                    },
                },
                OptionSpec {
                    key: "ignore_words",
                    label: "忽略词列表",
                    help: "以逗号分隔的单词。",
                    kind: OptionKind::Text {
                        default: "",
                        placeholder: "例如 keyide, gpui",
                        required: false,
                    },
                },
            ],
        }]),
        "language.default-xml-schemas" => Some(vec![SectionSpec {
            title: "",
            description: "",
            options: vec![
                OptionSpec {
                    key: "enabled",
                    label: "启用默认架构",
                    help: "加载内置默认 XML 架构。",
                    kind: OptionKind::Bool { default: true },
                },
                OptionSpec {
                    key: "schema_mapping",
                    label: "架构映射",
                    help: "命名空间到架构路径的映射。",
                    kind: OptionKind::Text {
                        default: "",
                        placeholder: "namespace=path",
                        required: false,
                    },
                },
                OptionSpec {
                    key: "auto_detect",
                    label: "自动检测架构",
                    help: "打开 XML 时自动匹配架构。",
                    kind: OptionKind::Bool { default: true },
                },
            ],
        }]),
        "language.xml.catalog" => Some(vec![SectionSpec {
            title: "",
            description: "",
            options: vec![
                OptionSpec {
                    key: "use_catalog",
                    label: "使用 XML 目录",
                    help: "解析 XML 时参考目录映射。",
                    kind: OptionKind::Bool { default: true },
                },
                OptionSpec {
                    key: "catalog_path",
                    label: "目录文件路径",
                    help: "本地 XML Catalog 路径。",
                    kind: OptionKind::Path {
                        default: "",
                        placeholder: "catalog.xml",
                        required: false,
                    },
                },
                OptionSpec {
                    key: "prefer_public_id",
                    label: "优先 Public ID",
                    help: "匹配时优先使用 Public ID。",
                    kind: OptionKind::Bool { default: false },
                },
            ],
        }]),
        "language.json-schema" => Some(vec![SectionSpec {
            title: "",
            description: "",
            options: vec![
                OptionSpec {
                    key: "version",
                    label: "默认架构版本",
                    help: "选择缺省 JSON Schema 草案。",
                    kind: OptionKind::Choice {
                        default: "Draft 7",
                        choices: &["Draft 7", "Draft 2019-09", "Draft 2020-12"],
                    },
                },
                OptionSpec {
                    key: "validate",
                    label: "自动验证",
                    help: "编辑时根据 $schema 验证 JSON。",
                    kind: OptionKind::Bool { default: true },
                },
            ],
        }]),
        "language.json-schema.remote" => Some(vec![SectionSpec {
            title: "",
            description: "",
            options: vec![
                OptionSpec {
                    key: "catalog_url",
                    label: "架构目录 URL",
                    help: "远程 schema 目录地址。",
                    kind: OptionKind::Text {
                        default: "https://www.schemastore.org/api/json/catalog.json",
                        placeholder: "https://...",
                        required: false,
                    },
                },
                OptionSpec {
                    key: "auto_download",
                    label: "自动下载架构",
                    help: "打开 JSON 文件时按需下载。",
                    kind: OptionKind::Bool { default: true },
                },
                OptionSpec {
                    key: "cache_hours",
                    label: "缓存时间（小时）",
                    help: "范围 1–720。",
                    kind: OptionKind::Int {
                        default: 24,
                        min: 1,
                        max: 720,
                    },
                },
            ],
        }]),
        "language.mermaid" => Some(vec![SectionSpec {
            title: "",
            description: "",
            options: vec![
                OptionSpec {
                    key: "enabled",
                    label: "启用图表预览",
                    help: "渲染 Markdown 中的 Mermaid 代码块。",
                    kind: OptionKind::Bool { default: true },
                },
                OptionSpec {
                    key: "theme",
                    label: "图表主题",
                    help: "选择图表配色主题。",
                    kind: OptionKind::Choice {
                        default: "跟随 IDE",
                        choices: &["跟随 IDE", "暗色", "亮色", "中性"],
                    },
                },
                OptionSpec {
                    key: "max_width",
                    label: "最大宽度（px）",
                    help: "范围 200–2000。",
                    kind: OptionKind::Int {
                        default: 800,
                        min: 200,
                        max: 2000,
                    },
                },
            ],
        }]),
        _ => None,
    }
}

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
        for id in [
            "editor.spelling",
            "editor.grazi",
            "language.default-xml-schemas",
            "language.xml.catalog",
            "language.json-schema",
            "language.json-schema.remote",
            "language.mermaid",
        ] {
            register_generic_page_spec(id, move || fixture_generic_spec(id).unwrap_or_default());
        }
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
