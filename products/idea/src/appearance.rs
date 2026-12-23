//! 产品外观运行时装配：把产品主题/图标/i18n 提供者注入通用外观运行时。

pub use keyide_ui::api::design::appearance::*;

use std::path::Path;
use std::rc::Rc;

use keyide_platform::Application;
use keyide_ui::api::kit::component::{TITLE_BAR_HEIGHT, Theme as KitTheme};
use keyide_ui::api::kit::{App, Global, Pixels, px};

#[derive(Default)]
struct OverlayOffsetsBaseline {
    notification_margins_top: Option<Pixels>,
    sheet_margin_top: Option<Pixels>,
}

impl Global for OverlayOffsetsBaseline {}

/// 把库内浮层的顶部留白对齐到产品标题栏高度（只补差值，不抄库内常量）。
pub fn sync_overlay_offsets(cx: &mut App) {
    let delta = f32::from(crate::theme::chrome(cx).title_bar_height) - f32::from(TITLE_BAR_HEIGHT);
    if cx.try_global::<OverlayOffsetsBaseline>().is_none() {
        let theme = KitTheme::global(cx);
        cx.set_global(OverlayOffsetsBaseline {
            notification_margins_top: Some(theme.notification.margins.top),
            sheet_margin_top: Some(theme.sheet.margin_top),
        });
    }
    let baseline = cx.global::<OverlayOffsetsBaseline>();
    let notification_top = baseline.notification_margins_top.unwrap_or(px(0.));
    let sheet_top = baseline.sheet_margin_top.unwrap_or(px(0.));
    KitTheme::update(cx, |theme| {
        theme.notification.margins.top = px(f32::from(notification_top) + delta);
        theme.sheet.margin_top = px(f32::from(sheet_top) + delta);
    });
}

fn install_host(cx: &mut App) {
    keyide_ui::api::design::appearance::install_appearance_host(
        cx,
        keyide_ui::api::design::appearance::AppearanceHost {
            install_i18n: Rc::new(crate::i18n::install),
            install_theme: Rc::new(|dir, application, cx| {
                crate::theme::install_with_application(dir, application, cx)
            }),
            install_icons: Rc::new(crate::icons::install),
            available_themes: Rc::new(crate::theme::available),
            current_theme_name: Rc::new(|cx| crate::theme::theme(cx).name.clone()),
            activate_theme: Rc::new(crate::theme::activate_theme),
            set_syntax_theme: Rc::new(crate::theme::set_syntax_theme),
            available_icon_themes: Rc::new(crate::icons::available),
            active_icon_theme: Rc::new(crate::icons::active_id),
            set_icon_theme: Rc::new(crate::icons::set_selection),
            apply_editor_surface: Rc::new(crate::theme::apply_editor_surface),
            sync_overlay_offsets: Rc::new(sync_overlay_offsets),
            sync_icons_to_theme_mode: Rc::new(crate::icons::sync_to_theme_mode),
            read_locale_compatibility: Rc::new(|application| {
                keyide_ui::api::settings::schema::load_appearance_settings(application)
                    .ok()
                    .and_then(|settings| settings.language)
                    .or_else(|| crate::i18n::read_idea_locale(application.config_dir()))
            }),
            write_locale_compatibility: Rc::new(|application, locale| {
                crate::i18n::save_idea_locale(application.config_dir(), locale)
            }),
        },
    );
}

/// 启动装配外观（安装产品提供者后委托通用外观运行时）。
pub fn install(application: &Application, themes_dir: &Path, cx: &mut App) -> Vec<String> {
    install_host(cx);
    keyide_ui::api::design::appearance::install(application, themes_dir, cx)
}
