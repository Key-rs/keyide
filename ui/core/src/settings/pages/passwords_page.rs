//! 设置窗口「密码」页（`system-settings.passwords`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `PasswordSafeConfigurable.kt` / `PasswordSafeSettings.kt`（_ref）：
//! 保存密码单选（在 KeePass 中 / 不保存，重启后忘记密码；Windows 不显示原生密钥链项）；
//! KeePass 缩进组：数据库 456×28 路径框 + 右侧浏览文件夹按钮 + 齿轮操作菜单（清除/导入/
//! 更改主密码）；「使用 PGP 密钥保护主密码(未配置密钥)」复选框 + 159×28 下拉框；
//! Apply 校验路径为空/目录/非 .kdbx 并持久化 provider/keepass_db/pgp_enabled。
//! 布局对照 `.scratch/idea-ref/settings/system-settings.passwords.png`（884×692）：
//! 页宽 596；保存密码 x272 y88；在 KeePass 圆钮 (303.5,117.5) 视觉 18px；数据库框
//! (384,139) 456×28、文件夹图标 x817..、齿轮图标 x850..；PGP 复选 (320,185) 16×16 +
//! 下拉框 (709,179) 159×28；不保存圆钮 (303.5,226.5)。

use std::path::Path;

use crate::api::design::Settings;
use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::component::{Icon, IconName};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use crate::api::settings::ui::controls;
use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("system-settings.passwords");
const DEFAULT_DB_FILE: &str = "c.kdbx";
const KEY_TITLES: [&str; 3] = ["provider", "keepass_db", "pgp_enabled"];
const BACKEND_UNAVAILABLE: &str = "KeePass 数据库操作失败: 未找到可用的 KeePass 存储后端。";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PasswordProvider {
    Keepass,
    MemoryOnly,
}

impl PasswordProvider {
    fn as_str(self) -> &'static str {
        match self {
            Self::Keepass => "keepass",
            Self::MemoryOnly => "memory_only",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "memory_only" => Self::MemoryOnly,
            _ => Self::Keepass,
        }
    }
}

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

fn default_db_path(application: Option<&Application>) -> String {
    let dir = application
        .map(|application| application.config_dir().to_path_buf())
        .unwrap_or_else(keyide_platform::paths::config_dir);
    dir.join(DEFAULT_DB_FILE).to_string_lossy().into_owned()
}

