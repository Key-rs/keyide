//! Editor > File Encodings (`FileEncodingConfigurable` / `PerFileConfigurableBase`).
//!
//! These settings do not change document I/O. The document service recognizes and preserves
//! UTF-8 with/without a BOM; it does not implement charset overrides, properties conversion,
//! or a BOM policy for new files. The charset list is a subset of the Community JVM catalogue.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use crate::api::host::current_product_brand;
use crate::api::kit::component::input::{InputEvent, Textarea, TextareaState};
use crate::api::kit::component::scroll::{Scrollbar, ScrollbarMode};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, ParentElement as _, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use crate::design::Settings;
use crate::settings::ui::controls;
use keyide_platform::application::Project;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};

use super::owned_page::{OwnedPage, OwnedPageState};
use super::raw_keys::RawKeySet;
use super::widgets::{self, DialogButtonSpec, MenuItem};
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost, tr_bundle};

const PAGE: &str = "editor.encoding";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.encoding");
const IDE: &str = "messages.IdeBundle";
const GLOBAL: &str = "global_encoding";
const PROJECT: &str = "project_encoding";
const MAPPINGS: &str = "file_mappings";
const PROPERTIES: &str = "default_charset_for_properties";
const NATIVE: &str = "native2ascii";
const BOM: &str = "bom_for_new_utf8";
const UTF8: &str = "UTF-8";
const BOM_CHOICES: [(&str, &str); 3] = [
    ("always", "create.new.UT8.file.option.always"),
    ("never", "create.new.UT8.file.option.never"),
    (
        "windows_only",
        "create.new.UT8.file.option.only.under.windows",
    ),
];
const FAVORITES: &[&str] = &["ISO-8859-1", "US-ASCII", "UTF-16", UTF8];
const CHARSETS: &[&str] = &[
    "Big5",
    "EUC-JP",
    "EUC-KR",
    "GB18030",
    "GBK",
    "ISO-8859-1",
    "ISO-8859-15",
    "KOI8-R",
    "Shift_JIS",
    "US-ASCII",
    "UTF-16",
    "UTF-16BE",
    "UTF-16LE",
    "UTF-32",
    "UTF-32BE",
    "UTF-32LE",
    UTF8,
    "windows-1251",
    "windows-1252",
];
const BOM_URL: &str = "https://en.wikipedia.org/wiki/Byte_order_mark#UTF-8";
const WIDTH: f32 = 596.;
const HEIGHT: f32 = 545.;
const TABLE_Y: f32 = 60.;
const TABLE_H: f32 = 255.;
const BODY_Y: f32 = 50.;
const PATH_W: f32 = 275.;
const MENU_W: f32 = 210.;
const ESCAPE_ROOT: &str = "只能添加当前项目目录内的文件或目录。";

fn id(suffix: &str) -> String {
    format!("settings-editor-encoding-{suffix}")
}

type Values = BTreeMap<String, Value>;

fn valid_charset(value: &Value) -> Result<(), String> {
    match value.as_str() {
        Some(text) if text.is_empty() || CHARSETS.contains(&text) => Ok(()),
        _ => Err("请选择列表中的文件编码。".into()),
    }
}

fn mapping_path(value: &Value) -> &str {
    value["path"]
        .as_str()
        .expect("validated encoding mapping path")
}

fn mapping_charset(value: &Value) -> &str {
    value["charset"]
        .as_str()
        .expect("validated mapping charset")
}

fn same_path(left: &str, right: &str) -> bool {
    if cfg!(windows) {
        left.eq_ignore_ascii_case(right)
    } else {
        left == right
    }
}

fn path_key(path: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(windows) && path.bytes().any(|byte| byte.is_ascii_uppercase()) {
        path.to_ascii_lowercase().into()
    } else {
        path.into()
    }
}

