//! 通用面板工厂（F-2）：通用面板由 keyide-ui 自带默认工厂，产品/插件仅提供专属面板工厂。

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::component::dock::panel_handle;
use gpui_kit::{AppContext as _, Entity};

use crate::panels::{
    PanelFactory, PanelFacts, PanelKind, builtin_general_panels, console::ConsolePanel,
    debug::DebugPanel, notifications::NotificationsPanel, placeholder_factory,
    problems::ProblemsPanel, structure::StructurePanel, terminal::TerminalPanel,
    tree::ProjectTreePanel,
};
use crate::terminal::TerminalRuntime;

/// 产品面板工厂表：按面板名注册产品专属工厂；未知/占位面板走通用占位工厂。
#[derive(Clone)]
pub struct PanelFactoryTable {
    entries: HashMap<String, fn(PanelFacts) -> PanelFactory>,
}

impl Default for PanelFactoryTable {
    fn default() -> Self {
        Self::new()
    }
}

impl PanelFactoryTable {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    pub fn register(
        mut self,
        name: impl Into<String>,
        factory: fn(PanelFacts) -> PanelFactory,
    ) -> Self {
        self.entries.insert(name.into(), factory);
        self
    }

    pub fn factory_for(&self, name: &str, facts: PanelFacts) -> PanelFactory {
        self.entries
            .get(name)
            .map_or_else(|| placeholder_factory(facts), |factory| factory(facts))
    }

    #[allow(dead_code)] // 测试与产品包 key 校验入口
    pub fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.entries.keys().cloned().collect();
        keys.sort_unstable();
        keys
    }
}

/// 控制台面板工厂（Build/Run 共用，由 PanelFacts.name 区分）。
pub fn console_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| ConsolePanel::new(facts, cx))))
}

pub fn project_tree_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| ProjectTreePanel::new(facts, cx))))
}

pub fn structure_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| StructurePanel::new(facts, cx))))
}

pub fn debug_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| DebugPanel::new(facts, cx))))
}

pub fn problems_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| ProblemsPanel::new(facts, cx))))
}

pub fn search_factory(facts: PanelFacts) -> PanelFactory {
    crate::panels::search::search_factory(facts)
}

pub fn notifications_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| NotificationsPanel::new(facts, cx))))
}

pub fn terminal_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |window, cx| {
        let runtime = crate::panels::panel_service::<Entity<TerminalRuntime>>(cx);
        panel_handle(cx.new(move |cx| TerminalPanel::new(facts, runtime, window, cx)))
    })
}

/// 通用面板类别对应的工厂构造器（`fn` 指针供 [`PanelFactoryTable`] 注册）。
pub fn general_panel_factory_builder(kind: PanelKind) -> fn(PanelFacts) -> PanelFactory {
    match kind {
        PanelKind::Run | PanelKind::Build => console_factory,
        PanelKind::Debug => debug_factory,
        PanelKind::Terminal => terminal_factory,
        PanelKind::Problems => problems_factory,
        PanelKind::Structure => structure_factory,
        PanelKind::Notifications => notifications_factory,
        PanelKind::ProjectTree => project_tree_factory,
        PanelKind::Search => search_factory,
    }
}

/// 按通用面板类别解析默认工厂。
pub fn default_general_panel_factory(kind: PanelKind, facts: PanelFacts) -> PanelFactory {
    general_panel_factory_builder(kind)(facts)
}

/// 按通用面板描述符 id/factory_key 解析默认工厂；未知名称返回 `None`。
pub fn general_panel_factory(name: &str, facts: PanelFacts) -> Option<PanelFactory> {
    builtin_general_panels()
        .into_iter()
        .find(|descriptor| descriptor.id == name || descriptor.factory_key == name)
        .map(|descriptor| default_general_panel_factory(descriptor.kind, facts))
}

/// 内置通用面板工厂表（由 `builtin_general_panels()` 描述符驱动）。
pub fn general_factory_table() -> PanelFactoryTable {
    let mut table = PanelFactoryTable::new();
    for descriptor in builtin_general_panels() {
        table = table.register(
            descriptor.factory_key,
            general_panel_factory_builder(descriptor.kind),
        );
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(name: &'static str) -> PanelFacts {
        PanelFacts {
            name: crate::panels::PanelName(name),
            title: "面板",
            hint: "提示",
            closable: true,
        }
    }

    #[test]
    fn general_factory_table_backs_every_builtin_descriptor() {
        let table = general_factory_table();
        let keys = table.keys();
        for descriptor in builtin_general_panels() {
            assert!(
                keys.contains(&descriptor.factory_key),
                "通用面板 {} 缺少默认工厂",
                descriptor.factory_key
            );
            assert!(
                general_panel_factory(&descriptor.id, facts("probe")).is_some(),
                "按 id {} 应解析到通用工厂",
                descriptor.id
            );
            assert!(
                general_panel_factory(&descriptor.factory_key, facts("probe")).is_some(),
                "按 factory_key {} 应解析到通用工厂",
                descriptor.factory_key
            );
        }
        assert!(general_panel_factory("unknown-panel", facts("unknown-panel")).is_none());
    }

    #[test]
    fn panel_factory_table_registers_overrides_and_falls_back_to_placeholder() {
        let table = PanelFactoryTable::new().register("custom", project_tree_factory);
        assert_eq!(table.keys(), vec!["custom".to_string()]);
        // 覆盖同名工厂只保留最后一次注册。
        let table = table.register("custom", notifications_factory);
        assert_eq!(table.keys(), vec!["custom".to_string()]);
        // 未知名字解析到占位工厂，不 panic；已注册名字返回对应工厂。
        let _ = table.factory_for("missing", facts("missing"));
        let _ = table.factory_for("custom", facts("custom"));
    }
}
