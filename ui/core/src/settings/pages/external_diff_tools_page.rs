//! IDEA `diff.external`: ExternalDiffSettingsConfigurable and its tool tree/association table.

use crate::api::kit::component::input::{InputEvent, InputState};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use crate::design::Settings;
use keyide_platform::diff::external::{
    EXTERNAL_DIFF_TOOLS_KEY, EXTERNAL_DIFF_TOOLS_PREFIX, ExternalDiffSettings, ExternalTool,
    ExternalToolAssociation, ExternalToolKind, ExternalToolSelection, ExternalToolTest,
};
use keyide_platform::file_types::FileTypeRegistry;
use keyide_platform::serde_json::{Value, to_value};
use keyide_platform::settings::{SettingScope, SettingsService};

use super::owned_page::{OwnedPage, OwnedPageState};
use super::widgets::{self as w, DialogButtonSpec, MenuItem};
use super::{PageInitContext, SettingsPagesHost};

const WIDTH: f32 = 596.;
const HEIGHT: f32 = 546.;
const INDENT: f32 = 24.;
const PANEL_WIDTH: f32 = WIDTH - INDENT;
const ROW: f32 = w::ROW_HEIGHT;
const TREE_Y: f32 = 43.;
const TABLE_Y: f32 = 285.;
const TOOLBAR: f32 = 25.;
const BODY: f32 = 8. * ROW;
const COL: f32 = (PANEL_WIDTH - 2.) / 3.;
const DIALOG_W: f32 = 520.;
const DIALOG_H: f32 = 486.;
const DIALOG_X: f32 = (WIDTH - DIALOG_W) / 2.;
const DIALOG_Y: f32 = (HEIGHT - DIALOG_H) / 2.;
const BUILTIN: &str = "内置";

fn group_label(kind: ExternalToolKind) -> &'static str {
    match kind {
        ExternalToolKind::Diff => "差异工具",
        ExternalToolKind::Merge => "合并工具",
    }
}

fn group_index(kind: ExternalToolKind) -> usize {
    match kind {
        ExternalToolKind::Diff => 0,
        ExternalToolKind::Merge => 1,
    }
}

#[derive(Clone, Copy)]
enum Menu {
    Group,
    FileType(usize),
    Tool(usize, ExternalToolKind),
}

#[derive(Clone, Copy)]
enum Removal {
    Tool(usize),
    Association(usize),
    Referenced,
}

struct ToolEditor {
    id: u64,
    index: Option<usize>,
    kind: ExternalToolKind,
    program: Entity<InputState>,
    name: Entity<InputState>,
    arguments: Entity<InputState>,
    suggested_name: Option<String>,
    trust_exit_code: bool,
    output: String,
    manual_merge_output: Option<String>,
    working: bool,
    error: Option<String>,
    _inputs: Vec<Subscription>,
}

impl ToolEditor {
    fn tool(&self, cx: &App) -> ExternalTool {
        ExternalTool {
            kind: self.kind,
            name: self.name.read(cx).value().to_string(),
            program: self.program.read(cx).value().to_string(),
            arguments: self.arguments.read(cx).value().to_string(),
            trust_exit_code: self.trust_exit_code,
        }
    }
}

pub(super) struct ExternalDiffToolsPage {
    settings: Option<SettingsService>,
    file_types: FileTypeRegistry,
    saved: ExternalDiffSettings,
    draft: ExternalDiffSettings,
    chosen_tool: Option<usize>,
    chosen_row: usize,
    collapsed: [bool; 2],
    associations_scroll: ScrollHandle,
    tree_scroll: ScrollHandle,
    menu: Option<(Menu, f32, f32)>,
    editor: Option<ToolEditor>,
    editor_serial: u64,
    removal: Option<Removal>,
}

