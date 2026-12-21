//! 统一贡献流水线（PLG-1）：插件（内置/运行时）贡献先经校验与中性 DTO 收敛，
//! 再由平台已注册的 sink 应用到各注册表/服务，并返回可按 owner 逆序撤回的记录。
//!
//! Sink 约定：
//! - `validate` 在应用任何贡献前全部执行，任何一条非法/重复都整批拒绝；
//! - `apply` 只写自己负责的注册表/服务，写入带 `PluginId` owner；
//! - `rollback` 按 owner 撤回（覆盖项恢复先前条目），由流水线按 sink 逆序调用。

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::Value;

use crate::application::Application;
use crate::commands::CommandContribution;
use crate::debugger::DebugAdapterDescriptor;
use crate::file_types::FileTypeDescriptor;
use crate::language::psi::PsiContribution;
use crate::language::{LanguageDescriptor, SyntaxLanguage};
use crate::plugin::PluginId;
use crate::settings::SettingScope;

/// 贡献的所有者（稳定 `PluginId` + 用于运行时设置页标题的显示名）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContributionOwner {
    pub plugin: PluginId,
    pub display_name: String,
    pub description: String,
}

impl ContributionOwner {
    pub fn new(plugin: PluginId, display_name: impl Into<String>) -> Self {
        Self {
            plugin,
            display_name: display_name.into(),
            description: String::new(),
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// 仅知插件 id 时使用：显示名回退为插件 id。
    pub fn plugin_only(plugin: PluginId) -> Self {
        Self::new(plugin, plugin.as_str())
    }
}

/// 贡献种类（与 sink 一一对应，用于撤回记录与诊断）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ContributionKind {
    Command,
    Action,
    Settings,
    Language,
    FileType,
    Syntax,
    Psi,
    DebugAdapter,
}

impl fmt::Display for ContributionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Command => "command",
            Self::Action => "action",
            Self::Settings => "settings",
            Self::Language => "language",
            Self::FileType => "fileType",
            Self::Syntax => "syntax",
            Self::Psi => "psi",
            Self::DebugAdapter => "debugAdapter",
        })
    }
}

/// 声明式设置字段的值形态（运行时插件 JSON schema 的中性 DTO）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingValueKind {
    String,
    Boolean,
    Integer,
    Choice(Vec<String>),
}

impl SettingValueKind {
    pub fn validate(&self, value: &Value) -> Result<(), String> {
        match self {
            Self::String => value
                .is_string()
                .then_some(())
                .ok_or_else(|| "期望字符串".to_string()),
            Self::Boolean => value
                .is_boolean()
                .then_some(())
                .ok_or_else(|| "期望布尔值".to_string()),
            Self::Integer => value
                .as_i64()
                .map(|_| ())
                .or_else(|| value.as_u64().map(|_| ()))
                .ok_or_else(|| "期望整数".to_string()),
            Self::Choice(values) => {
                if values.is_empty() {
                    return Err("选项列表不能为空".to_string());
                }
                let Some(selected) = value.as_str() else {
                    return Err("期望选项字符串".to_string());
                };
                values
                    .iter()
                    .any(|candidate| candidate == selected)
                    .then_some(())
                    .ok_or_else(|| format!("`{selected}` 不在可选值列表中"))
            }
        }
    }
}

/// 一条声明式设置贡献（schema key + 标题/说明 + 作用域 + 类型/默认值）。
#[derive(Clone, Debug, PartialEq)]
pub struct SettingContribution {
    pub key: String,
    pub title: String,
    pub description: String,
    pub scope: SettingScope,
    pub kind: SettingValueKind,
    pub default: Value,
}

impl SettingContribution {
    pub fn new(
        key: impl Into<String>,
        title: impl Into<String>,
        scope: SettingScope,
        kind: SettingValueKind,
        default: Value,
    ) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            description: String::new(),
            scope,
            kind,
            default,
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.key.trim().is_empty() {
            return Err("设置 key 不能为空".to_string());
        }
        if self.title.trim().is_empty() {
            return Err(format!("设置 {} 的标题不能为空", self.key));
        }
        self.kind
            .validate(&self.default)
            .map_err(|message| format!("设置 {} 的默认值无效: {message}", self.key))
    }
}

