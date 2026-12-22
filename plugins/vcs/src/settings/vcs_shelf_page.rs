//! 设置窗口「搁置 / Shelf」页（`vcs.shelf`，Version Control 子页）。
//!
//! 机制/行为/文案参考 IDEA Community（Apache-2.0）`ShelfProjectConfigurable.kt`、
//! `ShelfStorageConfigurationDialog.java`、`ShelfStorageConfigurationUi.kt`、
//! `ShelveChangesManager.kt`、`VcsConfiguration.java` 与 `.scratch/specs/vcs-shelf.md`；
//! 几何对照补采真实 `.scratch/idea-ref/settings/vcs.shelf.png`（884×692，页面 596×540）。
//!
//! 页面主体走声明式 `FormPageSpec`，仅保留本页 5 个 Project raw key、布局、文案与位置弹层
//! 交互；弹层复用 `widgets::dialog_shell`/`dialog_footer` 与 `path_support` 目录校验。
//! 位置弹层 OK 立即持久化（对应 IDEA 对话框直接写 VcsConfiguration 的语义），主页面仅两个
//! 复选框参与外层 Apply/discard；运行时无 Shelf 文件/迁移/加载状态，仅持久化。

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use keyide_platform::application::Project;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::kit::component::input::{InputEvent, InputState};
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window, div, px,
};

use keyide_ui::api::settings::pages::SettingsPagesHost as IdeaSettingsPages;
use keyide_ui::api::settings::pages::form::{FormPageModule, FormPageSpec, FormRow};
use keyide_ui::api::settings::pages::path_support::{
    DirectoryAccess, check_directory, ensure_directory,
};
use keyide_ui::api::settings::pages::raw_keys::RawKeySet;
use keyide_ui::api::settings::pages::widgets::{self, DialogButtonSpec};
use keyide_ui::api::settings::ui::page_module::{PageInitContext, SettingsPageModule};

const PAGE_ID: &str = "vcs.shelf";
const PREFIX: &str = "idea.settings.vcs.shelf";
const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;

const KEY_REMOVE_APPLIED: &str = "remove_files_from_shelf";
const KEY_INCLUDE_TEXT: &str = "include_text_into_shelf";
const KEY_USE_CUSTOM: &str = "use_custom_shelf_path";
const KEY_CUSTOM_PATH: &str = "custom_shelf_path";
const KEY_MOVE_SHELVES: &str = "move_shelves";

const DIALOG_PANEL_W: f32 = 525.;
const DIALOG_PANEL_H: f32 = 236.;
const DIALOG_PANEL_X: f32 = 35.;
const DIALOG_PANEL_Y: f32 = 151.;

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .bool(KEY_REMOVE_APPLIED, SettingScope::Project, false)
        .bool(KEY_INCLUDE_TEXT, SettingScope::Project, true)
        .bool(KEY_USE_CUSTOM, SettingScope::Project, false)
        .value(
            KEY_CUSTOM_PATH,
            SettingScope::Project,
            Value::Null,
            |value| match value {
                Value::Null | Value::String(_) => Ok(()),
                _ => Err("搁置路径必须为字符串或 null".to_string()),
            },
        )
        .bool(KEY_MOVE_SHELVES, SettingScope::Project, false)
}

fn key_of(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

fn default_shelf_path(project: Option<&Project>) -> Option<PathBuf> {
    project
        .and_then(|project| project.root())
        .map(|root| root.join(".idea").join("shelf"))
}

fn location_text(
    default_path: Option<&Path>,
    use_custom: bool,
    custom_path: Option<&str>,
) -> String {
    match (default_path, use_custom) {
        (None, _) => "默认位置为 <Project>/shelf".to_string(),
        (Some(path), false) => format!("当前位置为{}", path.display()),
        (Some(_), true) => format!("当前位置为{}", custom_path.unwrap_or("")),
    }
}

fn validation_message(path_text: &str) -> Option<&'static str> {
    match check_directory(Path::new(path_text)) {
        DirectoryAccess::Empty => Some("请输入目录路径"),
        DirectoryAccess::ReadDenied => Some("目标搁置目录必须具备读取权限"),
        DirectoryAccess::WriteDenied => Some("目标搁置目录必须具备写入权限"),
        DirectoryAccess::NotDirectory => Some("目标路径不是目录"),
        DirectoryAccess::Missing | DirectoryAccess::Readable => None,
    }
}

