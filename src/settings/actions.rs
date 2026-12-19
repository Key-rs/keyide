//! 设置窗口交互（P7.1/P7.2）：选中、历史、展开、清搜索、按钮动作与保存校验。

use gpui_kit::{ClickEvent, Context, KeyDownEvent, Window};

use super::SettingsView;
use super::tree::{self, NodeKind, TreeNode};
use crate::debug::DEBUG_ADAPTER_KEY;
use crate::run::RUN_CONFIGURATIONS_KEY;
use crate::settings_schema::LANGUAGE_SERVERS_KEY;
use crate::test_runtime::TEST_COMMAND_KEY;
use keyide_platform::settings::SettingScope;

impl SettingsView {
    pub(super) fn is_dirty(&self, cx: &gpui_kit::App) -> bool {
        self.run.is_dirty(cx)
            || self.debug.is_dirty(cx)
            || self.test.is_dirty(cx)
            || self.language_servers.is_dirty(cx)
            || self.plugin_pages.is_dirty(cx)
    }

    /// 该树节点是否处于未保存修改态（树行显示蓝点/蓝字）。
    pub(super) fn node_dirty(&self, node: &TreeNode, cx: &gpui_kit::App) -> bool {
        match node.kind {
            NodeKind::Run => self.run.is_dirty(cx),
            NodeKind::Debug => self.debug.is_dirty(cx),
            NodeKind::Test => self.test.is_dirty(cx),
            NodeKind::LanguageServers => self.language_servers.is_dirty(cx),
            NodeKind::Plugin => self
                .plugin_pages
                .page_dirty(node.id.trim_start_matches("plugin:"), cx),
            NodeKind::Group
            | NodeKind::Placeholder
            | NodeKind::Keymap
            | NodeKind::Appearance
            | NodeKind::Plugins
            | NodeKind::Operations => false,
        }
    }

    pub(super) fn node_error(&self, node: &TreeNode) -> bool {
        self.error_page.as_deref() == Some(node.id.as_str())
    }

    /// 消费 SettingsService 变更通知：仅在对应草稿未脏时刷新外部修改，避免覆盖用户输入。
    pub(super) fn consume_settings_events(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let events: Vec<keyide_platform::settings::SettingsChanged> =
            self.settings_events.borrow_mut().drain(..).collect();
        if events.is_empty() {
            return;
        }
        let Some(project) = self.project.clone() else {
            return;
        };
        let mut reload_run = false;
        let mut reload_debug = false;
        let mut reload_test = false;
        for event in events {
            if event.key == LANGUAGE_SERVERS_KEY {
                if matches!(
                    event.scope,
                    SettingScope::Application | SettingScope::Project
                ) && !self.language_servers.scope_dirty(event.scope, cx)
                {
                    self.language_servers
                        .reload_scope(window, cx, &project, event.scope);
                }
                continue;
            }
            if event.scope != keyide_platform::settings::SettingScope::Project {
                continue;
            }
            match event.key.as_str() {
                RUN_CONFIGURATIONS_KEY if !self.run.is_dirty(cx) => reload_run = true,
                DEBUG_ADAPTER_KEY if !self.debug.is_dirty(cx) => reload_debug = true,
                TEST_COMMAND_KEY if !self.test.is_dirty(cx) => reload_test = true,
                _ => {}
            }
        }
        if reload_run && let Ok(list) = crate::settings_schema::load_run_configurations(&project) {
            self.run.reload(window, cx, list);
        }
        if reload_debug && let Ok(config) = crate::settings_schema::load_debug_adapter(&project) {
            self.debug.reload(window, cx, &config);
        }
        if reload_test && let Ok(config) = crate::settings_schema::load_test_command(&project) {
            self.test.reload(window, cx, config.as_ref());
        }
    }

    pub(super) fn can_go_back(&self) -> bool {
        self.history_index > 0
    }

    pub(super) fn can_go_forward(&self) -> bool {
        self.history_index + 1 < self.history.len()
    }

