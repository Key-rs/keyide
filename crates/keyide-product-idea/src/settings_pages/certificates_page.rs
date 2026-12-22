//! 设置窗口「服务器证书」页（`system-settings.certificates`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `CertificateConfigurable.java` / `CertificateConfigurableUi.kt`（_ref）：
//! 自动接受非可信证书复选框；`接受的证书:` 标签 + 596×120 带工具栏边框盒（+ 添加 / − 移除，
//! 空态居中「无证书」）；下方详情区空态居中「未选择任何证书」。添加按钮打开「选择证书」
//! 对话框（证书文件过滤 .crt/.cer/.pem/.der），校验文件存在/可读/非空/不重复后加入列表并选中；
//! 选中项显示真实路径与文件大小，移除按钮可用。Apply 写
//! `idea.settings.system-settings.certificates.{accept_non_trusted,accepted}`。
//! 布局对照 `.scratch/idea-ref/settings/system-settings.certificates.png`（884×692）：
//! 复选框 (272,85)；标签 x272 y117；盒 x272 y137 596×120，工具栏分隔线 y162，+ 图标中心
//! (285,149)、− 图标中心 (311,149)；空态文字 y192、详情空态 y445。

use std::path::Path;

use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::{Input, InputEvent, InputState};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Rgba,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.system-settings.certificates";

const KEYS: [&str; 2] = ["accept_non_trusted", "accepted"];
const CERT_EXTENSIONS: [&str; 4] = ["crt", "cer", "pem", "der"];

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

fn disabled_icon_color() -> Hsla {
    Hsla::from(Rgba {
        r: 90.0 / 255.0,
        g: 90.0 / 255.0,
        b: 90.0 / 255.0,
        a: 1.0,
    })
}

pub(super) fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    for key in KEYS {
        let is_accept = key == "accept_non_trusted";
        let default = if is_accept {
            Value::Bool(false)
        } else {
            Value::Array(Vec::new())
        };
        let _ = settings.register_raw(
            storage_key(key),
            super::generic::STORAGE_PREFIX,
            SettingScope::Application,
            default,
            move |value| match value {
                Value::Bool(_) if is_accept => Ok(()),
                Value::Array(items) if !is_accept && items.iter().all(|item| item.is_string()) => {
                    Ok(())
                }
                _ => Err("证书选项类型不符合定义".to_string()),
            },
        );
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CertEntry {
    path: String,
}

impl CertEntry {
    fn file_name(&self) -> String {
        Path::new(&self.path)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.clone())
    }

    fn file_size(&self) -> Option<u64> {
        std::fs::metadata(&self.path)
            .ok()
            .filter(|metadata| metadata.is_file())
            .map(|metadata| metadata.len())
    }
}

/// 服务器证书页草稿状态。
pub(super) struct CertificatesUiState {
    accept_non_trusted: bool,
    baseline_accept_non_trusted: bool,
    entries: Vec<CertEntry>,
    baseline_entries: Vec<CertEntry>,
    selected: Option<usize>,
    add_dialog_open: bool,
    add_error: Option<String>,
    pub(super) add_input: Entity<InputState>,
}

impl CertificatesUiState {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        settings: Option<&SettingsService>,
    ) -> Self {
        register_schema(settings);
        let (accept, entries) = load_state(settings);
        let add_input = cx.new(|cx| InputState::new(window, cx).placeholder(""));
        Self {
            baseline_accept_non_trusted: accept,
            accept_non_trusted: accept,
            baseline_entries: entries.clone(),
            entries,
            selected: None,
            add_dialog_open: false,
            add_error: None,
            add_input,
        }
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.accept_non_trusted != self.baseline_accept_non_trusted
            || self.entries != self.baseline_entries
    }

    pub(super) fn build_updates(&self) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        if self.accept_non_trusted != self.baseline_accept_non_trusted {
            updates.push((
                storage_key(KEYS[0]),
                SettingScope::Application,
                Value::Bool(self.accept_non_trusted),
            ));
        }
        if self.entries != self.baseline_entries {
            updates.push((
                storage_key(KEYS[1]),
                SettingScope::Application,
                Value::Array(
                    self.entries
                        .iter()
                        .map(|entry| Value::String(entry.path.clone()))
                        .collect(),
                ),
            ));
        }
        updates
    }

    pub(super) fn mark_saved(&mut self) {
        self.baseline_accept_non_trusted = self.accept_non_trusted;
        self.baseline_entries = self.entries.clone();
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (accept, entries) = load_state(settings);
        self.accept_non_trusted = accept;
        self.baseline_accept_non_trusted = accept;
        self.entries = entries.clone();
        self.baseline_entries = entries;
        self.selected = (!self.entries.is_empty()).then_some(0);
        self.add_dialog_open = false;
        self.add_error = None;
        self.add_input
            .update(cx, |input, cx| input.set_value("", window, cx));
    }
}

