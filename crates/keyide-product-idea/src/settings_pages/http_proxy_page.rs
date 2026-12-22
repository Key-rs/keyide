//! 设置窗口「HTTP 代理」页（`system-settings.http-proxy`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `HttpProxyConfigurable.java` / `ProxySettingsUi.kt` / `ProxyConfiguration.kt`（_ref）：
//! 模式单选（无代理 / 自动检测代理设置（默认，`ProxyConfiguration.autodetect`） / 手动代理配置）；
//! 自动检测组：系统代理设置链接、PAC 复选框 + 322×28 URL 输入框（勾选才启用）+ 示例注释 +
//! 「清除密码」按钮；手动组：HTTP/SOCKS 单选、主机名 473×28、端口 spinner 93×28（默认 80）、
//! 例外主机 473×28 + 示例、「代理身份验证」复选框、登录/密码 469×28、记住密码；底部
//! 「检查连接」按钮。Apply 校验 PAC URL/主机/端口/凭据并持久化 raw key；密码写入平台
//! `CredentialStore` 不落普通设置。
//! 布局对照 `.scratch/idea-ref/settings/system-settings.http-proxy.png`（884×692）：
//! 页宽 582，控件列 x296/x320/x381/x385，右侧字段统一收于 x854；各行 y 坐标按实拍对齐。

use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::{
    Input, InputEvent, InputState, Textarea, TextareaState,
};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, TextAlign,
    Window, div, px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.system-settings.http-proxy";
const CREDENTIAL_SERVICE: &str = "keyide.http-proxy";
const PROXY_TEST_URL: &str = "example.com:443";
/// 手动代理表单标签列宽：按中文最长标签「不为以下项使用代理:」（约 121px）自适应，
/// 避免英文参考的 85px 列宽导致标签被字段遮挡；字段右边仍与参考一致（页面右侧 x=854）。
const MANUAL_LABEL_COLUMN: f32 = 130.;
const MANUAL_FIELD_WIDTH: f32 = 582. - 24. - MANUAL_LABEL_COLUMN;
const EXCEPTIONS_COMMENT_INDENT: f32 = 24. + MANUAL_LABEL_COLUMN;

const KEYS: [&str; 10] = [
    "mode",
    "pac_enabled",
    "pac_url",
    "protocol",
    "host",
    "port",
    "exceptions",
    "auth",
    "login",
    "remember",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProxyMode {
    Direct,
    Auto,
    Manual,
}

impl ProxyMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Auto => "auto",
            Self::Manual => "manual",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "direct" => Self::Direct,
            "manual" => Self::Manual,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProxyProtocol {
    Http,
    Socks,
}

impl ProxyProtocol {
    fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Socks => "socks",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "socks" => Self::Socks,
            _ => Self::Http,
        }
    }
}

struct ProxyInputs {
    pac_url: Entity<InputState>,
    host: Entity<InputState>,
    port: Entity<InputState>,
    exceptions: Entity<InputState>,
    login: Entity<InputState>,
    password: Entity<InputState>,
}

impl ProxyInputs {
    fn new(
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        baseline: &DraftSnapshot,
    ) -> Self {
        let make = |window: &mut Window, cx: &mut Context<IdeaSettingsPages>, value: String| {
            cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(value)))
        };
        let password = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(SharedString::from(baseline.password.clone()))
                .masked(true)
        });
        Self {
            pac_url: make(window, cx, baseline.pac_url.clone()),
            host: make(window, cx, baseline.host.clone()),
            port: make(window, cx, baseline.port.clone()),
            exceptions: make(window, cx, baseline.exceptions.clone()),
            login: make(window, cx, baseline.login.clone()),
            password,
        }
    }

    fn value(input: &Entity<InputState>, cx: &App) -> String {
        input.read(cx).value().to_string()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DraftSnapshot {
    mode: ProxyMode,
    pac_enabled: bool,
    pac_url: String,
    protocol: ProxyProtocol,
    host: String,
    port: String,
    exceptions: String,
    auth: bool,
    login: String,
    password: String,
    remember: bool,
}

/// HTTP 代理页草稿状态。
pub(super) struct HttpProxyUiState {
    inputs: ProxyInputs,
    exceptions_dialog_input: Entity<TextareaState>,
    exceptions_dialog_open: bool,
    mode: ProxyMode,
    pac_enabled: bool,
    protocol: ProxyProtocol,
    auth: bool,
    remember: bool,
    baseline: DraftSnapshot,
}

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

fn credential_account(host: &str, port: &str) -> String {
    let host = host.trim();
    let host = if host.is_empty() { "proxy" } else { host };
    format!("{host}:{}", port.trim())
}

fn disabled_icon_color() -> Hsla {
    Hsla::from(Rgba {
        r: 88.0 / 255.0,
        g: 88.0 / 255.0,
        b: 88.0 / 255.0,
        a: 1.0,
    })
}

pub(super) fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    for key in KEYS {
        let default = match key {
            "mode" => Value::String("auto".to_string()),
            "protocol" => Value::String("http".to_string()),
            "port" => Value::String("80".to_string()),
            "pac_url" | "host" | "exceptions" | "login" => Value::String(String::new()),
            _ => Value::Bool(false),
        };
        let is_text = matches!(
            key,
            "mode" | "protocol" | "port" | "pac_url" | "host" | "exceptions" | "login"
        );
        let _ = settings.register_raw(
            storage_key(key),
            super::generic::STORAGE_PREFIX,
            SettingScope::Application,
            default,
            move |value| match value {
                Value::String(_) if is_text => Ok(()),
                Value::Bool(_) if !is_text => Ok(()),
                _ => Err("HTTP 代理选项类型不符合定义".to_string()),
            },
        );
    }
}

