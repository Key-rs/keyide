//! 调试适配器扩展点（INF-P1.1b）：插件可贡献 DAP 适配器描述符。

use crate::application::Application;
use crate::contribution::{
    ContributionBatch, ContributionKind, ContributionOwner, ContributionPipeline, ContributionSink,
};
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

use super::types::DebugAdapterConfig;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugAdapterDescriptor {
    pub id: String,
    pub display_name: String,
    pub config: DebugAdapterConfig,
}

impl DebugAdapterDescriptor {
    pub fn new(
        id: impl Into<String>,
        display_name: impl Into<String>,
        config: DebugAdapterConfig,
    ) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            config,
        }
    }
}

pub const DEBUG_ADAPTER_EP: ExtensionPoint<DebugAdapterDescriptor> =
    ExtensionPoint::new("keyide.debugAdapter", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&DEBUG_ADAPTER_EP)
}

pub fn contribute_adapter(
    host: &mut PluginHost<'_>,
    order: i32,
    descriptor: DebugAdapterDescriptor,
) {
    host.register_extension(&DEBUG_ADAPTER_EP, order, descriptor);
}

pub fn adapters(application: &Application) -> Vec<DebugAdapterDescriptor> {
    application
        .extensions()
        .items(&DEBUG_ADAPTER_EP)
        .into_iter()
        .map(|entry| entry.value.as_ref().clone())
        .collect()
}

const DEBUG_ADAPTER_CONTRIBUTION_ORDER: i32 = 100;

struct DebugAdapterSink;

impl ContributionSink for DebugAdapterSink {
    fn kind(&self) -> ContributionKind {
        ContributionKind::DebugAdapter
    }

    fn validate(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        let existing = application.extensions().items(&DEBUG_ADAPTER_EP);
        let mut ids = std::collections::BTreeSet::new();
        for adapter in &batch.debug_adapters {
            if adapter.id.trim().is_empty() {
                return Err("调试适配器 id 不能为空".to_string());
            }
            if adapter.display_name.trim().is_empty() {
                return Err(format!(
                    "调试适配器 {} 的 display_name 不能为空",
                    adapter.id
                ));
            }
            if adapter.config.command.trim().is_empty() {
                return Err(format!("调试适配器 {} 的 command 不能为空", adapter.id));
            }
            if !ids.insert(adapter.id.as_str()) {
                return Err(format!("调试适配器 id 重复: {}", adapter.id));
            }
            if existing
                .iter()
                .any(|entry| entry.value.id == adapter.id && entry.plugin != owner.plugin)
            {
                return Err(format!("调试适配器 id 已存在: {}", adapter.id));
            }
        }
        Ok(())
    }

    fn apply(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String> {
        for descriptor in &batch.debug_adapters {
            application
                .extensions()
                .register(
                    &DEBUG_ADAPTER_EP,
                    owner.plugin,
                    DEBUG_ADAPTER_CONTRIBUTION_ORDER,
                    descriptor.clone(),
                )
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn rollback(&self, application: &Application, owner: &ContributionOwner) -> usize {
        application
            .extensions()
            .remove_plugin_from(&DEBUG_ADAPTER_EP, owner.plugin)
    }
}

pub(crate) fn install_contribution_sink(pipeline: &ContributionPipeline) {
    pipeline.register_sink(std::rc::Rc::new(DebugAdapterSink));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};

    struct AdapterPlugin;

    impl Plugin for AdapterPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("example.debug-adapter", "Fake Adapter", "0.1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_adapter(
                host,
                10,
                DebugAdapterDescriptor::new(
                    "fake-dap",
                    "Fake DAP",
                    DebugAdapterConfig::new("fake-dap").with_args(["--dap"]),
                ),
            );
        }
    }

    #[test]
    fn plugin_contributed_debug_adapter_is_listed() {
        let config =
            std::env::temp_dir().join(format!("keyide-debug-adapter-ep-{}", std::process::id()));
        let app = Application::new(config);
        declare_extensions(&app).expect("声明调试适配器扩展点");
        let report = app.load_plugins(&[&AdapterPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let adapters = adapters(&app);
        assert_eq!(adapters.len(), 1);
        assert_eq!(adapters[0].id, "fake-dap");
        assert_eq!(adapters[0].display_name, "Fake DAP");
        assert_eq!(adapters[0].config.command, "fake-dap");
        assert_eq!(adapters[0].config.args, vec!["--dap".to_string()]);
    }
}