pub(super) fn init_page(
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<ExternalDiffToolsPage> {
    OwnedPage::new(cx, |_| {
        let settings = init.settings.clone();
        let saved = settings
            .as_ref()
            .map(ExternalDiffSettings::load)
            .unwrap_or_default();
        let file_types = init
            .application
            .as_ref()
            .and_then(|app| app.services().get::<FileTypeRegistry>())
            .map(|registry| registry.as_ref().clone())
            .unwrap_or_default();
        ExternalDiffToolsPage {
            settings,
            file_types,
            draft: saved.clone(),
            saved,
            chosen_tool: None,
            chosen_row: 0,
            collapsed: [false; 2],
            associations_scroll: ScrollHandle::new(),
            tree_scroll: ScrollHandle::new(),
            menu: None,
            editor: None,
            editor_serial: 0,
            removal: None,
        }
    })
}

impl OwnedPageState for ExternalDiffToolsPage {
    const PAGE_ID: &'static str = "tools.external-diff-tools";
    const KEY_PREFIX: &'static str = EXTERNAL_DIFF_TOOLS_PREFIX;
    const CONTENT_WIDTH: Option<f32> = Some(WIDTH);
    const RELOAD_ON_SETTINGS_CHANGE: bool = true;

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        self.editor.as_ref().map_or_else(Vec::new, |editor| {
            vec![
                editor.program.clone(),
                editor.name.clone(),
                editor.arguments.clone(),
            ]
        })
    }

    fn is_dirty(&self, _cx: &App) -> bool {
        self.draft != self.saved
    }

    fn validate(&self, _cx: &App) -> Result<(), String> {
        self.draft.validate()
    }

    fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        if !self.is_dirty(cx) {
            return Vec::new();
        }
        vec![(
            EXTERNAL_DIFF_TOOLS_KEY.to_string(),
            SettingScope::Application,
            to_value(&self.draft).expect("serialize external diff tool settings"),
        )]
    }

    fn mark_saved(&mut self, _cx: &App) {
        self.saved.clone_from(&self.draft);
    }

    fn discard(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.saved = self
            .settings
            .as_ref()
            .map(ExternalDiffSettings::load)
            .unwrap_or_default();
        self.draft.clone_from(&self.saved);
        self.chosen_tool = None;
        self.chosen_row = 0;
        self.menu = None;
        self.editor = None;
        self.removal = None;
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.weak_entity();
        div()
            .id("settings-tools-external-diff-tools-page")
            .test_support()
            .relative()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .child(w::checkbox_row(
                "external-diff-enable",
                "启用外部工具",
                0.,
                2.,
                self.draft.enabled,
                true,
                s,
                move |_, _, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.draft.enabled = !page.draft.enabled;
                        cx.notify();
                    });
                },
            ))
            .child(self.section_label(
                "external-diff-tools-title",
                "配置外部工具:",
                TREE_Y - 20.,
                s,
            ))
            .child(self.tool_tree(s, cx))
            .child(self.section_label(
                "external-diff-associations-title",
                "配置与文件类型关联的外部差异/合并工具:",
                TABLE_Y - 20.,
                s,
            ))
            .child(self.associations_table(s, cx))
            .children(
                self.editor
                    .as_ref()
                    .map(|editor| self.editor_dialog(editor, s, cx)),
            )
            .children(
                self.removal
                    .map(|removal| self.removal_dialog(removal, s, cx)),
            )
            .children(self.menu.map(|menu| self.render_menu(menu, s, cx)))
            .into_any_element()
    }
}

impl ExternalDiffToolsPage {
    fn section_label(
        &self,
        id: &'static str,
        text: &'static str,
        y: f32,
        s: &Settings,
    ) -> AnyElement {
        w::label_box(
            id,
            text,
            INDENT,
            y,
            PANEL_WIDTH,
            16.,
            s,
            if self.draft.enabled {
                s.text
            } else {
                s.text_disabled
            },
            w::TEXT_SIZE,
        )
    }

