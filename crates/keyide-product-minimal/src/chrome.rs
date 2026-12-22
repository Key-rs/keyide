//! minimal 产品标题栏/状态栏内容（F-3）：中性图标 key 与最小产品占位，不引用 IDEA 数据。

use keyide_ui::api::design::{StatusBarContent, TitleBarContent};

/// minimal 标题栏内容：共享中性图标 key，只替换产品占位名。
pub fn title_bar_content() -> TitleBarContent {
    TitleBarContent {
        default_project_name: "Minimal",
        default_run_configuration: "Run Minimal",
        ..TitleBarContent::default()
    }
}

/// minimal 状态栏内容：无 IDEA 产品专属项。
pub fn status_bar_content() -> StatusBarContent {
    StatusBarContent {
        default_project_name: "Minimal",
        product_items: &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_chrome_content_has_no_idea_product_items_or_icon_keys() {
        let title = title_bar_content();
        assert_eq!(title.default_project_name, "Minimal");
        assert_eq!(title.default_run_configuration, "Run Minimal");
        assert_ne!(title.icons.run_configuration, "rust@20x20");
        let status = status_bar_content();
        assert_eq!(status.default_project_name, "Minimal");
        assert!(status.product_items.is_empty());
    }
}
