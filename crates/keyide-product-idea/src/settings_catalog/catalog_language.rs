//! 设置目录：语言和框架（R3-02 按 IDEA Community 2026.3 实机裁剪）。
//!
//! 本机 IDEA Community 2026.3（`D:\Program Files\JetBrains\IntelliJ IDEA OSS\plugins`）只捆绑
//! Java/Kotlin/Groovy、Maven/Gradle、JSON/YAML/TOML/Markdown/Mermaid/HTML/XML 等插件，没有
//! C/C++、Rust、Python、JavaScript/TypeScript、QML、Devicetree、PlatformIO、SQL、XSLT、CSS
//! 等插件；因此移除这些 Ultimate/CLion 独有页面。保留产品已接通的 `language.servers` 页、
//! 实机可见的 Markdown/Mermaid，以及 “架构和 DTD”（Schemas and DTDs，实机 HTTP 搜索树中可见
//! `Languages & Frameworks > Schemas and DTDs > Default XML Schemas`）。

use super::tree::{NodeKind, TreeNode};
use super::{group, leaf, live};

const DESC_LANGUAGE: &str = "配置与项目中使用的特定框架和技术相关的设置";
const DESC_LANGUAGE_SERVERS: &str = "配置语言服务器（LSP）的应用级/工程级覆盖：启用状态、命令、参数与环境变量，并查看健康状态、日志与重启入口。";

pub fn language() -> TreeNode {
    group(
        "group.language",
        "语言和框架",
        DESC_LANGUAGE,
        vec![
            live(
                "language.servers",
                "语言服务器",
                DESC_LANGUAGE_SERVERS,
                NodeKind::LanguageServers,
                "language server lsp rust analyzer clangd 语言服务器 服务器 命令 参数 环境变量 健康 日志 重启",
            )
            .project_scoped(),
            group(
                "language.java",
                "Java",
                "配置 Java 语言与 JVM 相关选项。",
                vec![leaf("language.java.jvm-logging", "JVM 日志记录")],
            )
            .project_scoped(),
            group(
                "language.kotlin",
                "Kotlin",
                "配置 Kotlin 语言选项与脚本支持。",
                vec![leaf("language.kotlin.scripting", "Kotlin 脚本")],
            )
            .project_scoped(),
            leaf("language.groovy", "Groovy"),
            leaf("language.html", "HTML"),
            leaf("language.xml", "XML"),
            leaf("language.json", "JSON"),
            leaf("language.yaml", "YAML"),
            leaf("language.toml", "TOML"),
            leaf("language.markdown", "Markdown"),
            leaf("language.mermaid", "Mermaid"),
            group(
                "language.external-resources",
                "架构和 DTD",
                "配置 XML/JSON 架构映射与 DTD 资源。",
                vec![
                    leaf("language.json-schema", "JSON 架构映射"),
                    leaf("language.json-schema.remote", "远程 JSON 架构"),
                    leaf("language.default-xml-schemas", "默认 XML 架构"),
                    leaf("language.xml.catalog", "XML 目录"),
                ],
            ),
        ],
    )
}