fn register_schema(settings: Option<&SettingsService>, default_db: &str) {
    let Some(settings) = settings else {
        return;
    };
    for key in KEY_TITLES {
        let (default, is_text) = match key {
            "provider" => (Value::String("keepass".to_string()), true),
            "keepass_db" => (Value::String(default_db.to_string()), true),
            _ => (Value::Bool(false), false),
        };
        let _ = settings.register_raw(
            storage_key(key),
            super::generic::STORAGE_PREFIX,
            SettingScope::Application,
            default,
            move |value| match value {
                Value::String(_) if is_text => Ok(()),
                Value::Bool(_) if !is_text => Ok(()),
                _ => Err("密码选项类型不符合定义".to_string()),
            },
        );
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DraftSnapshot {
    provider: PasswordProvider,
    keepass_db: String,
    pgp_enabled: bool,
}

fn load_snapshot(settings: Option<&SettingsService>, default_db: &str) -> DraftSnapshot {
    let mut provider = PasswordProvider::Keepass;
    let mut keepass_db = default_db.to_string();
    let mut pgp_enabled = false;
    if let Some(settings) = settings {
        if let Ok(Value::String(value)) = settings.get_raw(&storage_key("provider")) {
            provider = PasswordProvider::parse(&value);
        }
        if let Ok(Value::String(value)) = settings.get_raw(&storage_key("keepass_db"))
            && !value.trim().is_empty()
        {
            keepass_db = value;
        }
        if let Ok(Value::Bool(value)) = settings.get_raw(&storage_key("pgp_enabled")) {
            pgp_enabled = value;
        }
    }
    DraftSnapshot {
        provider,
        keepass_db,
        pgp_enabled,
    }
}

/// 密码页草稿状态。
pub(super) struct PasswordsUiState {
    provider: PasswordProvider,
    pgp_enabled: bool,
    db_input: Entity<InputState>,
    browse_input: Entity<InputState>,
    browse_dialog_open: bool,
    browse_error: Option<String>,
    actions_menu_open: bool,
    default_db: String,
    baseline: DraftSnapshot,
}

impl PasswordsUiState {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
        application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> Self {
        let default_db = default_db_path(application);
        register_schema(settings, &default_db);
        let baseline = load_snapshot(settings, &default_db);
        let db_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(SharedString::from(baseline.keepass_db.clone()))
        });
        let browse_input = cx.new(|cx| InputState::new(window, cx).default_value(""));
        Self {
            provider: baseline.provider,
            pgp_enabled: baseline.pgp_enabled,
            db_input,
            browse_input,
            browse_dialog_open: false,
            browse_error: None,
            actions_menu_open: false,
            default_db,
            baseline,
        }
    }

    fn db_value(&self, cx: &App) -> String {
        self.db_input.read(cx).value().to_string()
    }

    fn db_trimmed(&self, cx: &App) -> String {
        self.db_value(cx).trim().to_string()
    }

    fn draft(&self, cx: &App) -> DraftSnapshot {
        DraftSnapshot {
            provider: self.provider,
            keepass_db: self.db_trimmed(cx),
            pgp_enabled: self.pgp_enabled,
        }
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        self.draft(cx) != self.baseline
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![self.db_input.clone(), self.browse_input.clone()]
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let draft = self.draft(cx);
        let mut updates = Vec::new();
        if draft.provider != self.baseline.provider {
            updates.push((
                storage_key("provider"),
                SettingScope::Application,
                Value::String(draft.provider.as_str().to_string()),
            ));
        }
        if draft.keepass_db != self.baseline.keepass_db {
            updates.push((
                storage_key("keepass_db"),
                SettingScope::Application,
                Value::String(draft.keepass_db.clone()),
            ));
        }
        if draft.pgp_enabled != self.baseline.pgp_enabled {
            updates.push((
                storage_key("pgp_enabled"),
                SettingScope::Application,
                Value::Bool(draft.pgp_enabled),
            ));
        }
        updates
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        self.baseline = self.draft(cx);
        self.actions_menu_open = false;
    }

    fn reload(
        &mut self,
        application: Option<&Application>,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let default_db = default_db_path(application);
        let draft = load_snapshot(settings, &default_db);
        self.default_db = default_db;
        self.provider = draft.provider;
        self.pgp_enabled = draft.pgp_enabled;
        self.browse_dialog_open = false;
        self.browse_error = None;
        self.actions_menu_open = false;
        self.db_input.update(cx, |input, cx| {
            input.set_value(draft.keepass_db.clone(), window, cx);
        });
        self.browse_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.baseline = draft;
    }
}