fn load_settings_snapshot(settings: Option<&SettingsService>) -> DraftSnapshot {
    let text = |key: &str, default: &str| -> String {
        settings
            .and_then(|settings| settings.get_raw(&storage_key(key)).ok())
            .and_then(|value| match value {
                Value::String(text) => Some(text),
                _ => None,
            })
            .unwrap_or_else(|| default.to_string())
    };
    let flag = |key: &str| -> bool {
        settings
            .and_then(|settings| settings.get_raw(&storage_key(key)).ok())
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
    };
    DraftSnapshot {
        mode: ProxyMode::parse(&text("mode", "auto")),
        pac_enabled: flag("pac_enabled"),
        pac_url: text("pac_url", ""),
        protocol: ProxyProtocol::parse(&text("protocol", "http")),
        host: text("host", ""),
        port: text("port", "80"),
        exceptions: text("exceptions", ""),
        auth: flag("auth"),
        login: text("login", ""),
        password: String::new(),
        remember: flag("remember"),
    }
}

fn load_snapshot(
    application: Option<&Application>,
    settings: Option<&SettingsService>,
) -> DraftSnapshot {
    let mut draft = load_settings_snapshot(settings);
    if draft.auth
        && draft.remember
        && let Some(application) = application
    {
        let account = credential_account(&draft.host, &draft.port);
        if let Ok(Some(secret)) = application
            .credential_store()
            .get(CREDENTIAL_SERVICE, &account)
        {
            draft.password = secret;
        }
    }
    draft
}

impl HttpProxyUiState {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> Self {
        register_schema(settings);
        let baseline = load_snapshot(application, settings);
        let inputs = ProxyInputs::new(window, cx, &baseline);
        let exceptions_dialog_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .default_value(SharedString::from(""))
                .rows(8)
                .soft_wrap(true)
        });
        Self {
            inputs,
            exceptions_dialog_input,
            exceptions_dialog_open: false,
            mode: baseline.mode,
            pac_enabled: baseline.pac_enabled,
            protocol: baseline.protocol,
            auth: baseline.auth,
            remember: baseline.remember,
            baseline,
        }
    }

    fn draft(&self, cx: &App) -> DraftSnapshot {
        DraftSnapshot {
            mode: self.mode,
            pac_enabled: self.pac_enabled,
            pac_url: ProxyInputs::value(&self.inputs.pac_url, cx),
            protocol: self.protocol,
            host: ProxyInputs::value(&self.inputs.host, cx),
            port: ProxyInputs::value(&self.inputs.port, cx),
            exceptions: ProxyInputs::value(&self.inputs.exceptions, cx),
            auth: self.auth,
            login: ProxyInputs::value(&self.inputs.login, cx),
            password: ProxyInputs::value(&self.inputs.password, cx),
            remember: self.remember,
        }
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        self.draft(cx) != self.baseline
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![
            self.inputs.pac_url.clone(),
            self.inputs.host.clone(),
            self.inputs.port.clone(),
            self.inputs.exceptions.clone(),
            self.inputs.login.clone(),
            self.inputs.password.clone(),
        ]
    }

    fn close_exceptions_dialog(&mut self) {
        self.exceptions_dialog_open = false;
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let draft = self.draft(cx);
        let mut updates = Vec::new();
        if draft.mode != self.baseline.mode {
            updates.push((
                storage_key("mode"),
                SettingScope::Application,
                Value::String(draft.mode.as_str().to_string()),
            ));
        }
        if draft.pac_enabled != self.baseline.pac_enabled {
            updates.push((
                storage_key("pac_enabled"),
                SettingScope::Application,
                Value::Bool(draft.pac_enabled),
            ));
        }
        if draft.pac_url != self.baseline.pac_url {
            updates.push((
                storage_key("pac_url"),
                SettingScope::Application,
                Value::String(draft.pac_url.clone()),
            ));
        }
        if draft.protocol != self.baseline.protocol {
            updates.push((
                storage_key("protocol"),
                SettingScope::Application,
                Value::String(draft.protocol.as_str().to_string()),
            ));
        }
        if draft.host != self.baseline.host {
            updates.push((
                storage_key("host"),
                SettingScope::Application,
                Value::String(draft.host.clone()),
            ));
        }
        if draft.port != self.baseline.port {
            updates.push((
                storage_key("port"),
                SettingScope::Application,
                Value::String(draft.port.clone()),
            ));
        }
        if draft.exceptions != self.baseline.exceptions {
            updates.push((
                storage_key("exceptions"),
                SettingScope::Application,
                Value::String(draft.exceptions.clone()),
            ));
        }
        if draft.auth != self.baseline.auth {
            updates.push((
                storage_key("auth"),
                SettingScope::Application,
                Value::Bool(draft.auth),
            ));
        }
        if draft.login != self.baseline.login {
            updates.push((
                storage_key("login"),
                SettingScope::Application,
                Value::String(draft.login.clone()),
            ));
        }
        if draft.remember != self.baseline.remember {
            updates.push((
                storage_key("remember"),
                SettingScope::Application,
                Value::Bool(draft.remember),
            ));
        }
        updates
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        self.baseline = self.draft(cx);
    }

    fn reload(
        &mut self,
        application: Option<&Application>,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let draft = load_snapshot(application, settings);
        self.mode = draft.mode;
        self.pac_enabled = draft.pac_enabled;
        self.protocol = draft.protocol;
        self.auth = draft.auth;
        self.remember = draft.remember;
        self.exceptions_dialog_open = false;
        self.exceptions_dialog_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        for (input, value) in [
            (&self.inputs.pac_url, &draft.pac_url),
            (&self.inputs.host, &draft.host),
            (&self.inputs.port, &draft.port),
            (&self.inputs.exceptions, &draft.exceptions),
            (&self.inputs.login, &draft.login),
            (&self.inputs.password, &draft.password),
        ] {
            let value = value.clone();
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        self.baseline = draft;
    }
}

