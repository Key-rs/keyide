//! 设置对话框（P6.2）：CLion Islands 风格模态设置页，消费 `SETTINGS_PAGE_EP` 并内置
//! 运行配置 / 调试适配器 / 测试命令三个可编辑页面。保存走各 Runtime / Project settings。

mod drafts;
mod pages;
mod render;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Icon, WindowExt as _};
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, Entity, Hsla, ParentElement as _, Pixels,
    Styled as _, Subscription, Window,
};
use keyide_platform::application::Project;

use crate::debug::DEBUG_ADAPTER_KEY;
use crate::run::RUN_CONFIGURATIONS_KEY;
use crate::test_runtime::TEST_COMMAND_KEY;
use drafts::{DebugDraft, RunDraft, TestDraft};

const TESTS_ICON: &[u8] = br###"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#CED0D6" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zm3.1 4.6-3.7 4.2a.75.75 0 0 1-1.1 0L4.9 8.7a.75.75 0 1 1 1.1-1l.9.9 3.1-3.6a.75.75 0 0 1 1.1 1.1z"/></svg>"###;
const PLUGIN_ICON: &[u8] = include_bytes!("../assets/icons/settings@20x20_dark.svg");
const RUN_ICON: &[u8] = include_bytes!("../assets/icons/run_dark.svg");
const DEBUG_ICON: &[u8] = include_bytes!("../assets/icons/debug_dark.svg");

#[derive(Clone, Copy)]
pub(super) enum PageIcon {
    Run,
    Debug,
    Tests,
    Plugin,
}

pub(super) fn page_icon(icon: PageIcon, size: Pixels, color: Hsla) -> Icon {
    let data = match icon {
        PageIcon::Run => RUN_ICON,
        PageIcon::Debug => DEBUG_ICON,
        PageIcon::Tests => TESTS_ICON,
        PageIcon::Plugin => PLUGIN_ICON,
    };
    Icon::default().data(data).size(size).text_color(color)
}

#[derive(Clone)]
pub(super) struct PageEntry {
    pub id: String,
    pub title: String,
    pub section: &'static str,
    pub icon: PageIcon,
    pub keywords: Vec<String>,
    pub plugin: Option<&'static str>,
}

pub(super) fn builtin_pages() -> Vec<PageEntry> {
    vec![
        PageEntry {
            id: "run".into(),
            title: "运行配置".into(),
            section: "构建、执行与部署",
            icon: PageIcon::Run,
            keywords: vec!["run".into(), "运行".into(), "配置".into(), "python".into()],
            plugin: None,
        },
        PageEntry {
            id: "debug".into(),
            title: "调试适配器".into(),
            section: "构建、执行与部署",
            icon: PageIcon::Debug,
            keywords: vec!["debug".into(), "调试".into(), "dap".into(), "gdb".into()],
            plugin: None,
        },
        PageEntry {
            id: "test".into(),
            title: "测试命令".into(),
            section: "构建、执行与部署",
            icon: PageIcon::Tests,
            keywords: vec!["test".into(), "测试".into(), "unittest".into()],
            plugin: None,
        },
    ]
}

pub struct SettingsView {
    project: Option<Project>,
    #[allow(dead_code)]
    pub(super) root: Option<PathBuf>,
    search: Entity<InputState>,
    active_page: String,
    pages: Vec<PageEntry>,
    run: RunDraft,
    debug: DebugDraft,
    test: TestDraft,
    message: Option<String>,
    message_is_error: bool,
    _subscriptions: Vec<Subscription>,
}

