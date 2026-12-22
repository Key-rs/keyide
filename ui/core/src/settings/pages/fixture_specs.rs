//! Generated from `.scratch/settings-spec/<page-id>.json` by
//! `.scratch/ui-parity-rework/_tools/gen_fixture_specs.py` (source-first settings specs).
//! `tools.terminal` 已迁回 `keyide-plugin-terminal` 的 `register_generic_page_spec`。

use super::spec::SectionSpec;

pub fn fixture_spec(page_id: &str) -> Option<Vec<SectionSpec>> {
    match page_id {
        "build.run-targets" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "default_target",
                    label: "默认运行目标",
                    help: "运行按钮使用的目标名。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 keyide",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "workdir",
                    label: "工作目录",
                    help: "留空使用构建输出目录。",
                    kind: super::spec::OptionKind::Path {
                        default: "",
                        placeholder: "例如 target/debug",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "build_before_run",
                    label: "运行前构建",
                    help: "启动前自动构建所选目标。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.code-style" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "language",
                    label: "语言",
                    help: "选择要配置的语言。",
                    kind: super::spec::OptionKind::Choice {
                        default: "自动",
                        choices: &["自动", "语言 A", "语言 B", "语言 C", "JavaScript"],
                    },
                },
                super::spec::OptionSpec {
                    key: "indent_size",
                    label: "缩进大小",
                    help: "范围 1–16。",
                    kind: super::spec::OptionKind::Int {
                        default: 4,
                        min: 1,
                        max: 16,
                    },
                },
                super::spec::OptionSpec {
                    key: "use_tabs",
                    label: "使用制表符缩进",
                    help: "关闭则使用空格。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "detect_indent",
                    label: "自动检测缩进",
                    help: "打开文件时根据内容推断缩进。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),

        "editor.code.postfix" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用后缀补全",
                    help: "输入 .if/.for 等后缀展开模板。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "show_suggestions",
                    label: "显示模板建议",
                    help: "自动显示后缀模板候选。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "expand_delay_ms",
                    label: "展开延迟（ms）",
                    help: "范围 0–1000。",
                    kind: super::spec::OptionKind::Int {
                        default: 0,
                        min: 0,
                        max: 1000,
                    },
                },
            ],
        }]),
        "editor.encoding" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "default_encoding",
                    label: "默认编码",
                    help: "例如 UTF-8。",
                    kind: super::spec::OptionKind::Text {
                        default: "UTF-8",
                        placeholder: "UTF-8",
                        required: true,
                    },
                },
                super::spec::OptionSpec {
                    key: "detect",
                    label: "自动检测编码",
                    help: "根据文件内容推断编码。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "strip_bom",
                    label: "保存时移除 BOM",
                    help: "写入文件时去掉字节顺序标记。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
            ],
        }]),
        "editor.file-types" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "extension",
                    label: "文件扩展名",
                    help: "以分号分隔，如 `rs;toml`。",
                    kind: super::spec::OptionKind::Text {
                        default: "rs",
                        placeholder: "例如 rs;toml",
                        required: true,
                    },
                },
                super::spec::OptionSpec {
                    key: "ignore_case",
                    label: "忽略大小写",
                    help: "扩展名匹配时不区分大小写。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "detect_by_content",
                    label: "按内容检测",
                    help: "根据文件头推断文件类型。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "editor.inspections" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用代码检查",
                    help: "分析代码并报告问题。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "highlight_level",
                    label: "高亮级别",
                    help: "选择编辑器显示的问题级别。",
                    kind: super::spec::OptionKind::Choice {
                        default: "所有问题",
                        choices: &["无", "仅语法", "所有问题"],
                    },
                },
                super::spec::OptionSpec {
                    key: "on_the_fly",
                    label: "实时检查",
                    help: "编辑时在后台运行检查。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "profile",
                    label: "检查配置文件",
                    help: "留空使用工程默认配置。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 Default",
                        required: false,
                    },
                },
            ],
        }]),
        "editor.intentions" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用意图操作",
                    help: "允许 Alt+Enter 打开意图菜单。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "auto_show",
                    label: "自动显示意图",
                    help: "光标位于可修复位置时显示提示。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "delay_ms",
                    label: "提示延迟（ms）",
                    help: "范围 0–2000。",
                    kind: super::spec::OptionKind::Int {
                        default: 300,
                        min: 0,
                        max: 2000,
                    },
                },
            ],
        }]),
        "editor.language-injection" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用语言注入",
                    help: "识别字符串中的 SQL/HTML/正则等语言。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
                super::spec::OptionSpec {
                    key: "max_depth",
                    label: "最大嵌套深度",
                    help: "范围 1–10。",
                    kind: super::spec::OptionKind::Int {
                        default: 3,
                        min: 1,
                        max: 10,
                    },
                },
            ],
        }]),
        "editor.templates" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "default_template",
                    label: "默认模板",
                    help: "新建文件使用的初始内容。",
                    kind: super::spec::OptionKind::Text {
                        default: "",
                        placeholder: "例如 fn main() { }",
                        required: false,
                    },
                },
                super::spec::OptionSpec {
                    key: "show_tips",
                    label: "显示模板提示",
                    help: "新建文件时显示模板方案选择。",
                    kind: super::spec::OptionKind::Bool { default: true },
                },
            ],
        }]),
        "tools.startup-tasks" => Some(vec![super::spec::SectionSpec {
            title: "",
            description: "",
            options: vec![
                super::spec::OptionSpec {
                    key: "enabled",
                    label: "启用启动任务",
                    help: "启动时运行下方列出的任务。",
                    kind: super::spec::OptionKind::Bool { default: false },
                },
                super::spec::OptionSpec {
                    key: "tasks",
                    label: "任务列表",
                    help: "以逗号分隔的任务名，如 OpenLastProject。",
                    kind: super::spec::OptionKind::Text {
                        default: "OpenLastProject",
                        placeholder: "OpenLastProject",
                        required: false,
                    },
                },
            ],
        }]),
        _ => None,
    }
}
