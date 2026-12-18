//! 产品级 i18n 装配（INF-P1.5b）：内置 zh-CN/en-US 消息包 + 插件 `I18N_BUNDLE_EP`。
//!
//! 现有默认语言为 `zh-CN`，所有内置中文文案保持逐字不变；新增外观/按键映射页面文案
//! 经本模块 key 查表，切到 `en-US` 时可即时验证机制。

use gpui_kit::{App, SharedString};
use keyide_platform::Application;
use keyide_platform::i18n::{I18N_BUNDLE_EP, MessageBundle};

pub fn install(application: &Application) {
    let service = application.i18n();
    for bundle in builtin_bundles() {
        service.merge_bundle(bundle);
    }
    for entry in application.extensions().items(&I18N_BUNDLE_EP) {
        service.merge_bundle((*entry.value).clone());
    }
}

pub fn tr(cx: &App, key: &str) -> SharedString {
    crate::kernel::application(cx)
        .map(|application| application.i18n().text_or_key(key))
        .unwrap_or_else(|| key.to_string())
        .into()
}

pub fn tr_owned(application: Option<&Application>, key: &str) -> String {
    application
        .map(|application| application.i18n().text_or_key(key))
        .unwrap_or_else(|| key.to_string())
}

fn pair(key: &str, text: &str) -> (String, String) {
    (key.to_string(), text.to_string())
}