/// 一条语法提供者贡献：语言 id + 可后台解析的 grammar 句柄。
pub struct SyntaxContribution {
    pub language_id: String,
    pub grammar: Arc<dyn SyntaxLanguage>,
}

impl SyntaxContribution {
    pub fn new(language_id: impl Into<String>, grammar: Arc<dyn SyntaxLanguage>) -> Self {
        Self {
            language_id: language_id.into(),
            grammar,
        }
    }
}

/// 一批待应用的贡献（按种类分组；内置投影、运行时握手与测试共用同一形状）。
#[derive(Default)]
pub struct ContributionBatch {
    pub commands: Vec<CommandContribution>,
    pub actions: Vec<crate::ui::action::ActionContribution>,
    pub action_groups: Vec<crate::ui::action::ActionGroupContribution>,
    pub settings: Vec<SettingContribution>,
    pub languages: Vec<LanguageDescriptor>,
    pub file_types: Vec<FileTypeDescriptor>,
    pub syntax: Vec<SyntaxContribution>,
    pub psi: Vec<PsiContribution>,
    pub debug_adapters: Vec<DebugAdapterDescriptor>,
}

impl ContributionBatch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
            && self.actions.is_empty()
            && self.action_groups.is_empty()
            && self.settings.is_empty()
            && self.languages.is_empty()
            && self.file_types.is_empty()
            && self.syntax.is_empty()
            && self.psi.is_empty()
            && self.debug_adapters.is_empty()
    }

    pub fn has_kind(&self, kind: ContributionKind) -> bool {
        match kind {
            ContributionKind::Command => !self.commands.is_empty(),
            ContributionKind::Action => !self.actions.is_empty() || !self.action_groups.is_empty(),
            ContributionKind::Settings => !self.settings.is_empty(),
            ContributionKind::Language => !self.languages.is_empty(),
            ContributionKind::FileType => !self.file_types.is_empty(),
            ContributionKind::Syntax => !self.syntax.is_empty(),
            ContributionKind::Psi => !self.psi.is_empty(),
            ContributionKind::DebugAdapter => !self.debug_adapters.is_empty(),
        }
    }
}

/// 单类贡献 sink：平台模块各自实现并注册到 [`ContributionPipeline`]。
pub trait ContributionSink {
    fn kind(&self) -> ContributionKind;

    /// 整批预校验；不得产生写入。
    fn validate(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String>;

    /// 应用本类贡献（写入需带 owner，失败时自身也应可被 `rollback` 清理）。
    fn apply(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), String>;

    /// 按 owner 撤回本类贡献，返回撤回条目数（覆盖项恢复先前条目）。
    fn rollback(&self, application: &Application, owner: &ContributionOwner) -> usize;
}

/// 流水线错误：指出失败的 sink 种类与具体原因。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContributionError {
    pub kind: Option<ContributionKind>,
    pub message: String,
}

impl ContributionError {
    fn at(kind: ContributionKind, message: impl Into<String>) -> Self {
        Self {
            kind: Some(kind),
            message: message.into(),
        }
    }
}

impl fmt::Display for ContributionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            Some(kind) => write!(f, "{} 贡献被拒绝: {}", kind, self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for ContributionError {}

/// 成功应用后的贡献记录：只记录实际应用过的 sink，撤回按此列表逆序执行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContributionReceipt {
    pub owner: ContributionOwner,
    pub applied: Vec<ContributionKind>,
}

impl ContributionReceipt {
    pub fn contains(&self, kind: ContributionKind) -> bool {
        self.applied.contains(&kind)
    }
}

struct PipelineInner {
    sinks: RefCell<Vec<Rc<dyn ContributionSink>>>,
}

/// 应用级贡献流水线服务；克隆共享同一 sink 注册表。
#[derive(Clone)]
pub struct ContributionPipeline {
    inner: Rc<PipelineInner>,
}

impl Default for ContributionPipeline {
    fn default() -> Self {
        Self::new()
    }
}

