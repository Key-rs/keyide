//! 平台设置页使用的产品数据（主题显示名/字体族/字体预览/默认实时模板）；
//! 由产品在启动时注入，平台页面不硬编码产品品牌或生态文案。

use std::rc::Rc;

use crate::api::kit::{App, Global};

pub type FontPreviewLines = &'static [&'static [(&'static str, bool)]];
pub type FontPreviewProvider = Rc<dyn Fn() -> FontPreviewLines>;

pub struct SettingsProductData {
    pub theme_display_name: Rc<dyn Fn(&str) -> String>,
    pub font_families: Rc<dyn Fn() -> Vec<(String, bool)>>,
    pub font_preview_lines: FontPreviewProvider,
    pub live_templates_json: &'static str,
}

impl SettingsProductData {
    pub fn fallback() -> Self {
        Self {
            theme_display_name: Rc::new(|name| name.to_string()),
            font_families: Rc::new(|| {
                vec![
                    ("Consolas".to_string(), true),
                    ("Segoe UI".to_string(), false),
                    ("Microsoft YaHei UI".to_string(), false),
                ]
            }),
            font_preview_lines: Rc::new(|| &[]),
            live_templates_json: "[]",
        }
    }
}

struct CurrentProductData(Option<Rc<SettingsProductData>>);

impl Global for CurrentProductData {}

pub fn install_product_data(cx: &mut App, data: SettingsProductData) {
    cx.set_global(CurrentProductData(Some(Rc::new(data))));
}

fn product_data(cx: &App) -> Rc<SettingsProductData> {
    cx.try_global::<CurrentProductData>()
        .and_then(|state| state.0.clone())
        .unwrap_or_else(|| Rc::new(SettingsProductData::fallback()))
}

pub fn theme_display_name(cx: &App, name: &str) -> String {
    (product_data(cx).theme_display_name)(name)
}

pub fn font_families(cx: &App) -> Vec<(String, bool)> {
    (product_data(cx).font_families)()
}

pub fn font_preview_lines(cx: &App) -> &'static [&'static [(&'static str, bool)]] {
    (product_data(cx).font_preview_lines)()
}

pub fn live_templates_json(cx: &App) -> &'static str {
    product_data(cx).live_templates_json
}