pub(super) fn watch_inputs(
    state: &PasswordsUiState,
    cx: &mut Context<SettingsPagesHost>,
) -> Vec<Subscription> {
    let mut subscriptions = Vec::new();
    for input in [&state.db_input, &state.browse_input] {
        subscriptions.push(cx.subscribe(input, |_this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
    }
    subscriptions
}

fn validate_draft(draft: &DraftSnapshot) -> Result<(), String> {
    if draft.provider == PasswordProvider::MemoryOnly {
        return Ok(());
    }
    let trimmed = draft.keepass_db.trim();
    if trimmed.is_empty() {
        return Err("KeePass 数据库路径为空。".to_string());
    }
    let path = Path::new(trimmed);
    if path.is_dir() {
        return Err("KeePass 数据库文件为目录。".to_string());
    }
    if !trimmed.ends_with(".kdbx") {
        return Err("KeePass 数据库文件应以“.kdbx”结尾。".to_string());
    }
    Ok(())
}

impl SettingsPagesHost {
    pub(super) fn passwords_init(
        window: &mut Window,
        cx: &mut Context<Self>,
        application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> PasswordsUiState {
        PasswordsUiState::new(window, cx, application, settings)
    }

    fn passwords_set_provider(&mut self, provider: PasswordProvider, cx: &mut Context<Self>) {
        self.passwords_ui.provider = provider;
        self.passwords_ui.browse_dialog_open = false;
        self.passwords_ui.browse_error = None;
        self.passwords_ui.actions_menu_open = false;
        cx.notify();
    }

    fn passwords_toggle_pgp(&mut self, cx: &mut Context<Self>) {
        if self.passwords_ui.provider == PasswordProvider::Keepass {
            self.passwords_ui.pgp_enabled = !self.passwords_ui.pgp_enabled;
            cx.notify();
        }
    }

    fn passwords_open_browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.passwords_ui.provider != PasswordProvider::Keepass {
            return;
        }
        let current = self.passwords_ui.db_value(cx);
        self.passwords_ui.browse_input.update(cx, |input, cx| {
            input.set_value(current, window, cx);
        });
        self.passwords_ui.browse_error = None;
        self.passwords_ui.actions_menu_open = false;
        self.passwords_ui.browse_dialog_open = true;
        cx.notify();
    }

    fn passwords_cancel_browse(&mut self, cx: &mut Context<Self>) {
        self.passwords_ui.browse_dialog_open = false;
        self.passwords_ui.browse_error = None;
        cx.notify();
    }

    fn passwords_confirm_browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self
            .passwords_ui
            .browse_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if raw.is_empty() {
            self.passwords_ui.browse_error = Some("KeePass 数据库路径为空。".to_string());
            cx.notify();
            return;
        }
        let mut path = Path::new(&raw).to_path_buf();
        if path.is_dir() {
            path = path.join(DEFAULT_DB_FILE);
        }
        let text = path.to_string_lossy().into_owned();
        if !text.ends_with(".kdbx") {
            self.passwords_ui.browse_error =
                Some("KeePass 数据库文件应以“.kdbx”结尾。".to_string());
            cx.notify();
            return;
        }
        let db_input = self.passwords_ui.db_input.clone();
        db_input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
        });
        self.passwords_ui.browse_dialog_open = false;
        self.passwords_ui.browse_error = None;
        cx.notify();
    }

    fn passwords_toggle_actions(&mut self, cx: &mut Context<Self>) {
        if self.passwords_ui.provider != PasswordProvider::Keepass {
            return;
        }
        self.passwords_ui.actions_menu_open = !self.passwords_ui.actions_menu_open;
        cx.notify();
    }

    fn passwords_menu_action(&mut self, cx: &mut Context<Self>) {
        self.passwords_ui.actions_menu_open = false;
        self.view_message(BACKEND_UNAVAILABLE, cx);
    }

    fn passwords_pgp_combo_clicked(&mut self, cx: &mut Context<Self>) {
        if self.passwords_ui.provider == PasswordProvider::Keepass && self.passwords_ui.pgp_enabled
        {
            self.view_message("未配置 PGP 密钥，无法选择用于保护主密码的密钥。", cx);
        }
    }

    pub(super) fn passwords_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let application = self.application.clone();
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.passwords_ui
            .reload(application.as_ref(), settings.as_ref(), window, cx);
        cx.notify();
    }

    pub fn passwords_value(&self, key: &str, cx: &App) -> Option<String> {
        Some(match key {
            "provider" => self.passwords_ui.provider.as_str().to_string(),
            "keepass_db" => self.passwords_ui.db_value(cx),
            "pgp_enabled" => self.passwords_ui.pgp_enabled.to_string(),
            _ => return None,
        })
    }

    pub fn passwords_is_dirty(&self, cx: &App) -> bool {
        self.passwords_ui.is_dirty(cx)
    }

    pub fn passwords_input(&self, field: &str) -> Option<Entity<InputState>> {
        match field {
            "keepass_db" => Some(self.passwords_ui.db_input.clone()),
            "browse" => Some(self.passwords_ui.browse_input.clone()),
            _ => None,
        }
    }

    pub fn passwords_browse_dialog_open(&self) -> bool {
        self.passwords_ui.browse_dialog_open
    }

    pub fn passwords_actions_menu_open(&self) -> bool {
        self.passwords_ui.actions_menu_open
    }

    pub fn passwords_default_db(&self) -> String {
        self.passwords_ui.default_db.clone()
    }

    pub(super) fn passwords_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.passwords_ui.build_updates(cx)
    }

    pub(super) fn validate_passwords(&self, cx: &App) -> Result<(), String> {
        validate_draft(&self.passwords_ui.draft(cx))
    }

    pub(super) fn passwords_mark_saved(&mut self, cx: &App) {
        self.passwords_ui.mark_saved(cx);
    }

    pub(super) fn passwords_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.passwords_ui;
        let keepass_enabled = state.provider == PasswordProvider::Keepass;
        let field_border = if keepass_enabled {
            s.input_border
        } else {
            s.menu_border
        };
        let field_text = if keepass_enabled {
            s.text
        } else {
            s.text_disabled
        };
        let folder_color = if keepass_enabled {
            Hsla { a: 0.65, ..s.icon }
        } else {
            s.text_disabled
        };
        let gear_color = if keepass_enabled {
            s.icon
        } else {
            s.text_disabled
        };
        let pgp_combo_enabled = keepass_enabled && state.pgp_enabled;

        // 1) 保存密码标题
        let title_row = div()
            .h(px(16.))
            .flex()
            .items_center()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.text)
            .child("保存密码:");

        // 2) 在 KeePass 中
        let weak_keepass = cx.weak_entity();
        let keepass_row = div()
            .pl(px(24.))
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(8.))
            .child(controls::radio_button(
                "settings-passwords-provider-keepass",
                state.provider == PasswordProvider::Keepass,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_keepass.update(cx, |this, cx| {
                        this.passwords_set_provider(PasswordProvider::Keepass, cx)
                    });
                },
            ))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .child("在 KeePass 中"),
            );

        // 3) 数据库路径 + 浏览 + 操作菜单按钮
        let db_input_el = Input::new(&state.db_input)
            .aria_label("KeePass 数据库路径")
            .cleanable(false)
            .focus_bordered(false)
            .disabled(!keepass_enabled)
            .border_0()
            .w(px(424.))
            .bg(Hsla::transparent_black())
            .text_color(field_text)
            .text_size(px(13.));
        let db_input_el = crate::api::kit::Styled::h(db_input_el, px(28.));
        let db_field = div()
            .id("settings-passwords-db-field")
            .test_support()
            .relative()
            .w(px(456.))
            .h(px(28.))
            .flex_none()
            .rounded(px(4.))
            .border_1()
            .border_color(field_border)
            .bg(s.input_bg)
            .child(db_input_el)
            .child(
                div()
                    .id("settings-passwords-db-browse")
                    .aria_label("浏览 KeePass 数据库文件")
                    .test_support()
                    .absolute()
                    .right(px(3.))
                    .top(px(1.))
                    .size(px(24.))
                    .rounded(px(3.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .occlude()
                    .when(keepass_enabled, |this| {
                        this.cursor_pointer()
                            .hover(|style| style.bg(s.row_hover_bg))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.passwords_open_browse(window, cx)
                            }))
                    })
                    .child(controls::folder_icon(folder_color)),
            );
        let db_row = div()
            .pl(px(48.))
            .flex()
            .items_center()
            .h(px(28.))
            .child(
                div()
                    .w(px(64.))
                    .flex_none()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(field_text)
                    .child("数据库:"),
            )
            .child(db_field)
            .child(div().w(px(4.)).flex_none())
            .child(
                div()
                    .id("settings-passwords-actions")
                    .aria_label("KeePass 数据库操作")
                    .test_support()
                    .size(px(24.))
                    .flex_none()
                    .rounded(px(3.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(keepass_enabled, |this| {
                        this.cursor_pointer()
                            .hover(|style| style.bg(s.row_hover_bg))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.passwords_toggle_actions(cx)
                            }))
                    })
                    .child(
                        div()
                            .relative()
                            .left(px(1.))
                            .child(controls::actions_gear_icon(gear_color)),
                    ),
            );

        // 4) PGP 保护复选 + 下拉框
        let weak_pgp = cx.weak_entity();
        let pgp_label_color = if keepass_enabled {
            s.text
        } else {
            s.text_disabled
        };
        let pgp_combo_arrow = if pgp_combo_enabled {
            s.text_secondary
        } else {
            s.text_disabled
        };
        let pgp_row = div()
            .pl(px(48.))
            .flex()
            .items_center()
            .h(px(28.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(controls::checkbox_box(
                        "settings-passwords-pgp-checkbox",
                        state.pgp_enabled,
                        keepass_enabled,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_pgp.update(cx, |this, cx| this.passwords_toggle_pgp(cx));
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(pgp_label_color)
                            .whitespace_nowrap()
                            .child("使用 PGP 密钥保护主密码(未配置密钥)"),
                    ),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("settings-passwords-pgp-combo")
                    .aria_label("PGP 密钥")
                    .test_support()
                    .w(px(159.))
                    .h(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_end()
                    .pr(px(7.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(if pgp_combo_enabled {
                        s.input_border
                    } else {
                        s.menu_border
                    })
                    .when(pgp_combo_enabled, |this| {
                        this.bg(s.menu_bg).cursor_pointer().on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| this.passwords_pgp_combo_clicked(cx),
                        ))
                    })
                    .child(
                        div().relative().top(px(1.)).child(
                            Icon::new(IconName::ChevronDown)
                                .size(px(12.))
                                .text_color(pgp_combo_arrow),
                        ),
                    ),
            );

        // 5) 不保存，重启后忘记密码
        let weak_memory = cx.weak_entity();
        let memory_row = div()
            .pl(px(24.))
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(8.))
            .child(controls::radio_button(
                "settings-passwords-provider-memory",
                state.provider == PasswordProvider::MemoryOnly,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_memory.update(cx, |this, cx| {
                        this.passwords_set_provider(PasswordProvider::MemoryOnly, cx)
                    });
                },
            ))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .child("不保存，重启后忘记密码"),
            );

        // 6) 操作菜单弹层
        let path_now = state.db_trimmed(cx);
        let can_clear = !path_now.is_empty() && Path::new(&path_now).exists();
        let can_master = !path_now.is_empty();
        let menu_item =
            |id: &'static str,
             label: &'static str,
             enabled: bool,
             s: &Settings,
             cx: &mut Context<Self>| {
                div()
                    .id(id)
                    .aria_label(label)
                    .test_support()
                    .h(px(28.))
                    .w_full()
                    .px(px(8.))
                    .rounded(px(4.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(if enabled { s.text } else { s.text_disabled })
                    .when(enabled, |this| {
                        this.cursor_pointer()
                            .hover(|style| style.bg(s.row_hover_bg))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.passwords_menu_action(cx)
                            }))
                    })
                    .child(label)
            };
        let actions_menu = state.actions_menu_open.then(|| {
            div()
                .id("settings-passwords-actions-menu")
                .test_support()
                .absolute()
                .top(px(82.))
                .right(px(0.))
                .w(px(190.))
                .p(px(4.))
                .rounded(px(6.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .flex()
                .flex_col()
                .gap(px(2.))
                .occlude()
                .child(menu_item(
                    "settings-passwords-menu-clear",
                    "清除",
                    can_clear,
                    s,
                    cx,
                ))
                .child(menu_item(
                    "settings-passwords-menu-import",
                    "导入",
                    true,
                    s,
                    cx,
                ))
                .child(menu_item(
                    "settings-passwords-menu-master-password",
                    "更改主密码",
                    can_master,
                    s,
                    cx,
                ))
        });

        // 7) 浏览数据库对话框
        let browse_dialog = state.browse_dialog_open.then(|| {
            let input_element = Input::new(&state.browse_input)
                .aria_label("KeePass 数据库文件路径")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let input_element = crate::api::kit::Styled::h(input_element, px(28.));
            let mut dialog = div()
                .id("settings-passwords-browse-dialog")
                .test_support()
                .absolute()
                .top(px(96.))
                .left(px(48.))
                .w(px(500.))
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
                        .child("选择 KeePass 数据库文件"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(s.text_secondary)
                        .child("KeePass 数据库文件 (*.kdbx)"),
                )
                .child(
                    div()
                        .id("settings-passwords-browse-input-wrap")
                        .test_support()
                        .w_full()
                        .child(input_element),
                );
            if let Some(error) = &state.browse_error {
                dialog = dialog.child(
                    div()
                        .id("settings-passwords-browse-error")
                        .aria_label(error.clone())
                        .test_support()
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(s.error)
                        .child(error.clone()),
                );
            }
            dialog.child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(controls::outline_button(
                        "settings-passwords-browse-cancel",
                        "取消",
                        72.,
                        true,
                        s,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.passwords_cancel_browse(cx)),
                    ))
                    .child(controls::outline_button(
                        "settings-passwords-browse-confirm",
                        "确定",
                        72.,
                        true,
                        s,
                        cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.passwords_confirm_browse(window, cx)
                        }),
                    )),
            )
        });

        let mut page = div()
            .id("settings-passwords-page")
            .test_support()
            .relative()
            .flex()
            .flex_col()
            .w(px(596.))
            .child(title_row)
            .child(div().pt(px(9.)).child(keepass_row))
            .child(div().pt(px(13.)).child(db_row))
            .child(div().pt(px(12.)).child(pgp_row))
            .child(div().pt(px(12.)).child(memory_row));
        if let Some(menu) = actions_menu {
            page = page.child(menu);
        }
        if let Some(dialog) = browse_dialog {
            page = page.child(dialog);
        }
        page.into_any_element()
    }
}