impl ContributionPipeline {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(PipelineInner {
                sinks: RefCell::new(Vec::new()),
            }),
        }
    }

    /// 注册 sink；同一种类后注册者替换先注册者（保持注册位置）。
    pub fn register_sink(&self, sink: Rc<dyn ContributionSink>) {
        let mut sinks = self.inner.sinks.borrow_mut();
        if let Some(slot) = sinks.iter_mut().find(|slot| slot.kind() == sink.kind()) {
            *slot = sink;
        } else {
            sinks.push(sink);
        }
    }

    pub fn kinds(&self) -> Vec<ContributionKind> {
        let mut kinds: Vec<_> = self
            .inner
            .sinks
            .borrow()
            .iter()
            .map(|sink| sink.kind())
            .collect();
        kinds.sort();
        kinds
    }

    fn sinks(&self) -> Vec<Rc<dyn ContributionSink>> {
        self.inner.sinks.borrow().clone()
    }

    /// 仅做整批预校验（不写入）；权限/重复/非法 schema 在此阶段整批拒绝。
    pub fn validate(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<(), ContributionError> {
        for sink in self.sinks() {
            if !batch.has_kind(sink.kind()) {
                continue;
            }
            sink.validate(application, owner, batch)
                .map_err(|message| ContributionError::at(sink.kind(), message))?;
        }
        Ok(())
    }

    /// 校验全部 sink 后按注册顺序应用；中途失败时连同当前 sink 逆序回滚已应用部分。
    pub fn apply(
        &self,
        application: &Application,
        owner: &ContributionOwner,
        batch: &ContributionBatch,
    ) -> Result<ContributionReceipt, ContributionError> {
        if batch.is_empty() {
            return Ok(ContributionReceipt {
                owner: owner.clone(),
                applied: Vec::new(),
            });
        }
        let sinks = self.sinks();
        self.validate(application, owner, batch)?;
        let mut applied: Vec<Rc<dyn ContributionSink>> = Vec::new();
        for sink in &sinks {
            if !batch.has_kind(sink.kind()) {
                continue;
            }
            match sink.apply(application, owner, batch) {
                Ok(()) => applied.push(Rc::clone(sink)),
                Err(message) => {
                    let _ = sink.rollback(application, owner);
                    for previous in applied.iter().rev() {
                        let _ = previous.rollback(application, owner);
                    }
                    return Err(ContributionError::at(sink.kind(), message));
                }
            }
        }
        Ok(ContributionReceipt {
            owner: owner.clone(),
            applied: applied.into_iter().map(|sink| sink.kind()).collect(),
        })
    }

    /// 按记录逆序撤回贡献，返回各 sink 报告的撤回条目总数。
    pub fn rollback(&self, application: &Application, receipt: &ContributionReceipt) -> usize {
        let sinks = self.sinks();
        let mut removed = 0usize;
        for kind in receipt.applied.iter().rev() {
            if let Some(sink) = sinks.iter().rev().find(|sink| sink.kind() == *kind) {
                removed += sink.rollback(application, &receipt.owner);
            }
        }
        removed
    }
}

impl Application {
    /// 应用级贡献流水线服务（PlatformServices::install 注册默认 sinks）。
    pub fn contribution_pipeline(&self) -> ContributionPipeline {
        self.services()
            .get::<ContributionPipeline>()
            .map(|pipeline| (*pipeline).clone())
            .expect("ContributionPipeline 在 PlatformServices::install 中注册")
    }
}

/// 把内置插件通过扩展点贡献的声明式数据（文件类型/语言）投影进注册表 sink，
/// 并返回每个失败项；扩展点条目本身已带 PluginId owner。
pub fn materialize_extension_points(application: &Application) -> Vec<ContributionError> {
    use crate::file_types::FILE_TYPE_EP;
    use crate::language::LANGUAGE_EP;

    fn push(
        batches: &mut Vec<(PluginId, ContributionBatch)>,
        plugin: PluginId,
        apply: &mut dyn FnMut(&mut ContributionBatch),
    ) {
        if let Some((_, batch)) = batches.iter_mut().find(|(id, _)| *id == plugin) {
            apply(batch);
        } else {
            let mut batch = ContributionBatch::new();
            apply(&mut batch);
            batches.push((plugin, batch));
        }
    }

    let mut batches: Vec<(PluginId, ContributionBatch)> = Vec::new();
    for entry in application.extensions().items(&FILE_TYPE_EP) {
        let descriptor = (*entry.value).clone();
        push(&mut batches, entry.plugin, &mut |batch| {
            batch.file_types.push(descriptor.clone());
        });
    }
    for entry in application.extensions().items(&LANGUAGE_EP) {
        let descriptor = (*entry.value).clone();
        push(&mut batches, entry.plugin, &mut |batch| {
            batch.languages.push(descriptor.clone());
        });
    }

    let pipeline = application.contribution_pipeline();
    let mut failures = Vec::new();
    for (plugin, batch) in batches {
        let owner = ContributionOwner::plugin_only(plugin);
        if let Err(error) = pipeline.apply(application, &owner, &batch) {
            failures.push(error);
        }
    }
    failures
}

