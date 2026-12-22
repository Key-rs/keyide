//! 设置页 schema 驱动表单（INF-P1.5c）：为插件 `SETTINGS_PAGE_EP` 贡献的
//! `Configurable` 字段维护草稿，在应用时经 `SettingsService` 的 raw 校验事务保存。

use std::collections::{HashMap, HashSet};

use keyide_platform::application::{Application, Project};
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_platform::settings_pages::{Configurable, SettingsField, SettingsFieldKind};
use keyide_ui::api::kit::component::input::InputState;
use keyide_ui::api::kit::{App, AppContext as _, Context, Entity, SharedString, Window};

use super::IdeaSettingsPages;

type PluginUpdate = (String, SettingScope, Value);
type PluginUpdateResult = Result<Vec<PluginUpdate>, (String, String)>;

struct FieldDraft {
    field: SettingsField,
    scope: SettingScope,
    initial: Value,
    input: Option<Entity<InputState>>,
    initial_text: String,
    boolean: bool,
    choice: String,
}

impl FieldDraft {
    fn new(
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        field: SettingsField,
        scope: SettingScope,
        settings: Option<&SettingsService>,
    ) -> Self {
        let initial = settings
            .and_then(|service| service.get_raw(&field.key).ok())
            .unwrap_or(Value::Null);
        let mut draft = Self {
            initial_text: String::new(),
            boolean: false,
            choice: String::new(),
            input: None,
            scope,
            field,
            initial,
        };
        draft.reset_from_initial(window, cx);
        draft
    }

    fn reset_from_initial(&mut self, window: &mut Window, cx: &mut Context<IdeaSettingsPages>) {
        match &self.field.kind {
            SettingsFieldKind::Boolean => {
                self.boolean = self.initial.as_bool().unwrap_or(false);
            }
            SettingsFieldKind::Choice(choices) => {
                self.choice = self
                    .initial
                    .as_str()
                    .filter(|value| choices.contains(value))
                    .or_else(|| choices.first().copied())
                    .unwrap_or_default()
                    .to_string();
            }
            SettingsFieldKind::Text | SettingsFieldKind::Integer => {
                self.initial_text = match &self.initial {
                    Value::String(text) => text.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                if let Some(input) = &self.input {
                    let text = self.initial_text.clone();
                    input.update(cx, |input, cx| input.set_value(text, window, cx));
                } else {
                    let initial: SharedString = self.initial_text.clone().into();
                    let placeholder = self.field.label.clone();
                    let input = cx.new(|cx| {
                        InputState::new(window, cx)
                            .default_value(initial)
                            .placeholder(placeholder)
                    });
                    self.input = Some(input);
                }
            }
        }
    }

    fn current_value(&self, cx: &App) -> Result<Value, String> {
        match &self.field.kind {
            SettingsFieldKind::Boolean => Ok(Value::Bool(self.boolean)),
            SettingsFieldKind::Choice(_) => Ok(Value::String(self.choice.clone())),
            SettingsFieldKind::Text => Ok(Value::String(
                self.input
                    .as_ref()
                    .map(|input| input.read(cx).value().to_string())
                    .unwrap_or_default(),
            )),
            SettingsFieldKind::Integer => {
                let text = self
                    .input
                    .as_ref()
                    .map(|input| input.read(cx).value().to_string())
                    .unwrap_or_default();
                let trimmed = text.trim();
                let value = trimmed
                    .parse::<i64>()
                    .map_err(|_| format!("字段“{}”需要整数，当前为 {text:?}", self.field.label))?;
                Ok(Value::from(value))
            }
        }
    }

    fn dirty_value(&self, cx: &App) -> Result<Option<Value>, String> {
        let value = self.current_value(cx)?;
        Ok((value != self.initial).then_some(value))
    }

    fn mark_saved(&mut self, cx: &App) {
        if let Ok(value) = self.current_value(cx) {
            if matches!(
                self.field.kind,
                SettingsFieldKind::Text | SettingsFieldKind::Integer
            ) {
                self.initial_text = self
                    .input
                    .as_ref()
                    .map(|input| input.read(cx).value().to_string())
                    .unwrap_or_default();
            }
            self.initial = value;
        }
    }

    fn reset_value(&mut self, window: &mut Window, cx: &mut Context<IdeaSettingsPages>) {
        self.reset_from_initial(window, cx);
    }
}

struct PageDraft {
    page: Configurable,
    fields: Vec<FieldDraft>,
}

impl PageDraft {
    fn new(
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        page: Configurable,
        settings: Option<&SettingsService>,
    ) -> Self {
        let fields = page
            .fields
            .iter()
            .cloned()
            .map(|field| FieldDraft::new(window, cx, field, page.scope, settings))
            .collect();
        Self { page, fields }
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.fields
            .iter()
            .any(|field| matches!(field.dirty_value(cx), Ok(Some(_))))
    }
}

/// 所有插件设置页的字段草稿（key = Configurable.id）。
#[derive(Default)]
pub(super) struct PluginPagesDraft {
    pages: HashMap<String, PageDraft>,
}

impl PluginPagesDraft {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        application: Option<&Application>,
        project: Option<&Project>,
        settings: Option<&SettingsService>,
    ) -> Self {
        let mut draft = Self::default();
        draft.sync_from_application(window, cx, application, project, settings);
        draft
    }

