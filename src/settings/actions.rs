//! 设置窗口交互（P7.1/P7.2）：选中、历史、展开、清搜索、按钮动作与保存校验。

use gpui_kit::{ClickEvent, Context, KeyDownEvent, Window};

use super::SettingsView;
use super::tree::{self, NodeKind, TreeNode};
use crate::debug::DEBUG_ADAPTER_KEY;
use crate::run::RUN_CONFIGURATIONS_KEY;
use crate::test_runtime::TEST_COMMAND_KEY;

impl SettingsView {
    pub(super) fn is_dirty(&self, cx: &gpui_kit::App) -> bool {
        self.run.is_dirty(cx) || self.debug.is_dirty(cx) || self.test.is_dirty(cx)
    }

    /// 该树节点是否处于未保存修改态（树行显示蓝点/蓝字）。
    pub(super) fn node_dirty(&self, node: &TreeNode, cx: &gpui_kit::App) -> bool {
        match node.kind {
            NodeKind::Run => self.run.is_dirty(cx),
            NodeKind::Debug => self.debug.is_dirty(cx),
            NodeKind::Test => self.test.is_dirty(cx),
            NodeKind::Group | NodeKind::Placeholder | NodeKind::Plugin => false,
        }
    }

    pub(super) fn node_error(&self, node: &TreeNode) -> bool {
        self.error_page.as_deref() == Some(node.id.as_str())
    }

    pub(super) fn can_go_back(&self) -> bool {
        self.history_index > 0
    }

    pub(super) fn can_go_forward(&self) -> bool {
        self.history_index + 1 < self.history.len()
    }

    /// 保存全部脏页面；失败返回（出错页面 id, 错误文案）并切到该页（由调用方完成切页）。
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
        self.error_page = None;
        self.message = Some("设置已应用".to_string());
        self.message_is_error = false;
        Ok(())
    }

    /// 搜索变化时同步选中：当前页被过滤掉则落到首个命中页，并展开其祖先。
    pub(super) fn sync_selection_to_search(&mut self, cx: &mut Context<Self>) {
        let tokens = tree::query_tokens(&self.query_text(cx));
        if tokens.is_empty() {
            if tree::find(&self.tree, &self.selected).is_none()
                && let Some(node) = tree::find(&self.tree, super::DEFAULT_PAGE)
                    .or_else(|| tree::first_visible(&self.tree, &tokens))
            {
                self.selected = node.id.clone();
            }
            let selected = self.selected.clone();
            self.expand_ancestors_of(&selected);
            return;
        }
        let selected_visible = tree::find(&self.tree, &self.selected)
            .is_some_and(|node| tree::node_visible(node, &tokens));
        if !selected_visible && let Some(node) = tree::first_match(&self.tree, &tokens) {
            self.selected = node.id.clone();
        }
        let selected = self.selected.clone();
        self.expand_ancestors_of(&selected);
        self.message = None;
    }

    pub(super) fn expand_ancestors_of(&mut self, id: &str) {
        for ancestor in tree::ancestor_ids(&self.tree, id) {
            self.expanded.insert(ancestor);
        }
    }

    pub(super) fn select_page(&mut self, id: &str, push_history: bool, cx: &mut Context<Self>) {
        if tree::find(&self.tree, id).is_none() {
            return;
        }
        if push_history && self.selected != id {
            self.history.truncate(self.history_index + 1);
            self.history.push(id.to_string());
            self.history_index = self.history.len() - 1;
        }
        self.selected = id.to_string();
        self.expand_ancestors_of(id);
        self.message = None;
        self.message_is_error = false;
        cx.notify();
    }

    /// 历史回退/前进/错误跳转：展开目标祖先但不写历史。
    pub(super) fn reveal(&mut self, id: &str) {
        if tree::find(&self.tree, id).is_none() {
            return;
        }
        self.selected = id.to_string();
        self.expand_ancestors_of(id);
    }

    pub(super) fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.query_text(cx).is_empty() {
            return;
        }
        let search = self.search.clone();
        search.update(cx, |input, cx| input.set_value("", window, cx));
        self.sync_selection_to_search(cx);
    }

    /// 总览页链接：清搜索、选子页、写历史。
    pub(super) fn follow_link(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_search(window, cx);
        self.select_page(id, true, cx);
    }

    pub(super) fn toggle_expanded(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(node) = tree::find(&self.tree, id) else {
            return;
        };
        if !node.has_children() {
            return;
        }
        if !self.expanded.remove(id) {
            self.expanded.insert(id.to_string());
        }
        cx.notify();
    }

    pub(super) fn on_row_click(&mut self, id: &str, cx: &mut Context<Self>) {
        self.select_page(id, true, cx);
    }

    pub(super) fn on_apply(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Err((page, message)) = self.apply_all(cx) {
            self.show_apply_error(page, message, window, cx);
        }
        cx.notify();
    }

    pub(super) fn on_ok(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        match self.apply_all(cx) {
            Ok(()) => window.remove_window(),
            Err((page, message)) => {
                self.show_apply_error(page, message, window, cx);
                cx.notify();
            }
        }
    }

    pub(super) fn on_cancel(&mut self, _: &ClickEvent, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }

    fn show_apply_error(
        &mut self,
        page: String,
        message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_search(window, cx);
        self.select_page(&page, true, cx);
        self.error_page = Some(page);
        self.message = Some(message);
        self.message_is_error = true;
    }

    pub(super) fn on_back(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_go_back() {
            return;
        }
        self.history_index -= 1;
        let id = self.history[self.history_index].clone();
        self.clear_search(window, cx);
        self.reveal(&id);
        self.message = None;
        self.message_is_error = false;
        cx.notify();
    }

    pub(super) fn on_forward(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_go_forward() {
            return;
        }
        self.history_index += 1;
        let id = self.history[self.history_index].clone();
        self.clear_search(window, cx);
        self.reveal(&id);
        self.message = None;
        self.message_is_error = false;
        cx.notify();
    }

    pub(super) fn on_toggle_sidebar(
        &mut self,
        _: &ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_visible = !self.sidebar_visible;
        cx.notify();
    }

    pub(super) fn on_pin(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pinned = !self.pinned;
        cx.notify();
    }

    pub(super) fn on_help(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.message = Some("帮助：设置文档尚未接入（占位）".to_string());
        self.message_is_error = false;
        cx.notify();
    }

    /// Esc：有搜索词先清搜索，否则关闭设置窗口（对齐 SettingsEditor.cancel）。
    pub(super) fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key != "escape" {
            return;
        }
        if !self.query_text(cx).is_empty() {
            self.clear_search(window, cx);
            cx.notify();
        } else {
            window.remove_window();
        }
    }
}