fn valid_mappings(value: &Value) -> Result<(), String> {
    let rows = value.as_array().ok_or("需要文件编码映射列表。")?;
    let mut paths = BTreeSet::new();
    for row in rows {
        let path = row["path"].as_str().ok_or("缺少文件或目录路径。")?;
        if (path != "."
            && (path.split('/').any(|part| matches!(part, "" | "." | ".."))
                || Path::new(path).has_root()
                || matches!(
                    Path::new(path).components().next(),
                    Some(Component::Prefix(_))
                )
                || (cfg!(windows) && path.contains('\\'))))
            || path.contains('\0')
        {
            return Err("映射路径必须是规范的项目相对路径。".into());
        }
        if !paths.insert(path_key(path)) {
            return Err("文件编码列表中已有此路径。".into());
        }
        if !row["charset"]
            .as_str()
            .is_some_and(|value| CHARSETS.contains(&value))
        {
            return Err("请选择列表中的文件编码。".into());
        }
    }
    Ok(())
}

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .value(
            GLOBAL,
            SettingScope::Application,
            UTF8.into(),
            valid_charset,
        )
        .value(PROJECT, SettingScope::Project, "".into(), valid_charset)
        .value(MAPPINGS, SettingScope::Project, json!([]), valid_mappings)
        .value(PROPERTIES, SettingScope::Project, "".into(), valid_charset)
        .bool(NATIVE, SettingScope::Project, false)
        .choice(
            BOM,
            SettingScope::Project,
            "never",
            &["always", "never", "windows_only"],
        )
}

fn load(keys: &RawKeySet, settings: Option<&SettingsService>) -> Values {
    // `get_raw` merges all stores; only the declared layer may supply a value here.
    let mut values: Values = keys
        .specs()
        .map(|spec| {
            let value = settings
                .and_then(|settings| settings.get_raw_in(&spec.key, spec.scope).ok().flatten())
                .unwrap_or_else(|| spec.default.clone());
            (spec.field.clone(), value)
        })
        .collect();
    sort_mappings(rows_mut(&mut values));
    values
}

fn rows_mut(values: &mut Values) -> &mut Vec<Value> {
    values
        .get_mut(MAPPINGS)
        .and_then(Value::as_array_mut)
        .expect("encoding mappings")
}

fn natural_cmp(left: &str, right: &str) -> Ordering {
    let (mut a, mut b) = (left.as_bytes(), right.as_bytes());
    while let (Some(&x), Some(&y)) = (a.first(), b.first()) {
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let len = |bytes: &[u8]| {
                bytes
                    .iter()
                    .take_while(|byte| byte.is_ascii_digit())
                    .count()
            };
            let (nx, ny) = (len(a), len(b));
            let number_start = |bytes: &[u8]| {
                bytes
                    .iter()
                    .position(|&byte| byte != b'0')
                    .unwrap_or(bytes.len())
            };
            let (x, y) = (
                &a[number_start(&a[..nx])..nx],
                &b[number_start(&b[..ny])..ny],
            );
            let order = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
            if order != Ordering::Equal {
                return order;
            }
            (a, b) = (&a[nx..], &b[ny..]);
        } else {
            let order = x.cmp(&y);
            if order != Ordering::Equal {
                return order;
            }
            (a, b) = (&a[1..], &b[1..]);
        }
    }
    a.len().cmp(&b.len()).then_with(|| left.cmp(right))
}

fn sort_mappings(rows: &mut [Value]) {
    rows.sort_unstable_by(|left, right| natural_cmp(mapping_path(left), mapping_path(right)));
}

fn normalize_absolute(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            _ => normalized.push(part.as_os_str()),
        }
    }
    normalized
}

fn resolve_path(project: &Project, text: &str) -> Result<String, String> {
    let root = project.root().ok_or("当前项目没有文件目录。")?;
    let path = Path::new(text);
    if !path.is_absolute()
        && (path.has_root() || matches!(path.components().next(), Some(Component::Prefix(_))))
    {
        return Err(ESCAPE_ROOT.into());
    }
    let root = normalize_absolute(root);
    let path = normalize_absolute(&root.join(path));
    let mut relative = path.components();
    for expected in root.components() {
        let found = relative.next().ok_or(ESCAPE_ROOT)?;
        if found != expected
            && !(cfg!(windows) && found.as_os_str().eq_ignore_ascii_case(expected.as_os_str()))
        {
            return Err(ESCAPE_ROOT.into());
        }
    }
    project
        .vfs()
        .stat(&path)
        .map_err(|_| "找不到此文件或目录。")?;
    let mut parts = relative.map(|part| part.as_os_str().to_str().ok_or("路径无法保存为文本。"));
    let Some(first) = parts.next() else {
        return Ok(".".into());
    };
    let mut key = first?.to_string();
    for part in parts {
        key.push('/');
        key.push_str(part?);
    }
    Ok(key)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Global,
    Project,
    Properties,
    Bom,
    Row(usize),
}

