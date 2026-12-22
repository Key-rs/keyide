//! 标题栏/状态栏产品内容快照（F-3）：通用 UI 只消费产品包安装的图标 key、文案与状态栏项，
//! 不在 `keyide-ui` 硬编码产品图标或产品文案；未安装时使用中性默认值降级。

use gpui_kit::{App, Global};

/// 标题栏控件使用的图标 key 集合（解析走当前图标主题快照）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TitleBarIcons {
    pub chevron: &'static str,
    pub menu: &'static str,
    pub branch: &'static str,
    pub home: &'static str,
    pub run_configuration: &'static str,
    pub search: &'static str,
    pub settings: &'static str,
    pub build: &'static str,
    pub rerun: &'static str,
    pub run: &'static str,
    pub stop: &'static str,
    pub debug: &'static str,
    pub more: &'static str,
    pub new_chat: &'static str,
    pub minimize: &'static str,
    pub maximize: &'static str,
    pub restore: &'static str,
    pub close: &'static str,
}

impl Default for TitleBarIcons {
    fn default() -> Self {
        Self {
            chevron: "chevronDown",
            menu: "windowsMenu@20x20",
            branch: "vcs",
            home: "home",
            run_configuration: "run",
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
        }
    }
}

/// 标题栏产品内容：按钮图标 key、新建会话标题与无工程时的默认占位事实。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TitleBarContent {
    pub new_chat_title: &'static str,
    pub default_project_name: &'static str,
    pub default_branch: &'static str,
    pub default_profile: &'static str,
    pub default_run_configuration: &'static str,
    pub icons: TitleBarIcons,
}

impl Default for TitleBarContent {
    fn default() -> Self {
        Self {
            new_chat_title: "New Chat",
            default_project_name: "Project",
            default_branch: "main",
            default_profile: "dev",
            default_run_configuration: "Run",
            icons: TitleBarIcons::default(),
        }
    }
}

/// 状态栏产品项：图标 key + 文案 + 可选多色状态图标（走 `img` 保留彩色）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatusBarProductItem {
    pub id: &'static str,
    pub text: &'static str,
    pub aria_label: &'static str,
    pub icon: &'static str,
    pub status_icon: Option<&'static str>,
    pub status_icon_id: &'static str,
}

/// 状态栏产品内容：无工程时左侧回退名与产品专属项。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatusBarContent {
    pub default_project_name: &'static str,
    pub product_items: &'static [StatusBarProductItem],
}

impl Default for StatusBarContent {
    fn default() -> Self {
        Self {
            default_project_name: "Project",
            product_items: &[],
        }
    }
}

struct TitleBarContentState(Option<TitleBarContent>);

impl Global for TitleBarContentState {}

/// 安装标题栏产品内容（产品安装时由组合根/产品包调用；覆盖已有内容）。
pub fn install_title_bar_content(cx: &mut App, content: TitleBarContent) {
    cx.set_global(TitleBarContentState(Some(content)));
}

/// 当前标题栏产品内容；未安装时返回中性默认值。
pub fn current_title_bar_content(cx: &App) -> TitleBarContent {
    cx.try_global::<TitleBarContentState>()
        .and_then(|state| state.0)
        .unwrap_or_default()
}

struct StatusBarContentState(Option<StatusBarContent>);

impl Global for StatusBarContentState {}

/// 安装状态栏产品内容（产品安装时由组合根/产品包调用；覆盖已有内容）。
pub fn install_status_bar_content(cx: &mut App, content: StatusBarContent) {
    cx.set_global(StatusBarContentState(Some(content)));
}

/// 当前状态栏产品内容；未安装时返回中性默认值。
pub fn current_status_bar_content(cx: &App) -> StatusBarContent {
    cx.try_global::<StatusBarContentState>()
        .and_then(|state| state.0)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;

    const ITEM: StatusBarProductItem = StatusBarProductItem {
        id: "probe-item",
        text: "Probe",
        aria_label: "Probe",
        icon: "settings",
        status_icon: Some("success"),
        status_icon_id: "probe-status-icon",
    };
    const ITEMS: &[StatusBarProductItem] = &[ITEM];

    #[gpui_kit::test]
    fn content_missing_uses_neutral_defaults_and_install_overrides(cx: &mut TestAppContext) {
        cx.read(|cx| {
            let title = current_title_bar_content(cx);
            assert_eq!(title, TitleBarContent::default());
            assert_eq!(title.new_chat_title, "New Chat");
            assert_eq!(title.default_project_name, "Project");
            assert!(!title.icons.run_configuration.is_empty());
            let status = current_status_bar_content(cx);
            assert_eq!(status, StatusBarContent::default());
            assert!(status.product_items.is_empty());
        });

        cx.update(|cx| {
            install_title_bar_content(
                cx,
                TitleBarContent {
                    new_chat_title: "新建会话",
                    default_project_name: "demo",
                    default_branch: "trunk",
                    default_profile: "release",
                    default_run_configuration: "Run demo",
                    icons: TitleBarIcons {
                        run_configuration: "probe@20x20",
                        ..TitleBarIcons::default()
                    },
                },
            );
            install_status_bar_content(
                cx,
                StatusBarContent {
                    default_project_name: "demo",
                    product_items: ITEMS,
                },
            );
        });
        cx.read(|cx| {
            let title = current_title_bar_content(cx);
            assert_eq!(title.new_chat_title, "新建会话");
            assert_eq!(title.default_project_name, "demo");
            assert_eq!(title.icons.run_configuration, "probe@20x20");
            let status = current_status_bar_content(cx);
            assert_eq!(status.default_project_name, "demo");
            assert_eq!(status.product_items, ITEMS);
            assert_eq!(status.product_items[0].id, "probe-item");
        });
    }
}
