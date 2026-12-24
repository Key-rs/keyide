//! Generated from `.scratch/settings-spec/<page-id>.json` by
//! `.scratch/ui-parity-rework/_tools/gen_fixture_specs.py` (source-first settings specs).
//! `tools.terminal` 已迁回 `keyide-plugin-terminal` 的 `register_generic_page_spec`。

use super::spec::SectionSpec;

pub fn fixture_spec(page_id: &str) -> Option<Vec<SectionSpec>> {
    match page_id {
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