    /// 目录刷新后同步旧 `SETTINGS_PAGE_EP` 插件页：撤回消失页，新增/更新贡献页（保留未变化草稿）。
    pub fn sync_from_application(
        &mut self,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        application: Option<&Application>,
        project: Option<&Project>,
        settings: Option<&SettingsService>,
    ) {
        let Some(application) = application else {
            self.pages.clear();
            return;
        };
        let settings = settings
            .cloned()
            .or_else(|| project.map(|project| project.settings_service().clone()))
            .or_else(|| Some(application.settings_service().clone()));
        let current: Vec<Configurable> = keyide_platform::settings_pages::pages(application)
            .into_iter()
            .map(|entry| (*entry.value).clone())
            .collect();
        let valid: HashSet<String> = current.iter().map(|page| page.id.clone()).collect();
        self.pages.retain(|id, _| valid.contains(id));
        for page in current {
            let rebuild = if let Some(existing) = self.pages.get_mut(&page.id) {
                let fields_changed = existing.page.fields != page.fields
                    || existing.page.scope != page.scope
                    || existing.page.title != page.title
                    || existing.page.description != page.description;
                existing.page = page.clone();
                fields_changed
            } else {
                true
            };
            if rebuild {
                let id = page.id.clone();
                self.pages
                    .insert(id, PageDraft::new(window, cx, page, settings.as_ref()));
            }
        }
    }

    pub fn page(&self, id: &str) -> Option<&Configurable> {
        self.pages.get(id).map(|draft| &draft.page)
    }

    pub fn field_count(&self, id: &str) -> usize {
        self.pages.get(id).map_or(0, |draft| draft.fields.len())
    }

    pub fn field_control(
        &self,
        id: &str,
        index: usize,
    ) -> Option<(&SettingsField, Option<&Entity<InputState>>, bool, &str)> {
        let field = self.pages.get(id)?.fields.get(index)?;
        Some((
            &field.field,
            field.input.as_ref(),
            field.boolean,
            field.choice.as_str(),
        ))
    }

    #[allow(dead_code)]
    pub fn field_input(&self, id: &str, key: &str) -> Option<Entity<InputState>> {
        self.pages
            .get(id)?
            .fields
            .iter()
            .find(|field| field.field.key == key)?
            .input
            .clone()
    }

    pub fn inputs(&self) -> Vec<Entity<InputState>> {
        self.pages
            .values()
            .flat_map(|page| page.fields.iter())
            .filter_map(|field| field.input.clone())
            .collect()
    }

