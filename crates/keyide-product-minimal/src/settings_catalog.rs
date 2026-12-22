//! minimal 产品设置目录（F-5）：最小分类树，不含 IDEA 产品页面数据。

use std::rc::Rc;

use keyide_platform::application::Application;
use keyide_ui::api::settings::ui::tree::{NodeKind, TreeNode};
use keyide_ui::api::settings::ui::{SettingsCatalogProvider, install_settings_catalog_provider};

pub fn build_tree(_application: Option<&Application>) -> Vec<TreeNode> {
    vec![TreeNode::group(
        "general",
        "通用",
        "最小产品设置。",
        vec![
            TreeNode::leaf_with("look-feel", "外观", "界面主题与外观设置。", NodeKind::Page)
                .with_factory_key("schema.form")
                .with_keywords("外观 主题 appearance"),
            TreeNode::leaf_with(
                "keymap",
                "按键映射",
                "键盘快捷键与按键映射方案。",
                NodeKind::Page,
            )
            .with_factory_key("schema.form")
            .with_keywords("keymap 快捷键 键盘"),
        ],
    )]
}

pub struct MinimalSettingsCatalogProvider;

impl SettingsCatalogProvider for MinimalSettingsCatalogProvider {
    fn build_tree(&self, application: Option<&Application>) -> Vec<TreeNode> {
        build_tree(application)
    }
}

pub fn provider() -> Rc<dyn SettingsCatalogProvider> {
    Rc::new(MinimalSettingsCatalogProvider)
}

pub fn install(cx: &mut keyide_ui::api::kit::App) {
    install_settings_catalog_provider(cx, provider());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_settings_catalog_contains_only_general_pages() {
        let tree = build_tree(None);
        assert_eq!(tree.len(), 1);
        assert_eq!(tree[0].id, "general");
        assert_eq!(tree[0].kind, NodeKind::Group);
        let ids: Vec<&str> = tree[0]
            .children
            .iter()
            .map(|node| node.id.as_str())
            .collect();
        assert_eq!(ids, ["look-feel", "keymap"]);
        assert!(
            tree[0]
                .children
                .iter()
                .all(|node| node.kind == NodeKind::Page
                    && node.factory_key.as_deref() == Some("schema.form"))
        );
        let from_provider = provider().build_tree(None);
        assert_eq!(from_provider.len(), 1);
    }
}