pub(super) fn watch_inputs(
    state: &HttpProxyUiState,
    cx: &mut Context<IdeaSettingsPages>,
) -> Vec<Subscription> {
    let inputs = [
        &state.inputs.pac_url,
        &state.inputs.host,
        &state.inputs.port,
        &state.inputs.exceptions,
        &state.inputs.login,
        &state.inputs.password,
    ];
    let mut subscriptions: Vec<Subscription> = inputs
        .into_iter()
        .map(|input| {
            cx.subscribe(input, |_this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
        })
        .collect();
    subscriptions.push(cx.subscribe(
        &state.exceptions_dialog_input,
        |_this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        },
    ));
    subscriptions
}

fn validate_pac_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("URL 为空".to_string());
    }
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| "URL 无效".to_string())?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty()
        || host.contains(char::is_whitespace)
        || host.starts_with(':')
        || host.ends_with(':')
    {
        return Err("URL 无效".to_string());
    }
    Ok(())
}

fn validate_host(host: &str) -> Result<(), String> {
    let host = host.trim();
    if host.is_empty() {
        return Err("主机名为空".to_string());
    }
    if host.chars().any(char::is_whitespace)
        || host.contains('/')
        || host.contains(':')
        || host.contains('@')
        || host.starts_with('.')
        || host.ends_with('.')
    {
        return Err("主机值无效".to_string());
    }
    Ok(())
}

fn validate_draft(draft: &DraftSnapshot) -> Result<(), String> {
    match draft.mode {
        ProxyMode::Auto => {
            if draft.pac_enabled {
                validate_pac_url(&draft.pac_url)?;
            }
        }
        ProxyMode::Manual => {
            validate_host(&draft.host)?;
            let port = draft.port.trim();
            if port.parse::<u16>().is_err() {
                return Err("端口号无效".to_string());
            }
            if draft.auth {
                if draft.login.trim().is_empty() {
                    return Err("登录名为空".to_string());
                }
                if draft.password.is_empty() {
                    return Err("密码为空".to_string());
                }
            }
        }
        ProxyMode::Direct => {}
    }
    Ok(())
}

