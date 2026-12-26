//! 设置窗口交互（F-5）：选中、历史、展开、清搜索、按钮动作与产品页应用编排。

use gpui_kit::{ClickEvent, Context, KeyDownEvent, Window};
use keyide_platform::plugin::PLUGIN_DISABLED_SETTING_KEY;

use super::tree::{self, TreeNode};
use super::{SettingsApplyContext, SettingsView, catalog_tree};

impl SettingsView {
    pub fn is_dirty(&self, cx: &gpui_kit::App) -> bool {
        self.pages.borrow().is_dirty(cx) || self.schema_forms.is_dirty(cx)
    }

    /// 该树节点是否处于未保存修改态（树行显示蓝点/蓝字）。
    pub(crate) fn node_dirty(&self, node: &TreeNode, cx: &gpui_kit::App) -> bool {
        self.pages.borrow().page_dirty(node.id.as_str(), cx)
            || self.schema_forms.page_dirty(node.id.as_str(), cx)
    }

    pub(crate) fn node_error(&self, node: &TreeNode) -> bool {
        self.error_page.as_deref() == Some(node.id.as_str())
    }

    /// 消费 SettingsService 变更通知，交给产品页状态机在草稿未脏时刷新外部修改。
    pub(crate) fn consume_settings_events(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let events: Vec<keyide_platform::settings::SettingsChanged> =
            self.settings_events.borrow_mut().drain(..).collect();
        if events.is_empty() {
            return;
        }
        if events
            .iter()
            .any(|event| event.key == PLUGIN_DISABLED_SETTING_KEY)
        {
            self.catalog_dirty = true;
        }
        self.pages
            .borrow_mut()
            .consume_settings_events(window, cx, &events);
        let service = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        if let Some(service) = service {
            self.schema_forms
                .consume_events(window, cx, &service, &events);
        }
    }

    pub(crate) fn can_go_back(&self) -> bool {
        self.history_index > 0
    }

    pub(crate) fn can_go_forward(&self) -> bool {
        self.history_index + 1 < self.history.len()
    }

    /// 请求在下一帧渲染前重建目录快照（宿主/测试在外部目录输入变化后也可显式调用）。
    pub fn request_catalog_refresh(&mut self, cx: &mut Context<Self>) {
        self.catalog_dirty = true;
        cx.notify();
    }

    /// 目录输入变化（插件启用状态、扩展贡献/撤回、Extension Host 生命周期）时按需重建树。
    pub(crate) fn refresh_catalog_if_needed(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let revision = self
            .application
            .as_ref()
            .map(keyide_platform::application::Application::extensions_revision)
            .unwrap_or(0);
        if !self.catalog_dirty && revision == self.extensions_revision {
            return;
        }
        self.catalog_dirty = false;
        self.extensions_revision = revision;
        let new_tree = catalog_tree(cx, self.application.as_ref());
        if new_tree == self.tree {
            return;
        }
        self.apply_catalog_snapshot(new_tree, window, cx);
        cx.notify();
    }

    fn apply_catalog_snapshot(
        &mut self,
        new_tree: Vec<TreeNode>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let old_tree = std::mem::replace(&mut self.tree, new_tree);
        let tokens = tree::query_tokens(&self.query_text(cx));
        self.expanded
            .retain(|id| tree::find(&self.tree, id).is_some());
        let selected_exists = tree::find(&self.tree, &self.selected).is_some();
        if selected_exists {
            if !tokens.is_empty()
                && let Some(node) = tree::find(&self.tree, &self.selected)
                && !tree::node_visible(node, &tokens)
                && let Some(next) = tree::first_match(&self.tree, &tokens)
            {
                self.selected = next.id.clone();
            }
        } else {
            let fallback =
                tree::fallback_after_removal(&old_tree, &self.selected, &self.tree, &tokens)
                    .or_else(|| {
                        self.pages.borrow().default_page().filter(|page| {
                            tree::find(&self.tree, page).is_some_and(|node| {
                                tokens.is_empty() || tree::node_visible(node, &tokens)
                            })
                        })
                    })
                    .or_else(|| tree::first_match(&self.tree, &tokens).map(|node| node.id.clone()))
                    .or_else(|| {
                        tree::first_visible(&self.tree, &tokens).map(|node| node.id.clone())
                    });
            match fallback {
                Some(next) => {
                    if next != self.selected {
                        self.history.truncate(self.history_index + 1);
                        if self.history.last().map(String::as_str) != Some(next.as_str()) {
                            self.history.push(next.clone());
                            self.history_index = self.history.len() - 1;
                        }
                    }
                    self.selected = next;
                }
                None => {
                    self.selected.clear();
                }
            }
            // 原选中页已不存在：其未保存草稿随页面状态一起丢弃，离开确认不再适用。
            self.pending_switch = None;
        }
        if let Some(target) = self.pending_switch.clone()
            && tree::find(&self.tree, &target).is_none()
        {
            self.pending_switch = None;
        }
        if let Some(error_page) = self.error_page.clone()
            && tree::find(&self.tree, &error_page).is_none()
        {
            self.error_page = None;
        }
        let selected = self.selected.clone();
        if !selected.is_empty() {
            self.expand_ancestors_of(&selected);
        }
        self.pages
            .borrow_mut()
            .on_catalog_changed(&self.tree, window, cx);
        let service = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.schema_forms
            .sync(&self.tree, service.as_ref(), window, cx);
        self.sync_input_subscriptions(cx);
    }