    fn tool_tree(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let active = self.draft.enabled;
        let selected = self.chosen_tool;
        let weak = cx.weak_entity();
        let add = w::icon_button(
            "external-diff-add-tool",
            "添加外部工具",
            w::PLUS_SVG,
            0.,
            0.,
            ROW,
            ROW,
            14.,
            active,
            s,
            move |_, window, cx| {
                let _ = weak.update(cx, |page, cx| page.open_editor(None, window, cx));
            },
        );
        let weak = cx.weak_entity();
        let remove = w::icon_button(
            "external-diff-remove-tool",
            "删除外部工具",
            w::MINUS_SVG,
            ROW,
            0.,
            ROW,
            ROW,
            14.,
            active && selected.is_some(),
            s,
            move |_, _, cx| {
                if let Some(index) = selected {
                    let _ = weak.update(cx, |page, cx| {
                        let tool = &page.draft.tools[index];
                        let in_use = page
                            .draft
                            .selections()
                            .any(|selection| selection.get(tool.kind) == Some(tool.name.as_str()));
                        page.removal = Some(if in_use {
                            Removal::Referenced
                        } else {
                            Removal::Tool(index)
                        });
                        cx.notify();
                    });
                }
            },
        );
        let weak = cx.weak_entity();
        let edit = w::icon_button(
            "external-diff-edit-tool",
            "编辑外部工具",
            w::PENCIL_SVG,
            2. * ROW,
            0.,
            ROW,
            ROW,
            16.,
            active && selected.is_some(),
            s,
            move |_, window, cx| {
                let _ = weak.update(cx, |page, cx| page.open_editor(selected, window, cx));
            },
        );

        let rows = PANEL_WIDTH - 2.;
        let fg = if active { s.text } else { s.text_disabled };
        let mut content = Vec::new();
        for kind in ExternalToolKind::ALL {
            if !self.draft.tools.iter().any(|tool| tool.kind == kind) {
                continue;
            }
            let group = group_index(kind);
            let collapsed = self.collapsed[group];
            let weak = cx.weak_entity();
            content.push(w::list_row(
                format!("external-diff-tool-group-{group}"),
                0.,
                content.len() as f32 * ROW,
                rows,
                ROW,
                false,
                active,
                s,
                move |_, _, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.collapsed[group] = !page.collapsed[group];
                        page.chosen_tool = None;
                        cx.notify();
                    });
                },
                vec![w::label_box(
                    format!("external-diff-group-label-{group}"),
                    format!(
                        "{}  {}",
                        if collapsed { "›" } else { "⌄" },
                        group_label(kind)
                    ),
                    8.,
                    0.,
                    rows - 16.,
                    ROW,
                    s,
                    fg,
                    w::TEXT_SIZE,
                )],
            ));
            if collapsed {
                continue;
            }
            for (index, tool) in self
                .draft
                .tools
                .iter()
                .enumerate()
                .filter(|(_, tool)| tool.kind == kind)
            {
                let weak = cx.weak_entity();
                content.push(w::list_row(
                    format!("external-diff-tool-{index}"),
                    0.,
                    content.len() as f32 * ROW,
                    rows,
                    ROW,
                    active && selected == Some(index),
                    active,
                    s,
                    move |event, window, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            page.chosen_tool = Some(index);
                            if event.click_count() >= 2 {
                                page.open_editor(Some(index), window, cx);
                            } else {
                                cx.notify();
                            }
                        });
                    },
                    vec![w::label_box(
                        format!("external-diff-tool-name-{index}"),
                        tool.name.clone(),
                        28.,
                        0.,
                        rows - 36.,
                        ROW,
                        s,
                        fg,
                        w::TEXT_SIZE,
                    )],
                ));
            }
        }
        w::table_box(
            "external-diff-tool-tree",
            INDENT,
            TREE_Y,
            PANEL_WIDTH,
            TOOLBAR + BODY + 2.,
            s,
            vec![
                w::toolbar(
                    "external-diff-tool-toolbar",
                    0.,
                    0.,
                    rows,
                    TOOLBAR,
                    s,
                    vec![add, remove, edit],
                ),
                scroll_rows(
                    "external-diff-tool-scroll",
                    TOOLBAR,
                    content,
                    &self.tree_scroll,
                ),
            ],
        )
    }

    fn available_types(&self, except: Option<usize>) -> Vec<(String, String)> {
        let mut available: Vec<_> = self
            .file_types
            .descriptors()
            .into_iter()
            .filter(|ty| {
                !self
                    .draft
                    .associations
                    .iter()
                    .enumerate()
                    .any(|(index, row)| Some(index + 1) != except && row.file_type == ty.id)
            })
            .map(|ty| (ty.id, ty.name))
            .collect();
        available.sort_unstable_by(|(a_id, a), (b_id, b)| a.cmp(b).then(a_id.cmp(b_id)));
        available
    }

    fn selection(&self, row: usize) -> &ExternalToolSelection {
        if row == 0 {
            &self.draft.default_tools
        } else {
            &self.draft.associations[row - 1].tools
        }
    }

    fn selection_mut(&mut self, row: usize) -> &mut ExternalToolSelection {
        if row == 0 {
            &mut self.draft.default_tools
        } else {
            &mut self.draft.associations[row - 1].tools
        }
    }

    fn associations_table(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let active = self.draft.enabled;
        let next_type = active
            .then(|| self.available_types(None))
            .and_then(|types| types.into_iter().next())
            .map(|(id, _)| id);
        let weak = cx.weak_entity();
        let add = w::icon_button(
            "external-diff-add-association",
            "添加文件类型关联",
            w::PLUS_SVG,
            0.,
            0.,
            ROW,
            ROW,
            14.,
            next_type.is_some(),
            s,
            move |_, _, cx| {
                if let Some(file_type) = next_type.clone() {
                    let _ = weak.update(cx, |page, cx| {
                        page.draft.associations.push(ExternalToolAssociation {
                            file_type,
                            tools: ExternalToolSelection::default(),
                        });
                        page.chosen_row = page.draft.associations.len();
                        cx.notify();
                    });
                }
            },
        );
        let chosen = self.chosen_row;
        let weak = cx.weak_entity();
        let remove = w::icon_button(
            "external-diff-remove-association",
            "删除文件类型关联",
            w::MINUS_SVG,
            ROW,
            0.,
            ROW,
            ROW,
            14.,
            active && chosen != 0,
            s,
            move |_, _, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.removal = Some(Removal::Association(chosen - 1));
                    cx.notify();
                });
            },
        );
        let color = if active { s.text } else { s.text_disabled };
        let header = ["文件类型", "差异工具", "合并工具"]
            .into_iter()
            .enumerate()
            .map(|(col, text)| {
                w::label_box(
                    format!("external-diff-column-{col}"),
                    text,
                    col as f32 * COL + 8.,
                    0.,
                    COL - 8.,
                    ROW,
                    s,
                    color,
                    w::TEXT_SIZE,
                )
            })
            .collect();
        let mut content = Vec::new();
        for row in 0..=self.draft.associations.len() {
            let file_type = row
                .checked_sub(1)
                .map(|index| &self.draft.associations[index]);
            let default_label = div()
                .px(px(8.))
                .font_weight(crate::api::kit::FontWeight::SEMIBOLD)
                .text_size(px(w::TEXT_SIZE))
                .text_color(color)
                .child("默认")
                .into_any_element();
            let mut columns = vec![match file_type {
                None => default_label,
                Some(association) => {
                    let file_label = self
                        .file_types
                        .descriptor(&association.file_type)
                        .map(|ty| ty.name)
                        .unwrap_or_else(|| format!("{} (未知)", association.file_type));
                    association_cell(row, 0, file_label, Menu::FileType(row), active, s, cx)
                }
            }];
            columns.extend(ExternalToolKind::ALL.into_iter().map(|kind| {
                association_cell(
                    row,
                    group_index(kind) + 1,
                    self.selection(row).get(kind).unwrap_or(BUILTIN).to_string(),
                    Menu::Tool(row, kind),
                    active,
                    s,
                    cx,
                )
            }));
            let weak = cx.weak_entity();
            content.push(w::list_row(
                format!("external-diff-association-{row}"),
                0.,
                row as f32 * ROW,
                PANEL_WIDTH - 2.,
                ROW,
                active && chosen == row && row != 0,
                active,
                s,
                move |_, _, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.chosen_row = row;
                        cx.notify();
                    });
                },
                columns,
            ));
        }
        w::table_box(
            "external-diff-associations",
            INDENT,
            TABLE_Y,
            PANEL_WIDTH,
            TOOLBAR + ROW + BODY + 2.,
            s,
            vec![
                w::toolbar(
                    "external-diff-association-toolbar",
                    0.,
                    0.,
                    PANEL_WIDTH - 2.,
                    TOOLBAR,
                    s,
                    vec![add, remove],
                ),
                w::table_header(
                    "external-diff-association-header",
                    0.,
                    TOOLBAR,
                    PANEL_WIDTH - 2.,
                    ROW,
                    s,
                    header,
                ),
                scroll_rows(
                    "external-diff-association-scroll",
                    TOOLBAR + ROW,
                    content,
                    &self.associations_scroll,
                ),
            ],
        )
    }

    fn open_editor(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let tool = index.map(|index| self.draft.tools[index].clone());
        let kind = tool
            .as_ref()
            .map_or(ExternalToolKind::Diff, |tool| tool.kind);
        let trust_exit_code = tool.as_ref().is_some_and(|tool| tool.trust_exit_code);
        let (program, name, arguments) = tool.map_or_else(
            || {
                (
                    String::new(),
                    String::new(),
                    kind.default_arguments().into(),
                )
            },
            |tool| (tool.program, tool.name, tool.arguments),
        );
        let program = cx.new(|cx| InputState::new(window, cx).default_value(program));
        let name = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let arguments = cx.new(|cx| InputState::new(window, cx).default_value(arguments));
        let mut inputs: Vec<_> = [&name, &arguments]
            .into_iter()
            .map(|input| {
                cx.subscribe(input, |page, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        if let Some(editor) = &mut page.editor {
                            editor.error = None;
                        }
                        cx.notify();
                    }
                })
            })
            .collect();
        inputs.push(cx.subscribe_in(
            &program,
            window,
            |page, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change)
                    && let Some(editor) = &mut page.editor
                {
                    editor.error = None;
                    if let Some(previous) = &editor.suggested_name {
                        if editor.name.read(cx).value().as_ref() == previous {
                            let suggestion =
                                guess_tool_name(editor.program.read(cx).value().as_ref());
                            editor.name.update(cx, |input, cx| {
                                input.set_value(suggestion.clone(), window, cx)
                            });
                            editor.suggested_name = Some(suggestion);
                        } else {
                            editor.suggested_name = None;
                        }
                    }
                    cx.notify();
                }
            },
        ));
        window.focus(&program.read(cx).focus_handle(cx), cx);
        self.editor_serial = self.editor_serial.wrapping_add(1);
        self.editor = Some(ToolEditor {
            id: self.editor_serial,
            index,
            kind,
            program,
            name,
            arguments,
            trust_exit_code,
            suggested_name: index.is_none().then(String::new),
            output: String::new(),
            manual_merge_output: None,
            working: false,
            error: None,
            _inputs: inputs,
        });
        cx.notify();
    }

    fn save_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let tool = editor.tool(cx);
        let validity = tool.validate().and_then(|()| {
            if self.draft.tools.iter().enumerate().any(|(index, other)| {
                Some(index) != editor.index && other.kind == tool.kind && other.name == tool.name
            }) {
                Err(format!(
                    "{}中已存在名为“{}”的工具",
                    group_label(tool.kind),
                    tool.name
                ))
            } else {
                Ok(())
            }
        });
        if let Err(error) = validity {
            editor.error = Some(error);
            cx.notify();
            return;
        }
        if let Some(index) = editor.index {
            let old = std::mem::replace(&mut self.draft.tools[index], tool);
            if old.name != self.draft.tools[index].name {
                let name = self.draft.tools[index].name.clone();
                for selection in self.draft.selections_mut() {
                    if selection.get(old.kind) == Some(old.name.as_str()) {
                        selection.set(old.kind, Some(name.clone()));
                    }
                }
            }
            self.chosen_tool = Some(index);
        } else {
            self.collapsed[group_index(tool.kind)] = false;
            self.chosen_tool = Some(self.draft.tools.len());
            self.draft.tools.push(tool);
        }
        self.close_editor(window, cx);
    }

    fn close_editor(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.editor = None;
        cx.notify();
    }

    fn browse_program(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.editor else { return };
        let id = editor.id;
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择外部程序".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(result) = receiver.await {
                let _ = this.update_in(cx, |page, window, cx| {
                    let Some(editor) = page.editor.as_mut().filter(|editor| editor.id == id) else {
                        return;
                    };
                    match result {
                        Ok(Some(paths)) => {
                            if let Some(path) = paths.first() {
                                let value = path.to_string_lossy();
                                editor.program.update(cx, |input, cx| {
                                    input.set_value(value.as_ref(), window, cx)
                                });
                            }
                        }
                        Ok(None) => {}
                        Err(error) => editor.error = Some(error.to_string()),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn run_test(&mut self, test: ExternalToolTest, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let tool = editor.tool(cx);
        let needs_confirmation = tool.kind == ExternalToolKind::Merge && !tool.trust_exit_code;
        let id = editor.id;
        editor.working = true;
        editor.output.clear();
        editor.manual_merge_output = None;
        editor.error = None;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { test.run(&tool) })
                .await;
            let _ = this.update(cx, |page, cx| {
                let Some(editor) = page.editor.as_mut().filter(|editor| editor.id == id) else {
                    return;
                };
                editor.working = false;
                match result {
                    Ok(result) => {
                        editor.output = format!(
                            "{}\n{}{}\n进程已终止: {}",
                            result.command,
                            String::from_utf8_lossy(&result.stdout),
                            String::from_utf8_lossy(&result.stderr),
                            result.status
                        );
                        if let Some(output) = result.merge_output {
                            let output = String::from_utf8_lossy(&output);
                            if needs_confirmation {
                                editor.manual_merge_output = Some(output.into_owned());
                            } else {
                                editor.output.push_str("\n合并结果:\n");
                                editor.output.push_str(&output);
                            }
                        } else if editor.kind == ExternalToolKind::Merge {
                            editor.output.push_str("\n已取消合并冲突解决。");
                        }
                    }
                    Err(error) => editor.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn editor_dialog(
        &self,
        editor: &ToolEditor,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut children = Vec::new();
        let x = 109.;
        let wide = DIALOG_W - x - 16.;
        if editor.index.is_none() {
            children.push(w::label_box(
                "external-diff-group-title",
                "工具组",
                16.,
                42.,
                92.,
                28.,
                s,
                s.text,
                w::TEXT_SIZE,
            ));
            let weak = cx.weak_entity();
            children.push(w::combo_at_compact(
                "external-diff-editor-group",
                group_label(editor.kind),
                x,
                42.,
                wide,
                !editor.working,
                s,
                move |_, _, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.menu = Some((Menu::Group, DIALOG_X + x, DIALOG_Y + 70.));
                        cx.notify();
                    });
                },
            ));
        }
        for (id, label, input, y, width) in [
            (
                "external-diff-program",
                "程序路径",
                &editor.program,
                76.,
                wide - 40.,
            ),
            ("external-diff-name", "工具名称", &editor.name, 110., wide),
            (
                "external-diff-arguments",
                "参数模式",
                &editor.arguments,
                144.,
                wide,
            ),
        ] {
            let y = if editor.index.is_some() { y - 34. } else { y };
            children.push(w::label_box(
                format!("{id}-label"),
                label,
                16.,
                y,
                92.,
                28.,
                s,
                s.text,
                w::TEXT_SIZE,
            ));
            children.push(w::input_box(
                id,
                input,
                label,
                x,
                y,
                width,
                28.,
                !editor.working,
                s,
            ));
        }
        let weak = cx.weak_entity();
        children.push(w::outline_button_at(
            "external-diff-browse",
            "…",
            DIALOG_W - 52.,
            if editor.index.is_some() { 42. } else { 76. },
            36.,
            !editor.working,
            s,
            move |_, window, cx| {
                let _ = weak.update(cx, |page, cx| page.browse_program(window, cx));
            },
        ));
        let merge = editor.kind == ExternalToolKind::Merge;
        let mut y = if editor.index.is_some() { 145. } else { 179. };
        if merge {
            let weak = cx.weak_entity();
            children.push(w::checkbox_row(
                "external-diff-trust-exit-code",
                "信任进程退出代码",
                x,
                y,
                editor.trust_exit_code,
                !editor.working,
                s,
                move |_, _, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if let Some(editor) = &mut page.editor {
                            editor.trust_exit_code = !editor.trust_exit_code;
                            cx.notify();
                        }
                    });
                },
            ));
            y += 24.;
        }
        for text in [
            Some("不同工具使用不同参数，请按正确顺序指定参数:"),
            Some("%1 — 左侧 (本地更改)   %2 — 右侧 (服务器内容)"),
            Some("%3 — 基础 (无本地更改的当前版本)"),
            merge.then_some("%4 — 输出 (合并结果)"),
        ]
        .into_iter()
        .flatten()
        {
            children.push(w::secondary_label(
                format!("external-diff-parameter-help-{y}"),
                text,
                x,
                y,
                wide,
                16.,
                s,
            ));
            y += 16.;
        }
        let tests = if merge {
            &[("merge", "测试合并", 84.)][..]
        } else {
            &[
                ("diff", "测试差异", 84.),
                ("three-way", "测试三方差异", 108.),
            ][..]
        };
        let mut button_x = 16.;
        for &(id, text, width) in tests {
            let weak = cx.weak_entity();
            children.push(w::outline_button_at(
                format!("external-diff-test-{id}"),
                text,
                button_x,
                y + 6.,
                width,
                !editor.working,
                s,
                move |_, _, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.run_test(
                            match id {
                                "merge" => ExternalToolTest::Merge,
                                "three-way" => ExternalToolTest::ThreeSideDiff,
                                _ => ExternalToolTest::Diff,
                            },
                            cx,
                        )
                    });
                },
            ));
            button_x += width + 8.;
        }
        if editor.manual_merge_output.is_some() {
            for (accept, id, text) in [(true, "resolve", "标记为已解决"), (false, "revert", "还原")]
            {
                let weak = cx.weak_entity();
                children.push(w::outline_button_at(
                    format!("external-diff-test-{id}"),
                    text,
                    button_x,
                    y + 6.,
                    110.,
                    true,
                    s,
                    move |_, _, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            if let Some(editor) = &mut page.editor
                                && let Some(output) = editor.manual_merge_output.take()
                            {
                                if accept {
                                    editor.output.push_str("\n合并结果:\n");
                                    editor.output.push_str(&output);
                                } else {
                                    editor.output.push_str("\n已取消合并冲突解决。");
                                }
                                cx.notify();
                            }
                        });
                    },
                ));
                button_x += 118.;
            }
        }
        let output_y = y + 42.;
        children.push(
            div()
                .id("external-diff-test-output")
                .test_support()
                .absolute()
                .left(px(16.))
                .top(px(output_y))
                .w(px(DIALOG_W - 32.))
                .h(px(DIALOG_H - output_y - 70.))
                .border_1()
                .border_color(s.border)
                .bg(s.input_bg)
                .overflow_y_scroll()
                .p(px(6.))
                .text_color(s.text)
                .text_size(px(w::SMALL_TEXT_SIZE))
                .child(if editor.working {
                    "正在运行…".into()
                } else {
                    editor.output.clone()
                })
                .into_any_element(),
        );
        let weak = cx.weak_entity();
        let cancel = close_editor(cx);
        children.extend(w::dialog_footer(
            DIALOG_W,
            DIALOG_H,
            editor.error.as_deref(),
            DialogButtonSpec::new("external-diff-editor-ok", "确定", !editor.working, true),
            DialogButtonSpec::new("external-diff-editor-cancel", "取消", true, false),
            s,
            move |_, window, cx| {
                let _ = weak.update(cx, |page, cx| page.save_editor(window, cx));
            },
            cancel,
        ));
        w::dialog_shell(
            "external-diff-editor-layer",
            "external-diff-editor",
            WIDTH,
            HEIGHT,
            DIALOG_X,
            DIALOG_Y,
            DIALOG_W,
            DIALOG_H,
            Some(if editor.index.is_some() {
                "编辑外部工具"
            } else {
                "添加外部工具"
            }),
            s,
            close_editor(cx),
            children,
        )
    }

    fn removal_dialog(&self, removal: Removal, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let referenced = matches!(removal, Removal::Referenced);
        let message = if referenced {
            "该工具已被使用。请先移除表中的关联配置。"
        } else {
            "确定要删除此条目吗?"
        };
        let width = 408.;
        let height = 140.;
        let mut children = vec![w::label_box(
            "external-diff-remove-message",
            message,
            16.,
            46.,
            width - 32.,
            20.,
            s,
            s.text,
            w::TEXT_SIZE,
        )];
        let weak = cx.weak_entity();
        let accept = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |page, cx| {
                match removal {
                    Removal::Tool(index) => {
                        page.draft.tools.remove(index);
                        page.chosen_tool = None;
                    }
                    Removal::Association(index) => {
                        page.draft.associations.remove(index);
                        page.chosen_row = 0;
                    }
                    Removal::Referenced => {}
                }
                page.removal = None;
                cx.notify();
            });
        };
        let dismiss = || {
            let weak = cx.weak_entity();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |page, cx| {
                    page.removal = None;
                    cx.notify();
                });
            }
        };
        if referenced {
            children.push(w::primary_button_at(
                "external-diff-remove-ok",
                "确定",
                width - 88.,
                height - 44.,
                72.,
                true,
                s,
                accept,
            ));
        } else {
            children.extend(w::dialog_footer(
                width,
                height,
                None,
                DialogButtonSpec::new("external-diff-remove-ok", "确定", true, true),
                DialogButtonSpec::new("external-diff-remove-cancel", "取消", true, false),
                s,
                accept,
                dismiss(),
            ));
        }
        w::dialog_shell(
            "external-diff-remove-layer",
            "external-diff-remove-dialog",
            WIDTH,
            HEIGHT,
            (WIDTH - width) / 2.,
            (HEIGHT - height) / 2.,
            width,
            height,
            Some(if referenced {
                "无法删除选定的工具"
            } else {
                "删除外部差异工具"
            }),
            s,
            dismiss(),
            children,
        )
    }

    fn render_menu(
        &self,
        (menu, x, y): (Menu, f32, f32),
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (options, current, width) = match menu {
            Menu::Group => (
                ExternalToolKind::ALL
                    .into_iter()
                    .map(|kind| (None, group_label(kind).to_string()))
                    .collect::<Vec<_>>(),
                self.editor.as_ref().map(|editor| group_index(editor.kind)),
                180.,
            ),
            Menu::FileType(row) => {
                let current = &self.draft.associations[row - 1].file_type;
                let available = self.available_types(Some(row));
                let index = available.iter().position(|(id, _)| id == current);
                (
                    available
                        .into_iter()
                        .map(|(id, name)| (Some(id), name))
                        .collect(),
                    index,
                    COL,
                )
            }
            Menu::Tool(row, kind) => {
                let mut options = vec![(None, BUILTIN.to_string())];
                options.extend(
                    self.draft
                        .tools
                        .iter()
                        .filter(|tool| tool.kind == kind)
                        .map(|tool| (Some(tool.name.clone()), tool.name.clone())),
                );
                let current = self.selection(row).get(kind);
                let index = options.iter().position(|(id, _)| id.as_deref() == current);
                (options, index, COL)
            }
        };
        let items = options
            .iter()
            .enumerate()
            .map(|(index, (_, label))| MenuItem {
                id: format!("external-diff-option-{index}"),
                label: label.clone(),
                selected: Some(index) == current,
            })
            .collect::<Vec<_>>();
        let full_height = (items.len() as f32 * ROW) + 10.;
        let height = full_height.min(218.);
        let weak = cx.weak_entity();
        let popup = w::popup_menu(
            "external-diff-options",
            items,
            0.,
            0.,
            width,
            s,
            move |index, window, cx| {
                let selected = options[index].0.clone();
                let _ = weak.update(cx, |page, cx| {
                    match menu {
                        Menu::Group => {
                            if let Some(editor) = &mut page.editor {
                                let kind = ExternalToolKind::ALL[index];
                                if editor.kind != kind {
                                    editor.kind = kind;
                                    editor.trust_exit_code = false;
                                    editor.output.clear();
                                    editor.manual_merge_output = None;
                                    editor.arguments.update(cx, |input, cx| {
                                        input.set_value(kind.default_arguments(), window, cx)
                                    });
                                }
                            }
                        }
                        Menu::FileType(row) => {
                            page.draft.associations[row - 1].file_type =
                                selected.expect("file type option");
                        }
                        Menu::Tool(row, kind) => page.selection_mut(row).set(kind, selected),
                    }
                    page.menu = None;
                    cx.notify();
                });
            },
        );
        let weak = cx.weak_entity();
        div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .w_full()
            .h_full()
            .child(w::popup_backdrop(
                "external-diff-options-backdrop",
                WIDTH,
                HEIGHT,
                move |_, _, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.menu = None;
                        cx.notify();
                    });
                },
            ))
            .child(
                div()
                    .id("external-diff-options-scroll")
                    .absolute()
                    .top(px(y.min(HEIGHT - height)))
                    .left(px(x))
                    .w(px(width))
                    .h(px(height))
                    .overflow_y_scroll()
                    .occlude()
                    .child(div().relative().h(px(full_height)).child(popup)),
            )
            .into_any_element()
    }
}

