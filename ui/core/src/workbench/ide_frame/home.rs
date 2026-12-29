use std::rc::Rc;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, AnyElement, App, Context, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, SharedString, StatefulInteractiveElement as _, Styled as _,
    WeakEntity, Window, div, px, relative, rgb,
};

use super::{FrameAction, FrameHome, Workspace};
use crate::design::{IdeTheme, appearance, current_icon, current_ui_font};
use crate::host::host_application;

pub(crate) mod projects;
pub(crate) mod tools;

pub(crate) use projects::record_recent;

// Client pixels at 100% scale. The left island takes 26% of the space between the stripes.
const HEADER: Pixels = px(40.);
const PROJECT_ACTION_HEIGHT: Pixels = px(34.);
const PROJECT_ROW_HEIGHT: Pixels = px(72.);
const QUICK_ACTION_HEIGHT: Pixels = px(48.);

const PLUG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="M3.5 5.5h3v-2h4v9h-4v-2h-3zm7-1 3 0m-3 7 3 0M3.5 8H1" fill="none" stroke="currentColor" stroke-linejoin="round" stroke-linecap="round"/></svg>"#;
const KEYBOARD: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect x="1.5" y="2.5" width="13" height="11" rx="1.5" fill="none" stroke="currentColor"/><path d="M4 6h.1m2.6 0h.1m2.5 0h.1M12 6h.1M4 8.5h.1m2.6 0h.1m2.5 0h.1M12 8.5h.1M5 11h6" stroke="currentColor" stroke-linecap="round"/></svg>"#;
const MOON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="M13.5 10.3A5.8 5.8 0 0 1 5.7 2.5a6 6 0 1 0 7.8 7.8Z" fill="none" stroke="currentColor" stroke-linejoin="round"/></svg>"#;
const OPEN_FOLDER: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M2 4a1 1 0 0 1 1-1h4l1.5 2H13a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1Z" fill="none" stroke="currentColor" stroke-linejoin="round"/></svg>"#;
const BRANCH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><g fill="none" stroke="currentColor" stroke-linecap="round"><circle cx="4.5" cy="4" r="1.8"/><circle cx="11" cy="6.5" r="1.8"/><path d="M4.5 6v8m6.5-5.5c0 1.8-2.3 2.5-3.8 2.5H4.5"/></g></svg>"#;
const HOME_WINDOW: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><g fill="none" stroke="currentColor" stroke-linecap="round"><rect x="1.5" y="2.5" width="13" height="11" rx="2"/><path d="M2 6h12M4.3 4.3h.2m1.8 0h.2"/></g></svg>"#;

pub(super) use tools::restore_standalone_drafts;

type HomeCommand = fn(&mut Workspace, &mut Window, &mut Context<Workspace>);

pub(super) struct HomeView {
    projects: projects::HomeProjects,
    tools: tools::HomeTools,
    show_projects: bool,
}

impl HomeView {
    pub(super) fn new(state: FrameHome, window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let application = host_application(cx);
        let projects =
            projects::HomeProjects::new(application.as_ref(), state.recent_project, window, cx);
        projects
            .search
            .update(cx, |input, cx| input.focus(window, cx));
        Self {
            projects,
            tools: tools::HomeTools::default(),
            show_projects: true,
        }
    }
}

pub(super) fn title(cx: &App) -> String {
    crate::host::current_product_brand(cx)
        .map(|brand| brand.home_title)
        .unwrap_or_else(|| "Home".to_string())
}

fn drawable(icon: &str, edge: Pixels, color: Hsla, cx: &App) -> Icon {
    let bytes = current_icon(cx, icon);
    Icon::default()
        .data(bytes.as_ref())
        .size(edge)
        .text_color(color)
}

fn glyph(asset: &[u8], color: Hsla) -> Icon {
    Icon::default().data(asset).size(px(16.)).text_color(color)
}

fn control_label(icon: Icon, label: impl Into<SharedString>, gap: Pixels) -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .gap(gap)
        .text_size(px(13.))
        .child(icon)
        .child(label.into())
}