fn load_state(settings: Option<&SettingsService>) -> (bool, Vec<CertEntry>) {
    let mut accept = false;
    let mut entries = Vec::new();
    if let Some(settings) = settings {
        if let Ok(Value::Bool(stored)) = settings.get_raw(&storage_key(KEYS[0])) {
            accept = stored;
        }
        if let Ok(Value::Array(items)) = settings.get_raw(&storage_key(KEYS[1])) {
            entries = items
                .into_iter()
                .filter_map(|item| match item {
                    Value::String(path) if !path.trim().is_empty() => Some(CertEntry { path }),
                    _ => None,
                })
                .collect();
        }
    }
    (accept, entries)
}

pub(super) fn watch_input(
    input: &Entity<InputState>,
    cx: &mut Context<IdeaSettingsPages>,
) -> Subscription {
    cx.subscribe(input, |_this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    })
}

impl IdeaSettingsPages {
    pub(super) fn certificates_init(
        window: &mut Window,
        cx: &mut Context<Self>,
        application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> CertificatesUiState {
        let _ = application;
        CertificatesUiState::new(window, cx, settings)
    }

    fn certificates_toggle_accept(&mut self, cx: &mut Context<Self>) {
        self.certificates_ui.accept_non_trusted = !self.certificates_ui.accept_non_trusted;
        cx.notify();
    }

    fn certificates_open_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.certificates_ui.add_dialog_open = true;
        self.certificates_ui.add_error = None;
        self.certificates_ui
            .add_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn certificates_cancel_add(&mut self, cx: &mut Context<Self>) {
        self.certificates_ui.add_dialog_open = false;
        self.certificates_ui.add_error = None;
        cx.notify();
    }

    fn certificates_confirm_add(&mut self, cx: &mut Context<Self>) {
        let raw = self
            .certificates_ui
            .add_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if raw.is_empty() {
            self.certificates_ui.add_error = Some("请选择证书文件".to_string());
            cx.notify();
            return;
        }
        let extension = Path::new(&raw)
            .extension()
            .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if !CERT_EXTENSIONS.contains(&extension.as_str()) {
            self.certificates_ui.add_error =
                Some("无法添加证书: 仅支持 .crt/.cer/.pem/.der 证书文件".to_string());
            cx.notify();
            return;
        }
        let metadata = match std::fs::metadata(&raw) {
            Ok(metadata) if metadata.is_file() => metadata,
            _ => {
                self.certificates_ui.add_error = Some("无法添加证书: 无法读取证书文件".to_string());
                cx.notify();
                return;
            }
        };
        if metadata.len() == 0 {
            self.certificates_ui.add_error = Some("X509 服务器证书的格式错误".to_string());
            cx.notify();
            return;
        }
        if self
            .certificates_ui
            .entries
            .iter()
            .any(|entry| entry.path == raw)
        {
            self.certificates_ui.add_error = Some("证书已存在".to_string());
            cx.notify();
            return;
        }
        self.certificates_ui.entries.push(CertEntry { path: raw });
        let last = self.certificates_ui.entries.len() - 1;
        self.certificates_ui.selected = Some(last);
        self.certificates_ui.add_dialog_open = false;
        self.certificates_ui.add_error = None;
        cx.notify();
    }

    fn certificates_select_entry(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.certificates_ui.entries.len() {
            self.certificates_ui.selected = Some(index);
            cx.notify();
        }
    }

    fn certificates_remove_selected(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.certificates_ui.selected else {
            return;
        };
        if index >= self.certificates_ui.entries.len() {
            return;
        }
        self.certificates_ui.entries.remove(index);
        self.certificates_ui.selected = if self.certificates_ui.entries.is_empty() {
            None
        } else {
            Some(index.min(self.certificates_ui.entries.len() - 1))
        };
        cx.notify();
    }

    pub(super) fn certificates_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.certificates_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub fn certificates_accept_non_trusted(&self) -> bool {
        self.certificates_ui.accept_non_trusted
    }

    pub fn certificates_count(&self) -> usize {
        self.certificates_ui.entries.len()
    }

    pub fn certificates_paths(&self) -> Vec<String> {
        self.certificates_ui
            .entries
            .iter()
            .map(|entry| entry.path.clone())
            .collect()
    }

    pub fn certificates_selected(&self) -> Option<usize> {
        self.certificates_ui.selected
    }

    pub fn certificates_add_dialog_open(&self) -> bool {
        self.certificates_ui.add_dialog_open
    }

    pub fn certificates_add_input(&self) -> Entity<InputState> {
        self.certificates_ui.add_input.clone()
    }

    pub fn certificates_is_dirty(&self) -> bool {
        self.certificates_ui.is_dirty()
    }

    pub(super) fn certificates_updates(&self) -> Vec<(String, SettingScope, Value)> {
        self.certificates_ui.build_updates()
    }

    pub(super) fn certificates_mark_saved(&mut self) {
        self.certificates_ui.mark_saved();
    }

    pub(super) fn certificates_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.certificates_ui;
        let accept = state.accept_non_trusted;
        let selected_entry = state
            .selected
            .and_then(|index| state.entries.get(index).cloned());
        let remove_enabled = state.selected.is_some() && !state.entries.is_empty();

        let weak_accept = cx.weak_entity();
        let accept_row = div()
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(8.))
            .child(controls::checkbox_box(
                "settings-certificates-accept",
                accept,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_accept.update(cx, |this, cx| this.certificates_toggle_accept(cx));
                },
            ))
            .child(controls::label("自动接受非可信证书(&A)", s));

        let accepted_label = div()
            .pl(px(0.))
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.text)
            .child("接受的证书:");

        // ---------- 工具栏 + 空/列表树区域 ----------
        let add_button = div()
            .id("settings-certificates-add")
            .aria_label("添加证书")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|style| style.bg(s.row_hover_bg))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.certificates_open_add(window, cx)
            }))
            .child(
                div()
                    .relative()
                    .left(px(1.))
                    .top(px(0.))
                    .w(px(13.))
                    .h(px(13.))
                    .child(
                        div()
                            .absolute()
                            .left(px(6.))
                            .top(px(0.))
                            .w(px(1.))
                            .h(px(13.))
                            .bg(s.icon),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .top(px(6.))
                            .w(px(13.))
                            .h(px(1.))
                            .bg(s.icon),
                    ),
            );

        let remove_button = div()
            .id("settings-certificates-remove")
            .aria_label("移除证书")
            .test_support()
            .absolute()
            .left(px(26.))
            .top(px(0.))
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .when(remove_enabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.bg(s.row_hover_bg))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.certificates_remove_selected(cx);
                    }))
            })
            .child(
                div()
                    .relative()
                    .left(px(1.))
                    .top(px(0.))
                    .w(px(13.))
                    .h(px(13.))
                    .child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .top(px(6.))
                            .w(px(13.))
                            .h(px(1.))
                            .bg(if remove_enabled {
                                s.icon
                            } else {
                                disabled_icon_color()
                            }),
                    ),
            );

        let toolbar = div()
            .relative()
            .h(px(24.))
            .w_full()
            .flex_none()
            .child(add_button)
            .child(remove_button);

        let mut tree_body = div().h(px(93.)).w_full().flex().flex_col();
        if state.entries.is_empty() {
            tree_body = tree_body.child(
                div()
                    .id("settings-certificates-empty")
                    .test_support()
                    .pt(px(27.))
                    .w_full()
                    .flex()
                    .justify_center()
                    .text_size(px(12.))
                    .line_height(px(15.))
                    .text_color(s.text_secondary)
                    .child("无证书"),
            );
        } else {
            let mut list = div().flex().flex_col().w_full();
            for (index, entry) in state.entries.iter().enumerate() {
                let selected = state.selected == Some(index);
                list = list.child(
                    div()
                        .id(format!("settings-certificates-item-{index}"))
                        .aria_label(entry.file_name())
                        .test_support()
                        .h(px(24.))
                        .w_full()
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .when(selected, |this| this.bg(s.row_selected_bg))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.certificates_select_entry(index, cx)
                        }))
                        .child(entry.file_name()),
                );
            }
            tree_body = tree_body.child(list);
        }

        let cert_box = div()
            .id("settings-certificates-box")
            .test_support()
            .w(px(596.))
            .h(px(120.))
            .rounded(px(2.))
            .border_1()
            .border_color(s.menu_bg)
            .flex()
            .flex_col()
            .child(toolbar)
            .child(div().h(px(1.)).w_full().flex_none().bg(s.menu_bg))
            .child(tree_body);

        let details = if let Some(entry) = selected_entry {
            let size = entry
                .file_size()
                .map(|bytes| format!("{bytes} 字节"))
                .unwrap_or_else(|| "文件不可读".to_string());
            div().pt(px(186.)).w_full().flex().justify_center().child(
                div()
                    .id("settings-certificates-details")
                    .test_support()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .id("settings-certificates-detail-name")
                            .aria_label(entry.file_name())
                            .test_support()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(s.text)
                            .child(entry.file_name()),
                    )
                    .child(
                        div()
                            .id("settings-certificates-detail-path")
                            .aria_label(entry.path.clone())
                            .test_support()
                            .text_size(px(12.))
                            .line_height(px(15.))
                            .text_color(s.text_secondary)
                            .child(entry.path.clone()),
                    )
                    .child(
                        div()
                            .id("settings-certificates-detail-size")
                            .aria_label(size.clone())
                            .test_support()
                            .text_size(px(12.))
                            .line_height(px(15.))
                            .text_color(s.text_secondary)
                            .child(size),
                    ),
            )
        } else {
            div().pt(px(186.)).w_full().flex().justify_center().child(
                div()
                    .id("settings-certificates-details")
                    .test_support()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(s.text)
                            .child("未选择任何证书"),
                    ),
            )
        };

        let dialog = state.add_dialog_open.then(|| {
            let input = state.add_input.clone();
            let error = state.add_error.clone();
            let input_element = Input::new(&input)
                .aria_label("证书文件路径")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let input_element = keyide_ui::api::kit::Styled::h(input_element, px(28.));
            let mut dialog = div()
                .id("settings-certificates-dialog")
                .test_support()
                .absolute()
                .top(px(36.))
                .left(px(118.))
                .w(px(360.))
                .p(px(12.))
                .rounded(px(6.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .flex()
                .flex_col()
                .gap(px(8.))
                .occlude()
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(s.text)
                        .child("选择证书"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(s.text_secondary)
                        .child("证书文件 (*.crt, *.cer, *.pem, *.der)"),
                )
                .child(
                    div()
                        .id("settings-certificates-input-wrap")
                        .test_support()
                        .w_full()
                        .child(input_element),
                );
            if let Some(error) = error {
                dialog = dialog.child(
                    div()
                        .id("settings-certificates-error")
                        .aria_label(error.clone())
                        .test_support()
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(s.error)
                        .child(error),
                );
            }
            dialog.child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(controls::outline_button(
                        "settings-certificates-cancel",
                        "取消",
                        72.,
                        true,
                        s,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.certificates_cancel_add(cx)),
                    ))
                    .child(controls::outline_button(
                        "settings-certificates-confirm",
                        "确定",
                        72.,
                        true,
                        s,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.certificates_confirm_add(cx)
                        }),
                    )),
            )
        });

        let mut page = div()
            .id("settings-certificates-page")
            .test_support()
            .relative()
            .flex()
            .flex_col()
            .w(px(596.))
            .child(accept_row)
            .child(div().pt(px(14.)).child(accepted_label))
            .child(div().pt(px(6.)).child(cert_box))
            .child(details);
        if let Some(dialog) = dialog {
            page = page.child(dialog);
        }
        page.into_any_element()
    }
}