impl Target {
    fn field(self) -> &'static str {
        match self {
            Self::Global => GLOBAL,
            Self::Project => PROJECT,
            Self::Properties => PROPERTIES,
            Self::Bom => BOM,
            Self::Row(_) => MAPPINGS,
        }
    }

    fn combo(self) -> (&'static str, &'static str, f32, f32, f32) {
        match self {
            Self::Global => (
                "global",
                "file.encoding.option.global.encoding",
                110.,
                0.,
                165.,
            ),
            Self::Project => (
                "project",
                "file.encoding.option.project.encoding",
                110.,
                29.,
                165.,
            ),
            Self::Properties => (
                "properties",
                "editbox.default.encoding.for.properties.files",
                222.,
                411.,
                180.,
            ),
            Self::Bom => (
                "bom",
                "file.encoding.option.create.utf8.files",
                111.,
                482.,
                334.,
            ),
            Self::Row(_) => unreachable!("table cells have no default combo"),
        }
    }
}

struct Popup {
    target: Target,
    anchor: f32,
    more: bool,
}

#[derive(Clone, Copy)]
enum Pick {
    Value(&'static str),
    More,
    Back,
}

struct PathDialog {
    original: Option<String>,
    error: Option<String>,
}

struct EncodingPage {
    keys: RawKeySet,
    settings: Option<SettingsService>,
    project: Option<Project>,
    register_error: Option<String>,
    baseline: Values,
    draft: Values,
    selected: BTreeSet<String>,
    selection_anchor: Option<String>,
    sort_encoding: bool,
    descending: bool,
    scroll: ScrollHandle,
    popup: Option<Popup>,
    path_input: Entity<TextareaState>,
    dialog: Option<PathDialog>,
    _path_changes: Subscription,
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    OwnedPage::new(cx, |cx| {
        let settings = init.settings.clone();
        let keys = keys();
        let register_error = keys.register(settings.as_ref()).err();
        let baseline = load(&keys, settings.as_ref());
        let path_input = cx.new(|cx| TextareaState::new(window, cx).rows(3));
        let path_changes = cx.subscribe(
            &path_input,
            |page: &mut EncodingPage, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change)
                    && let Some(dialog) = &mut page.dialog
                {
                    dialog.error = None;
                    cx.notify();
                }
            },
        );
        EncodingPage {
            keys,
            settings,
            project: init.project.clone(),
            register_error,
            draft: baseline.clone(),
            baseline,
            selected: BTreeSet::new(),
            selection_anchor: None,
            sort_encoding: false,
            descending: false,
            scroll: ScrollHandle::new(),
            popup: None,
            path_input,
            dialog: None,
            _path_changes: path_changes,
        }
    })
}

impl EncodingPage {
    fn rows(&self) -> &[Value] {
        self.draft[MAPPINGS].as_array().expect("encoding mappings")
    }

    fn ordered_rows(&self) -> Vec<usize> {
        let mut rows: Vec<_> = (0..self.rows().len()).collect();
        if self.sort_encoding {
            rows.sort_unstable_by(|&a, &b| {
                mapping_charset(&self.rows()[a])
                    .cmp(mapping_charset(&self.rows()[b]))
                    .then_with(|| a.cmp(&b))
            });
        }
        if self.descending {
            rows.reverse();
        }
        rows
    }

    fn charset(&self, target: Target) -> &str {
        match target {
            Target::Row(index) => mapping_charset(&self.rows()[index]),
            _ => self.draft[target.field()]
                .as_str()
                .expect("encoding choice"),
        }
    }

    fn initial_charset(&self, path: &str) -> &str {
        let mut parent = path;
        while parent != "." {
            parent = parent.rsplit_once('/').map_or(".", |(parent, _)| parent);
            if let Some(mapping) = self
                .rows()
                .iter()
                .find(|row| same_path(mapping_path(row), parent))
            {
                return mapping_charset(mapping);
            }
        }
        [Target::Project, Target::Global]
            .into_iter()
            .map(|target| self.charset(target))
            .find(|charset| !charset.is_empty())
            .unwrap_or(UTF8)
    }