    fn sync_input_subscriptions(&mut self, cx: &mut Context<Self>) {
        let mut inputs = self.schema_forms.inputs();
        inputs.extend(self.pages.borrow().inputs(cx));
        let live_ids: Vec<gpui_kit::EntityId> =
            inputs.iter().map(|input| input.entity_id()).collect();
        self._input_subscriptions
            .retain(|(id, _)| live_ids.contains(id));
        for input in inputs {
            let id = input.entity_id();
            if self
                ._input_subscriptions
                .iter()
                .any(|(watched, _)| *watched == id)
            {
                continue;
            }
            self._input_subscriptions
                .push((id, super::watch_input(&input, cx)));
        }
    }

    /// 保存全部脏页面：校验与事务由产品页状态机执行；失败返回（出错页面 id, 错误文案）。
    pub fn apply_all(&mut self, cx: &mut Context<Self>) -> Result<(), (String, String)> {
        let Some(project) = self.project.clone() else {
            let page = self.pages.borrow().default_page().unwrap_or_default();
            return Err((page, "没有打开的工程，无法保存工程级设置".to_string()));
        };
        self.pages.borrow().validate(cx)?;
        self.schema_forms.validate(cx)?;
        let context = SettingsApplyContext {
            application: self.application.clone(),
            project: Some(project.clone()),
            parent_window: self.parent_window,
            window: self.window,
        };
        self.pages.borrow_mut().apply(cx, &context)?;
        self.schema_forms.apply(cx, project.settings_service())?;
        self.pages.borrow_mut().mark_saved(cx);
        self.schema_forms.mark_saved();
        self.error_page = None;
        self.message = Some("设置已应用".to_string());
        self.message_is_error = false;
        Ok(())
    }

