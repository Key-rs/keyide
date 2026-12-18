//! 设置窗口「外观」页（INF-P1.5b）：主题切换、语法配色方案、图标主题与界面语言。
//!
//! 选择立即生效并写入应用级 `appearance.settings`；所有文案经 `i18n::tr` 查表，
//! 默认 zh-CN 与既有中文一致，切到 en-US 时可即时验证。

use gpui_kit::component::ThemeMode;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Context, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, div, px, relative,
};

use super::SettingsView;
use crate::i18n::tr;
use crate::theme::Settings;

fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

impl SettingsView {
    fn report_appearance(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        match result {
            Ok(()) => {
                let title = crate::i18n::tr(cx, "settings.appearance.title").to_string();
                let description =
                    crate::i18n::tr(cx, "settings.appearance.description").to_string();
                fn walk(nodes: &mut [super::tree::TreeNode], title: &str, description: &str) {
                    for node in nodes {
                        if node.id == "look-feel" {
                            node.title = title.to_string();
                            node.description = description.to_string();
                            return;
                        }
                        walk(&mut node.children, title, description);
                    }
                }
                walk(&mut self.tree, &title, &description);
                self.message = Some("外观设置已更新".to_string());
                self.message_is_error = false;
                self.error_page = None;
            }
            Err(error) => {
                self.message = Some(error);
                self.message_is_error = true;
            }
        }
        cx.notify();
    }

    pub(super) fn appearance_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let Some(application) = crate::kernel::application(cx).cloned() else {
            return div()
                .id("settings-appearance-missing")
                .test_support()
                .text_size(px(13.))
                .text_color(s.text)
                .child("没有应用内核，无法读取外观设置")
                .into_any_element();
        };
        let saved = crate::appearance::current_settings(&application);
        let active_theme = crate::theme::theme(cx).name.clone();
        let active_syntax_theme = crate::theme::active_syntax_theme(cx);
        let themes = crate::appearance::available_themes(cx);
        let icon_themes = crate::appearance::available_icon_themes(cx);
        let languages = crate::appearance::available_languages(&application);
        let active_icon_selection = saved.icon_theme.clone();
        let active_icon_id = crate::appearance::active_icon_theme(cx);
        let active_language = crate::appearance::current_language(&application);