/// 校验一份设置贡献批次的重复 key（供 SettingsSink 与契约测试复用）。
pub(crate) fn duplicate_setting_keys(settings: &[SettingContribution]) -> Option<String> {
    let mut seen = BTreeSet::new();
    settings
        .iter()
        .find(|setting| !seen.insert(setting.key.clone()))
        .map(|setting| setting.key.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempProject;

    struct FailingSink;

    struct FakeGrammar(&'static str);

    impl crate::language::SyntaxLanguage for FakeGrammar {
        fn parse(
            &self,
            _text: &str,
        ) -> Result<crate::language::SyntaxSnapshot, crate::language::SyntaxError> {
            Ok(crate::language::SyntaxSnapshot::empty(self.0))
        }
    }

    impl ContributionSink for FailingSink {
        fn kind(&self) -> ContributionKind {
            ContributionKind::Syntax
        }

        fn validate(
            &self,
            _application: &Application,
            _owner: &ContributionOwner,
            _batch: &ContributionBatch,
        ) -> Result<(), String> {
            Ok(())
        }

        fn apply(
            &self,
            _application: &Application,
            _owner: &ContributionOwner,
            _batch: &ContributionBatch,
        ) -> Result<(), String> {
            Err("注入的 sink 应用失败".into())
        }

        fn rollback(&self, _application: &Application, _owner: &ContributionOwner) -> usize {
            0
        }
    }

    #[test]
    fn pipeline_validates_all_sinks_before_any_write_and_rolls_back_on_apply_failure() {
        let temp = TempProject::new("contribution-pipeline-rollback");
        let (app, _project) = temp.open_folder().expect("打开临时工程");
        app.extensions()
            .declare(&crate::commands::COMMAND_EP)
            .expect("声明命令 EP");
        let pipeline = app.contribution_pipeline();

        // 校验失败：设置默认值非法时命令也不能写入。
        let mut bad = ContributionBatch::new();
        bad.commands.push(CommandContribution::new(
            "pipeline.good.command",
            "Good",
            &[],
            |_| {},
        ));
        bad.settings.push(SettingContribution::new(
            "pipeline.bad.setting",
            "Bad",
            SettingScope::Application,
            SettingValueKind::Integer,
            Value::String("not-int".into()),
        ));
        let owner = ContributionOwner::plugin_only(PluginId("pipeline.test"));
        let error = pipeline
            .apply(&app, &owner, &bad)
            .expect_err("非法 schema 应整批拒绝");
        assert_eq!(error.kind, Some(ContributionKind::Settings));
        assert!(
            app.extensions()
                .items(&crate::commands::COMMAND_EP)
                .is_empty()
        );

        // 应用失败：前序 sink 已写入，后序 sink 失败时逆序回滚。
        let pipeline = ContributionPipeline::new();
        crate::commands::install_contribution_sink(&pipeline);
        pipeline.register_sink(Rc::new(FailingSink));
        let mut batch = ContributionBatch::new();
        batch.commands.push(CommandContribution::new(
            "pipeline.rollback.command",
            "Rollback",
            &[],
            |_| {},
        ));
        batch.syntax.push(SyntaxContribution::new(
            "rollback-lang",
            Arc::new(FakeGrammar("rollback-lang")),
        ));
        let error = pipeline
            .apply(&app, &owner, &batch)
            .expect_err("注入 sink 失败应回滚");
        assert_eq!(error.kind, Some(ContributionKind::Syntax));
        assert!(
            app.extensions()
                .items(&crate::commands::COMMAND_EP)
                .is_empty(),
            "失败批次不能留下命令贡献"
        );
    }

    fn declare_pipeline_extension_points(application: &Application) {
        crate::commands::declare_extensions(application).expect("声明命令 EP");
        crate::settings_pages::declare_extensions(application).expect("声明设置页 EP");
        crate::ui::settings::declare_extensions(application).expect("声明统一设置 EP");
        crate::file_types::declare_extensions(application).expect("声明文件类型 EP");
        crate::debugger::declare_extensions(application).expect("声明调试适配器 EP");
        application
            .extensions()
            .declare(&crate::language::LANGUAGE_EP)
            .expect("声明语言 EP");
    }

    #[test]
    fn contribution_pipeline_applies_all_sinks_with_owner_and_rolls_back_restoring_overrides() {
        let temp = TempProject::new("contribution-six-sinks");
        let (app, _project) = temp.open_folder().expect("打开临时工程");
        declare_pipeline_extension_points(&app);
        let pipeline = app.contribution_pipeline();

        let builtin = PluginId("builtin.owner");
        let plugin = PluginId("pipeline.test");
        let owner =
            ContributionOwner::new(plugin, "Pipeline Test").with_description("流水线契约测试插件");

        // 先准备会被插件覆盖的内置状态。
        let builtin_language = crate::language::LanguageDescriptor::new(
            "shared-lang",
            "Builtin Language",
            [crate::vfs::FileType::new("shared")],
        )
        .with_syntax("builtin-syntax");
        app.services()
            .get::<crate::language::LanguageRegistry>()
            .expect("LanguageRegistry")
            .register_owned(builtin, builtin_language.clone())
            .expect("注册内置语言");
        let builtin_file_type =
            crate::file_types::FileTypeDescriptor::new("shared", "Shared").with_extension("old");
        app.services()
            .get::<crate::file_types::FileTypeRegistry>()
            .expect("FileTypeRegistry")
            .register_owned(builtin, builtin_file_type.clone())
            .expect("注册内置文件类型");
        app.syntax_registry().register_owned(
            builtin,
            "shared-syntax",
            Arc::new(FakeGrammar("builtin-syntax")),
        );

        let batch = ContributionBatch {
            commands: vec![CommandContribution::new(
                "pipeline.test.command",
                "Pipeline Command",
                &[],
                |_| {},
            )],
            actions: Vec::new(),
            action_groups: Vec::new(),
            settings: vec![
                SettingContribution::new(
                    "pipeline.test.mode",
                    "Mode",
                    SettingScope::Application,
                    SettingValueKind::Choice(vec!["fast".into(), "safe".into()]),
                    serde_json::json!("safe"),
                )
                .with_description("模式"),
            ],
            languages: vec![
                crate::language::LanguageDescriptor::new(
                    "shared-lang",
                    "Plugin Language",
                    [crate::vfs::FileType::new("shared")],
                )
                .with_syntax("plugin-syntax"),
            ],
            file_types: vec![
                crate::file_types::FileTypeDescriptor::new("shared", "Plugin Shared")
                    .with_extension("new"),
            ],
            syntax: vec![SyntaxContribution::new(
                "shared-syntax",
                Arc::new(FakeGrammar("plugin-syntax")),
            )],
            psi: Vec::new(),
            debug_adapters: vec![crate::debugger::DebugAdapterDescriptor::new(
                "pipeline.test.dap",
                "Pipeline DAP",
                crate::debugger::DebugAdapterConfig::new("pipeline-dap"),
            )],
        };

        let receipt = pipeline.apply(&app, &owner, &batch).expect("应用全部 sink");
        assert_eq!(
            receipt.applied,
            vec![
                ContributionKind::Command,
                ContributionKind::Settings,
                ContributionKind::Language,
                ContributionKind::FileType,
                ContributionKind::Syntax,
                ContributionKind::DebugAdapter,
            ]
        );
        assert!(
            app.extensions()
                .items(&crate::commands::COMMAND_EP)
                .iter()
                .any(|entry| entry.value.id == "pipeline.test.command" && entry.plugin == plugin)
        );
        assert!(app.settings_service().is_registered("pipeline.test.mode"));
        assert_eq!(
            app.settings_service()
                .get_raw("pipeline.test.mode")
                .expect("读取默认设置"),
            serde_json::json!("safe")
        );
        let mut pages = app
            .extensions()
            .items(&crate::ui::settings::APPLICATION_CONFIGURABLE_EP);
        pages.extend(
            app.extensions()
                .items(&crate::ui::settings::PROJECT_CONFIGURABLE_EP),
        );
        assert!(pages.iter().any(|page| {
            page.plugin == plugin
                && page.value.id == "runtime.pipeline.test.settings"
                && page.value.display_name == "Pipeline Test 设置"
                && page.value.kind
                    == crate::ui::settings::ConfigurablePageKind::Custom {
                        factory_key: crate::ui::settings::SCHEMA_FORM_FACTORY_KEY.to_string(),
                    }
        }));
        let languages = app
            .services()
            .get::<crate::language::LanguageRegistry>()
            .expect("LanguageRegistry");
        assert_eq!(languages.owner_of("shared-lang"), Some(plugin));
        assert_eq!(
            languages.descriptor("shared-lang").expect("覆盖语言").name,
            "Plugin Language"
        );
        let file_types = app
            .services()
            .get::<crate::file_types::FileTypeRegistry>()
            .expect("FileTypeRegistry");
        assert_eq!(file_types.owner_of("shared"), Some(plugin));
        assert_eq!(
            file_types.classify(std::path::Path::new("a.new")).as_str(),
            "shared",
            "覆盖后的文件类型扩展名生效"
        );
        assert_eq!(
            file_types.classify(std::path::Path::new("a.old")).as_str(),
            "unknown",
            "同 id 覆盖后旧扩展名被替换"
        );
        assert_eq!(
            app.syntax_registry().owner_of("shared-syntax"),
            Some(plugin)
        );
        assert_eq!(
            app.syntax_registry()
                .parse("shared-syntax", "")
                .unwrap()
                .language_id,
            "plugin-syntax"
        );
        assert!(
            app.extensions()
                .items(&crate::debugger::DEBUG_ADAPTER_EP)
                .iter()
                .any(|entry| entry.value.id == "pipeline.test.dap")
        );

        let removed = pipeline.rollback(&app, &receipt);
        assert!(removed > 0, "回执应报告撤回条目");
        assert!(
            app.extensions()
                .items(&crate::commands::COMMAND_EP)
                .iter()
                .all(|entry| entry.plugin != plugin)
        );
        assert!(!app.settings_service().is_registered("pipeline.test.mode"));
        let mut pages = app
            .extensions()
            .items(&crate::ui::settings::APPLICATION_CONFIGURABLE_EP);
        pages.extend(
            app.extensions()
                .items(&crate::ui::settings::PROJECT_CONFIGURABLE_EP),
        );
        assert!(pages.iter().all(|page| page.plugin != plugin));
        assert!(
            crate::settings_pages::pages(&app)
                .iter()
                .all(|page| page.plugin != plugin)
        );
        assert_eq!(languages.owner_of("shared-lang"), Some(builtin));
        assert_eq!(
            languages.descriptor("shared-lang").expect("内置语言恢复"),
            builtin_language
        );
        assert_eq!(file_types.owner_of("shared"), Some(builtin));
        assert_eq!(
            file_types.descriptor("shared").expect("内置文件类型恢复"),
            builtin_file_type
        );
        assert_eq!(
            file_types.classify(std::path::Path::new("a.old")).as_str(),
            "shared"
        );
        assert_eq!(
            file_types.classify(std::path::Path::new("a.new")).as_str(),
            "unknown"
        );
        assert_eq!(
            app.syntax_registry().owner_of("shared-syntax"),
            Some(builtin)
        );
        assert_eq!(
            app.syntax_registry()
                .parse("shared-syntax", "")
                .unwrap()
                .language_id,
            "builtin-syntax"
        );
        assert!(
            app.extensions()
                .items(&crate::debugger::DEBUG_ADAPTER_EP)
                .iter()
                .all(|entry| entry.plugin != plugin)
        );

        // 撤回后同一 owner 可重装，不撞重复 key/条目。
        let reapply = pipeline.apply(&app, &owner, &batch).expect("重装贡献");
        assert!(app.settings_service().is_registered("pipeline.test.mode"));
        assert_eq!(languages.owner_of("shared-lang"), Some(plugin));
        pipeline.rollback(&app, &reapply);
        assert_eq!(languages.owner_of("shared-lang"), Some(builtin));
    }
}