fn theme_caption<'a>(name: &'a str, brand: &str) -> &'a str {
    name.strip_prefix(brand)
        .and_then(|suffix| suffix.strip_prefix(' '))
        .unwrap_or(name)
}

fn ui_text(cx: &App, bundle: &str, key: &str, fallback: &str) -> gpui_kit::SharedString {
    crate::host::host_application(cx)
        .and_then(|application| application.i18n().text_in_bundle(Some(bundle), key))
        .unwrap_or_else(|| fallback.to_string())
        .into()
}

fn home_text(cx: &App, key: &str, fallback: &str) -> gpui_kit::SharedString {
    crate::host::host_application(cx)
        .and_then(|application| application.i18n().text(key))
        .unwrap_or_else(|| fallback.to_string())
        .into()
}

fn tint(theme: &IdeTheme, alpha: f32) -> Hsla {
    let color: Hsla = if theme.mode.is_dark() {
        rgb(0xffffff)
    } else {
        rgb(0x000000)
    }
    .into();
    color.opacity(alpha)
}

fn button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    theme: &IdeTheme,
) -> Button {
    Button::new(id)
        .accessibility_label(label)
        .ghost()
        .border_0()
        .shadow_none()
        .gap(px(10.))
        .text_size(px(13.))
        .font_weight(FontWeight::NORMAL)
        .text_color(theme.active.settings.text)
}

fn small_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<String>,
    theme: &IdeTheme,
) -> Button {
    button(id, label.into(), theme)
        .p_0()
        .size(px(28.))
        .rounded(px(6.))
}

fn menu_command(
    workspace: &WeakEntity<Workspace>,
    label: impl Into<String>,
    command: HomeCommand,
) -> PopupMenuItem {
    let workspace = workspace.clone();
    PopupMenuItem::new(label.into()).on_click(move |_, window, cx| {
        let _ = workspace.update(cx, |frame, cx| command(frame, window, cx));
    })
}

fn open_folder(frame: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    frame.dispatch_host_action(FrameAction::OpenFolder, window, cx);
}

pub(super) fn plugins(_: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    crate::settings::ui::open_at(window, cx, Some("plugins"), None);
}

fn toggle_projects(frame: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>) {
    if let Some(home) = &mut frame.home {
        home.show_projects = !home.show_projects;
        cx.notify();
    }
}

fn focus_projects(frame: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    if let Some(home) = &mut frame.home {
        home.show_projects = true;
        home.projects
            .search
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }
}

fn warn(window: &mut Window, cx: &mut App, error: String) {
    crate::notifications::warning(
        window,
        cx,
        keyide_platform::notifications::WORKSPACE_GROUP,
        error,
    );
}

fn keymap_choice(id: &str, window: &mut Window, cx: &mut App) {
    let Some(app) = host_application(cx) else {
        return;
    };
    let result = (|| {
        let mut saved =
            crate::settings::schema::load_keymap_settings(&app).map_err(|e| e.to_string())?;
        saved.scheme = Some(id.to_string());
        crate::settings::schema::save_keymap_settings(&app, &saved).map_err(|e| e.to_string())?;
        let mut failures = crate::actions::keymap::apply_saved_keymap_settings(&app);
        failures.extend(crate::actions::keymap::install(cx));
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("; "))
        }
    })();
    match result {
        Ok(()) => cx.refresh_windows(),
        Err(error) => warn(window, cx, error),
    }
}