        let theme_choices: Vec<AnyElement> = themes
            .iter()
            .map(|(name, mode)| {
                let id = SharedString::from(format!("settings-appearance-theme-{}", slug(name)));
                let detail = match mode {
                    ThemeMode::Dark => "Dark · CLion Islands 令牌",
                    ThemeMode::Light => "Light · CLion Islands 令牌",
                };
                let selected = *name == active_theme;
                let name_click = name.clone();
                let app_click = application.clone();
                choice_row(
                    s,
                    id,
                    name.clone(),
                    detail.to_string(),
                    selected,
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let result = crate::appearance::set_theme(&app_click, &name_click, cx);
                        this.report_appearance(result, cx);
                    }),
                )
            })
            .collect();

        let app_syntax_follow = application.clone();
        let mut syntax_choices = vec![choice_row(
            s,
            "settings-appearance-syntax-follow".into(),
            tr(cx, "settings.appearance.syntax.follow").to_string(),
            tr(cx, "settings.appearance.syntax.follow_detail").to_string(),
            active_syntax_theme.is_none(),
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                let result = crate::appearance::set_syntax_theme(&app_syntax_follow, None, cx);
                this.report_appearance(result, cx);
            }),
        )];
        let syntax_choices_tail: Vec<AnyElement> = themes
            .iter()
            .map(|(name, mode)| {
                let id = SharedString::from(format!("settings-appearance-syntax-{}", slug(name)));
                let detail = match mode {
                    ThemeMode::Dark => "Dark 语法配色",
                    ThemeMode::Light => "Light 语法配色",
                };
                let selected = active_syntax_theme.as_deref() == Some(name.as_str());
                let name_click = name.clone();
                let app_click = application.clone();
                choice_row(
                    s,
                    id,
                    name.clone(),
                    detail.to_string(),
                    selected,
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let result =
                            crate::appearance::set_syntax_theme(&app_click, Some(&name_click), cx);
                        this.report_appearance(result, cx);
                    }),
                )
            })
            .collect();
        syntax_choices.extend(syntax_choices_tail);

        let app_icon_follow = application.clone();
        let mut icon_choices = vec![choice_row(
            s,
            "settings-appearance-icon-follow".into(),
            tr(cx, "settings.appearance.icon_theme.follow").to_string(),
            format!("当前生效: {active_icon_id}"),
            active_icon_selection.is_none(),
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                let result = crate::appearance::set_icon_theme(&app_icon_follow, None, cx);
                this.report_appearance(result, cx);
            }),
        )];
        let icon_choices_tail: Vec<AnyElement> = icon_themes
            .iter()
            .map(|(id, name, _kind)| {
                let element_id =
                    SharedString::from(format!("settings-appearance-icon-{}", slug(id)));
                let selected = active_icon_selection.as_deref() == Some(id.as_str());
                let id_click = id.clone();
                let app_click = application.clone();
                choice_row(
                    s,
                    element_id,
                    name.clone(),
                    id.clone(),
                    selected,
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let result =
                            crate::appearance::set_icon_theme(&app_click, Some(&id_click), cx);
                        this.report_appearance(result, cx);
                    }),
                )
            })
            .collect();
        icon_choices.extend(icon_choices_tail);

        let language_choices: Vec<AnyElement> = languages
            .iter()
            .map(|locale| {
                let key = match locale.as_str() {
                    "zh-CN" => "settings.appearance.language.zh",
                    "en-US" => "settings.appearance.language.en",
                    _ => "",
                };
                let label = if key.is_empty() {
                    locale.clone()
                } else {
                    tr(cx, key).to_string()
                };
                let id =
                    SharedString::from(format!("settings-appearance-language-{}", slug(locale)));
                let selected = active_language == *locale;
                let locale_click = locale.clone();
                let app_click = application.clone();
                choice_row(
                    s,
                    id,
                    label,
                    locale.clone(),
                    selected,
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let result =
                            crate::appearance::set_language(&app_click, Some(&locale_click), cx);
                        this.report_appearance(result, cx);
                    }),
                )
            })
            .collect();

        div()
            .id("settings-appearance-page")
            .test_support()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .child(section_card(
                s,
                tr(cx, "settings.appearance.theme").to_string(),
                tr(cx, "settings.appearance.theme.description").to_string(),
                theme_choices,
            ))
            .child(section_card(
                s,
                tr(cx, "settings.appearance.syntax").to_string(),
                tr(cx, "settings.appearance.syntax.description").to_string(),
                syntax_choices,
            ))
            .child(section_card(
                s,
                tr(cx, "settings.appearance.icon_theme").to_string(),
                tr(cx, "settings.appearance.icon_theme.description").to_string(),
                icon_choices,
            ))
            .child(section_card(
                s,
                tr(cx, "settings.appearance.language").to_string(),
                tr(cx, "settings.appearance.language.description").to_string(),
                language_choices,
            ))
            .into_any_element()
    }
}

fn section_card(
    s: &Settings,
    title: String,
    description: String,
    choices: Vec<AnyElement>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .p_3()
        .rounded(px(8.))
        .bg(s.sidebar_bg)
        .border_1()
        .border_color(s.border)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(s.text)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(relative(1.45))
                        .text_color(s.text_muted)
                        .child(description),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .children(choices),
        )
        .into_any_element()
}

