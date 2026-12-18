//! 按键映射设置页（INF-P1.5a）：方案切换、动作快捷键列表、用户改绑/解绑/重置与冲突处理。
//!
//! 编辑直接写 `KeymapService` 并把应用级 `keymap.settings` 持久化，再经 `keymap::install`
//! 把变化追加进 GPUI keymap（NoAction 抑制旧键 + 重新绑定生效键）。页面是应用级设置，
//! 与现有草稿式设置页不同，立即生效（对齐 IntelliJ KeymapPanel 的即时应用语义）。

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, ReadGlobal as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use keyide_platform::keymap::{KeymapConflict, KeymapOverride, normalize_keystrokes};

use super::SettingsView;
use crate::action::keymap::format_keystrokes;
use crate::action::{ActionId, ActionRegistry};
use crate::theme::Settings;

pub(super) struct KeymapState {
    pub selected: Option<String>,
    pub editing: bool,
    pub input: Entity<InputState>,
    pub error: Option<String>,
    pub message: Option<String>,
    pub conflict: Option<KeymapConflictPrompt>,
}

pub(super) struct KeymapConflictPrompt {
    pub action: String,
    pub keystrokes: String,
    pub conflicts: Vec<KeymapConflict>,
    pub previous_override: Option<KeymapOverride>,
}

impl KeymapState {
    pub fn new(window: &mut Window, cx: &mut Context<SettingsView>) -> Self {
        let input = cx
            .new(|cx| InputState::new(window, cx).placeholder("按下组合键或输入（如 Ctrl+Alt+K）"));
        Self {
            selected: None,
            editing: false,
            input,
            error: None,
            message: None,
            conflict: None,
        }
    }
}

pub(super) fn watch_input(
    input: &Entity<InputState>,
    cx: &mut Context<SettingsView>,
) -> Subscription {
    cx.subscribe(input, |this, _, event: &InputEvent, cx| match event {
        InputEvent::PressEnter { .. } => {
            this.submit_keymap_shortcut(cx);
        }
        InputEvent::Change => cx.notify(),
        _ => {}
    })
}

impl SettingsView {
    fn keymap_application(cx: &Context<SettingsView>) -> Option<keyide_platform::Application> {
        crate::kernel::application(cx).cloned()
    }

    fn select_keymap_action(&mut self, id: String, cx: &mut Context<Self>) {
        self.keymap.selected = Some(id);
        self.keymap.editing = false;
        self.keymap.conflict = None;
        self.keymap.error = None;
        self.keymap.message = None;
        cx.notify();
    }

