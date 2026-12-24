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
