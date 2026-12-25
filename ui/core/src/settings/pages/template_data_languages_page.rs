//! The project-level table from TemplateDataLanguageConfigurable / PerFileConfigurableBase.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use crate::api::host::{current_product_brand, host_application};
use crate::api::kit::component::input::{InputEvent, InputState};
use crate::api::kit::component::scroll::{Scrollbar, ScrollbarMode};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _,
    Window, div, px,
};
use crate::design::Settings;
use keyide_platform::application::Project;
use keyide_platform::language::template_data::{
    MAPPINGS_KEY, MappingKind, PathMapping, SETTINGS_PREFIX, TemplateDataMappings,
    filename_default, path_is_within, same_path,
};
use keyide_platform::language::{LanguageDescriptor, LanguageRegistry};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;

use super::form::elem_id;
use super::owned_page::{OwnedPage, OwnedPageState};
use super::widgets::{self, DialogButtonSpec, MenuItem};
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost};

const PAGE: &str = "language.template-data-languages";
const WIDTH: f32 = 596.;
const HEIGHT: f32 = 525.;
const TABLE_TOP: f32 = 39.;
const TABLE_HEIGHT: f32 = 415.;
const HEADER_TOP: f32 = 25.;
const BODY_TOP: f32 = 50.;
const PATH_WIDTH: f32 = 304.;
const COMBO_X: f32 = 125.;
const MENU_WIDTH: f32 = 176.;
const ROW: f32 = widgets::ROW_HEIGHT;

fn id(name: &str) -> String {
    elem_id(PAGE, name)
}

fn text(cx: &App, english: &'static str, chinese: &'static str) -> &'static str {
    if host_application(cx).is_none_or(|app| app.i18n().locale().starts_with("zh")) {
        chinese
    } else {
        english
    }
}

struct PathDialog {
    original: Option<String>,
    input: Entity<InputState>,
    error: Option<&'static str>,
    _events: Subscription,
}

struct Popup {
    path: Option<String>,
    top: f32,
}

#[derive(Clone)]
enum Change {
    Remove(BTreeSet<String>),
    SetLanguage {
        path: String,
        language: Option<String>,
    },
}

impl Change {
    fn targets(&self) -> impl Iterator<Item = &String> {
        let (path, paths) = match self {
            Self::SetLanguage { path, .. } => (Some(path), None),
            Self::Remove(paths) => (None, Some(paths)),
        };
        path.into_iter().chain(paths.into_iter().flatten())
    }
}

struct TemplateDataPage {
    project: Option<Project>,
    registry: Option<Rc<LanguageRegistry>>,
    saved: TemplateDataMappings,
    draft: TemplateDataMappings,
    // Rows with no explicit language are editable but are not saved by PerFileConfigurableBase.
    unconfigured: BTreeMap<String, MappingKind>,
    selected: BTreeSet<String>,
    anchor: Option<String>,
    sort_language: bool,
    descending: bool,
    scroll: ScrollHandle,
    focus: FocusHandle,
    dialog: Option<PathDialog>,
    popup: Option<Popup>,
    confirm: Option<Change>,
}

pub(super) fn init_page(
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    OwnedPage::new(cx, |cx| {
        let saved = init
            .project
            .as_ref()
            .map_or_else(TemplateDataMappings::default, |project| {
                TemplateDataMappings::load(project.settings_service())
            });
        TemplateDataPage {
            project: init.project.clone(),
            registry: init
                .application
                .as_ref()
                .and_then(|app| app.services().get::<LanguageRegistry>()),
            draft: saved.clone(),
            saved,
            unconfigured: BTreeMap::new(),
            selected: BTreeSet::new(),
            anchor: None,
            sort_language: false,
            descending: false,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            dialog: None,
            popup: None,
            confirm: None,
        }
    })
}

impl TemplateDataPage {
    fn language(&self, path: Option<&str>) -> Option<&str> {
        match path {
            Some(path) => self
                .draft
                .paths
                .get(path)
                .map(|mapping| mapping.language.as_str()),
            None => self.draft.project_language.as_deref(),
        }
    }