fn choice_row(
    s: &Settings,
    id: SharedString,
    label: String,
    detail: String,
    selected: bool,
    listener: impl Fn(&ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    let border = if selected {
        s.row_selected_border
    } else {
        s.border
    };
    div()
        .id(id.clone())
        .aria_label(label.clone())
        .test_support()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded(px(6.))
        .border_1()
        .border_color(border)
        .when(selected, |this| this.bg(s.row_selected_bg))
        .when(!selected, |this| {
            this.bg(s.input_bg)
                .cursor_pointer()
                .hover(|style| style.bg(s.row_hover_bg))
        })
        .on_click(listener)
        .child(
            div()
                .size(px(14.))
                .rounded(px(7.))
                .border_1()
                .border_color(if selected { s.accent } else { s.input_border })
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(px(7.)).rounded(px(3.5)).bg(if selected {
                    s.accent
                } else {
                    Hsla::transparent_black()
                })),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(s.text)
                        .whitespace_nowrap()
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(s.text_muted)
                        .whitespace_nowrap()
                        .child(detail),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::{
        available_icon_themes, available_themes, current_language, set_language, set_theme,
    };
    use gpui_kit::component::ActiveTheme as _;
    use gpui_kit::component::ThemeMode;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AnyWindowHandle, AppContext as _, Render, TestAppContext, Window, px, size};

    struct Harness {
        view: gpui_kit::Entity<SettingsView>,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            div().size_full().child(self.view.clone())
        }
    }

    #[gpui_kit::test]
    fn appearance_page_switches_theme_icon_syntax_language_and_reflows_text(
        cx: &mut TestAppContext,
    ) {
        let base =
            std::env::temp_dir().join(format!("keyide-settings-appearance-{}", std::process::id()));
        if base.exists() {
            std::fs::remove_dir_all(&base).ok();
        }
        let root = base.join("project");
        let config = base.join("config");
        std::fs::create_dir_all(&root).unwrap();
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配");
        });
        cx.run_until_parked();
        let mut slot = None;
        let handle: AnyWindowHandle = cx
            .open_window(size(px(1040.), px(700.)), |window, cx| {
                let view = cx.new(|cx| SettingsView::new(window, cx));
                slot = Some(view.clone());
                Harness { view }
            })
            .into();
        let view = slot.expect("settings view");
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |view, cx| view.select_page("look-feel", true, cx));
            window.render_frame(cx);
            assert!(window.try_find("settings-appearance-page").is_some());
            window.click("settings-appearance-theme-clion-islands-light", cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.read(|cx| {
            assert_eq!(cx.theme().mode, ThemeMode::Light);
            assert_eq!(crate::theme::theme(cx).name, "CLion Islands Light");
            assert_eq!(crate::appearance::active_icon_theme(cx), "light");
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("settings-appearance-syntax-clion-islands-dark", cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.read(|cx| {
            assert_eq!(
                crate::theme::active_syntax_theme(cx).as_deref(),
                Some("CLion Islands Dark")
            );
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("settings-appearance-icon-dark", cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.read(|cx| {
            assert_eq!(crate::appearance::active_icon_theme(cx), "dark");
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("settings-appearance-icon-follow", cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.read(|cx| {
            assert_eq!(crate::appearance::active_icon_theme(cx), "light");
        });

        // 切英文：页面标题/选项文案即时变化（树节点由重新构建的设置窗本地化）。
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("settings-appearance-language-en-us", cx);
            window.render_frame(cx);
        })
        .unwrap();
        let application = cx.update(|cx| crate::kernel::application(cx).unwrap().clone());
        assert_eq!(current_language(&application), "en-US");
        cx.read(|cx| {
            assert_eq!(
                crate::i18n::tr(cx, "settings.appearance.theme").as_ref(),
                "Theme"
            );
            assert_eq!(
                crate::i18n::tr(cx, "settings.appearance.syntax").as_ref(),
                "Color Scheme"
            );
        });
        // 在新窗口重新构建分类树，look-feel 标题/说明走 en-US。
        let tree = super::super::catalog::build_tree(Some(&application));
        let look_feel = super::super::tree::find(&tree, "look-feel").expect("look-feel");
        assert_eq!(look_feel.title, "Appearance");
        assert!(look_feel.description.contains("UI theme"));

        // 直接 API 切回中文/深色/跟随语法，确认持久化与 GPUI 状态一致。
        cx.update(|cx| {
            set_theme(&application, "CLion Islands Dark", cx).unwrap();
            set_language(&application, None, cx).unwrap();
            crate::appearance::set_syntax_theme(&application, None, cx).unwrap();
        });
        cx.read(|cx| {
            assert_eq!(cx.theme().mode, ThemeMode::Dark);
            assert_eq!(current_language(&application), "zh-CN");
            assert_eq!(crate::theme::theme(cx).name, "CLion Islands Dark");
            assert!(available_themes(cx).len() >= 2);
            assert!(
                available_icon_themes(cx)
                    .iter()
                    .any(|(id, _, _)| id == "dark")
            );
            assert_eq!(
                crate::i18n::tr(cx, "settings.appearance.theme").as_ref(),
                "主题"
            );
        });
        let _ = base;
    }
}