impl IdeaSettingsPages {
    pub(super) fn http_proxy_init(
        window: &mut Window,
        cx: &mut Context<Self>,
        application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> HttpProxyUiState {
        HttpProxyUiState::new(window, cx, application, settings)
    }

    fn http_proxy_set_mode(&mut self, mode: ProxyMode, cx: &mut Context<Self>) {
        self.http_proxy_ui.mode = mode;
        if mode != ProxyMode::Manual {
            self.http_proxy_ui.close_exceptions_dialog();
        }
        cx.notify();
    }

    fn http_proxy_toggle_pac(&mut self, cx: &mut Context<Self>) {
        self.http_proxy_ui.pac_enabled = !self.http_proxy_ui.pac_enabled;
        cx.notify();
    }

    fn http_proxy_set_protocol(&mut self, protocol: ProxyProtocol, cx: &mut Context<Self>) {
        self.http_proxy_ui.protocol = protocol;
        cx.notify();
    }

    fn http_proxy_toggle_auth(&mut self, cx: &mut Context<Self>) {
        if self.http_proxy_ui.mode == ProxyMode::Manual {
            self.http_proxy_ui.auth = !self.http_proxy_ui.auth;
            cx.notify();
        }
    }

    fn http_proxy_toggle_remember(&mut self, cx: &mut Context<Self>) {
        if self.http_proxy_ui.mode == ProxyMode::Manual && self.http_proxy_ui.auth {
            self.http_proxy_ui.remember = !self.http_proxy_ui.remember;
            cx.notify();
        }
    }

    fn http_proxy_open_exceptions_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.http_proxy_ui.mode != ProxyMode::Manual {
            return;
        }
        let current = ProxyInputs::value(&self.http_proxy_ui.inputs.exceptions, cx);
        self.http_proxy_ui
            .exceptions_dialog_input
            .update(cx, |input, cx| {
                input.set_value(current, window, cx);
            });
        self.http_proxy_ui.exceptions_dialog_open = true;
        cx.notify();
    }

    fn http_proxy_cancel_exceptions_dialog(&mut self, cx: &mut Context<Self>) {
        self.http_proxy_ui.close_exceptions_dialog();
        cx.notify();
    }

