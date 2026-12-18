//! 设置目录：语言和框架（P7.1）。

use super::catalog::{group, leaf, live};
use super::tree::{NodeKind, TreeNode};

const DESC_LANGUAGE: &str = "配置与项目中使用的特定框架和技术相关的设置";
const DESC_LANGUAGE_SERVERS: &str = "配置语言服务器（LSP）的应用级/工程级覆盖：启用状态、命令、参数与环境变量，并查看健康状态、日志与重启入口。";
const DESC_PYTHON: &str =
    "配置关键 Python 开发设置以自定义您的编码、调试、数据可视化和文档工作流。";
const DESC_PYTHON_TOOLS: &str = "配置外部 Python 工具设置。";

pub(super) fn language() -> TreeNode {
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
            ),
            group(
                "language.cpp",
                "C/C++",
                "配置 C/C++ 语言分析、Clangd 与代码生成选项。",
                vec![
                    leaf("language.cpp.clangd", "Clangd"),
                    leaf("language.cpp.clang-tidy", "Clang-Tidy"),
                    leaf("language.cpp.general", "常规"),
                    leaf("language.cpp.codegen", "代码生成"),
                    leaf("language.cpp.includes", "#include 的顺序"),
                    leaf("language.cpp.internal", "内部"),
                ],
            ),
            leaf("language.qml", "QML"),
            group(
                "language.rust",
                "Rust",
                "配置 Rust 工具链、Rustfmt 与 Cargo。",
                vec![
                    leaf("language.rust.linter", "外部 Linter"),
                    leaf("language.rust.rustfmt", "Rustfmt"),
                    leaf("language.rust.cargo", "Cargo"),
                ],
            ),
            leaf("language.devicetree", "Devicetree"),
            group(
                "language.javascript",
                "JavaScript",
                "配置 JavaScript 库、代码质量工具与打包器。",
                vec![
                    leaf("language.javascript.libs", "库"),
                    group(
                        "language.javascript.linters",
                        "代码质量工具",
                        "配置 ESLint、JSHint 等 JavaScript 检查工具。",
                        vec![
                            leaf("language.javascript.eslint", "ESLint"),
                            leaf("language.javascript.jshint", "JSHint"),
                        ],
                    ),
                    leaf("language.javascript.templates", "模板"),
                    leaf("language.javascript.storybook", "Storybook"),
                    leaf("language.javascript.prettier", "Prettier"),
                    leaf("language.javascript.styled-components", "样式化组件"),
                    leaf("language.javascript.vite", "Vite"),
                    leaf("language.javascript.webpack", "Webpack"),
                ],
            ),
            leaf("language.js-runtime", "JavaScript 运行时"),
            leaf("language.markdown", "Markdown"),
            leaf("language.mermaid", "Mermaid"),
            leaf("language.nodejs", "Node.js"),
            leaf("language.platformio", "PlatformIO"),
            leaf("language.sql-dialects", "SQL 方言"),
            leaf("language.sql-scopes", "SQL 解析作用域"),
            group(
                "language.typescript",
                "TypeScript",
                "配置 TypeScript 编译、Angular 与 Vue 支持。",
                vec![
                    leaf("language.typescript.angular", "Angular"),
                    leaf("language.typescript.tslint", "TSLint"),
                    leaf("language.typescript.vue", "Vue"),
                ],
            ),
            leaf("language.xslt", "XSLT"),
            leaf("language.xslt-assoc", "XSLT 文件关联"),
            group(
                "language.external-resources",
                "架构和 DTD",
                "配置 XML/JSON 架构映射与 DTD 资源。",
                vec![
                    leaf("language.json-schema", "JSON 架构映射"),
                    leaf("language.json-schema.remote", "远程 JSON 架构"),
                ],
            ),
            group(
                "language.stylesheets",
                "样式表",
                "配置样式表方言、Stylelint 与 Tailwind CSS。",
                vec![
                    leaf("language.stylesheets.dialects", "方言"),
                    leaf("language.stylesheets.stylelint", "Stylelint"),
                    leaf("language.stylesheets.tailwind", "Tailwind CSS"),
                ],
            ),
            group(
                "group.language.python",
                "Python",
                DESC_PYTHON,
                vec![
                    leaf("language.python.type-engine", "类型引擎"),
                    leaf("language.python.docs", "外部文档"),
                    leaf("language.python.repositories", "软件包仓库"),
                    group(
                        "group.language.python.tools",
                        "工具",
                        DESC_PYTHON_TOOLS,
                        vec![
                            leaf("language.python.tools.integrated", "集成工具"),
                            leaf("language.python.tools.external", "外部工具"),
                            leaf("language.python.tools.managers", "软件包管理器"),
                        ],
                    ),
                ],
            ),
        ],
    )
}
