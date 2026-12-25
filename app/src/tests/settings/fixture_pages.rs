//! Test-only configurable contributions for the generic and schema form renderers.

use gpui_kit::Entity;
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::ui::settings::{
    ConfigurableEP, SCHEMA_FORM_FACTORY_KEY, SettingsOptionControl, SettingsOptionDescriptor,
    SettingsOptionValue, contribute_application_configurable,
};
use keyide_ui::api::settings::pages::{
    OptionKind, OptionSpec, SectionSpec, SettingsPagesHost, SettingsPagesHostController,
    register_generic_page_spec,
};
use keyide_ui::api::settings::ui::SettingsView;

pub(super) const GENERIC_PAGE: &str = "vendor.fixture.settings";
pub(super) const SCHEMA_PAGE: &str = "vendor.fixture.schema";

pub(super) fn pages_host(view: &SettingsView) -> Entity<SettingsPagesHost> {
    view.pages_controller()
        .borrow()
        .as_any()
        .downcast_ref::<SettingsPagesHostController>()
        .expect("settings pages controller")
        .pages_entity()
}

pub(super) struct VendorFixturePlugin;

impl Plugin for VendorFixturePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("vendor.fixture", "Vendor Fixture", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        register_generic_page_spec(GENERIC_PAGE, || {
            vec![SectionSpec {
                title: "",
                description: "",
                options: vec![
                    OptionSpec {
                        key: "enabled",
                        label: "启用任务",
                        help: "",
                        kind: OptionKind::Bool { default: true },
                    },
                    OptionSpec {
                        key: "mode",
                        label: "执行模式",
                        help: "",
                        kind: OptionKind::Choice {
                            default: "balanced",
                            choices: &["balanced", "strict"],
                        },
                    },
                    OptionSpec {
                        key: "limit",
                        label: "并发上限",
                        help: "",
                        kind: OptionKind::Int {
                            default: 8,
                            min: 1,
                            max: 32,
                        },
                    },
                    OptionSpec {
                        key: "label",
                        label: "任务标签",
                        help: "",
                        kind: OptionKind::Text {
                            default: "local",
                            placeholder: "任务标签",
                            required: true,
                        },
                    },
                ],
            }]
        });
        contribute_application_configurable(
            host,
            ConfigurableEP::new(GENERIC_PAGE, "测试插件任务")
                .with_keywords(["fixture-task"])
                .with_group("group.tools")
                .with_factory_key("generic.page"),
        );
    }
}

pub(super) struct SchemaSettingsPlugin;

impl Plugin for SchemaSettingsPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new(SCHEMA_PAGE, "Schema Fixture", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        contribute_application_configurable(
            host,
            ConfigurableEP::new(SCHEMA_PAGE, "测试插件表单")
                .with_keywords(["fixture-schema"])
                .with_parent("group.appearance")
                .with_factory_key(SCHEMA_FORM_FACTORY_KEY)
                .with_options([
                    SettingsOptionDescriptor::new(
                        "enabled",
                        "启用文件钩子",
                        SettingsOptionControl::CheckBox,
                        SettingsOptionValue::Bool(false),
                    ),
                    SettingsOptionDescriptor::new(
                        "mode",
                        "运行模式",
                        SettingsOptionControl::ComboBox(vec!["fast".into(), "safe".into()]),
                        SettingsOptionValue::Text("fast".into()),
                    ),
                    SettingsOptionDescriptor::new(
                        "limit",
                        "并发上限",
                        SettingsOptionControl::Integer { min: 1, max: 32 },
                        SettingsOptionValue::Int(5),
                    ),
                ]),
        );
    }
}