fn project_actions(theme: &IdeTheme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let icon = theme.active.settings.icon;
    let task_button = |id: &'static str, title: gpui_kit::SharedString| {
        button(id, title, theme)
            .w_full()
            .h(PROJECT_ACTION_HEIGHT)
            .px(px(16.))
            .justify_start()
            .rounded(px(8.))
            .bg(tint(theme, 0.07))
    };
    let workspace = cx.weak_entity();
    let open_label = ui_text(
        cx,
        "messages.ActionsBundle",
        "action.Tabbed.WelcomeScreen.OpenProject.text",
        "Open",
    );
    let new_label = ui_text(
        cx,
        "messages.NonModalWelcomeScreenBundle",
        "action.NonModalWelcomeScreen.LeftTabActions.New.Action.text",
        "New",
    );
    let clone_label = ui_text(
        cx,
        "messages.ActionsBundle",
        "Vcs.VcsClone.Tabbed.Welcome.NonModal.text",
        "Clone Repository",
    );
    let new_project_label = home_text(cx, "keyide.home.new_project", "New Project…");
    let new_markdown_label = home_text(cx, "keyide.home.new_markdown", "New Markdown File…");
    div()
        .flex_none()
        .flex()
        .flex_col()
        .px(px(20.))
        .pt(px(8.))
        .pb(px(25.))
        .gap(px(8.))
        .border_b_1()
        .border_color(tint(theme, 0.1))
        .child(
            task_button("home-open-folder", open_label.clone())
                .child(control_label(glyph(OPEN_FOLDER, icon), open_label, px(12.)).w_full())
                .on_click(cx.listener(|frame, _, window, cx| open_folder(frame, window, cx))),
        )
        .child(
            task_button("home-new", new_label.clone())
                .child(
                    control_label(
                        Icon::new(IconName::Plus).size(px(16.)).text_color(icon),
                        new_label,
                        px(12.),
                    )
                    .w_full()
                    .child(div().ml_auto().child(drawable(
                        "chevronDown",
                        px(12.),
                        icon,
                        cx,
                    ))),
                )
                .dropdown_menu(move |menu, _, _| {
                    menu.item(menu_command(
                        &workspace,
                        new_project_label.to_string(),
                        projects::new_project,
                    ))
                    .item(menu_command(
                        &workspace,
                        new_markdown_label.to_string(),
                        tools::new_markdown,
                    ))
                }),
        )
        .child(
            task_button("home-clone", clone_label.clone())
                .child(control_label(glyph(BRANCH, icon), clone_label, px(12.)).w_full())
                .on_click(cx.listener(|frame, _, window, cx| {
                    projects::clone_repository(frame, window, cx);
                })),
        )
}