impl SettingsView {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let application = crate::kernel::application(cx);
        let project = crate::kernel::project(cx).cloned();
        let root = project
            .as_ref()
            .and_then(|project| project.root().map(Path::to_path_buf));
        let mut pages = builtin_pages();
        if let Some(application) = application {
            for entry in crate::settings_pages::pages(application) {
                pages.push(PageEntry {
                    id: format!("plugin:{}", entry.value.id),
                    title: entry.value.title.to_string(),
                    section: "插件设置",
                    icon: PageIcon::Plugin,
                    keywords: vec![entry.value.id.to_string(), entry.value.title.to_string()],
                    plugin: Some(entry.plugin.0),
                });
            }
        }
        let active_page = pages
            .first()
            .map(|page| page.id.clone())
            .unwrap_or_default();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("搜索设置"));
        let run = RunDraft::new(window, cx, project.as_ref());
        let debug = DebugDraft::new(window, cx, project.as_ref());
        let test = TestDraft::new(window, cx, project.as_ref());
        let mut subscriptions = Vec::new();
        subscriptions.push(watch_input(&search, cx));
        for input in run
            .inputs()
            .into_iter()
            .chain(debug.inputs())
            .chain(test.inputs())
        {
            subscriptions.push(watch_input(&input, cx));
        }
        Self {
            project,
            root,
            search,
            active_page,
            pages,
            run,
            debug,
            test,
            message: None,
            message_is_error: false,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn select_page(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.pages.iter().any(|page| page.id == id) {
            self.active_page = id.to_string();
            self.message = None;
            self.message_is_error = false;
            cx.notify();
        }
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        self.run.is_dirty(cx) || self.debug.is_dirty(cx) || self.test.is_dirty(cx)
    }

    /// 保存全部脏页面；失败返回（出错页面 id, 错误文案）并切到该页。
    pub(super) fn apply_all(&mut self, cx: &mut Context<Self>) -> Result<(), (String, String)> {
        let Some(project) = self.project.clone() else {
            return Err((
                "run".to_string(),
                "没有打开的工程，无法保存工程级设置".to_string(),
            ));
        };
        if self.run.is_dirty(cx) {
            let config = self
                .run
                .build(cx)
                .map_err(|message| ("run".to_string(), message))?;
            let list = self.run.updated_list(config.clone());
            if let Some(run) = crate::workspace_session::run(cx) {
                run.update(cx, |run, cx| {
                    run.save_configurations(&project, list.clone(), cx)
                })
                .map_err(|message| ("run".to_string(), message))?;
            } else {
                project
                    .settings()
                    .save_json(RUN_CONFIGURATIONS_KEY, &list)
                    .map_err(|error| ("run".to_string(), error.to_string()))?;
            }
            self.run.mark_saved(cx, &config, list);
        }
        if self.debug.is_dirty(cx) {
            let config = self
                .debug
                .build(cx)
                .map_err(|message| ("debug".to_string(), message))?;
            project
                .settings()
                .save_json(DEBUG_ADAPTER_KEY, &config)
                .map_err(|error| ("debug".to_string(), error.to_string()))?;
            if let Some(debug) = crate::workspace_session::debug(cx) {
                debug.update(cx, |debug, cx| debug.reload_settings(cx));
            }
            self.debug.mark_saved(cx);
        }
        if self.test.is_dirty(cx) {
            let config = self
                .test
                .build(cx)
                .map_err(|message| ("test".to_string(), message))?;
            project
                .settings()
                .save_json(TEST_COMMAND_KEY, &config)
                .map_err(|error| ("test".to_string(), error.to_string()))?;
            if let Some(tests) = crate::workspace_session::tests(cx) {
                tests.update(cx, |tests, cx| tests.reload_project(cx));
            }
            self.test.mark_saved(cx, &config);
        }
        self.message = Some("设置已应用".to_string());
        self.message_is_error = false;
        Ok(())
    }

    fn on_apply(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Err((page, message)) = self.apply_all(cx) {
            self.active_page = page;
            self.message = Some(message);
            self.message_is_error = true;
        }
        cx.notify();
    }

    fn on_ok(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        match self.apply_all(cx) {
            Ok(()) => window.close_dialog(cx),
            Err((page, message)) => {
                self.active_page = page;
                self.message = Some(message);
                self.message_is_error = true;
                cx.notify();
            }
        }
    }
}

fn watch_input(input: &Entity<InputState>, cx: &mut Context<SettingsView>) -> Subscription {
    cx.subscribe(input, |_, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    })
}

/// 打开设置对话框（标题栏齿轮 / 命令面板 `ShowSettings` / `Ctrl+Alt+S` 共用入口）。
pub fn open(window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| SettingsView::new(window, cx));
    window.open_dialog(cx, move |dialog, _, cx| {
        let s = crate::theme::settings(cx).clone();
        let view = view.clone();
        dialog
            .width(s.width)
            .h(s.height)
            .p_0()
            .bg(s.sidebar_bg)
            .border_color(s.border)
            .rounded(s.radius)
            .close_button(false)
            .overlay_closable(false)
            .keyboard(true)
            .content(move |content, _, _| content.p_0().child(view.clone()))
    });
}
