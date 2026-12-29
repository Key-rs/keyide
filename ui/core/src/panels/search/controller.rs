use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Task, Window};
use keyide_platform::application::Project;
use keyide_platform::language::TextRange;
use keyide_platform::search::{
    DEFAULT_FILE_SEARCH_MAX_RESULTS, FileSearchQuery, FileSearchResponse,
};
use keyide_platform::tasks::CancelToken;

use crate::editor::session::EditorSession;
use crate::runtime::window_services::WindowService;

const SEARCH_DEBOUNCE: Duration = Duration::from_millis(140);

#[derive(Clone)]
pub struct SearchPanelView {
    pub replace_visible: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub busy: bool,
    pub results: Option<Rc<FileSearchResponse>>,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub confirming: bool,
    pub can_undo: bool,
    pub has_project: bool,
    pub root: Option<PathBuf>,
}

pub struct SearchController {
    editor: Entity<EditorSession>,
    project: Option<Project>,
    root: Option<PathBuf>,
    query_input: Option<Entity<InputState>>,
    replace_input: Option<Entity<InputState>>,
    filter_input: Option<Entity<InputState>>,
    input_subscriptions: Vec<Subscription>,
    case_sensitive: bool,
    whole_word: bool,
    replace_visible: bool,
    busy: bool,
    results: Option<Rc<FileSearchResponse>>,
    error: Option<String>,
    notice: Option<String>,
    confirming: bool,
    generation: u64,
    cancel: Option<CancelToken>,
    debounce_task: Option<Task<()>>,
    search_task: Option<Task<()>>,
}

impl SearchController {
    pub fn new(editor: Entity<EditorSession>, _cx: &mut Context<Self>) -> Self {
        Self {
            editor,
            project: None,
            root: None,
            query_input: None,
            replace_input: None,
            filter_input: None,
            input_subscriptions: Vec::new(),
            case_sensitive: false,
            whole_word: false,
            replace_visible: false,
            busy: false,
            results: None,
            error: None,
            notice: None,
            confirming: false,
            generation: 0,
            cancel: None,
            debounce_task: None,
            search_task: None,
        }
    }

    pub fn view(&self) -> SearchPanelView {
        SearchPanelView {
            replace_visible: self.replace_visible,
            case_sensitive: self.case_sensitive,
            whole_word: self.whole_word,
            busy: self.busy,
            results: self.results.clone(),
            error: self.error.clone(),
            notice: self.notice.clone(),
            confirming: self.confirming,
            can_undo: self
                .project
                .as_ref()
                .is_some_and(|project| project.documents().has_workspace_edit_to_undo()),
            has_project: self.project.is_some() && self.root.is_some(),
            root: self.root.clone(),
        }
    }

    pub fn query_input(&self) -> Option<Entity<InputState>> {
        self.query_input.clone()
    }

    pub fn replace_input(&self) -> Option<Entity<InputState>> {
        self.replace_input.clone()
    }