fn recent_row(
    index: usize,
    project: &projects::RecentProject,
    theme: &IdeTheme,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let path = Rc::new(project.path.clone());
    let path_text: SharedString = project.path.to_string_lossy().into_owned().into();
    let name = project.name.clone();
    let branch = project.branch.clone();
    let initial = name
        .chars()
        .next()
        .map(|ch| ch.to_uppercase().to_string())
        .unwrap_or_default();
    let icon = theme.active.settings.icon;
    let muted = theme.active.settings.text_secondary;
    let row_id: gpui_kit::ElementId = if index == 0 {
        "home-reopen-project".into()
    } else {
        ("home-reopen-project", index).into()
    };
    let open = {
        let path = path.clone();
        button(row_id, name.clone(), theme)
            .flex_1()
            .min_w_0()
            .h_full()
            .pl(px(10.))
            .pr_0()
            .pt(px(9.))
            .on_click(
                cx.listener(move |frame, _, window, cx| frame.switch_folder(&path, window, cx)),
            )
            .child(
                div()
                    .size_full()
                    .flex()
                    .items_start()
                    .gap(px(12.))
                    .text_size(px(13.))
                    .child(
                        div()
                            .flex_none()
                            .size(px(20.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(5.))
                            .bg(theme.active.title_bar.avatar_start)
                            .text_color(rgb(0xffffff))
                            .text_size(px(12.))
                            .child(initial),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .items_start()
                            .line_height(px(20.))
                            .child(div().w_full().truncate().child(name))
                            .child(
                                div()
                                    .w_full()
                                    .text_size(px(12.))
                                    .text_color(muted)
                                    .truncate()
                                    .child(path_text),
                            )
                            .when_some(branch.clone(), |details, branch| {
                                details.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .min_w_0()
                                        .text_size(px(12.))
                                        .text_color(muted)
                                        .child(glyph(BRANCH, muted).size(px(14.)))
                                        .child(div().truncate().child(branch)),
                                )
                            }),
                    ),
            )
    };
    let workspace = cx.weak_entity();
    let branch_template = home_text(cx, "keyide.home.branch", "Branch: {0}").to_string();
    let copy_branch_label =
        home_text(cx, "keyide.home.copy_branch", "Copy Branch Name").to_string();
    let copy_project_path_label =
        home_text(cx, "keyide.home.copy_project_path", "Copy Project Path").to_string();
    let open_project_label = home_text(cx, "keyide.home.open_project", "Open Project…").to_string();
    let copy_path_label = home_text(cx, "keyide.home.copy_path", "Copy Path").to_string();
    let remove_recent_label = home_text(
        cx,
        "keyide.home.remove_recent",
        "Remove from Recent Projects",
    )
    .to_string();
    let branch_menu = branch.map(|branch| {
        let clipboard_path = path.clone();
        let branch_template = branch_template.clone();
        small_button(("home-recent-vcs", index), "Version Control", theme)
            .child(glyph(BRANCH, icon))
            .dropdown_menu(move |menu, _, _| {
                let branch = branch.clone();
                let path = clipboard_path.clone();
                let copy_project_path_label = copy_project_path_label.clone();
                menu.label(branch_template.replace("{0}", &branch))
                    .item(PopupMenuItem::new(copy_branch_label.clone()).on_click(
                        move |_, _, cx| {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                branch.to_string(),
                            ));
                        },
                    ))
                    .item(
                        PopupMenuItem::new(copy_project_path_label).on_click(move |_, _, cx| {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                path.to_string_lossy().into_owned(),
                            ));
                        }),
                    )
            })
    });
    let more = small_button(("home-recent-more", index), "Project Actions", theme)
        .child(drawable("moreVertical", px(16.), icon, cx))
        .dropdown_menu(move |menu, _, _| {
            let open = path.clone();
            let copy = path.clone();
            let remove = path.clone();
            let open_workspace = workspace.clone();
            let remove_workspace = workspace.clone();
            menu.item(PopupMenuItem::new(open_project_label.clone()).on_click(
                move |_, window, cx| {
                    let _ = open_workspace
                        .update(cx, |frame, cx| frame.switch_folder(&open, window, cx));
                },
            ))
            .item(
                PopupMenuItem::new(copy_path_label.clone()).on_click(move |_, _, cx| {
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                        copy.to_string_lossy().into_owned(),
                    ));
                }),
            )
            .separator()
            .item(
                PopupMenuItem::new(remove_recent_label.clone()).on_click(move |_, _, cx| {
                    let _ = remove_workspace
                        .update(cx, |frame, cx| projects::remove_recent(frame, &remove, cx));
                }),
            )
        });
    div()
        .flex_none()
        .flex()
        .items_center()
        .w_full()
        .h(PROJECT_ROW_HEIGHT)
        .pr(px(9.))
        .rounded(px(4.))
        .when(index == 0, |row| {
            row.bg(theme.active.header.tab_selected_bg_focused)
        })
        .child(open)
        .when_some(branch_menu, |row, branch_menu| row.child(branch_menu))
        .child(more)
}