fn builtin_bundles() -> Vec<MessageBundle> {
    let zh = MessageBundle::new("zh-CN").with_messages([
        pair("settings.appearance.title", "外观"),
        pair(
            "settings.appearance.description",
            "自定义界面主题、编辑器语法配色方案、图标主题与界面语言。",
        ),
        pair("settings.appearance.group", "界面外观"),
        pair("settings.appearance.theme", "主题"),
        pair(
            "settings.appearance.theme.description",
            "切换深色/浅色 CLion Islands 主题令牌（默认外观保持 CLion Islands Dark）。",
        ),
        pair("settings.appearance.syntax", "语法配色方案"),
        pair(
            "settings.appearance.syntax.description",
            "编辑器关键字/字符串/注释/数字/函数/类型配色；可独立于界面主题。",
        ),
        pair("settings.appearance.syntax.follow", "跟随界面主题"),
        pair(
            "settings.appearance.syntax.follow_detail",
            "使用当前界面主题自带的语法配色",
        ),
        pair("settings.appearance.icon_theme", "图标主题"),
        pair(
            "settings.appearance.icon_theme.description",
            "工具栏/状态栏/设置窗口等图标集；可跟随界面明暗或选独立图标主题。",
        ),
        pair("settings.appearance.icon_theme.follow", "跟随界面主题"),
        pair("settings.appearance.icon_theme.dark", "深色图标"),
        pair("settings.appearance.icon_theme.light", "浅色图标"),
        pair("settings.appearance.language", "界面语言"),
        pair(
            "settings.appearance.language.description",
            "切换内置界面文案语言；插件可通过 I18N_BUNDLE_EP 补充译文。",
        ),
        pair("settings.appearance.language.zh", "简体中文"),
        pair("settings.appearance.language.en", "English"),
        pair("settings.keymap.title", "按键映射方案"),
        pair("settings.keymap.actions", "动作"),
        pair("settings.keymap.shortcut", "快捷键"),
        pair("settings.keymap.status", "状态"),
        pair("settings.keymap.conflict", "冲突"),
        pair("settings.keymap.unbound", "未绑定"),
        pair(
            "settings.keymap.hint",
            "在列表中选择一个动作以查看或编辑快捷键。",
        ),
        pair("settings.keymap.add", "添加键盘快捷键"),
        pair("settings.keymap.remove", "移除快捷键"),
        pair("settings.keymap.reset", "重置"),
        pair("settings.keymap.confirm", "确定"),
        pair("settings.keymap.cancel", "取消"),
        pair(
            "settings.keymap.input_placeholder",
            "按下组合键或输入（如 Ctrl+Alt+K）",
        ),
        pair("settings.keymap.updated", "快捷键已更新"),
        pair("settings.keymap.cancelled", "已取消修改"),
        pair("settings.keymap.conflict_remove", "移除冲突快捷键"),
        pair("settings.keymap.conflict_keep", "保留"),
        pair("settings.keymap.default", "默认"),
        pair("settings.keymap.current", "当前"),
        pair("settings.keymap.none", "无"),
        pair(
            "settings.keymap.selected_missing",
            "选中的动作已不在注册表中。",
        ),
        pair(
            "settings.keymap.no_kernel",
            "没有应用内核，无法读取键位设置",
        ),
    ]);
    let en = MessageBundle::new("en-US").with_messages([
        pair("settings.appearance.title", "Appearance"),
        pair(
            "settings.appearance.description",
            "Customize the UI theme, editor color scheme, icon theme and interface language.",
        ),
        pair("settings.appearance.group", "UI Appearance"),
        pair("settings.appearance.theme", "Theme"),
        pair(
            "settings.appearance.theme.description",
            "Switch between dark/light CLion Islands design tokens.",
        ),
        pair("settings.appearance.syntax", "Color Scheme"),
        pair(
            "settings.appearance.syntax.description",
            "Editor colors for keywords, strings, comments, numbers, functions and types.",
        ),
        pair("settings.appearance.syntax.follow", "Follow UI Theme"),
        pair(
            "settings.appearance.syntax.follow_detail",
            "Use the syntax palette bundled with the active UI theme",
        ),
        pair("settings.appearance.icon_theme", "Icon Theme"),
        pair(
            "settings.appearance.icon_theme.description",
            "Icon set for toolbars, status bar and settings; follow the UI theme or pick one.",
        ),
        pair("settings.appearance.icon_theme.follow", "Follow UI Theme"),
        pair("settings.appearance.icon_theme.dark", "Dark Icons"),
        pair("settings.appearance.icon_theme.light", "Light Icons"),
        pair("settings.appearance.language", "Language"),
        pair(
            "settings.appearance.language.description",
            "Switch the built-in UI language; plugins can add translations via I18N_BUNDLE_EP.",
        ),
        pair("settings.appearance.language.zh", "简体中文"),
        pair("settings.appearance.language.en", "English"),
        pair("settings.keymap.title", "Keymap"),
        pair("settings.keymap.actions", "Action"),
        pair("settings.keymap.shortcut", "Shortcut"),
        pair("settings.keymap.status", "Status"),
        pair("settings.keymap.conflict", "Conflict"),
        pair("settings.keymap.unbound", "Unbound"),
        pair(
            "settings.keymap.hint",
            "Select an action in the list to view or edit its shortcut.",
        ),
        pair("settings.keymap.add", "Add Keyboard Shortcut"),
        pair("settings.keymap.remove", "Remove Shortcut"),
        pair("settings.keymap.reset", "Reset"),
        pair("settings.keymap.confirm", "OK"),
        pair("settings.keymap.cancel", "Cancel"),
        pair(
            "settings.keymap.input_placeholder",
            "Press a shortcut or type one (e.g. Ctrl+Alt+K)",
        ),
        pair("settings.keymap.updated", "Shortcut updated"),
        pair("settings.keymap.cancelled", "Changes cancelled"),
        pair(
            "settings.keymap.conflict_remove",
            "Remove Conflicting Shortcuts",
        ),
        pair("settings.keymap.conflict_keep", "Keep"),
        pair("settings.keymap.default", "Default"),
        pair("settings.keymap.current", "Current"),
        pair("settings.keymap.none", "None"),
        pair(
            "settings.keymap.selected_missing",
            "The selected action is no longer registered.",
        ),
        pair(
            "settings.keymap.no_kernel",
            "Application kernel is unavailable; keymap cannot be loaded.",
        ),
    ]);
    vec![zh, en]
}