    fn select_row(&mut self, index: usize, event: &ClickEvent) {
        let modifiers = event.modifiers();
        let path = mapping_path(&self.rows()[index]).to_string();
        if modifiers.shift
            && let Some(anchor) = self.selection_anchor.as_deref()
        {
            let ordered = self.ordered_rows();
            if let Some(from) = ordered
                .iter()
                .position(|&i| mapping_path(&self.rows()[i]) == anchor)
                && let Some(to) = ordered.iter().position(|&i| i == index)
            {
                self.selected = ordered[from.min(to)..=from.max(to)]
                    .iter()
                    .map(|&i| mapping_path(&self.rows()[i]).to_string())
                    .collect();
                return;
            }
        }
        if modifiers.control || modifiers.platform {
            if !self.selected.remove(&path) {
                self.selected.insert(path.clone());
            }
        } else {
            self.selected.clear();
            self.selected.insert(path.clone());
        }
        self.selection_anchor = Some(path);
    }

    fn open_dialog(
        &mut self,
        original: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.popup = None;
        self.path_input.update(cx, |input, cx| {
            input.set_value(original.as_deref().unwrap_or_default(), window, cx);
            input.focus(window, cx);
        });
        self.dialog = Some(PathDialog {
            original,
            error: None,
        });
        cx.notify();
    }

