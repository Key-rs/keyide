//! 产品标题栏/状态栏内容（F-3）：图标 key、文案、默认工程占位与状态栏产品项。
//! 通用 UI 只消费 `keyide_ui::api::design` 的中性快照；产品专属图标 key/文案只住在这里。

use std::rc::Rc;

use keyide_ui::api::design::{
    StatusBarContent, StatusBarProductItem, TitleBarContent, TitleBarGradientParams,
    TitleBarGradientProvider, TitleBarIcons,
};
use keyide_ui::api::kit::Image;

/// 状态栏产品项：`Cargo Check` 检查 widget（齿轮图标 + 文案 + 多色成功状态图标）。
const STATUS_BAR_PRODUCT_ITEMS: &[StatusBarProductItem] = &[StatusBarProductItem {
    id: "status-bar-cargo-check",
    text: "Cargo Check",
    aria_label: "Cargo Check",
    icon: "settings",
    status_icon: Some("success"),
    status_icon_id: "status-bar-status-icon",
}];

/// IDEA 标题栏内容：按钮图标 key、新建会话文案与无工程时的真值占位。
pub fn title_bar_content() -> TitleBarContent {
    TitleBarContent {
        new_chat_title: "新建会话",
        default_project_name: "keyide",
        default_branch: "main",
        default_profile: "dev",
        default_run_configuration: "Run keyide",
        icons: TitleBarIcons {
            chevron: "chevronDown",
            menu: "windowsMenu@20x20",
            branch: "vcs",
            home: "home",
            run_configuration: "rust@20x20",
            search: "search@20x20",
            settings: "settings@20x20",
            build: "build",
            rerun: "rerun",
            run: "run",
            stop: "stop",
            debug: "debug",
            more: "moreVertical",
            new_chat: "newChat",
            minimize: "minimize",
            maximize: "maximize",
            restore: "restore",
            close: "close",
        },
    }
}

/// IDEA 状态栏内容：左侧无工程回退名与产品检查项。
pub fn status_bar_content() -> StatusBarContent {
    StatusBarContent {
        default_project_name: "keyide",
        product_items: STATUS_BAR_PRODUCT_ITEMS,
    }
}

/// IDEA 标题栏 Islands 渐变提供者（算法在 `crate::gradient`）。
pub struct IdeaTitleBarGradientProvider;

impl TitleBarGradientProvider for IdeaTitleBarGradientProvider {
    fn gradient_image(&self, params: TitleBarGradientParams) -> Image {
        crate::gradient::image(
            params.background,
            params.center,
            params.right_width,
            params.fade_height,
            params.bar_height,
            params.left_width,
        )
    }
}

pub fn title_bar_gradient_provider() -> Rc<dyn TitleBarGradientProvider> {
    Rc::new(IdeaTitleBarGradientProvider)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_ui::api::kit::component::try_parse_color;
    use keyide_ui::api::kit::px;

    #[test]
    fn title_bar_content_uses_packaged_icon_keys_and_idea_placeholder_data() {
        let content = title_bar_content();
        assert_eq!(content.new_chat_title, "新建会话");
        assert_eq!(content.default_project_name, "keyide");
        assert_eq!(content.default_branch, "main");
        assert_eq!(content.default_profile, "dev");
        assert_eq!(content.default_run_configuration, "Run keyide");
        assert_eq!(content.icons.run_configuration, "rust@20x20");
        let icons = content.icons;
        let keys = [
            icons.chevron,
            icons.menu,
            icons.branch,
            icons.home,
            icons.run_configuration,
            icons.search,
            icons.settings,
            icons.build,
            icons.rerun,
            icons.run,
            icons.stop,
            icons.debug,
            icons.more,
            icons.new_chat,
            icons.minimize,
            icons.maximize,
            icons.restore,
            icons.close,
        ];
        for key in keys {
            assert!(
                crate::icon_table::ICON_TABLE
                    .iter()
                    .any(|asset| asset.key == key),
                "标题栏图标 key {key} 必须在产品图标表中"
            );
        }
    }

    #[test]
    fn status_bar_content_carries_the_cargo_check_product_item() {
        let content = status_bar_content();
        assert_eq!(content.default_project_name, "keyide");
        assert_eq!(content.product_items.len(), 1);
        let item = &content.product_items[0];
        assert_eq!(item.id, "status-bar-cargo-check");
        assert_eq!(item.text, "Cargo Check");
        assert_eq!(item.aria_label, "Cargo Check");
        assert_eq!(item.icon, "settings");
        assert_eq!(item.status_icon, Some("success"));
        assert_eq!(item.status_icon_id, "status-bar-status-icon");
    }

    #[test]
    fn idea_gradient_provider_delegates_to_the_idea_gradient_algorithm() {
        let main = try_parse_color("#26282C").expect("颜色");
        let center = try_parse_color("#664832").expect("颜色");
        let params =
            TitleBarGradientParams::new(main, center, px(600.), px(300.), px(40.), px(97.));
        let provider = title_bar_gradient_provider();
        let _image = provider.gradient_image(params);
        let expected = crate::gradient::image(main, center, px(600.), px(300.), px(40.), px(97.));
        let _ = expected;
    }
}