    fn begin_edit_keymap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.keymap.selected.clone() else {
            return;
        };
        let Some(application) = Self::keymap_application(cx) else {
            return;
        };
        let current = application
            .keymap()
            .binding_for(&action)
            .map(|binding| binding.keystrokes)
            .unwrap_or_default();
        self.keymap.input.update(cx, |input, cx| {
            input.set_value(current, window, cx);
            input.focus(window, cx);
        });
        self.keymap.editing = true;
        self.keymap.conflict = None;
        self.keymap.error = None;
        self.keymap.message = None;
        cx.notify();
    }

    fn cancel_edit_keymap(&mut self, cx: &mut Context<Self>) {
        self.keymap.editing = false;
        self.keymap.error = None;
        cx.notify();
    }

    fn persist_and_rebind(
        application: &keyide_platform::Application,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let service = application.keymap();
        let mut overrides = std::collections::BTreeMap::new();
        for (action, value) in service.overrides_snapshot() {
            overrides.insert(
                action,
                match value {
                    KeymapOverride::Bind(keystrokes) => Some(keystrokes),
                    KeymapOverride::Unbind => None,
                },
            );
        }
        let settings = crate::settings_schema::KeymapSettings {
            scheme: Some(service.active_scheme_id()),
            overrides,
        };
        crate::settings_schema::save_keymap_settings(application, &settings)
            .map_err(|error| format!("键位设置保存失败: {error}"))?;
        let failures = crate::action::keymap::install(cx);
        if failures.is_empty() {
            Ok(())
        } else {
            Err(format!("键位应用失败: {}", failures.join("；")))
        }
    }

    fn submit_keymap_shortcut(&mut self, cx: &mut Context<Self>) {
        if !self.keymap.editing {
            return;
        }
        let Some(action) = self.keymap.selected.clone() else {
            return;
        };
        let Some(application) = Self::keymap_application(cx) else {
            return;
        };
        let raw = self.keymap.input.read(cx).value().to_string();
        let keystrokes = match normalize_keystrokes(&raw) {
            Ok(value) => value,
            Err(error) => {
                self.keymap.error = Some(format!("快捷键格式无效：{error}"));
                self.keymap.message = None;
                cx.notify();
                return;
            }
        };
        let service = application.keymap();
        let previous_override = service.overrides_snapshot().get(&action).cloned();
        match service.set_override(&action, Some(KeymapOverride::Bind(keystrokes.clone()))) {
            Ok(conflicts) if !conflicts.is_empty() => {
                self.keymap.editing = false;
                self.keymap.error = None;
                self.keymap.message = None;
                self.keymap.conflict = Some(KeymapConflictPrompt {
                    action,
                    keystrokes,
                    conflicts,
                    previous_override,
                });
            }
            Ok(_) => {
                let result = Self::persist_and_rebind(&application, cx);
                self.keymap.editing = false;
                self.keymap.conflict = None;
                match result {
                    Ok(()) => {
                        self.keymap.error = None;
                        self.keymap.message =
                            Some(crate::i18n::tr(cx, "settings.keymap.updated").to_string());
                    }
                    Err(error) => {
                        self.keymap.error = Some(error);
                        self.keymap.message = None;
                    }
                }
            }
            Err(error) => {
                self.keymap.error = Some(format!("快捷键设置失败：{error}"));
                self.keymap.message = None;
            }
        }
        cx.notify();
    }

    fn remove_keymap_shortcut(&mut self, cx: &mut Context<Self>) {
        let Some(action) = self.keymap.selected.clone() else {
            return;
        };
        let Some(application) = Self::keymap_application(cx) else {
            return;
        };
        let service = application.keymap();
        if let Err(error) = service.set_override(&action, Some(KeymapOverride::Unbind)) {
            self.keymap.error = Some(format!("移除快捷键失败：{error}"));
            cx.notify();
            return;
        }
        self.finish_keymap_change(&application, cx);
    }

    fn reset_keymap_shortcut(&mut self, cx: &mut Context<Self>) {
        let Some(action) = self.keymap.selected.clone() else {
            return;
        };
        let Some(application) = Self::keymap_application(cx) else {
            return;
        };
        let service = application.keymap();
        if let Err(error) = service.clear_override(&action) {
            self.keymap.error = Some(format!("重置快捷键失败：{error}"));
            cx.notify();
            return;
        }
        self.finish_keymap_change(&application, cx);
    }

    fn finish_keymap_change(
        &mut self,
        application: &keyide_platform::Application,
        cx: &mut Context<Self>,
    ) {
        match Self::persist_and_rebind(application, cx) {
            Ok(()) => {
                self.keymap.error = None;
                self.keymap.message =
                    Some(crate::i18n::tr(cx, "settings.keymap.updated").to_string());
            }
            Err(error) => {
                self.keymap.error = Some(error);
                self.keymap.message = None;
            }
        }
        cx.notify();
    }

    fn switch_keymap_scheme(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(application) = Self::keymap_application(cx) else {
            return;
        };
        let service = application.keymap();
        if let Err(error) = service.set_active_scheme(id) {
            self.keymap.error = Some(format!("切换键位方案失败：{error}"));
            cx.notify();
            return;
        }
        self.keymap.editing = false;
        self.keymap.conflict = None;
        self.finish_keymap_change(&application, cx);
    }

    fn resolve_keymap_conflict(&mut self, resolution: ConflictResolution, cx: &mut Context<Self>) {
        let Some(prompt) = self.keymap.conflict.take() else {
            return;
        };
        let Some(application) = Self::keymap_application(cx) else {
            return;
        };
        let service = application.keymap();
        match resolution {
            ConflictResolution::RemoveOthers => {
                for conflict in &prompt.conflicts {
                    for action in &conflict.actions {
                        if action != &prompt.action {
                            let _ = service.set_override(action, Some(KeymapOverride::Unbind));
                        }
                    }
                }
                self.finish_keymap_change(&application, cx);
            }
            ConflictResolution::KeepBoth => {
                self.finish_keymap_change(&application, cx);
            }
            ConflictResolution::Cancel => {
                let _ = service.set_override(&prompt.action, prompt.previous_override.clone());
                self.keymap.error = None;
                self.keymap.message =
                    Some(crate::i18n::tr(cx, "settings.keymap.cancelled").to_string());
                cx.notify();
            }
        }
    }

    pub(super) fn keymap_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let Some(application) = Self::keymap_application(cx) else {
            return div()
                .id("settings-keymap-missing")
                .test_support()
                .child("没有应用内核，无法读取键位设置")
                .into_any_element();
        };
        let service = application.keymap();
        let schemes = service.schemes();
        let active_scheme = service.active_scheme_id();
        let scheme_row = div()
            .id("settings-keymap-schemes")
            .test_support()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(crate::i18n::tr(cx, "settings.keymap.title")),
            )
            .children(schemes.into_iter().map(|scheme| {
                let selected = scheme.id == active_scheme;
                let scheme_id = scheme.id.clone();
                let active_for_click = active_scheme.clone();
                div()
                    .id(SharedString::from(format!(
                        "settings-keymap-scheme-{}",
                        scheme.id
                    )))
                    .aria_label(scheme.name.clone())
                    .test_support()
                    .h(px(26.))
                    .px_3()
                    .flex()
                    .items_center()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if selected {
                        s.row_selected_border
                    } else {
                        s.border
                    })
                    .when(selected, |this| this.bg(s.row_selected_bg))
                    .when(!selected, |this| {
                        this.cursor_pointer()
                            .hover(|style| style.bg(s.row_hover_bg))
                    })
                    .text_size(px(12.))
                    .text_color(s.text)
                    .child(scheme.name)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if scheme_id != active_for_click {
                            this.switch_keymap_scheme(scheme_id.clone(), cx);
                        }
                    }))
                    .into_any_element()
            }));

        let conflicts: std::collections::HashSet<String> = service
            .conflicts()
            .into_iter()
            .flat_map(|conflict| conflict.actions)
            .collect();
        let mut actions: Vec<(String, SharedString)> = ActionRegistry::global(cx)
            .entries()
            .map(|(id, entry)| (id.as_str().to_string(), entry.text.clone()))
            .collect();
        actions.sort_by(|a, b| {
            a.1.to_lowercase()
                .cmp(&b.1.to_lowercase())
                .then_with(|| a.0.cmp(&b.0))
        });
        let selected = self.keymap.selected.clone();
        let rows = actions.into_iter().map(|(id, title)| {
            let active = selected.as_deref() == Some(id.as_str());
            let unbound = service.binding_for(&id).is_none();
            let shortcut = service
                .binding_for(&id)
                .map(|binding| format_keystrokes(&binding.keystrokes))
                .unwrap_or_else(|| crate::i18n::tr(cx, "settings.keymap.unbound"));
            let conflict = conflicts.contains(&id);
            let click_id = id.clone();
            div()
                .id(SharedString::from(format!("settings-keymap-action-{id}")))
                .aria_label(title.clone())
                .test_support()
                .h(px(28.))
                .px_3()
                .flex()
                .items_center()
                .gap_3()
                .border_l_2()
                .border_color(if active {
                    s.row_selected_border
                } else {
                    gpui_kit::Hsla::transparent_black()
                })
                .when(active, |this| this.bg(s.row_selected_bg))
                .when(!active, |this| {
                    this.cursor_pointer()
                        .hover(|style| style.bg(s.row_hover_bg))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(12.))
                        .text_color(s.text)
                        .child(title),
                )
                .child(
                    div()
                        .w(px(160.))
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(if unbound { s.text_muted } else { s.text })
                        .child(shortcut),
                )
                .child(
                    div()
                        .w(px(44.))
                        .flex_none()
                        .text_size(px(11.))
                        .text_color(s.error)
                        .child(if conflict {
                            crate::i18n::tr(cx, "settings.keymap.conflict")
                        } else {
                            SharedString::default()
                        }),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.select_keymap_action(click_id.clone(), cx);
                }))
                .into_any_element()
        });

        let list = div()
            .id("settings-keymap-list")
            .test_support()
            .h(px(220.))
            .overflow_y_scroll()
            .border_1()
            .border_color(s.border)
            .rounded(px(8.))
            .bg(s.sidebar_bg)
            .child(
                div()
                    .h(px(28.))
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_3()
                    .border_b_1()
                    .border_color(s.border)
                    .text_size(px(11.))
                    .text_color(s.text_muted)
                    .child(
                        div()
                            .flex_1()
                            .child(crate::i18n::tr(cx, "settings.keymap.actions")),
                    )
                    .child(
                        div()
                            .w(px(160.))
                            .flex_none()
                            .child(crate::i18n::tr(cx, "settings.keymap.shortcut")),
                    )
                    .child(
                        div()
                            .w(px(44.))
                            .flex_none()
                            .child(crate::i18n::tr(cx, "settings.keymap.status")),
                    ),
            )
            .children(rows);

        let detail = self.keymap_detail(s, &application, cx);
        div()
            .id("settings-keymap-page")
            .test_support()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .child(scheme_row)
            .child(list)
            .child(detail)
            .into_any_element()
    }

    fn keymap_detail(
        &self,
        s: &Settings,
        application: &keyide_platform::Application,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let service = application.keymap();
        let mut card = div()
            .id("settings-keymap-detail")
            .test_support()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(px(8.))
            .bg(s.sidebar_bg)
            .border_1()
            .border_color(s.border);
        let Some(action_id) = self.keymap.selected.clone() else {
            return card
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(s.text_muted)
                        .child(crate::i18n::tr(cx, "settings.keymap.hint")),
                )
                .into_any_element();
        };
        let Some(entry) = ActionRegistry::global(cx).entry(ActionId::new(action_id.clone())) else {
            return card
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(s.text_muted)
                        .child(crate::i18n::tr(cx, "settings.keymap.selected_missing")),
                )
                .into_any_element();
        };
        let title = entry.text.clone();
        let current = service.binding_for(&action_id);
        let current_text = current
            .as_ref()
            .map(|binding| format_keystrokes(&binding.keystrokes))
            .unwrap_or_else(|| crate::i18n::tr(cx, "settings.keymap.unbound"));
        let default_text = crate::action::keymap::bindings()
            .iter()
            .find(|binding| binding.action == action_id)
            .map(|binding| format_keystrokes(binding.keystrokes))
            .unwrap_or_else(|| crate::i18n::tr(cx, "settings.keymap.none"));
        let has_override = service.overrides_snapshot().contains_key(&action_id);

        card = card.child(
            div().flex().items_center().justify_between().gap_4().child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(s.text)
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(s.text_muted)
                            .child(format!(
                                "{action_id} · {} {current_text} · {} {default_text}",
                                crate::i18n::tr(cx, "settings.keymap.current"),
                                crate::i18n::tr(cx, "settings.keymap.default")
                            )),
                    ),
            ),
        );

        if self.keymap.editing {
            card = card
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().child(Input::new(&self.keymap.input)))
                        .child(action_button(
                            s,
                            "settings-keymap-confirm",
                            crate::i18n::tr(cx, "settings.keymap.confirm").to_string(),
                            true,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.submit_keymap_shortcut(cx);
                            }),
                        ))
                        .child(action_button(
                            s,
                            "settings-keymap-cancel",
                            crate::i18n::tr(cx, "settings.keymap.cancel").to_string(),
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.cancel_edit_keymap(cx);
                            }),
                        )),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(s.text_muted)
                        .child("输入 gpui 键串（如 Ctrl+Alt+K），回车确认。"),
                );
        } else {
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(action_button(
                        s,
                        "settings-keymap-add",
                        crate::i18n::tr(cx, "settings.keymap.add").to_string(),
                        true,
                        cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.begin_edit_keymap(window, cx);
                        }),
                    ))
                    .when(current.is_some(), |this| {
                        this.child(action_button(
                            s,
                            "settings-keymap-remove",
                            crate::i18n::tr(cx, "settings.keymap.remove").to_string(),
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.remove_keymap_shortcut(cx);
                            }),
                        ))
                    })
                    .when(has_override, |this| {
                        this.child(action_button(
                            s,
                            "settings-keymap-reset",
                            crate::i18n::tr(cx, "settings.keymap.reset").to_string(),
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.reset_keymap_shortcut(cx);
                            }),
                        ))
                    }),
            );
        }

        if let Some(prompt) = &self.keymap.conflict {
            let names: Vec<String> = prompt
                .conflicts
                .iter()
                .flat_map(|conflict| conflict.actions.iter())
                .filter(|action| *action != &prompt.action)
                .map(|action| {
                    ActionRegistry::global(cx)
                        .entry(ActionId::new(action.clone()))
                        .map(|entry| entry.text.to_string())
                        .unwrap_or_else(|| action.clone())
                })
                .collect();
            let conflict_text = format!(
                "{} {} — {}",
                crate::i18n::tr(cx, "settings.keymap.conflict"),
                format_keystrokes(&prompt.keystrokes),
                names.join(", ")
            );
            card = card.child(
                div()
                    .id("settings-keymap-conflict")
                    .test_support()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(s.error)
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(s.error)
                            .child(conflict_text),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(action_button(
                                s,
                                "settings-keymap-conflict-remove",
                                crate::i18n::tr(cx, "settings.keymap.conflict_remove").to_string(),
                                true,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.resolve_keymap_conflict(
                                        ConflictResolution::RemoveOthers,
                                        cx,
                                    );
                                }),
                            ))
                            .child(action_button(
                                s,
                                "settings-keymap-conflict-keep",
                                crate::i18n::tr(cx, "settings.keymap.conflict_keep").to_string(),
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.resolve_keymap_conflict(ConflictResolution::KeepBoth, cx);
                                }),
                            ))
                            .child(action_button(
                                s,
                                "settings-keymap-conflict-cancel",
                                crate::i18n::tr(cx, "settings.keymap.cancel").to_string(),
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.resolve_keymap_conflict(ConflictResolution::Cancel, cx);
                                }),
                            )),
                    ),
            );
        }

        if let Some(error) = &self.keymap.error {
            card = card.child(
                div()
                    .id("settings-keymap-error")
                    .test_support()
                    .text_size(px(12.))
                    .text_color(s.error)
                    .child(error.clone()),
            );
        } else if let Some(message) = &self.keymap.message {
            card = card.child(
                div()
                    .id("settings-keymap-message")
                    .test_support()
                    .text_size(px(12.))
                    .text_color(s.link)
                    .child(message.clone()),
            );
        }
        card.into_any_element()
    }
}