    fn kind(&self, path: &str) -> MappingKind {
        self.draft
            .paths
            .get(path)
            .map(|mapping| mapping.kind)
            .unwrap_or_else(|| self.unconfigured[path])
    }

    fn paths(&self) -> impl Iterator<Item = &String> {
        self.draft.paths.keys().chain(self.unconfigured.keys())
    }

    fn begin_path_edit(
        &mut self,
        original: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = original.as_ref().map(|path| path_for_display(path));
        let input =
            cx.new(|cx| InputState::new(window, cx).default_value(value.unwrap_or_default()));
        let events = cx.subscribe_in(
            &input,
            window,
            |page: &mut Self, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => page.finish_path_edit(window, cx),
                InputEvent::Change
                    if page
                        .dialog
                        .as_mut()
                        .is_some_and(|dialog| dialog.error.take().is_some()) =>
                {
                    cx.notify();
                }
                _ => {}
            },
        );
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.dialog = Some(PathDialog {
            original,
            input,
            error: None,
            _events: events,
        });
        self.popup = None;
        cx.notify();
    }

    fn browse(&mut self, files: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.as_ref() else {
            return;
        };
        let input = dialog.input.clone();
        let receiver = cx.prompt_for_paths(crate::api::kit::PathPromptOptions {
            files,
            directories: !files,
            multiple: false,
            prompt: Some(text(cx, "Select Path", "选择路径").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver.await;
            let _ = this.update_in(cx, |page, window, cx| {
                if let Some(dialog) = page.dialog.as_mut().filter(|dialog| dialog.input == input) {
                    match result {
                        Ok(Ok(Some(paths))) => {
                            if let Some(path) = paths.first() {
                                input.update(cx, |input, cx| {
                                    input.set_value(path.to_string_lossy().into_owned(), window, cx)
                                });
                                dialog.error = None;
                            }
                        }
                        Ok(Err(_)) => {
                            dialog.error = Some(text(
                                cx,
                                "Could not open the path chooser.",
                                "无法打开路径选择器。",
                            ))
                        }
                        _ => {}
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn finish_path_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(dialog), Some(project)) = (self.dialog.as_ref(), self.project.as_ref()) else {
            return;
        };
        let input = dialog.input.read(cx).value();
        let (path, kind) = match mapping_path(project, input.trim()) {
            Some(path) => path,
            None => {
                self.path_error(
                    text(
                        cx,
                        "Select an existing local file or directory.",
                        "请选择存在的本地文件或目录。",
                    ),
                    cx,
                );
                return;
            }
        };
        if self.paths().any(|stored| {
            Some(stored) != dialog.original.as_ref() && same_path(Path::new(stored), &path)
        }) {
            self.path_error(
                text(
                    cx,
                    "A mapping already exists for this path.",
                    "此路径已有映射。",
                ),
                cx,
            );
            return;
        }
        let Some(path) = path.to_str().map(str::to_owned) else {
            self.path_error(
                text(
                    cx,
                    "The path must be valid Unicode.",
                    "路径必须是有效的 Unicode 文本。",
                ),
                cx,
            );
            return;
        };
        let original = self.dialog.take().and_then(|dialog| dialog.original);
        if let Some(original) = original {
            if let Some(mut mapping) = self.draft.paths.remove(&original) {
                mapping.kind = kind;
                self.draft.paths.insert(path.clone(), mapping);
            } else {
                self.unconfigured.remove(&original);
                self.unconfigured.insert(path.clone(), kind);
            }
        } else if let Some(language) = self.draft.resolve(project, Path::new(&path)) {
            self.draft.paths.insert(
                path.clone(),
                PathMapping {
                    kind,
                    language: language.id,
                },
            );
        } else {
            self.unconfigured.insert(path.clone(), kind);
        }
        self.selected.clear();
        self.selected.insert(path.clone());
        self.anchor = Some(path);
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn path_error(&mut self, message: &'static str, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog.as_mut() {
            dialog.error = Some(message);
        }
        cx.notify();
    }

    fn change(&mut self, change: Change, cx: &mut Context<Self>) {
        self.popup = None;
        if change.targets().any(|target| {
            self.kind(target) == MappingKind::Directory
                && self
                    .draft
                    .paths
                    .keys()
                    .any(|path| strict_child(path, target))
        }) {
            self.confirm = Some(change);
        } else {
            self.apply_change(change, false);
        }
        cx.notify();
    }

    fn apply_change(&mut self, change: Change, override_children: bool) {
        if override_children {
            let keep = |path: &str| {
                change.targets().any(|target| target == path)
                    || !change.targets().any(|parent| strict_child(path, parent))
            };
            self.draft.paths.retain(|path, _| keep(path));
            self.unconfigured.retain(|path, _| keep(path));
        }
        match change {
            Change::Remove(paths) => {
                for path in paths {
                    self.draft.paths.remove(&path);
                    self.unconfigured.remove(&path);
                }
                self.selected.clear();
                self.anchor = None;
            }
            Change::SetLanguage { path, language } => {
                let kind = self.kind(&path);
                if let Some(language) = language {
                    self.unconfigured.remove(&path);
                    self.draft
                        .paths
                        .insert(path, PathMapping { kind, language });
                } else {
                    self.draft.paths.remove(&path);
                    self.unconfigured.insert(path, kind);
                }
            }
        }
    }

    fn select_path(&mut self, path: String, event: &ClickEvent) {
        let modifiers = event.modifiers();
        if modifiers.shift
            && let Some(anchor) = self.anchor.as_ref()
        {
            let languages = self
                .registry
                .as_ref()
                .filter(|_| self.sort_language)
                .map_or_else(Vec::new, |registry| registry.descriptors());
            let paths = self.sorted_paths(&languages);
            if let (Some(start), Some(end)) = (
                paths.iter().position(|item| *item == anchor),
                paths.iter().position(|item| **item == path),
            ) {
                self.selected = paths[start.min(end)..=start.max(end)]
                    .iter()
                    .map(|path| (*path).clone())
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
        self.anchor = Some(path);
    }

    fn sorted_paths(&self, languages: &[LanguageDescriptor]) -> Vec<&String> {
        let mut paths: Vec<_> = self.paths().collect();
        if self.sort_language {
            paths.sort_unstable_by(|a, b| {
                let language = |path: &str| {
                    self.language(Some(path))
                        .map(|id| language_name(languages, id))
                };
                language(a).cmp(&language(b)).then_with(|| a.cmp(b))
            });
        } else {
            paths.sort_unstable();
        }
        if self.descending {
            paths.reverse();
        }
        paths
    }
}

fn mapping_path(project: &Project, input: &str) -> Option<(PathBuf, MappingKind)> {
    if input.is_empty() || input.chars().any(char::is_control) {
        return None;
    }
    let input = Path::new(input);
    let absolute = if input.is_absolute() {
        input.to_path_buf()
    } else {
        if input.has_root() || matches!(input.components().next(), Some(Component::Prefix(_))) {
            return None;
        }
        project.root()?.join(input)
    };
    let mut normalized = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::CurDir => {}
            _ => normalized.push(part.as_os_str()),
        }
    }
    let metadata = std::fs::metadata(&normalized).ok()?;
    let kind = if metadata.is_dir() {
        MappingKind::Directory
    } else if metadata.is_file() {
        MappingKind::File
    } else {
        return None;
    };
    Some((normalized, kind))
}

fn strict_child(path: &str, parent: &str) -> bool {
    let (path, parent) = (Path::new(path), Path::new(parent));
    path_is_within(path, parent) && !same_path(path, parent)
}

fn path_for_display(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.to_owned()
    }
}

fn language_name<'a>(languages: &'a [LanguageDescriptor], id: &'a str) -> &'a str {
    languages
        .iter()
        .find(|language| language.id == id)
        .map_or(id, |language| language.name.as_str())
}

impl OwnedPageState for TemplateDataPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = SETTINGS_PREFIX;
    const CONTENT_WIDTH: Option<f32> = Some(WIDTH);
    const RELOAD_ON_SETTINGS_CHANGE: bool = true;

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        self.dialog
            .iter()
            .map(|dialog| dialog.input.clone())
            .collect()
    }

    fn is_dirty(&self, _cx: &App) -> bool {
        self.saved != self.draft
    }

    fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        if self.is_dirty(cx) {
            vec![(
                MAPPINGS_KEY.into(),
                SettingScope::Project,
                json!(self.draft),
            )]
        } else {
            Vec::new()
        }
    }

    fn mark_saved(&mut self, _cx: &App) {
        self.saved.clone_from(&self.draft);
    }

    fn discard(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.saved = self
            .project
            .as_ref()
            .map_or_else(TemplateDataMappings::default, |project| {
                TemplateDataMappings::load(project.settings_service())
            });
        self.draft.clone_from(&self.saved);
        self.dialog = None;
        self.popup = None;
        self.confirm = None;
        self.unconfigured.clear();
        self.selected.clear();
        self.anchor = None;
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let mut languages = self
            .registry
            .as_ref()
            .map_or_else(Vec::new, |registry| registry.descriptors());
        languages.sort_unstable_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        let label = self
            .language(None)
            .map_or(text(cx, "<None>", "<无>"), |id| {
                language_name(&languages, id)
            });
        let brand = current_product_brand(cx)
            .map_or_else(|| "KeyIDE".to_owned(), |brand| brand.display_name);
        let caption = text(cx,
            "Template data languages are the underlying languages in template files like those of FreeMarker/Velocity frameworks. To change template data language settings {0} uses for a file, a directory, or the entire project, add its path if necessary and then select a language from the drop-down list.",
            "模板数据语言是 FreeMarker/Velocity 等框架模板文件的底层语言。要更改 {0} 对文件、目录或整个项目使用的模板数据语言设置，请按需添加路径，然后从下拉列表中选择语言。",
        ).replace("{0}", &brand);
        div()
            .id(id("page"))
            .test_support()
            .relative()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                let editing =
                    page.dialog.is_some() || page.popup.is_some() || page.confirm.is_some();
                match event.keystroke.key.as_str() {
                    "escape" if editing => {
                        page.confirm = None;
                        page.popup = None;
                        page.dialog = None;
                        page.focus.focus(window, cx);
                        cx.notify();
                    }
                    "insert"
                        if !editing && event.keystroke.modifiers.alt && page.project.is_some() =>
                    {
                        page.begin_path_edit(None, window, cx);
                    }
                    "delete" if !editing && !page.selected.is_empty() => {
                        page.change(Change::Remove(page.selected.clone()), cx);
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(widgets::label_box(
                id("project-label"),
                text(cx, "Project Language:", "项目语言:"),
                0.,
                0.,
                COMBO_X,
                28.,
                s,
                s.text,
                widgets::TEXT_SIZE,
            ))
            .child(widgets::combo_at_compact(
                id("project-language"),
                label.to_owned(),
                COMBO_X,
                0.,
                MENU_WIDTH,
                self.project.is_some(),
                s,
                cx.listener(|page, _, window, cx| {
                    page.focus.focus(window, cx);
                    page.popup = Some(Popup {
                        path: None,
                        top: widgets::CONTROL_HEIGHT,
                    });
                    cx.notify();
                }),
            ))
            .child(self.render_table(&languages, s, cx))
            .child(
                div()
                    .id(id("caption"))
                    .test_support()
                    .absolute()
                    .top(px(TABLE_TOP + TABLE_HEIGHT + 5.))
                    .w_full()
                    .text_size(px(widgets::SMALL_TEXT_SIZE))
                    .line_height(px(widgets::SMALL_LINE_HEIGHT))
                    .text_color(s.text_secondary)
                    .child(caption),
            )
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
                .child(self.render_menu(popup, languages, s, cx))
            })
            .when_some(self.dialog.as_ref(), |this, dialog| {
                this.child(self.render_dialog(dialog, s, cx))
            })
            .when(self.confirm.is_some(), |this| {
                this.child(self.render_confirm(s, cx))
            })
            .into_any_element()
    }
}

impl TemplateDataPage {
    fn render_table(
        &self,
        languages: &[LanguageDescriptor],
        s: &Settings,
        cx: &Context<Self>,
    ) -> AnyElement {
        let width = WIDTH - 2.;
        let height = TABLE_HEIGHT - BODY_TOP - 2.;
        let paths = self.sorted_paths(languages);
        let tools = vec![
            widgets::icon_button(
                id("add"),
                text(cx, "Add", "添加"),
                widgets::PLUS_SVG,
                1.,
                0.,
                24.,
                24.,
                14.,
                self.project.is_some(),
                s,
                cx.listener(|page, _, window, cx| page.begin_path_edit(None, window, cx)),
            ),
            widgets::icon_button(
                id("remove"),
                text(cx, "Remove", "移除"),
                widgets::MINUS_SVG,
                27.,
                0.,
                24.,
                24.,
                14.,
                !self.selected.is_empty(),
                s,
                cx.listener(|page, _, _, cx| {
                    page.change(Change::Remove(page.selected.clone()), cx)
                }),
            ),
            widgets::icon_button(
                id("edit"),
                text(cx, "Edit", "编辑"),
                widgets::PENCIL_SVG,
                53.,
                0.,
                24.,
                24.,
                14.,
                self.selected.len() == 1,
                s,
                cx.listener(|page, _, window, cx| {
                    page.begin_path_edit(page.selected.first().cloned(), window, cx)
                }),
            ),
        ];
        let header = [
            (false, "path", text(cx, "Path", "路径"), PATH_WIDTH),
            (
                true,
                "language",
                text(cx, "Language", "语言"),
                width - PATH_WIDTH,
            ),
        ]
        .into_iter()
        .map(|(language, name, label, width)| {
            div()
                .id(id(&format!("sort-{name}")))
                .test_support()
                .aria_label(label)
                .w(px(width))
                .h_full()
                .px(px(8.))
                .flex()
                .items_center()
                .when(!language, |this| this.border_r_1().border_color(s.border))
                .cursor_pointer()
                .child(label)
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.descending = page.sort_language == language && !page.descending;
                    page.sort_language = language;
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();
        let body = if paths.is_empty() {
            widgets::empty_state_at(
                id("empty"),
                text(cx, "New Mapping (Alt+Insert)", "新建映射 (Alt+Insert)"),
                0.,
                BODY_TOP,
                width,
                height,
                s,
            )
        } else {
            let rows = paths.into_iter().enumerate().map(|(index, path)| {
                let rendered_path = SharedString::from(path_for_display(path));
                let language = self.language(Some(path));
                let default = self
                    .project
                    .as_ref()
                    .filter(|_| language.is_none())
                    .and_then(|project| filename_default(project, Path::new(path)));
                let label = SharedString::from(match default {
                    Some(language) => language.name,
                    None => language
                        .map_or("", |id| language_name(languages, id))
                        .to_owned(),
                });
                let for_selection = path.clone();
                let for_language = path.clone();
                div()
                    .id(id(&format!("row-{index}")))
                    .test_support()
                    .flex()
                    .items_center()
                    .h(px(ROW))
                    .w_full()
                    .flex_none()
                    .when(self.selected.contains(path), |this| {
                        this.bg(s.row_selected_bg)
                    })
                    .hover(|row| row.bg(s.row_hover_bg))
                    .child(
                        div()
                            .id(id(&format!("path-{index}")))
                            .test_support()
                            .aria_label(rendered_path.clone())
                            .w(px(PATH_WIDTH))
                            .h_full()
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .cursor_pointer()
                            .on_click(cx.listener(move |page, event: &ClickEvent, window, cx| {
                                if event.click_count() == 2 {
                                    page.begin_path_edit(Some(for_selection.clone()), window, cx);
                                } else {
                                    page.focus.focus(window, cx);
                                    page.select_path(for_selection.clone(), event);
                                    cx.notify();
                                }
                            }))
                            .child(rendered_path),
                    )
                    .child(
                        div()
                            .id(id(&format!("language-{index}")))
                            .test_support()
                            .aria_label(label.clone())
                            .flex_1()
                            .h_full()
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .when(language.is_none(), |this| {
                                this.italic().text_color(s.text_secondary)
                            })
                            .on_click(cx.listener(move |page, _, window, cx| {
                                page.focus.focus(window, cx);
                                page.selected.clear();
                                page.selected.insert(for_language.clone());
                                page.anchor = Some(for_language.clone());
                                let top = TABLE_TOP
                                    + BODY_TOP
                                    + (index + 1) as f32 * ROW
                                    + f32::from(page.scroll.offset().y);
                                page.popup = Some(Popup {
                                    path: Some(for_language.clone()),
                                    top,
                                });
                                cx.notify();
                            }))
                            .child(label),
                    )
            });
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(BODY_TOP))
                .h(px(height))
                .child(
                    div()
                        .id(id("table-scroll"))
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
            TABLE_TOP,
            WIDTH,
            TABLE_HEIGHT,
            s,
            vec![
                widgets::toolbar(id("toolbar"), 0., 0., width, HEADER_TOP, s, tools),
                widgets::table_header(
                    id("header"),
                    0.,
                    HEADER_TOP,
                    width,
                    BODY_TOP - HEADER_TOP,
                    s,
                    header,
                ),
                body,
            ],
        )
    }

    fn render_menu(
        &self,
        popup: &Popup,
        languages: Vec<LanguageDescriptor>,
        s: &Settings,
        cx: &Context<Self>,
    ) -> AnyElement {
        let matched = self.language(popup.path.as_deref());
        let items = std::iter::once(MenuItem {
            id: id("choice-none"),
            label: text(cx, "<None>", "<无>").into(),
            selected: matched.is_none(),
        })
        .chain(languages.iter().map(|language| MenuItem {
            id: id(&format!("choice-{}", language.id)),
            label: language.name.clone(),
            selected: matched == Some(language.id.as_str()),
        }))
        .collect::<Vec<_>>();
        let full_height = ROW * items.len() as f32 + 10.;
        let height = full_height.min(HEIGHT - 10.);
        let top = popup.top.clamp(0., HEIGHT - height);
        let x = if popup.path.is_some() {
            PATH_WIDTH
        } else {
            COMBO_X
        };
        let weak = cx.weak_entity();
        div()
            .id(id("menu-scroll"))
            .absolute()
            .left(px(x))
            .top(px(top))
            .w(px(MENU_WIDTH))
            .h(px(height))
            .overflow_y_scroll()
            .occlude()
            .child(
                div()
                    .relative()
                    .h(px(full_height))
                    .child(widgets::popup_menu(
                        id("menu"),
                        items,
                        0.,
                        0.,
                        MENU_WIDTH,
                        s,
                        move |index, _, cx| {
                            let _ = weak.update(cx, |page, cx| {
                                let Some(popup) = page.popup.take() else {
                                    return;
                                };
                                let language = index
                                    .checked_sub(1)
                                    .map(|index| languages[index].id.clone());
                                if let Some(path) = popup.path {
                                    if page.language(Some(&path)) != language.as_deref() {
                                        page.change(Change::SetLanguage { path, language }, cx);
                                    }
                                } else {
                                    page.draft.project_language = language;
                                }
                                cx.notify();
                            });
                        },
                    )),
            )
            .into_any_element()
    }

    fn render_dialog(&self, dialog: &PathDialog, s: &Settings, cx: &Context<Self>) -> AnyElement {
        let (width, height) = (454., 173.);
        let title = if dialog.original.is_some() {
            text(cx, "Edit Mapping Path", "编辑映射路径")
        } else {
            text(cx, "Add File or Directory", "添加文件或目录")
        };
        let mut children = vec![
            widgets::input_box(
                id("path-input"),
                &dialog.input,
                text(cx, "Path", "路径"),
                16.,
                41.,
                width - 32.,
                28.,
                true,
                s,
            ),
            widgets::outline_button_at(
                id("browse-file"),
                text(cx, "File…", "文件…"),
                16.,
                75.,
                80.,
                true,
                s,
                cx.listener(|page, _, window, cx| page.browse(true, window, cx)),
            ),
            widgets::outline_button_at(
                id("browse-folder"),
                text(cx, "Directory…", "目录…"),
                104.,
                75.,
                96.,
                true,
                s,
                cx.listener(|page, _, window, cx| page.browse(false, window, cx)),
            ),
        ];
        children.extend(widgets::dialog_footer(
            width,
            height,
            dialog.error,
            DialogButtonSpec::new(id("dialog-ok"), text(cx, "OK", "确定"), true, true),
            DialogButtonSpec::new(id("dialog-cancel"), text(cx, "Cancel", "取消"), true, false),
            s,
            cx.listener(|page, _, window, cx| page.finish_path_edit(window, cx)),
            cx.listener(|page, _, window, cx| {
                page.dialog = None;
                page.focus.focus(window, cx);
                cx.notify();
            }),
        ));
        widgets::dialog_shell(
            id("dialog-layer"),
            id("dialog"),
            WIDTH,
            HEIGHT,
            (WIDTH - width) * 0.5,
            110.,
            width,
            height,
            Some(title),
            s,
            |_, _, _| {},
            children,
        )
    }

    fn render_confirm(&self, s: &Settings, cx: &Context<Self>) -> AnyElement {
        let (width, height) = (459., 151.);
        let mut children = vec![div().id(id("override-message")).test_support().absolute().left(px(16.)).right(px(16.)).top(px(43.))
            .text_size(px(widgets::TEXT_SIZE)).line_height(px(widgets::TEXT_LINE_HEIGHT)).child(text(cx,
                "There are template data languages specified for the subdirectories. Override them?", "子目录已指定模板数据语言。是否覆盖？")).into_any_element()];
        children.extend(widgets::dialog_footer(
            width,
            height,
            None,
            DialogButtonSpec::new(id("override-yes"), text(cx, "Override", "覆盖"), true, true),
            DialogButtonSpec::new(
                id("override-cancel"),
                text(cx, "Cancel", "取消"),
                true,
                false,
            ),
            s,
            cx.listener(|page, _, _, cx| page.finish_confirmation(Some(true), cx)),
            cx.listener(|page, _, _, cx| page.finish_confirmation(None, cx)),
        ));
        children.push(widgets::outline_button_at(
            id("override-no"),
            text(cx, "Do Not Override", "不覆盖"),
            100.,
            height - 16. - widgets::CONTROL_HEIGHT,
            125.,
            true,
            s,
            cx.listener(|page, _, _, cx| page.finish_confirmation(Some(false), cx)),
        ));
        widgets::dialog_shell(
            id("override-layer"),
            id("override-dialog"),
            WIDTH,
            HEIGHT,
            (WIDTH - width) * 0.5,
            130.,
            width,
            height,
            Some(text(
                cx,
                "Override Subdirectory Template Data Languages",
                "覆盖子目录模板数据语言",
            )),
            s,
            |_, _, _| {},
            children,
        )
    }

    fn finish_confirmation(&mut self, override_children: Option<bool>, cx: &mut Context<Self>) {
        if let Some(change) = self.confirm.take()
            && let Some(override_children) = override_children
        {
            self.apply_change(change, override_children);
        }
        cx.notify();
    }
}