    pub fn is_dirty(&self, cx: &App) -> bool {
        self.pages.values().any(|page| page.is_dirty(cx))
    }

    pub fn page_dirty(&self, id: &str, cx: &App) -> bool {
        self.pages.get(id).is_some_and(|page| page.is_dirty(cx))
    }

    pub fn page_for_key(&self, key: &str) -> Option<&str> {
        self.pages.iter().find_map(|(id, page)| {
            page.fields
                .iter()
                .any(|field| field.field.key == key)
                .then_some(id.as_str())
        })
    }

    pub fn build_updates(&self, cx: &App) -> PluginUpdateResult {
        let mut updates = Vec::new();
        for (page_id, page) in &self.pages {
            for field in &page.fields {
                let value = field
                    .dirty_value(cx)
                    .map_err(|message| (page_id.clone(), message))?;
                if let Some(value) = value {
                    updates.push((field.field.key.clone(), field.scope, value));
                }
            }
        }
        Ok(updates)
    }

    pub fn mark_saved(&mut self, cx: &App) {
        for page in self.pages.values_mut() {
            for field in &mut page.fields {
                field.mark_saved(cx);
            }
        }
    }

    pub fn toggle_bool(&mut self, id: &str, index: usize) {
        if let Some(field) = self
            .pages
            .get_mut(id)
            .and_then(|page| page.fields.get_mut(index))
            && matches!(field.field.kind, SettingsFieldKind::Boolean)
        {
            field.boolean = !field.boolean;
        }
    }

    pub fn set_choice(&mut self, id: &str, index: usize, choice: &str) {
        if let Some(field) = self
            .pages
            .get_mut(id)
            .and_then(|page| page.fields.get_mut(index))
            && let SettingsFieldKind::Choice(choices) = field.field.kind
            && choices.contains(&choice)
        {
            field.choice = choice.to_string();
        }
    }

    pub fn reload_page(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        settings: Option<&SettingsService>,
    ) {
        let Some(page) = self.pages.get_mut(id) else {
            return;
        };
        for field in &mut page.fields {
            field.initial = settings
                .and_then(|service| service.get_raw(&field.field.key).ok())
                .unwrap_or(Value::Null);
            field.reset_value(window, cx);
        }
    }

    pub fn reset_page(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
        application: &Application,
        settings: Option<&SettingsService>,
    ) -> Result<(), String> {
        let Some(page) = self.pages.get(id) else {
            return Ok(());
        };
        page.page.reset(application)?;
        self.reload_page(id, window, cx, settings);
        Ok(())
    }
}

impl IdeaSettingsPages {
    pub(super) fn toggle_plugin_bool(
        &mut self,
        page_id: &str,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        self.plugin_pages.toggle_bool(page_id, index);
        cx.notify();
    }

    pub(super) fn choose_plugin_choice(
        &mut self,
        page_id: &str,
        index: usize,
        choice: String,
        cx: &mut Context<Self>,
    ) {
        self.plugin_pages.set_choice(page_id, index, &choice);
        cx.notify();
    }

    pub(super) fn reset_plugin_page(
        &mut self,
        page_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(application) = keyide_ui::api::host::host_application(cx) else {
            return;
        };
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .unwrap_or_else(|| application.settings_service().clone());
        let result =
            self.plugin_pages
                .reset_page(page_id, window, cx, &application, Some(&settings));
        match result {
            Ok(()) => {
                let _ = self.view.update(cx, |view, cx| {
                    view.set_message(Some(format!("插件设置页 {page_id} 已重置")), false);
                    cx.notify();
                });
            }
            Err(error) => {
                let _ = self.view.update(cx, |view, cx| {
                    view.set_message(Some(format!("重置插件设置页失败: {error}")), true);
                    cx.notify();
                });
            }
        }
        cx.notify();
    }
}