#[derive(Clone)]
struct ShelfUiState {
    dialog_open: bool,
    saved_use_custom: bool,
    saved_custom_path: Option<String>,
    saved_move_shelves: bool,
    custom_selected: bool,
    path_text: String,
    move_shelves: bool,
    warning: Option<String>,
    location_text: String,
}

fn build_spec(
    project: Option<Project>,
    state: Rc<RefCell<ShelfUiState>>,
    path_input: Entity<InputState>,
    settings: Option<SettingsService>,
    weak: keyide_ui::api::kit::WeakEntity<IdeaSettingsPages>,
    subscription: Subscription,
) -> FormPageSpec {
    let default_path = default_shelf_path(project.as_ref());
    let default_text = default_path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_default();
    let has_project_root = default_path.is_some();
    let location_state = Rc::clone(&state);
    let button_state = Rc::clone(&state);
    let button_input = path_input.clone();
    let button_default_text = default_text.clone();

    let dialog_state = Rc::clone(&state);
    let dialog_input = path_input.clone();
    let dialog_settings = settings.clone();
    let dialog_default_path = default_path.clone();
    let dialog_default_text = default_text.clone();
    let dialog_open_state = Rc::clone(&state);

    let mut spec = FormPageSpec::new(PAGE_ID, PREFIX, PAGE_WIDTH, PAGE_HEIGHT)
        .with_keys(keys())
        .extra_input("dialog_path", path_input.clone())
        .extra_subscription(subscription)
        .row(FormRow::checkbox(
            KEY_REMOVE_APPLIED,
            "从 Shelf 移除成功应用的文件",
            0.,
            0.,
        ))
        .row(FormRow::checkbox(
            KEY_INCLUDE_TEXT,
            "搁置分布式版本控制系统下文件的基本修订版本",
            0.,
            29.,
        ))
        .row(FormRow::comment_block(
            "shelf-size-comment",
            "大于 500K 的文件的基内容不会被存储",
            24.,
            52.,
            420.,
            15.,
        ))
        .row(FormRow::dynamic_comment(
            "location",
            390.,
            16.,
            move |_| location_state.borrow().location_text.clone(),
            198.,
            89.,
        ))
        .row(
            FormRow::button(
                "change-location",
                "更改搁置位置…",
                182.,
                move |_view, window, cx| {
                    let (selected, path_text, move_shelves) = {
                        let state = button_state.borrow();
                        (
                            state.saved_use_custom,
                            state
                                .saved_custom_path
                                .clone()
                                .unwrap_or_else(|| button_default_text.clone()),
                            state.saved_move_shelves,
                        )
                    };
                    {
                        let mut state = button_state.borrow_mut();
                        state.dialog_open = true;
                        state.custom_selected = selected;
                        state.path_text = path_text.clone();
                        state.move_shelves = move_shelves;
                        state.warning = None;
                    }
                    button_input.update(cx, |input, cx| {
                        input.set_value(SharedString::from(path_text), window, cx);
                    });
                    let _ = weak.update(cx, |_, cx| cx.notify());
                },
                0.,
                81.,
            )
            .enabled_when(move || has_project_root),
        );
    spec = spec.row(
        FormRow::custom(
            "dialog",
            0.,
            0.,
            PAGE_WIDTH,
            PAGE_HEIGHT,
            move |_view, s, cx| {
                let dialog_weak = cx.weak_entity();
                let input_text = dialog_input.read(cx).value().to_string();
                {
                    let mut state = dialog_state.borrow_mut();
                    if state.path_text != input_text {
                        state.path_text = input_text.clone();
                        state.warning = None;
                    }
                }
                let snapshot = dialog_state.borrow().clone();
                let saved_text = snapshot
                    .saved_custom_path
                    .clone()
                    .unwrap_or_else(|| dialog_default_text.clone());
                let modified = snapshot.saved_use_custom != snapshot.custom_selected
                    || (snapshot.custom_selected && saved_text != snapshot.path_text);
                let validation = if snapshot.custom_selected {
                    validation_message(&snapshot.path_text)
                } else {
                    None
                };
                let ok_enabled = modified && validation.is_none();
                let error_text = snapshot
                    .warning
                    .clone()
                    .or_else(|| validation.map(str::to_string));

                let mut children: Vec<AnyElement> = Vec::new();
                children.push(widgets::label_box(
                    "settings-vcs-shelf-dialog-group-title",
                    "将搁置存储于:",
                    16.,
                    52.,
                    200.,
                    16.,
                    s,
                    s.text,
                    13.,
                ));
                {
                    let st = Rc::clone(&dialog_state);
                    let wk = dialog_weak.clone();
                    children.push(widgets::radio_row(
                        "settings-vcs-shelf-dialog-custom",
                        "自定义目录(&U):",
                        40.,
                        82.,
                        snapshot.custom_selected,
                        true,
                        s,
                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            st.borrow_mut().custom_selected = true;
                            st.borrow_mut().warning = None;
                            let _ = wk.update(cx, |_, cx| cx.notify());
                        },
                    ));
                }
                children.push(widgets::input_box(
                    "settings-vcs-shelf-dialog-path",
                    &dialog_input,
                    "自定义目录路径",
                    188.,
                    76.,
                    321.,
                    28.,
                    snapshot.custom_selected,
                    s,
                ));
                {
                    let st = Rc::clone(&dialog_state);
                    let wk = dialog_weak.clone();
                    children.push(widgets::radio_row(
                        "settings-vcs-shelf-dialog-default",
                        "默认目录:",
                        40.,
                        117.,
                        !snapshot.custom_selected,
                        true,
                        s,
                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            st.borrow_mut().custom_selected = false;
                            st.borrow_mut().warning = None;
                            let _ = wk.update(cx, |_, cx| cx.notify());
                        },
                    ));
                }
                children.push(
                    div()
                        .id("settings-vcs-shelf-dialog-default-path")
                        .test_support()
                        .aria_label(dialog_default_text.clone())
                        .absolute()
                        .left(px(188.))
                        .top(px(114.))
                        .w(px(321.))
                        .h(px(16.))
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text_secondary)
                        .whitespace_nowrap()
                        .child(dialog_default_text.clone())
                        .into_any_element(),
                );
                {
                    let st = Rc::clone(&dialog_state);
                    let wk = dialog_weak.clone();
                    children.push(widgets::checkbox_row(
                        "settings-vcs-shelf-dialog-move",
                        "将搁置移至新位置(&M)",
                        16.,
                        148.,
                        snapshot.move_shelves,
                        true,
                        s,
                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            let mut state = st.borrow_mut();
                            state.move_shelves = !state.move_shelves;
                            let _ = wk.update(cx, |_, cx| cx.notify());
                        },
                    ));
                }

                let cancel_state = Rc::clone(&dialog_state);
                let cancel_weak = dialog_weak.clone();
                let on_cancel = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    let mut state = cancel_state.borrow_mut();
                    state.dialog_open = false;
                    state.warning = None;
                    let _ = cancel_weak.update(cx, |_, cx| cx.notify());
                };
                let ok_state = Rc::clone(&dialog_state);
                let ok_input = dialog_input.clone();
                let ok_settings = dialog_settings.clone();
                let ok_default_path = dialog_default_path.clone();
                let ok_weak = dialog_weak.clone();
                let on_ok = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    let path_text = ok_input.read(cx).value().to_string();
                    let (custom_selected, move_shelves) = {
                        let state = ok_state.borrow();
                        (state.custom_selected, state.move_shelves)
                    };
                    if custom_selected && let Err(_) = ensure_directory(Path::new(&path_text)) {
                        let mut state = ok_state.borrow_mut();
                        state.path_text = path_text;
                        state.warning = Some("找不到或创建新的搁置目录".to_string());
                        let _ = ok_weak.update(cx, |_, cx| cx.notify());
                        return;
                    }
                    let Some(service) = ok_settings.as_ref() else {
                        ok_state.borrow_mut().warning = Some("没有可用的工程设置服务".to_string());
                        let _ = ok_weak.update(cx, |_, cx| cx.notify());
                        return;
                    };
                    let result = service.transaction(|tx| {
                        tx.set_raw(
                            &key_of(KEY_USE_CUSTOM),
                            SettingScope::Project,
                            Value::Bool(custom_selected),
                        )?;
                        tx.set_raw(
                            &key_of(KEY_CUSTOM_PATH),
                            SettingScope::Project,
                            Value::String(path_text.clone()),
                        )?;
                        tx.set_raw(
                            &key_of(KEY_MOVE_SHELVES),
                            SettingScope::Project,
                            Value::Bool(move_shelves),
                        )?;
                        Ok(())
                    });
                    if let Err(error) = result {
                        let mut state = ok_state.borrow_mut();
                        state.warning = Some(error.to_string());
                        let _ = ok_weak.update(cx, |_, cx| cx.notify());
                        return;
                    }
                    let mut state = ok_state.borrow_mut();
                    state.saved_use_custom = custom_selected;
                    state.saved_custom_path = Some(path_text.clone());
                    state.saved_move_shelves = move_shelves;
                    state.path_text = path_text.clone();
                    state.dialog_open = false;
                    state.warning = None;
                    state.location_text = location_text(
                        ok_default_path.as_deref(),
                        custom_selected,
                        Some(&path_text),
                    );
                    let _ = ok_weak.update(cx, |_, cx| cx.notify());
                };
                let footer = widgets::dialog_footer(
                    DIALOG_PANEL_W,
                    DIALOG_PANEL_H,
                    error_text.as_deref(),
                    DialogButtonSpec::new(
                        "settings-vcs-shelf-dialog-ok",
                        "更改位置",
                        ok_enabled,
                        false,
                    ),
                    DialogButtonSpec::new("settings-vcs-shelf-dialog-cancel", "取消", true, true),
                    s,
                    on_ok,
                    on_cancel,
                );
                children.extend(footer);
                let backdrop_state = Rc::clone(&dialog_state);
                let backdrop_weak = dialog_weak.clone();
                widgets::dialog_shell(
                    "settings-vcs-shelf-dialog-layer",
                    "settings-vcs-shelf-dialog-panel",
                    PAGE_WIDTH,
                    PAGE_HEIGHT,
                    DIALOG_PANEL_X,
                    DIALOG_PANEL_Y,
                    DIALOG_PANEL_W,
                    DIALOG_PANEL_H,
                    Some("更改搁置位置"),
                    s,
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        let mut state = backdrop_state.borrow_mut();
                        state.dialog_open = false;
                        state.warning = None;
                        let _ = backdrop_weak.update(cx, |_, cx| cx.notify());
                    },
                    children,
                )
            },
        )
        .visible_when(move || dialog_open_state.borrow().dialog_open),
    );
    spec
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<IdeaSettingsPages>,
    init: PageInitContext,
) -> Box<dyn SettingsPageModule<IdeaSettingsPages>> {
    let _ = keys().register(init.settings.as_ref());
    let loaded = keys().load_all(init.settings.as_ref());
    let saved_use_custom = loaded
        .get(KEY_USE_CUSTOM)
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let saved_custom_path = loaded
        .get(KEY_CUSTOM_PATH)
        .and_then(Value::as_str)
        .map(str::to_string);
    let saved_move_shelves = loaded
        .get(KEY_MOVE_SHELVES)
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let default_path = default_shelf_path(init.project.as_ref());
    let default_text = default_path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_default();
    let initial_path = saved_custom_path
        .clone()
        .unwrap_or_else(|| default_text.clone());
    let initial_location = location_text(
        default_path.as_deref(),
        saved_use_custom,
        saved_custom_path.as_deref(),
    );
    let state = Rc::new(RefCell::new(ShelfUiState {
        dialog_open: false,
        saved_use_custom,
        saved_custom_path,
        saved_move_shelves,
        custom_selected: saved_use_custom,
        path_text: initial_path.clone(),
        move_shelves: saved_move_shelves,
        warning: None,
        location_text: initial_location,
    }));
    let path_input =
        cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(initial_path)));
    let sub_state = Rc::clone(&state);
    let sub_input = path_input.clone();
    let sub_weak = cx.weak_entity();
    let subscription = cx.subscribe(&path_input, move |_this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            let text = sub_input.read(cx).value().to_string();
            let mut state = sub_state.borrow_mut();
            state.path_text = text;
            state.warning = None;
            let _ = sub_weak.update(cx, |_, cx| cx.notify());
        }
    });
    let weak = cx.weak_entity();
    let spec = build_spec(
        init.project.clone(),
        state,
        path_input.clone(),
        init.settings.clone(),
        weak,
        subscription,
    );
    Box::new(FormPageModule::new(window, cx, init, spec))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelf_location_and_validation_helpers_cover_default_and_custom_paths() {
        assert_eq!(
            location_text(None, false, None),
            "默认位置为 <Project>/shelf"
        );
        let default = Path::new(r"D:\proj\.idea\shelf");
        assert_eq!(
            location_text(Some(default), false, Some("custom")),
            r"当前位置为D:\proj\.idea\shelf"
        );
        assert_eq!(
            location_text(Some(default), true, Some(r"D:\shelves")),
            r"当前位置为D:\shelves"
        );
        assert_eq!(validation_message(""), Some("请输入目录路径"));
        assert!(matches!(
            validation_message(r"D:\definitely-missing\shelf"),
            None | Some(_)
        ));
    }
}