    /// 搜索变化时同步选中：当前页被过滤掉则落到首个命中页，并展开其祖先。
    pub fn sync_selection_to_search(&mut self, cx: &mut Context<Self>) {
        let tokens = tree::query_tokens(&self.query_text(cx));
        if tokens.is_empty() {
            if tree::find(&self.tree, &self.selected).is_none() {
                let default = self
                    .pages
                    .borrow()
                    .default_page()
                    .and_then(|page| tree::find(&self.tree, &page).map(|node| node.id.clone()));
                if let Some(id) = default.or_else(|| {
                    tree::first_visible(&self.tree, &tokens).map(|node| node.id.clone())
                }) {
                    self.selected = id;
                }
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

    pub(crate) fn expand_ancestors_of(&mut self, id: &str) {
        for ancestor in tree::ancestor_ids(&self.tree, id) {
            self.expanded.insert(ancestor);
        }
    }

    pub fn select_page(&mut self, id: &str, push_history: bool, cx: &mut Context<Self>) {
        if tree::find(&self.tree, id).is_none() {
            return;
        }
        // BHV-06：当前页有未保存修改且切到别的页 → 先进入确认态，不直接丢弃草稿。
        if self.selected != id
            && (self.pages.borrow().page_dirty(&self.selected, cx)
                || self.schema_forms.page_dirty(&self.selected, cx))
        {
            self.pending_switch = Some(id.to_string());
            cx.notify();
            return;
        }
        self.select_page_now(id, push_history, cx);
    }

    fn select_page_now(&mut self, id: &str, push_history: bool, cx: &mut Context<Self>) {
        if tree::find(&self.tree, id).is_none() {
            return;
        }
        self.pending_switch = None;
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

    /// 离开未保存页确认：`discard=true` 放弃草稿并切到目标页；`false` 取消并留在当前页。
    pub fn resolve_pending_switch(
        &mut self,
        discard: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.pending_switch.take() else {
            return;
        };
        if discard {
            let leaving = self.selected.clone();
            self.pages.borrow_mut().discard_page(&leaving, window, cx);
            self.schema_forms.discard_page(&leaving, window, cx);
            self.select_page_now(&target, true, cx);
        } else {
            cx.notify();
        }
    }

    /// 待确认切换的目标页 id（BHV-06）。
    pub fn pending_switch_target(&self) -> Option<&str> {
        self.pending_switch.as_deref()
    }

    pub(crate) fn on_leave_discard(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.resolve_pending_switch(true, window, cx);
    }

    pub(crate) fn on_leave_cancel(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.resolve_pending_switch(false, window, cx);
    }

    /// 历史回退/前进/错误跳转：展开目标祖先但不写历史。
    pub(crate) fn reveal(&mut self, id: &str) {
        if tree::find(&self.tree, id).is_none() {
            return;
        }
        self.selected = id.to_string();
        self.expand_ancestors_of(id);
    }

    pub(crate) fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.query_text(cx).is_empty() {
            return;
        }
        let search = self.search.clone();
        search.update(cx, |input, cx| input.set_value("", window, cx));
        self.sync_selection_to_search(cx);
    }

    /// 总览页链接：清搜索、选子页、写历史。
    pub(crate) fn follow_link(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_search(window, cx);
        self.select_page(id, true, cx);
    }

    pub(crate) fn toggle_expanded(&mut self, id: &str, cx: &mut Context<Self>) {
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

    pub(crate) fn on_row_click(&mut self, id: &str, cx: &mut Context<Self>) {
        self.select_page(id, true, cx);
    }

    pub fn on_apply(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Err((page, message)) = self.apply_all(cx) {
            self.show_apply_error(page, message, window, cx);
        }
        cx.notify();
    }

    pub fn on_ok(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        match self.apply_all(cx) {
            Ok(()) => super::close_settings_window(window, self.parent_window),
            Err((page, message)) => {
                self.show_apply_error(page, message, window, cx);
                cx.notify();
            }
        }
    }

    pub fn on_cancel(&mut self, _: &ClickEvent, window: &mut Window, _: &mut Context<Self>) {
        super::close_settings_window(window, self.parent_window);
    }

    fn show_apply_error(
        &mut self,
        page: String,
        message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_search(window, cx);
        self.select_page_now(&page, true, cx);
        self.error_page = Some(page);
        self.message = Some(message);
        self.message_is_error = true;
    }

    pub(crate) fn on_back(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mut index = self.history_index;
        let mut target = None;
        while index > 0 {
            index -= 1;
            if let Some(id) = self.history.get(index)
                && tree::find(&self.tree, id).is_some()
            {
                target = Some(id.clone());
                break;
            }
        }
        let Some(id) = target else {
            return;
        };
        self.history_index = index;
        self.clear_search(window, cx);
        self.reveal(&id);
        self.message = None;
        self.message_is_error = false;
        cx.notify();
    }

    pub(crate) fn on_forward(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut index = self.history_index;
        let mut target = None;
        while index + 1 < self.history.len() {
            index += 1;
            if let Some(id) = self.history.get(index)
                && tree::find(&self.tree, id).is_some()
            {
                target = Some(id.clone());
                break;
            }
        }
        let Some(id) = target else {
            return;
        };
        self.history_index = index;
        self.clear_search(window, cx);
        self.reveal(&id);
        self.message = None;
        self.message_is_error = false;
        cx.notify();
    }

    pub(crate) fn on_pin(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pinned = !self.pinned;
        cx.notify();
    }

    pub(crate) fn on_help(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let message = self
            .tree
            .iter()
            .find(|node| node.id == self.selected)
            .or_else(|| self.active_node(&[]))
            .map(|node| format!("帮助：{} — {}", node.title, node.description))
            .unwrap_or_else(|| "帮助：在左侧分类树选择设置页以查看该页说明。".to_string());
        self.message = Some(message);
        self.message_is_error = false;
        cx.notify();
    }

    /// Esc：先交给产品页状态机（例如退出键位编辑），否则有搜索词清搜索，再否则关闭窗口。
    pub(crate) fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pages.borrow().on_key_down(event, window, cx) {
            return;
        }
        if event.keystroke.key != "escape" {
            return;
        }
        if !self.query_text(cx).is_empty() {
            self.clear_search(window, cx);
            cx.notify();
        } else {
            super::close_settings_window(window, self.parent_window);
        }
    }
}