enum ConflictResolution {
    RemoveOthers,
    KeepBoth,
    Cancel,
}

fn action_button(
    s: &Settings,
    id: &'static str,
    label: String,
    primary: bool,
    listener: impl Fn(&ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    let label: SharedString = label.into();
    div()
        .id(id)
        .aria_label(label.clone())
        .test_support()
        .h(px(26.))
        .px_3()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .border_1()
        .border_color(if primary { s.accent } else { s.input_border })
        .when(primary, |this| this.bg(s.accent))
        .when(!primary, |this| this.bg(s.input_bg))
        .cursor_pointer()
        .text_size(px(12.))
        .text_color(if primary { s.accent_foreground } else { s.text })
        .child(label)
        .on_click(listener)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::keymap::shortcut_text_in;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AnyWindowHandle, Render, TestAppContext, px, size};

    struct Harness {
        view: Entity<SettingsView>,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.view.clone())
        }
    }

    #[gpui_kit::test]
    fn keymap_page_edits_persists_rebinds_and_resolves_conflicts(cx: &mut TestAppContext) {
        let base =
            std::env::temp_dir().join(format!("keyide-settings-keymap-{}", std::process::id()));
        if base.exists() {
            std::fs::remove_dir_all(&base).ok();
        }
        let root = base.join("project");
        let config = base.join("config");
        std::fs::create_dir_all(&root).unwrap();
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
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
            view.update(cx, |view, cx| {
                view.keymap.selected = Some("ShowSettings".to_string());
                view.select_page("keymap", true, cx);
            });
            window.render_frame(cx);
            assert!(window.try_find("settings-keymap-page").is_some());
            assert!(
                window
                    .try_find("settings-keymap-action-ShowSettings")
                    .is_some()
            );
            window.click("settings-keymap-add", cx);
            window.render_frame(cx);
            assert!(window.try_find("settings-keymap-confirm").is_some());
        })
        .unwrap();
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |view, cx| {
                view.keymap.input.update(cx, |input, cx| {
                    input.set_value("Shift+Alt+K", window, cx);
                });
                view.submit_keymap_shortcut(cx);
            });
            window.render_frame(cx);
            assert!(window.try_find("settings-keymap-error").is_none());
        })
        .unwrap();

        let application = cx.update(|cx| crate::kernel::application(cx).expect("内核").clone());
        assert_eq!(
            application
                .keymap()
                .binding_for("ShowSettings")
                .unwrap()
                .keystrokes,
            "alt-shift-k"
        );
        let saved = crate::settings_schema::load_keymap_settings(&application).unwrap();
        assert_eq!(
            saved.overrides.get("ShowSettings"),
            Some(&Some("alt-shift-k".to_string()))
        );
        cx.read(|cx| {
            assert_eq!(
                shortcut_text_in(cx, "ShowSettings"),
                Some("Alt+Shift+K".into())
            );
        });

        // 给 SaveAll 改绑到同一键：冲突面板出现且此时尚未落盘；点“移除冲突快捷键”后
        // SaveAll 占用新键、ShowSettings 被解绑，写入用户覆盖。
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |view, cx| {
                view.select_keymap_action("SaveAll".to_string(), cx);
            });
            window.render_frame(cx);
            window.click("settings-keymap-add", cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |view, cx| {
                view.keymap.input.update(cx, |input, cx| {
                    input.set_value("alt-shift-k", window, cx);
                });
                view.submit_keymap_shortcut(cx);
            });
            window.render_frame(cx);
            assert!(window.try_find("settings-keymap-conflict").is_some());
        })
        .unwrap();
        let before_resolution = crate::settings_schema::load_keymap_settings(&application).unwrap();
        assert_eq!(
            before_resolution.overrides.get("SaveAll"),
            None,
            "冲突未解决前不得把 SaveAll 覆盖落盘"
        );
        cx.update_window(handle, |_, window, cx| {
            window.click("settings-keymap-conflict-remove", cx);
            window.render_frame(cx);
        })
        .unwrap();
        assert!(application.keymap().binding_for("ShowSettings").is_none());
        assert_eq!(
            application
                .keymap()
                .binding_for("SaveAll")
                .unwrap()
                .keystrokes,
            "alt-shift-k"
        );
        let resolved = crate::settings_schema::load_keymap_settings(&application).unwrap();
        assert_eq!(
            resolved.overrides.get("SaveAll"),
            Some(&Some("alt-shift-k".into()))
        );
        assert_eq!(resolved.overrides.get("ShowSettings"), Some(&None));

        // 重置 SaveAll：清掉用户覆盖，恢复默认 Ctrl+S。
        cx.update_window(handle, |_, window, cx| {
            window.click("settings-keymap-reset", cx);
            window.render_frame(cx);
        })
        .unwrap();
        assert_eq!(
            application
                .keymap()
                .binding_for("SaveAll")
                .unwrap()
                .keystrokes,
            "ctrl-s"
        );
        let reset = crate::settings_schema::load_keymap_settings(&application).unwrap();
        assert!(!reset.overrides.contains_key("SaveAll"));

        // 取消冲突分支：OpenFile 改绑到已占用键后点取消，必须恢复原状态（无绑定、无落盘）。
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |view, cx| {
                view.select_keymap_action("OpenFile".to_string(), cx);
            });
            window.render_frame(cx);
            window.click("settings-keymap-add", cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |view, cx| {
                view.keymap.input.update(cx, |input, cx| {
                    input.set_value("ctrl-s", window, cx);
                });
                view.submit_keymap_shortcut(cx);
            });
            window.render_frame(cx);
            assert!(window.try_find("settings-keymap-conflict").is_some());
            window.click("settings-keymap-conflict-cancel", cx);
            window.render_frame(cx);
        })
        .unwrap();
        assert!(application.keymap().binding_for("OpenFile").is_none());
        let cancelled = crate::settings_schema::load_keymap_settings(&application).unwrap();
        assert!(!cancelled.overrides.contains_key("OpenFile"));
        let _ = base;
    }
}