    pub fn filter_input(&self) -> Option<Entity<InputState>> {
        self.filter_input.clone()
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.query_input.is_some() {
            return;
        }
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("在文件中查找"));
        let replace = cx.new(|cx| InputState::new(window, cx).placeholder("替换为"));
        let filter =
            cx.new(|cx| InputState::new(window, cx).placeholder("文件筛选，例如 *.rs *.toml"));
        let query_subscription = cx.subscribe_in(
            &query,
            window,
            |controller: &mut SearchController,
             _: &Entity<InputState>,
             event: &InputEvent,
             _,
             cx| match event {
                InputEvent::Change => controller.schedule_search(cx),
                InputEvent::PressEnter { .. } => controller.search_now(cx),
                _ => {}
            },
        );
        let replace_subscription = cx.subscribe_in(
            &replace,
            window,
            |controller: &mut SearchController,
             _: &Entity<InputState>,
             event: &InputEvent,
             _,
             cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    controller.request_replace(cx);
                }
            },
        );
        let filter_subscription = cx.subscribe_in(
            &filter,
            window,
            |controller: &mut SearchController,
             _: &Entity<InputState>,
             event: &InputEvent,
             _,
             cx| match event {
                InputEvent::Change => controller.schedule_search(cx),
                InputEvent::PressEnter { .. } => controller.search_now(cx),
                _ => {}
            },
        );
        self.query_input = Some(query);
        self.replace_input = Some(replace);
        self.filter_input = Some(filter);
        self.input_subscriptions = vec![
            query_subscription,
            replace_subscription,
            filter_subscription,
        ];
    }

    pub fn open(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_inputs(window, cx);
        self.replace_visible = replace;
        self.confirming = false;
        if let Some(query) = &self.query_input {
            query.update(cx, |query, cx| {
                query.select_all(window, cx);
                query.focus(window, cx);
            });
        }
        if self.query_text(cx).is_empty() {
            self.cancel_active();
            self.generation = self.generation.wrapping_add(1).max(1);
            self.results = None;
            self.busy = false;
            self.error = None;
            self.notice = None;
            cx.notify();
        } else {
            self.search_now(cx);
        }
    }

    pub fn open_with_query(
        &mut self,
        replace: bool,
        query_text: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ensure_inputs(window, cx);
        if let Some(text) = query_text
            && let Some(query) = &self.query_input
        {
            query.update(cx, |query, cx| query.set_value(text, window, cx));
        }
        self.replace_visible = replace;
        self.confirming = false;
        if let Some(query) = &self.query_input {
            query.update(cx, |query, cx| {
                query.select_all(window, cx);
                query.focus(window, cx);
            });
        }
        if self.query_text(cx).is_empty() {
            self.cancel_active();
            self.generation = self.generation.wrapping_add(1).max(1);
            self.results = None;
            self.busy = false;
            self.error = None;
            self.notice = None;
            cx.notify();
        } else {
            self.search_now(cx);
        }
    }

    pub fn set_query(&mut self, query_text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_inputs(window, cx);
        if let Some(query) = &self.query_input {
            query.update(cx, |query, cx| query.set_value(query_text, window, cx));
        }
        self.search_now(cx);
    }

    pub fn set_replacement(
        &mut self,
        replacement: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ensure_inputs(window, cx);
        if let Some(replace) = &self.replace_input {
            replace.update(cx, |replace, cx| replace.set_value(replacement, window, cx));
        }
        cx.notify();
    }

    pub fn set_filter(&mut self, filter_text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_inputs(window, cx);
        if let Some(filter) = &self.filter_input {
            filter.update(cx, |filter, cx| filter.set_value(filter_text, window, cx));
        }
        self.schedule_search(cx);
    }

    pub fn focus_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_inputs(window, cx);
        if let Some(query) = &self.query_input {
            query.update(cx, |query, cx| query.focus(window, cx));
        }
        cx.notify();
    }

    pub fn toggle_replace_visible(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_inputs(window, cx);
        self.replace_visible = !self.replace_visible;
        let target = if self.replace_visible {
            self.replace_input.clone()
        } else {
            self.query_input.clone()
        };
        if let Some(input) = target {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    pub fn toggle_case_sensitive(&mut self, cx: &mut Context<Self>) {
        self.case_sensitive = !self.case_sensitive;
        self.schedule_search(cx);
    }

    pub fn toggle_whole_word(&mut self, cx: &mut Context<Self>) {
        self.whole_word = !self.whole_word;
        self.schedule_search(cx);
    }

    fn query_text(&self, cx: &App) -> String {
        self.query_input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default()
    }

    fn replacement_text(&self, cx: &App) -> String {
        self.replace_input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default()
    }

    fn filter_text(&self, cx: &App) -> String {
        self.filter_input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default()
    }

    fn cancel_active(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.cancel();
        }
        self.debounce_task = None;
        self.search_task = None;
    }

    pub fn schedule_search(&mut self, cx: &mut Context<Self>) {
        self.cancel_active();
        self.generation = self.generation.wrapping_add(1).max(1);
        let generation = self.generation;
        self.results = None;
        self.error = None;
        self.notice = None;
        self.confirming = false;
        if self.query_text(cx).is_empty() {
            self.busy = false;
            cx.notify();
            return;
        }
        if self.project.is_none() || self.root.is_none() {
            self.busy = false;
            self.error = Some("当前没有打开的工程".to_owned());
            cx.notify();
            return;
        }
        self.busy = true;
        self.debounce_task = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            let _ = weak.update(cx, |controller, cx| {
                if controller.generation != generation {
                    return;
                }
                controller.start_search(false, cx);
            });
        }));
        cx.notify();
    }

    pub fn search_now(&mut self, cx: &mut Context<Self>) {
        self.cancel_active();
        self.generation = self.generation.wrapping_add(1).max(1);
        self.start_search(true, cx);
    }

    fn start_search(&mut self, clear_notice: bool, cx: &mut Context<Self>) {
        let query_text = self.query_text(cx);
        if query_text.is_empty() {
            self.results = None;
            self.busy = false;
            self.error = None;
            self.confirming = false;
            cx.notify();
            return;
        }
        let Some(project) = self.project.clone() else {
            self.busy = false;
            self.error = Some("当前没有打开的工程".to_owned());
            cx.notify();
            return;
        };
        let query = FileSearchQuery {
            query: query_text,
            case_sensitive: self.case_sensitive,
            whole_word: self.whole_word,
            include_globs: parse_filter_globs(&self.filter_text(cx)),
            max_results: DEFAULT_FILE_SEARCH_MAX_RESULTS,
        };
        let plan = match project
            .search()
            .plan_file_search(&project.documents(), query)
        {
            Ok(plan) => plan,
            Err(error) => {
                self.busy = false;
                self.results = None;
                self.confirming = false;
                self.error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        let generation = self.generation;
        let cancel = CancelToken::new();
        self.cancel = Some(cancel.clone());
        self.results = None;
        self.busy = true;
        self.confirming = false;
        self.error = None;
        if clear_notice {
            self.notice = None;
        }
        // The background run can block on disk I/O; cancellation is cooperative.
        self.search_task = Some(cx.spawn(async move |weak, cx| {
            let response = cx
                .background_executor()
                .spawn(async move { plan.execute(&cancel) })
                .await;
            let _ = weak.update(cx, |controller, cx| {
                if controller.generation != generation {
                    return;
                }
                controller.cancel = None;
                controller.busy = false;
                if response.cancelled {
                    return;
                }
                controller.results = Some(Rc::new(response));
                controller.confirming = false;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn request_replace(&mut self, cx: &mut Context<Self>) {
        let Some(response) = &self.results else {
            self.notice = Some("请先搜索要替换的内容".to_owned());
            cx.notify();
            return;
        };
        if self.busy {
            return;
        }
        if response.truncated {
            self.confirming = false;
            self.error = Some("结果过多，请缩小查找范围后再替换".to_owned());
            cx.notify();
            return;
        }
        if response.match_count == 0 {
            self.confirming = false;
            self.notice = Some("没有可替换的匹配".to_owned());
            cx.notify();
            return;
        }
        self.confirming = true;
        self.error = None;
        cx.notify();
    }

    pub fn cancel_replace(&mut self, cx: &mut Context<Self>) {
        self.confirming = false;
        cx.notify();
    }

    pub fn confirm_replace(&mut self, cx: &mut Context<Self>) {
        if !self.confirming {
            return;
        }
        self.confirming = false;
        let Some(response) = self.results.clone() else {
            return;
        };
        if response.truncated || response.match_count == 0 {
            self.error = Some("当前搜索结果不可用于替换，请重新搜索".to_owned());
            cx.notify();
            return;
        }
        let replacement = self.replacement_text(cx);
        let Some(project) = self.project.clone() else {
            self.error = Some("当前没有打开的工程".to_owned());
            cx.notify();
            return;
        };
        let Some(root) = self.root.clone() else {
            self.error = Some("当前没有打开的工程".to_owned());
            cx.notify();
            return;
        };
        let documents = project.documents();
        let result = (|| {
            let guard = documents
                .begin_project_workspace_edit(&root)
                .map_err(|error| error.to_string())?;
            let edit = response
                .to_workspace_edit(&replacement)
                .map_err(|error| error.to_string())?;
            documents
                .apply_workspace_edit(&guard, &edit)
                .map_err(|error| error.to_string())
        })();
        match result {
            Ok(0) => {
                self.notice = Some("内容没有变化".to_owned());
                self.error = None;
                cx.notify();
            }
            Ok(count) => {
                self.notice = Some(format!(
                    "已替换 {} 个文件中的 {} 处",
                    count, response.match_count
                ));
                self.error = None;
                self.results = None;
                self.cancel_active();
                self.generation = self.generation.wrapping_add(1).max(1);
                self.start_search(false, cx);
            }
            Err(error) => {
                self.error = Some(format!("替换失败：{error}"));
                self.results = None;
                cx.notify();
            }
        }
    }

    pub fn undo_last_change(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let documents = project.documents();
        match documents.undo_workspace_edit() {
            Ok(0) => {
                self.notice = Some("没有可撤销的工作区修改".to_owned());
                self.error = None;
                cx.notify();
            }
            Ok(count) => {
                self.notice = Some(format!("已撤销 {count} 个文件的修改"));
                self.error = None;
                self.results = None;
                self.cancel_active();
                self.generation = self.generation.wrapping_add(1).max(1);
                self.start_search(false, cx);
            }
            Err(error) => {
                self.error = Some(format!("无法撤销：{error}"));
                cx.notify();
            }
        }
    }

    pub fn activate_result(
        &mut self,
        path: &Path,
        range: TextRange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.editor.update(cx, |session, cx| {
            session.jump_to_text_range(path, range, window, cx)
        });
        if let Err(error) = result {
            self.error = Some(format!("无法打开搜索结果：{error}"));
            cx.notify();
        }
    }
}

impl Drop for SearchController {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.cancel();
        }
    }
}

impl WindowService for SearchController {
    fn open_project(&mut self, root: Option<PathBuf>, project: &Project, cx: &mut Context<Self>) {
        self.cancel_active();
        self.generation = self.generation.wrapping_add(1).max(1);
        self.project = Some(project.clone());
        self.root = root;
        self.results = None;
        self.busy = false;
        self.error = None;
        self.notice = None;
        self.confirming = false;
        cx.notify();
    }
}

fn parse_filter_globs(text: &str) -> Vec<String> {
    text.split(|character: char| character.is_whitespace() || character == ',' || character == ';')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .collect()
}