    /// 保存全部脏页面：先校验草稿/Configurable，再用 SettingsService 事务一次提交；
    /// 失败返回（出错页面 id, 错误文案）并切到该页（由调用方完成切页）。
    pub(super) fn apply_all(&mut self, cx: &mut Context<Self>) -> Result<(), (String, String)> {
        let Some(project) = self.project.clone() else {
            return Err((
                "run".to_string(),
                "没有打开的工程，无法保存工程级设置".to_string(),
            ));
        };
        if let Some(application) = crate::kernel::application(cx) {
            for entry in crate::settings_pages::pages(application) {
                if let Err(message) = entry.value.validate() {
                    return Err((
                        format!("plugin:{}", entry.value.id),
                        format!("插件设置页 {} 校验失败: {message}", entry.value.title),
                    ));
                }
            }
        }

        let plugin_updates = self
            .plugin_pages
            .build_updates(cx)
            .map_err(|(page_id, message)| (format!("plugin:{page_id}"), message))?;
        let run_update = if self.run.is_dirty(cx) {
            let config = self
                .run
                .build(cx)
                .map_err(|message| ("run".to_string(), message))?;
            let list = self.run.updated_list(config.clone());
            Some((config, list))
        } else {
            None
        };
        let debug_update = if self.debug.is_dirty(cx) {
            Some(
                self.debug
                    .build(cx)
                    .map_err(|message| ("debug".to_string(), message))?,
            )
        } else {
            None
        };
        let test_update = if self.test.is_dirty(cx) {
            Some(
                self.test
                    .build(cx)
                    .map_err(|message| ("test".to_string(), message))?,
            )
        } else {
            None
        };
        let language_application = if self
            .language_servers
            .scope_dirty(SettingScope::Application, cx)
        {
            Some(
                self.language_servers
                    .build_scope(SettingScope::Application, cx)
                    .map_err(|message| ("language.servers".to_string(), message))?,
            )
        } else {
            None
        };
        let language_project = if self.language_servers.scope_dirty(SettingScope::Project, cx) {
            Some(
                self.language_servers
                    .build_scope(SettingScope::Project, cx)
                    .map_err(|message| ("language.servers".to_string(), message))?,
            )
        } else {
            None
        };
        let language_dirty = language_application.is_some() || language_project.is_some();

        if run_update.is_some()
            || debug_update.is_some()
            || test_update.is_some()
            || language_dirty
            || !plugin_updates.is_empty()
        {
            crate::settings_schema::register(project.application())
                .map_err(|error| ("run".to_string(), error.to_string()))?;
            let transaction = project.settings_service().transaction(|transaction| {
                if let Some((_, list)) = &run_update {
                    transaction.set(
                        &crate::settings_schema::run_configurations_key(),
                        list.clone(),
                    )?;
                }
                if let Some(config) = &debug_update {
                    transaction
                        .set(&crate::settings_schema::debug_adapter_key(), config.clone())?;
                }
                if let Some(config) = &test_update {
                    transaction.set(
                        &crate::settings_schema::test_command_key(),
                        Some(config.clone()),
                    )?;
                }
                if let Some(settings) = &language_application {
                    transaction.set_in(
                        &crate::settings_schema::language_servers_key(),
                        SettingScope::Application,
                        settings.clone(),
                    )?;
                }
                if let Some(settings) = &language_project {
                    transaction.set_in(
                        &crate::settings_schema::language_servers_key(),
                        SettingScope::Project,
                        settings.clone(),
                    )?;
                }
                for (key, scope, value) in &plugin_updates {
                    transaction.set_raw(key, *scope, value.clone())?;
                }
                Ok(())
            });
            if let Err(error) = transaction {
                if let keyide_platform::settings::SettingsError::Validation { key, .. } = &error
                    && let Some(page_id) = self.plugin_pages.page_for_key(key)
                {
                    return Err((format!("plugin:{page_id}"), error.to_string()));
                }
                let page = match &error {
                    keyide_platform::settings::SettingsError::Validation { key, .. }
                        if key == RUN_CONFIGURATIONS_KEY =>
                    {
                        "run"
                    }
                    keyide_platform::settings::SettingsError::Validation { key, .. }
                        if key == DEBUG_ADAPTER_KEY =>
                    {
                        "debug"
                    }
                    keyide_platform::settings::SettingsError::Validation { key, .. }
                        if key == TEST_COMMAND_KEY =>
                    {
                        "test"
                    }
                    keyide_platform::settings::SettingsError::Validation { key, .. }
                        if key == LANGUAGE_SERVERS_KEY =>
                    {
                        "language.servers"
                    }
                    _ if run_update.is_some() => "run",
                    _ if debug_update.is_some() => "debug",
                    _ if test_update.is_some() => "test",
                    _ => "language.servers",
                };
                return Err((page.to_string(), error.to_string()));
            }

            let session = self
                .runtime
                .as_ref()
                .map(|runtime| runtime.read(cx).session.clone())
                .or_else(|| {
                    crate::workspace_runtime::current_runtime(cx)
                        .map(|runtime| runtime.read(cx).session.clone())
                });
            if let Some((config, list)) = run_update {
                let run_entity = session
                    .as_ref()
                    .map(|session| session.run.clone())
                    .or_else(|| crate::workspace_session::run(cx));
                if let Some(run) = run_entity {
                    run.update(cx, |run, cx| {
                        if let Err(message) = run.reload_settings(&project, cx) {
                            crate::debug_log::warn(format!("重新加载运行配置失败: {message}"));
                        }
                    });
                }
                self.run.mark_saved(cx, &config, list);
            }
            if debug_update.is_some() {
                let debug_entity = session
                    .as_ref()
                    .map(|session| session.debug.clone())
                    .or_else(|| crate::workspace_session::debug(cx));
                if let Some(debug) = debug_entity {
                    debug.update(cx, |debug, cx| debug.reload_settings(cx));
                }
                self.debug.mark_saved(cx);
            }
            if let Some(config) = test_update {
                let tests_entity = session
                    .as_ref()
                    .map(|session| session.tests.clone())
                    .or_else(|| crate::workspace_session::tests(cx));
                if let Some(tests) = tests_entity {
                    tests.update(cx, |tests, cx| tests.reload_project(cx));
                }
                self.test.mark_saved(cx, &config);
            }
            if language_dirty {
                let language_entity = session
                    .as_ref()
                    .map(|session| session.language.clone())
                    .or_else(|| crate::workspace_session::language(cx));
                if let Some(runtime) = language_entity {
                    runtime.update(cx, |runtime, cx| runtime.reload_settings(&project, cx));
                }
                self.language_servers.mark_saved(cx);
            }
        }
        self.plugin_pages.mark_saved(cx);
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