    fn resolve_dialog(&self, dialog: &PathDialog, cx: &App) -> Result<Vec<String>, String> {
        let project = self.project.as_ref().ok_or("当前没有打开项目。")?;
        let text = self.path_input.read(cx).value();
        let mut paths = Vec::new();
        for text in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
            if dialog.original.is_some() && !paths.is_empty() {
                return Err("一次只能修改一个映射路径。".into());
            }
            let path = resolve_path(project, text)?;
            if self.rows().iter().any(|row| {
                let name = mapping_path(row);
                dialog.original.as_deref() != Some(name) && same_path(name, &path)
            }) || paths.iter().any(|other: &String| same_path(other, &path))
            {
                return Err("文件编码列表中已有此路径。".into());
            }
            paths.push(path);
        }
        if paths.is_empty() {
            return Err("请输入文件或目录路径。".into());
        }
        Ok(paths)
    }

    fn finish_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = &self.dialog else { return };
        match self.resolve_dialog(dialog, cx) {
            Ok(paths) => {
                if let Some(original) = &dialog.original {
                    let row = rows_mut(&mut self.draft)
                        .iter_mut()
                        .find(|row| mapping_path(row) == original)
                        .expect("selected mapping");
                    row["path"] = paths[0].as_str().into();
                } else {
                    let added: Vec<_> = paths
                        .iter()
                        .map(|path| json!({"path": path, "charset": self.initial_charset(path)}))
                        .collect();
                    rows_mut(&mut self.draft).extend(added);
                }
                sort_mappings(rows_mut(&mut self.draft));
                self.selection_anchor = paths.first().cloned();
                self.selected = paths.into_iter().collect();
                self.dialog = None;
            }
            Err(error) => self.dialog.as_mut().expect("open path editor").error = Some(error),
        }
        cx.notify();
    }

    fn remove_selected(&mut self) {
        let Some(first) = self
            .ordered_rows()
            .iter()
            .position(|&i| self.selected.contains(mapping_path(&self.rows()[i])))
        else {
            return;
        };
        rows_mut(&mut self.draft).retain(|row| !self.selected.contains(mapping_path(row)));
        self.selected.clear();
        self.selection_anchor = None;
        let order = self.ordered_rows();
        if let Some(&next) = order.get(first.min(order.len().saturating_sub(1))) {
            let path = mapping_path(&self.rows()[next]).to_string();
            self.selection_anchor = Some(path.clone());
            self.selected.insert(path);
        }
    }

    fn render_combo(&self, target: Target, s: &Settings, cx: &Context<Self>) -> [AnyElement; 2] {
        let (name, key, x, y, mut width) = target.combo();
        let raw = tr_bundle(cx, IDE, key);
        let label = if matches!(target, Target::Global | Target::Project) {
            format!("{raw}:").into()
        } else {
            raw
        };
        let value = self.charset(target);
        if matches!(target, Target::Global) && value == UTF8 {
            width = 66.;
        }
        let button: SharedString = match target {
            Target::Bom => tr_bundle(
                cx,
                IDE,
                BOM_CHOICES
                    .iter()
                    .find(|(choice, _)| *choice == value)
                    .expect("validated BOM policy")
                    .1,
            ),
            Target::Properties if value.is_empty() => {
                tr_bundle(cx, IDE, "encoding.name.properties.default")
                    .replace("{0}", UTF8)
                    .into()
            }
            _ if value.is_empty() => tr_bundle(cx, IDE, "encoding.name.system.default")
                .replace("{0}", UTF8)
                .into(),
            _ => value.to_string().into(),
        };
        [
            widgets::label_box(
                id(&format!("{name}-label")),
                label,
                0.,
                y,
                x,
                widgets::CONTROL_HEIGHT,
                s,
                s.text,
                widgets::TEXT_SIZE,
            ),
            widgets::combo_at_compact(
                id(name),
                button,
                x,
                y,
                width,
                true,
                s,
                cx.listener(move |page, _, _, cx| {
                    page.popup = Some(Popup {
                        target,
                        anchor: y + widgets::CONTROL_HEIGHT,
                        more: false,
                    });
                    cx.notify();
                }),
            ),
        ]
    }

    fn render_table(&self, s: &Settings, cx: &Context<Self>) -> AnyElement {
        let inner_width = WIDTH - 2.;
        let toolbar = widgets::toolbar(
            id("toolbar"),
            0.,
            0.,
            inner_width,
            25.,
            s,
            vec![
                widgets::icon_button(
                    id("add"),
                    "添加路径",
                    widgets::PLUS_SVG,
                    1.,
                    0.,
                    24.,
                    24.,
                    14.,
                    self.project.as_ref().is_some_and(Project::is_folder),
                    s,
                    cx.listener(|page, _, window, cx| page.open_dialog(None, window, cx)),
                ),
                widgets::icon_button(
                    id("remove"),
                    "移除路径",
                    widgets::MINUS_SVG,
                    27.,
                    0.,
                    24.,
                    24.,
                    14.,
                    !self.rows().is_empty(),
                    s,
                    cx.listener(|page, _, _, cx| {
                        page.remove_selected();
                        cx.notify();
                    }),
                ),
                widgets::icon_button(
                    id("edit"),
                    "编辑路径",
                    widgets::PENCIL_SVG,
                    53.,
                    0.,
                    24.,
                    24.,
                    14.,
                    self.selected.len() == 1,
                    s,
                    cx.listener(|page, _, window, cx| {
                        page.open_dialog(page.selected.first().cloned(), window, cx)
                    }),
                ),
            ],
        );
        let header = widgets::table_header(
            id("header"),
            0.,
            25.,
            inner_width,
            25.,
            s,
            [
                (false, "file.encoding.option.path.column", PATH_W),
                (
                    true,
                    "file.encoding.option.encoding.column",
                    inner_width - PATH_W,
                ),
            ]
            .into_iter()
            .map(|(encoding, key, width)| {
                div()
                    .id(id(if encoding {
                        "sort-encoding"
                    } else {
                        "sort-path"
                    }))
                    .test_support()
                    .h_full()
                    .w(px(width))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .when(!encoding, |this| this.border_r_1().border_color(s.border))
                    .text_color(s.text)
                    .text_size(px(widgets::TEXT_SIZE))
                    .cursor_pointer()
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.descending = page.sort_encoding == encoding && !page.descending;
                        page.sort_encoding = encoding;
                        cx.notify();
                    }))
                    .child(tr_bundle(cx, IDE, key))
                    .into_any_element()
            })
            .collect(),
        );
        let body_height = TABLE_H - BODY_Y - 2.;
        let body = if self.rows().is_empty() {
            widgets::empty_state_at(
                id("empty"),
                tr_bundle(cx, IDE, "file.encodings.not.configured"),
                0.,
                BODY_Y,
                inner_width,
                body_height,
                s,
            )
        } else {
            let rows = self
                .ordered_rows()
                .into_iter()
                .enumerate()
                .map(|(position, index)| {
                    let row = &self.rows()[index];
                    let path = SharedString::from(mapping_path(row).to_string());
                    let charset = SharedString::from(mapping_charset(row).to_string());
                    div()
                        .id(id(&format!("row-{position}")))
                        .test_support()
                        .aria_label(path.clone())
                        .w_full()
                        .h(px(widgets::ROW_HEIGHT))
                        .flex()
                        .items_center()
                        .flex_none()
                        .when(self.selected.contains(path.as_ref()), |this| {
                            this.bg(s.row_selected_bg)
                        })
                        .text_size(px(widgets::TEXT_SIZE))
                        .text_color(s.text)
                        .child(
                            div()
                                .id(id(&format!("path-{position}")))
                                .aria_label(path.clone())
                                .test_support()
                                .w(px(PATH_W))
                                .h_full()
                                .px(px(8.))
                                .flex()
                                .items_center()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .on_click(cx.listener(move |page, event, _, cx| {
                                    page.select_row(index, event);
                                    cx.notify();
                                }))
                                .child(path),
                        )
                        .child(
                            div()
                                .id(id(&format!("encoding-{position}")))
                                .aria_label(charset.clone())
                                .test_support()
                                .flex_1()
                                .h_full()
                                .px(px(8.))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .on_click(cx.listener(move |page, _, _, cx| {
                                    page.selected.clear();
                                    let path = mapping_path(&page.rows()[index]).to_string();
                                    page.selection_anchor = Some(path.clone());
                                    page.selected.insert(path);
                                    let y = TABLE_Y
                                        + BODY_Y
                                        + (position + 1) as f32 * widgets::ROW_HEIGHT
                                        + f32::from(page.scroll.offset().y);
                                    page.popup = Some(Popup {
                                        target: Target::Row(index),
                                        anchor: y,
                                        more: false,
                                    });
                                    cx.notify();
                                }))
                                .child(charset),
                        )
                });
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(BODY_Y))
                .h(px(body_height))
                .child(
                    div()
                        .id(id("mapping-scroll"))
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .children(rows),
                )
                .child(
                    Scrollbar::vertical(&self.scroll)
                        .mode(ScrollbarMode::Always)
                        .viewport_from_layout(),
                )
                .into_any_element()
        };
        widgets::table_box(
            id("table"),
            0.,
            TABLE_Y,
            WIDTH,
            TABLE_H,
            s,
            vec![toolbar, header, body],
        )
    }

    fn render_popup(&self, popup: &Popup, s: &Settings, cx: &Context<Self>) -> AnyElement {
        let target = popup.target;
        let selected = self.charset(target);
        let mut picks = Vec::new();
        let mut items = Vec::new();
        let mut item = |key: &str, label: SharedString, pick, selected| {
            items.push(MenuItem {
                id: id(&format!("option-{key}")),
                label: label.to_string(),
                selected,
            });
            picks.push(pick);
        };
        if target == Target::Bom {
            for (value, message) in BOM_CHOICES {
                item(
                    value,
                    tr_bundle(cx, IDE, message),
                    Pick::Value(value),
                    selected == value,
                );
            }
        } else if popup.more {
            item("back", "‹ 返回".into(), Pick::Back, false);
            for &value in CHARSETS {
                item(value, value.into(), Pick::Value(value), selected == value);
            }
        } else {
            if !matches!(target, Target::Row(_)) {
                item(
                    "default",
                    "<默认>".into(),
                    Pick::Value(""),
                    selected.is_empty(),
                );
            }
            for &value in CHARSETS {
                let configured = FAVORITES.contains(&value)
                    || [Target::Global, Target::Project, Target::Properties]
                        .into_iter()
                        .any(|target| self.charset(target) == value)
                    || self.rows().iter().any(|row| mapping_charset(row) == value);
                if configured {
                    item(value, value.into(), Pick::Value(value), selected == value);
                }
            }
            item(
                "more",
                tr_bundle(cx, IDE, "action.text.more"),
                Pick::More,
                false,
            );
        }
        let (x, width) = if matches!(target, Target::Row(_)) {
            (PATH_W, MENU_W)
        } else {
            let (_, _, x, _, width) = target.combo();
            (x, width.max(MENU_W))
        };
        let height = items.len() as f32 * widgets::ROW_HEIGHT + 10.;
        let y = popup.anchor.clamp(0., HEIGHT - height);
        let weak = cx.weak_entity();
        widgets::popup_menu(id("menu"), items, x, y, width, s, move |index, _, cx| {
            let _ = weak.update(cx, |page, cx| {
                match picks[index] {
                    Pick::Value(value) => {
                        if let Target::Row(row) = target {
                            rows_mut(&mut page.draft)[row]["charset"] = value.into();
                        } else {
                            *page.draft.get_mut(target.field()).expect("encoding choice") =
                                value.into();
                        }
                        page.popup = None;
                    }
                    Pick::More | Pick::Back => {
                        if let Some(popup) = &mut page.popup {
                            popup.more = matches!(picks[index], Pick::More);
                        }
                    }
                }
                cx.notify();
            });
        })
    }

    fn render_dialog(&self, dialog: &PathDialog, s: &Settings, cx: &Context<Self>) -> AnyElement {
        let (width, height) = (456., 203.);
        let title = if dialog.original.is_some() {
            "编辑映射路径"
        } else {
            "添加文件或目录"
        };
        let hint = if dialog.original.is_some() {
            "输入项目内的新路径。"
        } else {
            "输入项目内的路径，每行一个文件或目录。"
        };
        let mut children = vec![
            widgets::secondary_label(id("dialog-hint"), hint, 16., 36., width - 32., 15., s),
            div()
                .id(id("path-input"))
                .test_support()
                .absolute()
                .left(px(16.))
                .right(px(16.))
                .top(px(56.))
                .on_key_down(cx.listener(|page, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        page.dialog = None;
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .child(
                    Textarea::new(&self.path_input)
                        .aria_label("项目内的文件或目录路径")
                        .w_full()
                        .text_size(px(widgets::TEXT_SIZE)),
                )
                .into_any_element(),
        ];
        children.extend(widgets::dialog_footer(
            width,
            height,
            dialog.error.as_deref(),
            DialogButtonSpec::new(id("dialog-ok"), "确定", true, true),
            DialogButtonSpec::new(id("dialog-cancel"), "取消", true, false),
            s,
            cx.listener(|page, _, _, cx| page.finish_dialog(cx)),
            cx.listener(|page, _, _, cx| {
                page.dialog = None;
                cx.notify();
            }),
        ));
        widgets::dialog_shell(
            id("dialog-layer"),
            id("dialog"),
            WIDTH,
            HEIGHT,
            (WIDTH - width) / 2.,
            (HEIGHT - height) / 2.,
            width,
            height,
            Some(title),
            s,
            |_, _, _| {},
            children,
        )
    }
}

impl OwnedPageState for EncodingPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = PREFIX;
    const RELOAD_ON_SETTINGS_CHANGE: bool = true;

    fn is_dirty(&self, cx: &App) -> bool {
        self.draft != self.baseline
            || self.dialog.as_ref().is_some_and(|dialog| {
                self.path_input.read(cx).value().as_ref()
                    != dialog.original.as_deref().unwrap_or_default()
            })
    }

    fn validate(&self, _: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        if self.dialog.is_some() {
            return Err("请先完成或取消路径编辑。".into());
        }
        self.keys.validate_all(&self.draft)?;
        if self.draft[MAPPINGS] != self.baseline[MAPPINGS] {
            let project = self.project.as_ref().ok_or("当前没有打开项目。")?;
            for row in self.rows() {
                let path = mapping_path(row);
                // A stale, unchanged mapping must not prevent removal or changes to other rows.
                if !self.baseline[MAPPINGS]
                    .as_array()
                    .expect("encoding mappings")
                    .contains(row)
                {
                    resolve_path(project, path).map_err(|error| format!("{path}: {error}"))?;
                }
            }
        }
        Ok(())
    }

    fn build_updates(&self, _: &App) -> Vec<(String, SettingScope, Value)> {
        self.keys.build_updates(&self.draft, &self.baseline)
    }

    fn mark_saved(&mut self, _: &App) {
        self.baseline.clone_from(&self.draft);
        self.popup = None;
    }

    fn discard(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.baseline = load(&self.keys, self.settings.as_ref());
        self.draft.clone_from(&self.baseline);
        self.selected.clear();
        self.selection_anchor = None;
        self.popup = None;
        self.dialog = None;
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let brand = current_product_brand(cx);
        let product = brand
            .as_ref()
            .map_or("IDE", |brand| brand.display_name.as_str());
        let caption = tr_bundle(cx, IDE, "encodings.dialog.caption").replace("{0}", product);
        let warning_key = match self.charset(Target::Bom) {
            "always" => "file.encoding.option.warning.always",
            "windows_only" => "file.encoding.option.warning.windows.only",
            _ => "file.encoding.option.warning.never",
        };
        let warning = tr_bundle(cx, IDE, warning_key)
            .replace("{0}", product)
            .replace("''", "'");
        let warning_text = warning
            .replace(&format!("<a href=\"{BOM_URL}\">"), "")
            .replace("</a>", "");
        let (before, after) = warning_text
            .split_once("UTF-8 BOM")
            .unwrap_or((&warning_text, ""));
        div()
            .id(id("page"))
            .test_support()
            .relative()
            .w_full()
            .h(px(HEIGHT))
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && page.popup.take().is_some() {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .children(
                [
                    Target::Global,
                    Target::Project,
                    Target::Properties,
                    Target::Bom,
                ]
                .into_iter()
                .flat_map(|target| self.render_combo(target, s, cx)),
            )
            .child(self.render_table(s, cx))
            .child(
                div()
                    .id(id("caption"))
                    .absolute()
                    .top(px(TABLE_Y + TABLE_H + 5.))
                    .w(px(414.))
                    .flex()
                    .flex_col()
                    .text_size(px(widgets::SMALL_TEXT_SIZE))
                    .line_height(px(widgets::SMALL_LINE_HEIGHT))
                    .text_color(s.text_secondary)
                    .whitespace_normal()
                    .children(
                        caption
                            .split("<br>")
                            .map(|text| div().child(text.trim().to_owned())),
                    ),
            )
            .child(widgets::checkbox_row(
                id("native2ascii"),
                tr_bundle(cx, IDE, "checkbox.transparent.native.to.ascii.conversion"),
                24.,
                440.,
                self.draft[NATIVE].as_bool() == Some(true),
                true,
                s,
                cx.listener(|page, _, _, cx| {
                    let checked = page.draft[NATIVE].as_bool() == Some(true);
                    *page.draft.get_mut(NATIVE).expect("native-to-ascii setting") =
                        (!checked).into();
                    cx.notify();
                }),
            ))
            .child(
                div()
                    .id(id("bom-warning"))
                    .test_support()
                    .aria_label(warning_text.clone())
                    .absolute()
                    .left(px(111.))
                    .top(px(514.))
                    .w(px(WIDTH - 111.))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .text_size(px(widgets::SMALL_TEXT_SIZE))
                    .line_height(px(widgets::SMALL_LINE_HEIGHT))
                    .text_color(s.text_secondary)
                    .child(before.to_string())
                    .child(
                        div()
                            .id(id("bom-link"))
                            .test_support()
                            .flex()
                            .items_center()
                            .gap(px(3.))
                            .text_color(s.link)
                            .hover(|style| style.text_color(s.link_hover))
                            .cursor_pointer()
                            .on_click(|_, _, cx| cx.open_url(BOM_URL))
                            .child("UTF-8 BOM")
                            .child(controls::external_link_arrow(s.icon)),
                    )
                    .child(after.to_string()),
            )
            .child(widgets::secondary_label(
                id("runtime-notice"),
                "仅保存设置。编辑器目前读写 UTF-8 并保留已有 BOM，不应用这些首选项。",
                0.,
                532.,
                WIDTH,
                15.,
                s,
            ))
            .when_some(self.popup.as_ref(), |this, popup| {
                this.child(widgets::popup_backdrop(
                    id("menu-backdrop"),
                    WIDTH,
                    HEIGHT,
                    cx.listener(|page, _, _, cx| {
                        page.popup = None;
                        cx.notify();
                    }),
                ))
                .child(self.render_popup(popup, s, cx))
            })
            .when_some(self.dialog.as_ref(), |this, dialog| {
                this.child(self.render_dialog(dialog, s, cx))
            })
            .into_any_element()
    }
}