fn close_editor(
    cx: &Context<ExternalDiffToolsPage>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let weak = cx.weak_entity();
    move |_, window, cx| {
        let _ = weak.update(cx, |page, cx| page.close_editor(window, cx));
    }
}

fn guess_tool_name(program: &str) -> String {
    let mut name = program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .chars();
    name.next()
        .map(|first| first.to_uppercase().chain(name).collect())
        .unwrap_or_default()
}

fn scroll_rows(
    id: &'static str,
    top: f32,
    rows: Vec<AnyElement>,
    scroll: &ScrollHandle,
) -> AnyElement {
    let height = rows.len() as f32 * ROW;
    div()
        .absolute()
        .top(px(top))
        .left(px(0.))
        .right(px(0.))
        .h(px(BODY))
        .child(
            div()
                .id(id)
                .size_full()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .child(div().relative().h(px(height)).children(rows)),
        )
        .when(height > BODY, |panel| {
            panel.child(
                crate::api::kit::component::scroll::Scrollbar::vertical(scroll)
                    .viewport_from_layout(),
            )
        })
        .into_any_element()
}

fn association_cell(
    row: usize,
    col: usize,
    text: String,
    menu: Menu,
    enabled: bool,
    s: &Settings,
    cx: &Context<ExternalDiffToolsPage>,
) -> AnyElement {
    let weak = cx.weak_entity();
    div()
        .id(format!("external-diff-cell-{row}-{col}"))
        .test_support()
        .aria_label(text.clone())
        .absolute()
        .left(px(col as f32 * COL))
        .top(px(0.))
        .h(px(ROW))
        .w(px(COL))
        .px(px(8.))
        .flex()
        .items_center()
        .justify_between()
        .text_size(px(w::TEXT_SIZE))
        .text_color(if enabled { s.text } else { s.text_disabled })
        .child(div().overflow_hidden().whitespace_nowrap().child(text))
        .child(if enabled { "⌄" } else { "" })
        .when(enabled, |cell| {
            cell.cursor_pointer()
                .hover(|cell| cell.bg(s.row_hover_bg))
                .on_click(move |_, _, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.chosen_row = row;
                        let top = TABLE_Y
                            + TOOLBAR
                            + (row + 2) as f32 * ROW
                            + f32::from(page.associations_scroll.offset().y);
                        page.menu = Some((menu, INDENT + col as f32 * COL, top));
                        cx.notify();
                    });
                })
        })
        .into_any_element()
}