    fn http_proxy_confirm_exceptions_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = self
            .http_proxy_ui
            .exceptions_dialog_input
            .read(cx)
            .value()
            .to_string();
        let normalized = raw
            .split([',', '\n', '\r'])
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        let exceptions = self.http_proxy_ui.inputs.exceptions.clone();
        exceptions.update(cx, |input, cx| {
            input.set_value(normalized, window, cx);
        });
        self.http_proxy_ui.close_exceptions_dialog();
        cx.notify();
    }

    fn http_proxy_step_port(&mut self, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        if self.http_proxy_ui.mode != ProxyMode::Manual {
            return;
        }
        let input = self.http_proxy_ui.inputs.port.clone();
        let current: i64 = input.read(cx).value().trim().parse().unwrap_or(80);
        let next = (current + i64::from(delta)).clamp(0, 65535);
        let text = next.to_string();
        input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
        });
        cx.notify();
    }

    pub(super) fn http_proxy_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        self.http_proxy_ui
            .reload(application.as_ref(), settings.as_ref(), window, cx);
        cx.notify();
    }

    pub fn http_proxy_value(&self, key: &str, cx: &App) -> Option<String> {
        let draft = self.http_proxy_ui.draft(cx);
        Some(match key {
            "mode" => draft.mode.as_str().to_string(),
            "pac_enabled" => draft.pac_enabled.to_string(),
            "pac_url" => draft.pac_url,
            "protocol" => draft.protocol.as_str().to_string(),
            "host" => draft.host,
            "port" => draft.port,
            "exceptions" => draft.exceptions,
            "auth" => draft.auth.to_string(),
            "login" => draft.login,
            "password" => draft.password,
            "remember" => draft.remember.to_string(),
            _ => return None,
        })
    }

    pub fn http_proxy_is_dirty(&self, cx: &App) -> bool {
        self.http_proxy_ui.is_dirty(cx)
    }

    pub fn http_proxy_exceptions_dialog_input(&self) -> Entity<TextareaState> {
        self.http_proxy_ui.exceptions_dialog_input.clone()
    }

    pub fn http_proxy_exceptions_dialog_open(&self) -> bool {
        self.http_proxy_ui.exceptions_dialog_open
    }

    pub fn http_proxy_input(&self, field: &str) -> Option<Entity<InputState>> {
        let inputs = &self.http_proxy_ui.inputs;
        Some(match field {
            "pac_url" => inputs.pac_url.clone(),
            "host" => inputs.host.clone(),
            "port" => inputs.port.clone(),
            "exceptions" => inputs.exceptions.clone(),
            "login" => inputs.login.clone(),
            "password" => inputs.password.clone(),
            _ => return None,
        })
    }

    pub(super) fn http_proxy_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.http_proxy_ui.build_updates(cx)
    }

    pub(super) fn validate_http_proxy(&self, cx: &App) -> Result<(), String> {
        validate_draft(&self.http_proxy_ui.draft(cx))
    }

    pub(super) fn http_proxy_apply_credentials(
        &mut self,
        application: &Application,
        cx: &App,
    ) -> Result<(), String> {
        let draft = self.http_proxy_ui.draft(cx);
        let store = application.credential_store();
        let account = credential_account(&draft.host, &draft.port);
        if draft.mode == ProxyMode::Manual && draft.auth && draft.remember {
            store
                .set(CREDENTIAL_SERVICE, &account, &draft.password)
                .map_err(|error| error.to_string())?;
        } else {
            let _ = store.delete(CREDENTIAL_SERVICE, &account);
        }
        Ok(())
    }

    pub(super) fn http_proxy_mark_saved(&mut self, cx: &App) {
        self.http_proxy_ui.mark_saved(cx);
    }

    fn http_proxy_clear_passwords(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.http_proxy_ui.draft(cx);
        if let Some(application) = self.application.clone() {
            let account = credential_account(&draft.host, &draft.port);
            let _ = application
                .credential_store()
                .delete(CREDENTIAL_SERVICE, &account);
        }
        self.http_proxy_ui.auth = false;
        self.http_proxy_ui.remember = false;
        for input in [
            self.http_proxy_ui.inputs.login.clone(),
            self.http_proxy_ui.inputs.password.clone(),
        ] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.view_message("已清除代理密码。", cx);
    }

    fn http_proxy_show_system_settings(&mut self, cx: &mut Context<Self>) {
        self.view_message("系统代理设置: ms-settings:network-proxy", cx);
    }

    fn http_proxy_check_connection(&mut self, cx: &mut Context<Self>) {
        let draft = self.http_proxy_ui.draft(cx);
        if let Err(error) = validate_draft(&draft) {
            self.view_message(&format!("检查连接失败: {error}"), cx);
            return;
        }
        let target = if draft.mode == ProxyMode::Manual {
            format!("{}:{}", draft.host.trim(), draft.port.trim())
        } else {
            PROXY_TEST_URL.to_string()
        };
        let result = (|| -> Result<String, String> {
            let mut addresses = target
                .to_socket_addrs()
                .map_err(|error| error.to_string())?;
            let address = addresses.next().ok_or_else(|| "无法解析地址".to_string())?;
            TcpStream::connect_timeout(&address, Duration::from_secs(2))
                .map_err(|error| error.to_string())?;
            Ok(address.to_string())
        })();
        let message = match result {
            Ok(address) => format!("检查连接: 连接成功 ({address})"),
            Err(error) => format!("检查连接失败: {error}"),
        };
        self.view_message(&message, cx);
    }

    pub(super) fn http_proxy_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.http_proxy_ui;
        let mode = state.mode;
        let auto_enabled = mode == ProxyMode::Auto;
        let manual_enabled = mode == ProxyMode::Manual;
        let pac_field_enabled = auto_enabled && state.pac_enabled;
        let auth_group_enabled = manual_enabled && state.auth;

        let radio_label_color = |enabled: bool| if enabled { s.text } else { s.text_disabled };
        let field_colors = |enabled: bool| {
            (
                if enabled { s.input_bg } else { s.content_bg },
                if enabled {
                    s.input_border
                } else {
                    s.menu_border
                },
                if enabled { s.text } else { s.text_disabled },
            )
        };

        // 1) 无代理
        let weak_direct = cx.weak_entity();
        let direct_row = div()
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(8.))
            .child(controls::radio_button(
                "settings-http-proxy-mode-direct",
                mode == ProxyMode::Direct,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_direct.update(cx, |this, cx| {
                        this.http_proxy_set_mode(ProxyMode::Direct, cx)
                    });
                },
            ))
            .child(controls::label("无代理", s));

        // 2) 自动检测 + 右侧系统代理设置链接
        let weak_auto = cx.weak_entity();
        let auto_row = div()
            .relative()
            .w_full()
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(8.))
            .child(controls::radio_button(
                "settings-http-proxy-mode-auto",
                mode == ProxyMode::Auto,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_auto
                        .update(cx, |this, cx| this.http_proxy_set_mode(ProxyMode::Auto, cx));
                },
            ))
            .child(controls::label("自动检测代理设置", s))
            .child(div().flex_1())
            .when(auto_enabled, |this| {
                this.child(
                    div()
                        .id("settings-http-proxy-system-link")
                        .aria_label("系统代理设置")
                        .test_support()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .mr(px(6.))
                        .cursor_pointer()
                        .relative()
                        .top(px(1.))
                        .font_family("Segoe UI")
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(s.link)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.http_proxy_show_system_settings(cx)
                        }))
                        .child("系统代理设置(&S)…")
                        .child(controls::external_link_arrow(s.icon)),
                )
            });

        // 3) PAC 组
        let weak_pac = cx.weak_entity();
        let pac_checkbox = controls::checkbox_box(
            "settings-http-proxy-pac-checkbox",
            state.pac_enabled,
            auto_enabled,
            s,
            move |_: &ClickEvent, _, cx| {
                let _ = weak_pac.update(cx, |this, cx| this.http_proxy_toggle_pac(cx));
            },
        );
        let (pac_bg, pac_border, pac_text) = field_colors(pac_field_enabled);
        let pac_input = Input::new(&state.inputs.pac_url)
            .aria_label("自动代理配置 URL")
            .cleanable(false)
            .focus_bordered(false)
            .disabled(!pac_field_enabled)
            .w_full()
            .bg(pac_bg)
            .border_color(pac_border)
            .text_color(pac_text)
            .text_size(px(13.))
            .rounded(px(4.));
        let pac_input = keyide_ui::api::kit::Styled::h(pac_input, px(28.));
        let pac_row = div()
            .pl(px(24.))
            .flex()
            .items_center()
            .h(px(28.))
            .child(
                div()
                    .w(px(236.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .h(px(28.))
                    .gap(px(8.))
                    .child(div().relative().top(px(-1.)).child(pac_checkbox))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(radio_label_color(auto_enabled))
                            .whitespace_nowrap()
                            .child("自动代理配置 URL:"),
                    ),
            )
            .child(
                div()
                    .id("settings-http-proxy-pac-field")
                    .test_support()
                    .w(px(322.))
                    .h(px(28.))
                    .child(pac_input),
            );
        let pac_comment = div()
            .pt(px(6.))
            .pl(px(260.))
            .text_size(px(12.))
            .line_height(px(15.))
            .text_color(if pac_field_enabled {
                s.text_secondary
            } else {
                s.text_disabled
            })
            .child("示例: https://example.com/wpad.pac");
        let pac_block = div().flex().flex_col().child(pac_row).child(pac_comment);

        // 4) 清除密码
        let clear_row =
            div()
                .pl(px(24.))
                .flex()
                .items_center()
                .h(px(28.))
                .child(controls::outline_button(
                    "settings-http-proxy-clear-passwords",
                    "清除密码",
                    124.,
                    auto_enabled,
                    s,
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.http_proxy_clear_passwords(window, cx)
                    }),
                ));

        // 5) 手动代理配置
        let weak_manual = cx.weak_entity();
        let manual_row = div()
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(8.))
            .child(controls::radio_button(
                "settings-http-proxy-mode-manual",
                manual_enabled,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_manual.update(cx, |this, cx| {
                        this.http_proxy_set_mode(ProxyMode::Manual, cx)
                    });
                },
            ))
            .child(controls::label("手动代理配置", s));

        // 6) HTTP / SOCKS
        let weak_http = cx.weak_entity();
        let weak_socks = cx.weak_entity();
        let proto_row = div()
            .pl(px(24.))
            .flex()
            .items_center()
            .h(px(16.))
            .child(
                div()
                    .w(px(70.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(controls::radio_button(
                        "settings-http-proxy-protocol-http",
                        state.protocol == ProxyProtocol::Http,
                        manual_enabled,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_http.update(cx, |this, cx| {
                                this.http_proxy_set_protocol(ProxyProtocol::Http, cx)
                            });
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(radio_label_color(manual_enabled))
                            .child("HTTP"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(controls::radio_button(
                        "settings-http-proxy-protocol-socks",
                        state.protocol == ProxyProtocol::Socks,
                        manual_enabled,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_socks.update(cx, |this, cx| {
                                this.http_proxy_set_protocol(ProxyProtocol::Socks, cx)
                            });
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(radio_label_color(manual_enabled))
                            .child("SOCKS"),
                    ),
            );

        // 字段标签辅助
        let field_label = |text: &'static str, enabled: bool, width: f32| {
            div()
                .w(px(width))
                .flex_none()
                .h(px(28.))
                .flex()
                .items_center()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(if enabled { s.text } else { s.text_disabled })
                .child(text)
        };

        // 7) 主机名
        let (host_bg, host_border, host_text) = field_colors(manual_enabled);
        let host_input = Input::new(&state.inputs.host)
            .aria_label("主机名")
            .cleanable(false)
            .focus_bordered(false)
            .disabled(!manual_enabled)
            .w_full()
            .bg(host_bg)
            .border_color(host_border)
            .text_color(host_text)
            .text_size(px(13.))
            .rounded(px(4.));
        let host_input = keyide_ui::api::kit::Styled::h(host_input, px(28.));
        let host_row = div()
            .pl(px(24.))
            .flex()
            .items_center()
            .h(px(28.))
            .child(field_label(
                "主机名(&H):",
                manual_enabled,
                MANUAL_LABEL_COLUMN,
            ))
            .child(
                div()
                    .id("settings-http-proxy-host-field")
                    .test_support()
                    .w(px(MANUAL_FIELD_WIDTH))
                    .h(px(28.))
                    .child(host_input),
            );

        // 8) 端口 spinner
        let mut port_input_el = Input::new(&state.inputs.port)
            .aria_label("端口号")
            .cleanable(false)
            .focus_bordered(false)
            .disabled(!manual_enabled)
            .border_0()
            .w(px(64.))
            .relative()
            .left(px(4.))
            .bg(Hsla::transparent_black())
            .text_color(host_text)
            .text_size(px(13.))
            .text_align(TextAlign::Right);
        port_input_el = keyide_ui::api::kit::Styled::h(port_input_el, px(26.));
        let arrow_color = if manual_enabled {
            s.text_secondary
        } else {
            disabled_icon_color()
        };
        let port_spinner = div()
            .id("settings-http-proxy-port")
            .test_support()
            .w(px(93.))
            .h(px(28.))
            .flex_none()
            .flex()
            .items_center()
            .rounded(px(4.))
            .border_1()
            .border_color(host_border)
            .bg(host_bg)
            .child(port_input_el)
            .child(div().w(px(1.)).h(px(26.)).flex_none().bg(host_border))
            .child(
                div()
                    .w(px(26.))
                    .h(px(26.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("settings-http-proxy-port-up")
                            .aria_label("端口加一")
                            .test_support()
                            .h(px(13.))
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(manual_enabled, |this| {
                                this.cursor_pointer().on_click(cx.listener(
                                    |this, _: &ClickEvent, window, cx| {
                                        this.http_proxy_step_port(1, window, cx)
                                    },
                                ))
                            })
                            .child(
                                div()
                                    .mt(px(6.))
                                    .child(controls::spinner_triangle(true, arrow_color)),
                            ),
                    )
                    .child(
                        div()
                            .id("settings-http-proxy-port-down")
                            .aria_label("端口减一")
                            .test_support()
                            .h(px(13.))
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(manual_enabled, |this| {
                                this.cursor_pointer().on_click(cx.listener(
                                    |this, _: &ClickEvent, window, cx| {
                                        this.http_proxy_step_port(-1, window, cx)
                                    },
                                ))
                            })
                            .child(
                                div()
                                    .mb(px(4.))
                                    .child(controls::spinner_triangle(false, arrow_color)),
                            ),
                    ),
            );
        let port_row = div()
            .pl(px(24.))
            .flex()
            .items_center()
            .h(px(28.))
            .child(field_label(
                "端口号(&N):",
                manual_enabled,
                MANUAL_LABEL_COLUMN,
            ))
            .child(port_spinner);

        // 9) 例外主机
        let excl_input = Input::new(&state.inputs.exceptions)
            .aria_label("不为以下项使用代理")
            .cleanable(false)
            .focus_bordered(false)
            .disabled(!manual_enabled)
            .w_full()
            .bg(host_bg)
            .border_color(host_border)
            .text_color(host_text)
            .text_size(px(13.))
            .rounded(px(4.));
        let excl_input = keyide_ui::api::kit::Styled::h(excl_input, px(28.));
        let excl_field = div()
            .id("settings-http-proxy-exceptions-field")
            .test_support()
            .relative()
            .w(px(MANUAL_FIELD_WIDTH))
            .h(px(28.))
            .child(excl_input)
            .child(
                div()
                    .id("settings-http-proxy-exceptions-expand")
                    .aria_label("展开例外列表")
                    .test_support()
                    .absolute()
                    .right(px(9.))
                    .top(px(7.))
                    .when(manual_enabled, |this| {
                        this.cursor_pointer().on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.http_proxy_open_exceptions_dialog(window, cx)
                            },
                        ))
                    })
                    .child(controls::expand_arrows(if manual_enabled {
                        s.text_secondary
                    } else {
                        disabled_icon_color()
                    })),
            );
        let excl_row = div()
            .pl(px(24.))
            .flex()
            .items_center()
            .h(px(28.))
            .child(field_label(
                "不为以下项使用代理:",
                manual_enabled,
                MANUAL_LABEL_COLUMN,
            ))
            .child(excl_field);
        let excl_comment = div()
            .pt(px(6.))
            .pl(px(EXCEPTIONS_COMMENT_INDENT))
            .text_size(px(12.))
            .line_height(px(15.))
            .text_color(if manual_enabled {
                s.text_secondary
            } else {
                s.text_disabled
            })
            .child("示例: *.example.com, 192.168.*");
        let excl_block = div().flex().flex_col().child(excl_row).child(excl_comment);

        // 10) 代理身份验证
        let weak_auth = cx.weak_entity();
        let auth_row = div()
            .pl(px(24.))
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(8.))
            .child(controls::checkbox_box(
                "settings-http-proxy-auth",
                state.auth,
                manual_enabled,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_auth.update(cx, |this, cx| this.http_proxy_toggle_auth(cx));
                },
            ))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(radio_label_color(manual_enabled))
                    .child("代理身份验证(&U)"),
            );

        // 11) 登录 / 密码 / 记住
        let (auth_bg, auth_border, auth_text) = field_colors(auth_group_enabled);
        let login_input = Input::new(&state.inputs.login)
            .aria_label("登录")
            .cleanable(false)
            .focus_bordered(false)
            .disabled(!auth_group_enabled)
            .w_full()
            .bg(auth_bg)
            .border_color(auth_border)
            .text_color(auth_text)
            .text_size(px(13.))
            .rounded(px(4.));
        let login_input = keyide_ui::api::kit::Styled::h(login_input, px(28.));
        let login_row = div()
            .pl(px(48.))
            .flex()
            .items_center()
            .h(px(28.))
            .child(field_label("登录(&L):", auth_group_enabled, 65.))
            .child(
                div()
                    .id("settings-http-proxy-login-field")
                    .test_support()
                    .w(px(469.))
                    .h(px(28.))
                    .child(login_input),
            );
        let password_input = Input::new(&state.inputs.password)
            .aria_label("密码")
            .cleanable(false)
            .focus_bordered(false)
            .disabled(!auth_group_enabled)
            .w_full()
            .bg(auth_bg)
            .border_color(auth_border)
            .text_color(auth_text)
            .text_size(px(13.))
            .rounded(px(4.));
        let password_input = keyide_ui::api::kit::Styled::h(password_input, px(28.));
        let password_row = div()
            .pl(px(48.))
            .flex()
            .items_center()
            .h(px(28.))
            .child(field_label("密码(&P):", auth_group_enabled, 65.))
            .child(
                div()
                    .id("settings-http-proxy-password-field")
                    .test_support()
                    .w(px(469.))
                    .h(px(28.))
                    .child(password_input),
            );
        let weak_remember = cx.weak_entity();
        let remember_row = div()
            .pl(px(113.))
            .flex()
            .items_center()
            .h(px(16.))
            .gap(px(8.))
            .child(controls::checkbox_box(
                "settings-http-proxy-remember",
                state.remember,
                auth_group_enabled,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ =
                        weak_remember.update(cx, |this, cx| this.http_proxy_toggle_remember(cx));
                },
            ))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(radio_label_color(auth_group_enabled))
                    .child("记住(&R)"),
            );

        // 12) 检查连接
        let test_row = div()
            .flex()
            .items_center()
            .h(px(28.))
            .child(controls::outline_button(
                "settings-http-proxy-check-connection",
                "检查连接",
                132.,
                true,
                s,
                cx.listener(|this, _: &ClickEvent, _, cx| this.http_proxy_check_connection(cx)),
            ));

        let exceptions_dialog = state.exceptions_dialog_open.then(|| {
            let editor = Textarea::new(&state.exceptions_dialog_input)
                .aria_label("例外主机列表")
                .appearance(false)
                .bordered(false)
                .w_full()
                .h(px(132.))
                .text_size(px(13.))
                .text_color(s.text);
            div()
                .id("settings-http-proxy-exceptions-dialog")
                .test_support()
                .absolute()
                .top(px(120.))
                .left(px(24.))
                .w(px(534.))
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
                        .child("例外主机"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(s.text_secondary)
                        .child("输入不使用代理的主机或通配符（以逗号或换行分隔）。"),
                )
                .child(
                    div()
                        .w_full()
                        .p(px(6.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(s.input_border)
                        .bg(s.input_bg)
                        .child(editor),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(controls::outline_button(
                            "settings-http-proxy-exceptions-cancel",
                            "取消",
                            72.,
                            true,
                            s,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.http_proxy_cancel_exceptions_dialog(cx)
                            }),
                        ))
                        .child(controls::outline_button(
                            "settings-http-proxy-exceptions-confirm",
                            "确定",
                            72.,
                            true,
                            s,
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.http_proxy_confirm_exceptions_dialog(window, cx)
                            }),
                        )),
                )
        });

        let mut page = div()
            .id("settings-http-proxy-page")
            .test_support()
            .relative()
            .flex()
            .flex_col()
            .w(px(582.))
            .child(div().pt(px(6.)).child(direct_row))
            .child(div().pt(px(13.)).child(auto_row))
            .child(div().pt(px(13.)).child(pac_block))
            .child(div().pt(px(14.)).child(clear_row))
            .child(div().pt(px(12.)).child(manual_row))
            .child(div().pt(px(13.)).child(proto_row))
            .child(div().pt(px(13.)).child(host_row))
            .child(div().pt(px(12.)).child(port_row))
            .child(div().pt(px(12.)).child(excl_block))
            .child(div().pt(px(12.)).child(auth_row))
            .child(div().pt(px(13.)).child(login_row))
            .child(div().pt(px(12.)).child(password_row))
            .child(div().pt(px(12.)).child(remember_row))
            .child(div().pt(px(13.)).child(test_row));
        if let Some(dialog) = exceptions_dialog {
            page = page.child(dialog);
        }
        page.into_any_element()
    }
}