fn project_panel(
    home: &HomeView,
    theme: &IdeTheme,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let icon = theme.active.settings.icon;
    let mut rows = div()
        .id("home-project-results")
        .test_support()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .px(px(12.))
        .pt(px(10.))
        .gap(px(4.));
    let mut count = 0;
    for (index, project) in home.projects.matching(cx).enumerate() {
        rows = rows.child(recent_row(index, project, theme, cx));
        count += 1;
    }
    if count == 0 {
        let label = if home.projects.search.read(cx).value().trim().is_empty() {
            ui_text(
                cx,
                "messages.NonModalWelcomeScreenBundle",
                "welcome.screen.no.recent.projects",
                "No recent projects",
            )
        } else {
            home_text(cx, "keyide.home.no_match", "No matching projects")
        };
        rows = rows.child(
            div()
                .px_2()
                .py_3()
                .text_color(theme.active.settings.text_secondary)
                .child(label),
        );
    }
    let projects_title = ui_text(
        cx,
        "messages.NonModalWelcomeScreenBundle",
        "welcome.screen.project.view.title",
        "Projects and Files",
    );
    let search_projects_label = home_text(cx, "keyide.home.search_projects", "Search Projects");
    let open_file_label = home_text(cx, "keyide.home.open_file", "Open File…");
    let projects_options_label = home_text(
        cx,
        "keyide.home.projects_options",
        "Projects and Files Options",
    );
    let open_project_label = home_text(cx, "keyide.home.open_project", "Open Project…");
    let clone_repository_label = home_text(cx, "keyide.home.clone_repository", "Clone Repository…");
    let hide_projects_label = home_text(cx, "keyide.home.hide_projects", "Hide Projects and Files");
    let hide_projects_menu_label = hide_projects_label.to_string();
    let workspace = cx.weak_entity();
    let more_workspace = workspace.clone();
    div()
        .id("home-projects-panel")
        .test_support()
        .w(relative(0.26))
        .min_w(px(216.))
        .flex_none()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(theme.active.chrome.island_radius)
        .bg(theme.active.header.panel_background)
        .child(
            div()
                .h(HEADER)
                .flex_none()
                .flex()
                .items_center()
                .justify_between()
                .pl(px(8.))
                .pr(px(4.))
                .border_b_1()
                .border_color(tint(theme, 0.055))
                .child(
                    button("home-projects-mode", projects_title.clone(), theme)
                        .px(px(4.))
                        .gap(px(5.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(div().text_size(px(13.)).child(projects_title))
                        .child(drawable("chevronDown", px(12.), icon, cx))
                        .dropdown_menu(move |menu, _, _| {
                            menu.item(menu_command(
                                &workspace,
                                search_projects_label.to_string(),
                                focus_projects,
                            ))
                            .item(menu_command(
                                &workspace,
                                open_file_label.to_string(),
                                tools::open_file,
                            ))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(
                            small_button(
                                "home-projects-more",
                                projects_options_label.clone(),
                                theme,
                            )
                            .child(drawable("moreVertical", px(16.), icon, cx))
                            .dropdown_menu(move |menu, _, _| {
                                menu.item(menu_command(
                                    &more_workspace,
                                    open_project_label.to_string(),
                                    open_folder,
                                ))
                                .item(menu_command(
                                    &more_workspace,
                                    clone_repository_label.to_string(),
                                    projects::clone_repository,
                                ))
                                .separator()
                                .item(menu_command(
                                    &more_workspace,
                                    hide_projects_menu_label.clone(),
                                    toggle_projects,
                                ))
                            }),
                        )
                        .child(
                            small_button("home-projects-hide", hide_projects_label.clone(), theme)
                                .child(Icon::new(IconName::Minus).size(px(16.)).text_color(icon))
                                .on_click(cx.listener(|frame, _, window, cx| {
                                    toggle_projects(frame, window, cx)
                                })),
                        ),
                ),
        )
        .child(project_actions(theme, cx))
        .child(
            div()
                .id("home-project-search")
                .test_support()
                .h(px(43.))
                .flex_none()
                .flex()
                .items_center()
                .px(px(14.))
                .border_b_1()
                .border_color(tint(theme, 0.1))
                .child(
                    Input::new(&home.projects.search)
                        .aria_label(ui_text(
                            cx,
                            "messages.IdeBundle",
                            "welcome.screen.search.projects.empty.text",
                            "Search projects",
                        ))
                        .appearance(false)
                        .focus_bordered(false)
                        .w_full()
                        .text_size(px(13.))
                        .text_color(theme.active.settings.text)
                        .prefix(drawable("search@20x20", px(16.), icon, cx)),
                ),
        )
        .child(rows)
}

fn quick_actions(theme: &IdeTheme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let icon = theme.active.settings.icon;
    let markdown_label = ui_text(
        cx,
        "messages.KeyideBundle",
        "keyide.home.new_markdown_file",
        "New Markdown File",
    );
    let open_file_label = ui_text(
        cx,
        "messages.KeyideBundle",
        "keyide.home.open_file",
        "Open File",
    );
    let terminal_label = ui_text(
        cx,
        "messages.KeyideBundle",
        "keyide.home.open_terminal",
        "Open Terminal",
    );
    let action = |id, label: gpui_kit::SharedString, icon: Icon, command: HomeCommand| {
        button(id, label.clone(), theme)
            .flex_none()
            .h(QUICK_ACTION_HEIGHT)
            .px(px(16.))
            .rounded(px(9.))
            .bg(tint(theme, 0.07))
            .child(control_label(icon, label, px(12.)))
            .on_click(cx.listener(move |frame, _, window, cx| command(frame, window, cx)))
    };
    div()
        .id("home-quick-actions")
        .test_support()
        .flex()
        .items_center()
        .justify_center()
        .flex_wrap()
        .gap(px(16.))
        .child(action(
            "home-new-markdown",
            markdown_label,
            drawable("markdown", px(16.), theme.active.settings.link, cx),
            tools::new_markdown,
        ))
        .child(action(
            "home-open-file",
            open_file_label,
            glyph(OPEN_FOLDER, icon),
            tools::open_file,
        ))
        .child(action(
            "home-open-terminal",
            terminal_label,
            drawable("terminal@20x20", px(16.), icon, cx),
            tools::toggle_terminal,
        ))
}

fn footer(theme: &IdeTheme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let icon = theme.active.settings.icon;
    let plugins_label = ui_text(
        cx,
        "messages.IdeBundle",
        "welcome.screen.plugins.title",
        "Plugins",
    );
    let theme_prefix = ui_text(
        cx,
        "messages.NonModalWelcomeScreenBundle",
        "welcome.screen.right.tab.theme.switch.prefix",
        "Theme: ",
    );
    let keymap_prefix = ui_text(
        cx,
        "messages.NonModalWelcomeScreenBundle",
        "welcome.screen.right.tab.keymap.switch.prefix",
        "Keymap: ",
    );
    let keymap_settings_label = home_text(cx, "keyide.home.keymap_settings", "Keymap Settings…");
    let settings_button = |id, label| {
        button(id, label, theme)
            .h(px(28.))
            .px(px(6.))
            .gap(px(6.))
            .rounded(px(6.))
    };
    let theme_name = theme.name.clone();
    let brand = crate::host::current_product_brand(cx)
        .map(|brand| brand.display_name)
        .unwrap_or_default();
    let keymap = host_application(cx).map(|app| app.keymap());
    let active_keymap = keymap.as_ref().map(|service| service.active_scheme_id());
    let keymap_name = keymap
        .as_ref()
        .zip(active_keymap.as_ref())
        .and_then(|(service, active)| {
            service.scheme(active).map(|scheme| {
                if scheme.id == keyide_platform::keymap::DEFAULT_KEYMAP_SCHEME_ID
                    && let Some(name) = crate::host::current_product_brand(cx)
                        .and_then(|brand| brand.home_default_keymap)
                {
                    name.to_string()
                } else {
                    scheme.name
                }
            })
        })
        .unwrap_or_default();
    div()
        .id("home-shortcuts-footer")
        .test_support()
        .flex_none()
        .h(px(70.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(24.))
        .child(
            settings_button("home-plugins", plugins_label.to_string())
                .child(control_label(glyph(PLUG, icon), plugins_label, px(5.)))
                .on_click(cx.listener(|frame, _, window, cx| plugins(frame, window, cx))),
        )
        .child(
            settings_button("home-theme", theme_name.to_string())
                .child(
                    control_label(
                        glyph(MOON, icon),
                        format!("{}{}", theme_prefix, theme_caption(&theme_name, &brand)),
                        px(5.),
                    )
                    .child(drawable("chevronDown", px(12.), icon, cx)),
                )
                .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, cx| {
                    appearance::available_themes(cx)
                        .into_iter()
                        .fold(menu, |menu, (name, _)| {
                            let checked = name == theme_name;
                            menu.item(
                                PopupMenuItem::new(theme_caption(&name, &brand).to_string())
                                    .checked(checked)
                                    .on_click(move |_, window, cx| {
                                        if let Some(app) = host_application(cx)
                                            && let Err(error) =
                                                appearance::set_theme(&app, &name, cx)
                                        {
                                            warn(window, cx, error);
                                        }
                                    }),
                            )
                        })
                }),
        )
        .child(
            settings_button("home-keymap", keymap_name.to_string())
                .child(
                    control_label(
                        glyph(KEYBOARD, icon),
                        format!("{}{}", keymap_prefix, keymap_name),
                        px(5.),
                    )
                    .child(drawable("chevronDown", px(12.), icon, cx)),
                )
                .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
                    let mut menu = menu;
                    if let Some(service) = &keymap {
                        for scheme in service.schemes() {
                            let checked = active_keymap.as_ref() == Some(&scheme.id);
                            let name =
                                if scheme.id == keyide_platform::keymap::DEFAULT_KEYMAP_SCHEME_ID {
                                    keymap_name.clone()
                                } else {
                                    scheme.name
                                };
                            menu = menu.item(PopupMenuItem::new(name).checked(checked).on_click(
                                move |_, window, cx| {
                                    keymap_choice(&scheme.id, window, cx);
                                },
                            ));
                        }
                    }
                    menu.separator().item(
                        PopupMenuItem::new(keymap_settings_label.to_string()).on_click(
                            |_, window, cx| {
                                crate::settings::ui::open_at(window, cx, Some("keymap"), None);
                            },
                        ),
                    )
                }),
        )
}

fn stripe(theme: &IdeTheme) -> gpui_kit::Div {
    div()
        .w(theme.active.stripe.width)
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
}

fn stripe_icon(
    id: &str,
    title: &str,
    name: &str,
    selected: bool,
    theme: &IdeTheme,
    cx: &App,
) -> Button {
    let stripe = &theme.active.stripe;
    button(SharedString::from(id.to_string()), title.to_string(), theme)
        .p_0()
        .size(stripe.highlight_size)
        .rounded(stripe.highlight_radius)
        .when(selected, |b| b.bg(stripe.focused_bg))
        .child(drawable(
            name,
            stripe.icon_size,
            if selected {
                stripe.icon_selected
            } else {
                stripe.icon
            },
            cx,
        ))
}

pub(super) fn render(home: &HomeView, theme: &IdeTheme, cx: &mut Context<Workspace>) -> AnyElement {
    let chrome = &theme.active.chrome;
    let center =
        div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(home.tools.editor(cx).unwrap_or_else(|| {
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .pt(px(14.))
                    .pr(px(10.))
                    .child(quick_actions(theme, cx))
                    .into_any_element()
            }));
    let terminal = home.tools.terminal();
    let notifications = home.tools.notifications();
    let workspace = cx.weak_entity();
    let more_tools_label = home_text(cx, "keyide.home.more_tools", "More Tool Windows");
    let projects_and_files_label =
        home_text(cx, "keyide.home.projects_and_files", "Projects and Files");
    let projects_and_files_menu_label = projects_and_files_label.to_string();
    let terminal_label = home_text(cx, "keyide.home.terminal", "Terminal");
    let terminal_menu_label = terminal_label.to_string();
    let notifications_label = home_text(cx, "keyide.home.notifications", "Notifications");
    let notifications_menu_label = notifications_label.to_string();
    let left = stripe(theme)
        .pt(px(4.))
        .pb(px(3.))
        .gap(px(8.))
        .child(
            stripe_icon(
                "home-projects-tool",
                &projects_and_files_label,
                "project@20x20",
                home.show_projects,
                theme,
                cx,
            )
            .on_click(cx.listener(|frame, _, window, cx| toggle_projects(frame, window, cx))),
        )
        .child(
            small_button("home-tools-menu", more_tools_label.to_string(), theme)
                .child(
                    Icon::new(IconName::Ellipsis)
                        .size(px(20.))
                        .text_color(theme.active.stripe.icon),
                )
                .dropdown_menu(move |menu, _, _| {
                    menu.item(menu_command(
                        &workspace,
                        projects_and_files_menu_label.clone(),
                        toggle_projects,
                    ))
                    .item(menu_command(
                        &workspace,
                        terminal_menu_label.clone(),
                        tools::toggle_terminal,
                    ))
                    .item(menu_command(
                        &workspace,
                        notifications_menu_label.clone(),
                        tools::toggle_notifications,
                    ))
                }),
        )
        .child(div().flex_1())
        .child(
            stripe_icon(
                "home-terminal-tool",
                &terminal_label,
                "terminal@20x20",
                terminal.is_some(),
                theme,
                cx,
            )
            .on_click(
                cx.listener(|frame, _, window, cx| tools::toggle_terminal(frame, window, cx)),
            ),
        );
    let right = stripe(theme)
        .w(theme.active.stripe.width - super::RIGHT_RAIL_WIDTH_ADJUST)
        .pt(px(4.))
        .child(
            stripe_icon(
                "home-notifications-tool",
                &notifications_label,
                "notifications@20x20",
                notifications.is_some(),
                theme,
                cx,
            )
            .on_click(
                cx.listener(|frame, _, window, cx| tools::toggle_notifications(frame, window, cx)),
            ),
        );
    let count = host_application(cx).map_or(0, |app| app.notifications().active_count());
    div()
        .id("workspace-home")
        .test_support()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .font_family(current_ui_font(cx))
        .text_size(px(13.))
        .text_color(theme.active.settings.text)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(left)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .pt(super::DOCK_TOP_INSET)
                        .gap(chrome.island_gap)
                        .when(home.show_projects, |body| {
                            body.child(project_panel(home, theme, cx))
                        })
                        .child(
                            div()
                                .id("home-main-island")
                                .test_support()
                                .relative()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .overflow_hidden()
                                .rounded(chrome.island_radius)
                                .bg(theme.active.header.panel_background)
                                .child(center)
                                .when_some(terminal, |body, terminal| {
                                    body.child(
                                        div()
                                            .h(relative(0.32))
                                            .min_h(px(150.))
                                            .border_t_1()
                                            .border_color(tint(theme, 0.1))
                                            .child(terminal),
                                    )
                                })
                                .child(footer(theme, cx))
                                .when_some(notifications, |body, panel| {
                                    body.child(
                                        div()
                                            .id("home-notifications-panel")
                                            .occlude()
                                            .absolute()
                                            .top_0()
                                            .right_0()
                                            .bottom_0()
                                            .w(px(340.))
                                            .max_w_full()
                                            .border_l_1()
                                            .border_color(tint(theme, 0.1))
                                            .bg(theme.active.header.panel_background)
                                            .child(panel),
                                    )
                                }),
                        ),
                )
                .child(right),
        )
        .child(
            div()
                .h(chrome.status_bar_height)
                .flex_none()
                .flex()
                .items_center()
                .px(px(12.))
                .gap(px(6.))
                .text_size(px(12.))
                .text_color(theme.active.settings.text_secondary)
                .bg(chrome.status_bar_background)
                .child(glyph(HOME_WINDOW, theme.active.settings.link).size(px(14.)))
                .child(title(cx))
                .child(div().flex_1())
                .child(
                    small_button(
                        "home-event-log",
                        home_text(cx, "keyide.home.event_log", "Event Log").to_string(),
                        theme,
                    )
                    .child(
                        div()
                            .relative()
                            .child(drawable(
                                "notifications@20x20",
                                px(16.),
                                theme.active.settings.icon,
                                cx,
                            ))
                            .when(count > 0, |icon| {
                                icon.child(
                                    div()
                                        .absolute()
                                        .right_0()
                                        .top_0()
                                        .size(px(6.))
                                        .rounded_full()
                                        .bg(theme.active.settings.error),
                                )
                            }),
                    )
                    .on_click(cx.listener(|frame, _, window, cx| {
                        tools::toggle_notifications(frame, window, cx)
                    })),
                ),
        )
        .into_any_element()
}
