//! 设置窗口「Git」页（`vcs.git`，Version Control 子页，由 bundled `git` 插件贡献）。
//!
//! 机制/行为/文案参考 IDEA Community（Apache-2.0）与 `.scratch/specs/vcs-git.md`；几何依据
//! 真实参考图 `.scratch/idea-ref/settings/vcs.git.png`（884×692，页面可横向/纵向滚动）。
//!
//! 页面使用声明式 `FormPageSpec`：flat 设置键（24 个 Project/Application raw key）由框架注册
//! schema/校验/稀疏 Apply；静态复选/spinner/下拉走声明式行；路径行（全局/项目覆盖输入与真实
//! `git --version` Test）、GPG 状态、受保护分支文本（分号拆分/正则校验）、Update 枚举单选与
//! incoming 策略复选由单个 Custom 覆盖区块经 `FormPageHooks` 接入统一 dirty/validate/updates/
//! mark_saved/reset；`extra_text` 钩子在 discard 时回填路径/受保护分支输入框。
//!
//! 未接线登记：GPG 配置弹层、文件选择器、rebase/merge/stash/fetch/credential helper/staging area
//! 的 Git 运行期行为仅持久化；Update 信息过滤行/Cherry-Pick 条件组按缺少服务与 registry 默认关闭
//! 不渲染；GitProtectedBranchProvider 扩展点无实现（只读规则为空）。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use keyide_platform::application::Project;
use keyide_platform::regex_support::Regex;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::{InputEvent, InputState};
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, IntoElement, ParentElement as _,
    SharedString, Styled as _, Subscription, Window, div, px,
};
use keyide_ui::api::settings::ui::controls;

use keyide_ui::api::settings::pages::SettingsPagesHost as IdeaSettingsPages;
use keyide_ui::api::settings::pages::form::{
    ChoiceOption, Cond, ControlKind, ControlSpec, FormPageHooks, FormPageModule, FormPageSpec,
    FormRow,
};
use keyide_ui::api::settings::pages::raw_keys::RawKeySet;
use keyide_ui::api::settings::pages::widgets;
use keyide_ui::api::settings::ui::page_module::{PageInitContext, SettingsPageModule};

const PAGE_ID: &str = "vcs.git";
const PREFIX: &str = "idea.settings.vcs.git";
const PAGE_WIDTH: f32 = 611.;
const PAGE_HEIGHT: f32 = 980.;
const SCROLL_WIDTH: f32 = 636.;

const KEY_PROJECT_PATH: &str = "project_path_to_git";
const KEY_GLOBAL_PATH: &str = "global_path_to_git";
const KEY_PUSH_AUTO_UPDATE: &str = "push_auto_update";
const KEY_ROOT_SYNC: &str = "root_sync";
const KEY_CRLF: &str = "warn_about_crlf";
const KEY_DETACHED: &str = "warn_about_detached_head";
const KEY_LARGE_FILES: &str = "warn_about_large_files";
const KEY_LARGE_LIMIT: &str = "warn_about_large_files_limit_mb";
const KEY_BAD_NAMES: &str = "warn_about_bad_file_names";
const KEY_UPDATE_METHOD: &str = "update_method";
const KEY_SAVE_POLICY: &str = "save_changes_policy";
const KEY_FETCH_TAGS: &str = "fetch_tags_mode";
const KEY_INCOMING: &str = "incoming_commits_check_strategy";
const KEY_PREVIEW_PUSH: &str = "preview_push_on_commit_and_push";
const KEY_PROTECTED_ONLY: &str = "preview_push_protected_only";
const KEY_CHERRY_SUFFIX: &str = "add_suffix_to_cherry_picks";
const KEY_PROTECTED_PATTERNS: &str = "force_push_prohibited_patterns";
const KEY_SYNC_PROTECTION: &str = "synchronize_branch_protection_rules";
const KEY_EXCLUDE_IGNORED: &str = "exclude_ignored_directories";
const KEY_STAGING: &str = "enable_staging_area";
const KEY_CREDENTIAL_HELPER: &str = "use_credential_helper";
const KEY_COMBINE_STASH: &str = "combine_stashes_and_shelves";
const KEY_STASH_LOCAL: &str = "stash_compare_with_local";
const KEY_EMPTY_CHERRY: &str = "empty_cherry_pick_strategy";

const DEFAULT_PATTERNS: [&str; 2] = ["master", "main"];
const ICON_MUTED: u32 = 0x86_8A_91;

fn elem(suffix: &str) -> String {
    format!("settings-vcs-git-{suffix}")
}

fn key_of(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

fn validate_null_or_string(value: &Value) -> Result<(), String> {
    if value.is_null() || value.is_string() {
        Ok(())
    } else {
        Err("路径必须为字符串或 null".to_string())
    }
}

fn validate_pattern_array(value: &Value) -> Result<(), String> {
    let Some(items) = value.as_array() else {
        return Err("受保护分支模式必须为字符串数组".to_string());
    };
    if items.iter().all(Value::is_string) {
        Ok(())
    } else {
        Err("受保护分支模式数组项必须为字符串".to_string())
    }
}

fn validate_limit(value: &Value) -> Result<(), String> {
    match value.as_i64() {
        Some(number) if (1..=100_000).contains(&number) => Ok(()),
        Some(_) => Err("请输入 1 到 100000 的数字".to_string()),
        None => Err("需要整数".to_string()),
    }
}

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .value(
            KEY_PROJECT_PATH,
            SettingScope::Project,
            Value::Null,
            validate_null_or_string,
        )
        .value(
            KEY_GLOBAL_PATH,
            SettingScope::Application,
            Value::Null,
            validate_null_or_string,
        )
        .bool(KEY_PUSH_AUTO_UPDATE, SettingScope::Project, false)
        .choice(
            KEY_ROOT_SYNC,
            SettingScope::Project,
            "not_decided",
            &["not_decided", "sync", "dont_sync"],
        )
        .bool(KEY_CRLF, SettingScope::Project, true)
        .bool(KEY_DETACHED, SettingScope::Project, true)
        .bool(KEY_LARGE_FILES, SettingScope::Project, true)
        .value(
            KEY_LARGE_LIMIT,
            SettingScope::Project,
            json!(50),
            validate_limit,
        )
        .bool(KEY_BAD_NAMES, SettingScope::Project, true)
        .choice(
            KEY_UPDATE_METHOD,
            SettingScope::Project,
            "merge",
            &["merge", "rebase"],
        )
        .choice(
            KEY_SAVE_POLICY,
            SettingScope::Project,
            "shelve",
            &["stash", "shelve"],
        )
        .choice(
            KEY_FETCH_TAGS,
            SettingScope::Project,
            "default",
            &["default", "prune_tags", "all_tags", "no_tags"],
        )
        .choice(
            KEY_INCOMING,
            SettingScope::Project,
            "ls_remote",
            &["ls_remote", "fetch", "none"],
        )
        .bool(KEY_PREVIEW_PUSH, SettingScope::Project, true)
        .bool(KEY_PROTECTED_ONLY, SettingScope::Project, false)
        .bool(KEY_CHERRY_SUFFIX, SettingScope::Project, true)
        .value(
            KEY_PROTECTED_PATTERNS,
            SettingScope::Project,
            json!(DEFAULT_PATTERNS),
            validate_pattern_array,
        )
        .bool(KEY_SYNC_PROTECTION, SettingScope::Project, true)
        .bool(KEY_EXCLUDE_IGNORED, SettingScope::Project, false)
        .bool(KEY_STAGING, SettingScope::Application, false)
        .bool(KEY_CREDENTIAL_HELPER, SettingScope::Application, false)
        .bool(KEY_COMBINE_STASH, SettingScope::Application, false)
        .bool(KEY_STASH_LOCAL, SettingScope::Application, true)
        .choice(
            KEY_EMPTY_CHERRY,
            SettingScope::Application,
            "skip",
            &["skip", "create_empty"],
        )
}

fn detect_git_path() -> String {
    if let Some(configured) = std::env::var_os("KEYIDE_GIT")
        && !configured.is_empty()
    {
        return PathBuf::from(configured).display().to_string();
    }
    let names: &[&str] = if cfg!(windows) {
        &["git.exe", "git"]
    } else {
        &["git", "git.exe"]
    };
    if let Some(entries) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&entries) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return candidate.display().to_string();
                }
            }
        }
    }
    if cfg!(windows) {
        "git.exe".to_string()
    } else {
        "git".to_string()
    }
}

fn parse_patterns(text: &str) -> Vec<String> {
    text.split(';')
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
fn patterns_text(value: &Value) -> String {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(";")
        })
        .unwrap_or_else(|| DEFAULT_PATTERNS.join(";"))
}

fn validate_pattern(pattern: &str) -> Result<(), String> {
    Regex::new(pattern).map(|_| ()).map_err(|error| {
        let cause = error
            .to_string()
            .lines()
            .next()
            .unwrap_or("无效的正则表达式")
            .to_string();
        format!("跳过无效的受保护分支模式 '{pattern}': {cause}")
    })
}

fn string_field<'a>(
    loaded: &'a std::collections::BTreeMap<String, Value>,
    field: &str,
    default: &'a str,
) -> &'a str {
    loaded.get(field).and_then(Value::as_str).unwrap_or(default)
}

fn bool_field(
    loaded: &std::collections::BTreeMap<String, Value>,
    field: &str,
    default: bool,
) -> bool {
    loaded
        .get(field)
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

#[derive(Clone)]
struct GitBaseline {
    project_path: Option<String>,
    global_path: Option<String>,
    override_checked: bool,
    path_text: String,
    protected_patterns: Vec<String>,
    protected_text: String,
    update_method: String,
    save_policy: String,
    incoming: String,
    root_sync: String,
    stash_local: bool,
}

impl GitBaseline {
    fn from_loaded(loaded: &std::collections::BTreeMap<String, Value>) -> Self {
        let project_path = loaded
            .get(KEY_PROJECT_PATH)
            .and_then(Value::as_str)
            .map(str::to_string);
        let global_path = loaded
            .get(KEY_GLOBAL_PATH)
            .and_then(Value::as_str)
            .map(str::to_string);
        let override_checked = project_path.is_some();
        let path_text = if override_checked {
            project_path.clone().unwrap_or_default()
        } else {
            global_path.clone().unwrap_or_default()
        };
        let protected = loaded
            .get(KEY_PROTECTED_PATTERNS)
            .cloned()
            .unwrap_or_else(|| json!(DEFAULT_PATTERNS));
        let protected_patterns: Vec<String> = protected
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        Self {
            project_path,
            global_path,
            override_checked,
            path_text,
            protected_text: protected_patterns.join(";"),
            protected_patterns,
            update_method: string_field(loaded, KEY_UPDATE_METHOD, "merge").to_string(),
            save_policy: string_field(loaded, KEY_SAVE_POLICY, "shelve").to_string(),
            incoming: string_field(loaded, KEY_INCOMING, "ls_remote").to_string(),
            root_sync: string_field(loaded, KEY_ROOT_SYNC, "not_decided").to_string(),
            stash_local: bool_field(loaded, KEY_STASH_LOCAL, true),
        }
    }
}

struct GitUiState {
    baseline: GitBaseline,
    path_text: String,
    override_checked: bool,
    protected_text: String,
    protected_error: Option<String>,
    update_method: String,
    save_policy: String,
    incoming: String,
    root_sync: String,
    stash_local: bool,
    test_result: Option<(bool, String)>,
    auto_path: String,
    gpg_root: bool,
}

impl GitUiState {
    fn path_values(&self) -> (Option<String>, Option<String>) {
        let trimmed = self.path_text.trim().to_string();
        let value = (!trimmed.is_empty()).then_some(trimmed);
        if self.override_checked {
            (value, self.baseline.global_path.clone())
        } else {
            (None, value)
        }
    }

    fn is_dirty(&self) -> bool {
        let (project, global) = self.path_values();
        let path_dirty = self.override_checked != self.baseline.override_checked
            || project != self.baseline.project_path
            || global != self.baseline.global_path
            || self.path_text.trim() != self.baseline.path_text.trim();
        path_dirty
            || self.protected_text != self.baseline.protected_text
            || self.update_method != self.baseline.update_method
            || self.save_policy != self.baseline.save_policy
            || self.incoming != self.baseline.incoming
            || self.root_sync != self.baseline.root_sync
            || self.stash_local != self.baseline.stash_local
    }

    fn updates(&self) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        let (project, global) = self.path_values();
        if project != self.baseline.project_path {
            updates.push((
                key_of(KEY_PROJECT_PATH),
                SettingScope::Project,
                project
                    .as_deref()
                    .map_or(Value::Null, |text| Value::String(text.to_string())),
            ));
        }
        if global != self.baseline.global_path {
            updates.push((
                key_of(KEY_GLOBAL_PATH),
                SettingScope::Application,
                global
                    .as_deref()
                    .map_or(Value::Null, |text| Value::String(text.to_string())),
            ));
        }
        let patterns = parse_patterns(&self.protected_text);
        if patterns != self.baseline.protected_patterns {
            updates.push((
                key_of(KEY_PROTECTED_PATTERNS),
                SettingScope::Project,
                Value::Array(patterns.into_iter().map(Value::String).collect()),
            ));
        }
        for (field, scope, current, previous) in [
            (
                KEY_UPDATE_METHOD,
                SettingScope::Project,
                &self.update_method,
                &self.baseline.update_method,
            ),
            (
                KEY_SAVE_POLICY,
                SettingScope::Project,
                &self.save_policy,
                &self.baseline.save_policy,
            ),
            (
                KEY_INCOMING,
                SettingScope::Project,
                &self.incoming,
                &self.baseline.incoming,
            ),
            (
                KEY_ROOT_SYNC,
                SettingScope::Project,
                &self.root_sync,
                &self.baseline.root_sync,
            ),
        ] {
            if current != previous {
                updates.push((key_of(field), scope, Value::String(current.clone())));
            }
        }
        if self.stash_local != self.baseline.stash_local {
            updates.push((
                key_of(KEY_STASH_LOCAL),
                SettingScope::Application,
                Value::Bool(self.stash_local),
            ));
        }
        updates
    }

    fn mark_saved(&mut self) {
        let (project, global) = self.path_values();
        let override_checked = project.is_some();
        let path_text = self.path_text.clone();
        let protected_text = self.protected_text.clone();
        let patterns = parse_patterns(&protected_text);
        self.baseline = GitBaseline {
            project_path: project,
            global_path: global,
            override_checked,
            path_text,
            protected_patterns: patterns,
            protected_text,
            update_method: self.update_method.clone(),
            save_policy: self.save_policy.clone(),
            incoming: self.incoming.clone(),
            root_sync: self.root_sync.clone(),
            stash_local: self.stash_local,
        };
        self.protected_error = None;
    }

    fn apply_loaded(&mut self, loaded: &std::collections::BTreeMap<String, Value>) {
        let baseline = GitBaseline::from_loaded(loaded);
        self.path_text = baseline.path_text.clone();
        self.override_checked = baseline.override_checked;
        self.protected_text = baseline.protected_text.clone();
        self.protected_error = None;
        self.update_method = baseline.update_method.clone();
        self.save_policy = baseline.save_policy.clone();
        self.incoming = baseline.incoming.clone();
        self.root_sync = baseline.root_sync.clone();
        self.stash_local = baseline.stash_local;
        self.test_result = None;
        self.baseline = baseline;
    }
}

fn run_git_test(path: &str, auto_path: &str) -> (bool, String) {
    let executable = if path.trim().is_empty() {
        auto_path
    } else {
        path.trim()
    };
    match std::process::Command::new(executable)
        .arg("--version")
        .output()
    {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let line = stdout.lines().next().unwrap_or("").trim();
            let version = line.strip_prefix("git version ").unwrap_or(line);
            if version.is_empty() {
                (
                    false,
                    format!("无法识别 Git 可执行文件 {executable} 的版本"),
                )
            } else {
                (true, format!("Git 版本为 {version}"))
            }
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr.lines().next().unwrap_or("").trim();
            let message = format!("无法识别 Git 可执行文件 {executable} 的版本");
            if detail.is_empty() {
                (false, message)
            } else {
                (false, format!("{message}: {detail}"))
            }
        }
        Err(error) => (
            false,
            format!("无法识别 Git 可执行文件 {executable} 的版本: {error}"),
        ),
    }
}

fn build_spec(
    state: Rc<RefCell<GitUiState>>,
    path_input: Entity<InputState>,
    protected_input: Entity<InputState>,
    settings: Option<SettingsService>,
    weak: keyide_ui::api::kit::WeakEntity<IdeaSettingsPages>,
    subscriptions: Vec<Subscription>,
) -> FormPageSpec {
    let hook_dirty = Rc::clone(&state);
    let hook_validate = Rc::clone(&state);
    let hook_updates = Rc::clone(&state);
    let hook_saved = Rc::clone(&state);
    let hook_reset = Rc::clone(&state);
    let hook_extra_text = Rc::clone(&state);
    let settings_for_reset = settings.clone();
    let hooks = FormPageHooks {
        dirty: Some(Rc::new(move || hook_dirty.borrow().is_dirty())),
        validate: Some(Rc::new(move || {
            let mut st = hook_validate.borrow_mut();
            let mut error = None;
            for pattern in parse_patterns(&st.protected_text) {
                if let Err(message) = validate_pattern(&pattern) {
                    error = Some(message);
                    break;
                }
            }
            st.protected_error = error.clone();
            match error {
                Some(message) => Err(message),
                None => Ok(()),
            }
        })),
        updates: Some(Rc::new(move || hook_updates.borrow().updates())),
        mark_saved: Some(Rc::new(move || hook_saved.borrow_mut().mark_saved())),
        reset: Some(Rc::new(move || {
            let loaded = keys().load_all(settings_for_reset.as_ref());
            hook_reset.borrow_mut().apply_loaded(&loaded);
        })),
        extra_text: Some(Rc::new(move |field| {
            let st = hook_extra_text.borrow();
            match field {
                "git_path" => Some(st.path_text.clone()),
                "protected_branches" => Some(st.protected_text.clone()),
                _ => None,
            }
        })),
    };

    let overlay_state = Rc::clone(&state);
    let overlay_path = path_input.clone();
    let overlay_protected = protected_input.clone();
    let overlay_weak = weak.clone();

    let mut spec = FormPageSpec::new(PAGE_ID, PREFIX, PAGE_WIDTH, PAGE_HEIGHT)
        .with_keys(keys())
        .extra_input("git_path", path_input)
        .extra_input("protected_branches", protected_input)
        .content_width(SCROLL_WIDTH)
        .with_hooks(hooks)
        .row(FormRow::checkbox(
            KEY_EXCLUDE_IGNORED,
            "自动从分析中排除被忽略的目录",
            0.,
            63.,
        ))
        .row(FormRow::label("commit-title", "提交", 0., 112., 100.))
        .row(FormRow::separator(
            "commit-line",
            34.,
            121.,
            PAGE_WIDTH - 34.,
        ))
        .row(FormRow::checkbox(KEY_STAGING, "启用暂存区域", 24., 141.))
        .row(FormRow::comment(
            "staging-comment",
            "这将禁用更改列表支持。仅适用于非模式提交界面。",
            48.,
            165.,
            540.,
            15.,
        ))
        .row(FormRow::checkbox(
            KEY_CRLF,
            "如果即将提交 CRLF 行分隔符，则发出警告",
            24.,
            193.,
        ))
        .row(FormRow::checkbox(
            KEY_DETACHED,
            "在游离的 HEAD 中或变基期间提交时发出警告",
            24.,
            222.,
        ))
        .row(FormRow::checkbox(
            KEY_LARGE_FILES,
            "提交大于以下大小的文件时发出警告:",
            24.,
            256.,
        ))
        .row(FormRow::control(ControlSpec {
            field: KEY_LARGE_LIMIT,
            kind: ControlKind::Spinner {
                min: 1,
                max: 100_000,
                step: 1,
                unit: Some("MB"),
            },
            x: 283.,
            y: 251.,
            width: 104.,
            compact_combo: false,
            menu_min_width: 0.,
            unit_at: Some((393., 260., 60., 16.)),
            enabled_if: Some(Cond::bool_is(KEY_LARGE_FILES, true)),
            visible_if: None,
        }))
        .row(FormRow::checkbox(
            KEY_BAD_NAMES,
            "提交名称可能会导致其他系统出现问题的文件时发出警告",
            24.,
            291.,
        ))
        .row(FormRow::checkbox(
            KEY_CHERRY_SUFFIX,
            "在挑选推送到受保护分支的提交时，添加 'cherry-picked from <hash>' 后缀",
            24.,
            320.,
        ))
        .row(FormRow::label("push-title", "推送", 0., 409., 100.))
        .row(FormRow::separator("push-line", 34., 418., PAGE_WIDTH - 34.))
        .row(FormRow::checkbox(
            KEY_PUSH_AUTO_UPDATE,
            "如果当前分支的推送被拒，则自动更新",
            24.,
            438.,
        ))
        .row(FormRow::checkbox(
            KEY_PREVIEW_PUSH,
            "显示提交和推送的推送对话框",
            24.,
            467.,
        ))
        .row(
            FormRow::checkbox(
                KEY_PROTECTED_ONLY,
                "仅在提交到受保护分支时显示推送对话框",
                48.,
                496.,
            )
            .enabled_if(Cond::bool_is(KEY_PREVIEW_PUSH, true)),
        )
        .row(FormRow::label("update-title", "更新", 0., 612., 100.))
        .row(FormRow::separator(
            "update-line",
            34.,
            621.,
            PAGE_WIDTH - 34.,
        ))
        .row(FormRow::checkbox(
            KEY_SYNC_PROTECTION,
            "从 GitHub 加载分支保护规则",
            48.,
            562.,
        ))
        .row(FormRow::comment(
            "sync-protection-comment",
            "将 GitHub 规则添加到本地规则中，并在每次提取时进行同步",
            72.,
            587.,
            540.,
            15.,
        ))
        .row(FormRow::label(
            "fetch-tags-label",
            "提取标签:",
            0.,
            788.,
            100.,
        ))
        .row(FormRow::control(ControlSpec::combo(
            KEY_FETCH_TAGS,
            vec![
                ChoiceOption::string("default", "自动", "default"),
                ChoiceOption::string("prune_tags", "同步", "prune_tags"),
                ChoiceOption::string("all_tags", "始终", "all_tags"),
                ChoiceOption::string("no_tags", "从不", "no_tags"),
            ],
            110.,
            783.,
            240.,
        )))
        .row(FormRow::checkbox(
            KEY_CREDENTIAL_HELPER,
            "使用凭据帮助程序",
            0.,
            822.,
        ))
        .row(FormRow::label("stash-title", "隐藏", 0., 852., 100.))
        .row(FormRow::separator(
            "stash-line",
            34.,
            861.,
            PAGE_WIDTH - 34.,
        ))
        .row(FormRow::checkbox(
            KEY_COMBINE_STASH,
            "将隐藏和搁置合并到一个标签页中",
            24.,
            880.,
        ))
        .row(FormRow::label(
            "stash-diff-label",
            "调用“显示差异”时，比较隐藏的更改:",
            24.,
            909.,
            360.,
        ));
    for subscription in subscriptions {
        spec = spec.extra_subscription(subscription);
    }
    spec.row(FormRow::custom(
        "overlay",
        0.,
        0.,
        PAGE_WIDTH,
        PAGE_HEIGHT,
        move |_view, s, cx| {
            render_overlay(
                &overlay_state,
                &overlay_path,
                &overlay_protected,
                &overlay_weak,
                s,
                cx,
            )
        },
    ))
}

#[allow(clippy::too_many_arguments)]
fn render_overlay(
    state: &Rc<RefCell<GitUiState>>,
    path_input: &Entity<InputState>,
    protected_input: &Entity<InputState>,
    weak: &keyide_ui::api::kit::WeakEntity<IdeaSettingsPages>,
    s: &Settings,
    cx: &mut Context<IdeaSettingsPages>,
) -> AnyElement {
    let path_text = path_input.read(cx).value().to_string();
    let protected_text = protected_input.read(cx).value().to_string();
    {
        let mut st = state.borrow_mut();
        if st.path_text != path_text {
            st.path_text = path_text;
            st.test_result = None;
        }
        if st.protected_text != protected_text {
            st.protected_text = protected_text;
            st.protected_error = None;
        }
    }
    let snapshot = {
        let st = state.borrow();
        (
            st.override_checked,
            st.protected_error.clone(),
            st.update_method.clone(),
            st.save_policy.clone(),
            st.incoming.clone(),
            st.root_sync.clone(),
            st.stash_local,
            st.test_result.clone(),
            st.gpg_root,
        )
    };
    let (
        override_checked,
        protected_error,
        update_method,
        save_policy,
        incoming,
        root_sync,
        stash_local,
        test_result,
        gpg_root,
    ) = snapshot;

    let mut children: Vec<AnyElement> = Vec::new();
    children.push(widgets::label_box(
        elem("path-label"),
        "Git 可执行文件路径(&P):",
        0.,
        4.,
        140.,
        16.,
        s,
        s.text,
        13.,
    ));
    children.push(widgets::input_box(
        elem("path"),
        path_input,
        "Git 可执行文件路径",
        143.,
        0.,
        379.,
        28.,
        true,
        s,
    ));
    children.push(
        div()
            .absolute()
            .left(px(497.))
            .top(px(6.))
            .w(px(16.))
            .h(px(16.))
            .child(controls::folder_icon(widgets::hsla(ICON_MUTED)))
            .into_any_element(),
    );
    {
        let click_state = Rc::clone(state);
        let click_weak = weak.clone();
        let click_input = path_input.clone();
        children.push(widgets::outline_button_at(
            elem("test"),
            "测试",
            538.,
            0.,
            72.,
            true,
            s,
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                let text = click_input.read(cx).value().to_string();
                let auto = click_state.borrow().auto_path.clone();
                let result = run_git_test(&text, &auto);
                click_state.borrow_mut().test_result = Some(result);
                let _ = click_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    {
        let toggle_state = Rc::clone(state);
        let toggle_weak = weak.clone();
        children.push(widgets::checkbox_row(
            elem("project-override"),
            "仅为当前项目设置此路径",
            144.,
            32.,
            override_checked,
            true,
            s,
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                {
                    let mut st = toggle_state.borrow_mut();
                    st.override_checked = !st.override_checked;
                }
                let _ = toggle_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    if let Some((success, message)) = test_result {
        children.push(widgets::label_box(
            elem("test-result"),
            message,
            0.,
            90.,
            580.,
            15.,
            s,
            if success { s.text_secondary } else { s.error },
            12.,
        ));
    }

    // GPG 行：无根禁用/状态；有根显示未配置（GPG 配置弹层未接线）。
    children.push(widgets::outline_button_at(
        elem("gpg"),
        "配置 GPG 密钥…",
        24.,
        349.,
        149.,
        false,
        s,
        |_: &ClickEvent, _: &mut Window, _: &mut App| {},
    ));
    let gpg_status = if gpg_root {
        "未配置使用 GPG 密钥签署提交"
    } else {
        "项目中没有 Git 根"
    };
    children.push(widgets::label_box(
        elem("gpg-status"),
        gpg_status,
        190.,
        355.,
        320.,
        16.,
        s,
        s.text_secondary,
        13.,
    ));

    // 受保护分支行
    children.push(widgets::label_box(
        elem("protected-label"),
        "受保护分支:",
        24.,
        529.,
        116.,
        16.,
        s,
        s.text,
        13.,
    ));
    children.push(widgets::input_box(
        elem("protected"),
        protected_input,
        "受保护分支",
        146.,
        525.,
        465.,
        28.,
        true,
        s,
    ));
    children.push(
        div()
            .absolute()
            .left(px(589.))
            .top(px(532.))
            .w(px(14.))
            .h(px(14.))
            .child(controls::expand_arrows(widgets::hsla(ICON_MUTED)))
            .into_any_element(),
    );
    if let Some(error) = protected_error {
        children.push(widgets::label_box(
            elem("protected-error"),
            error,
            146.,
            555.,
            450.,
            15.,
            s,
            s.error,
            12.,
        ));
    }

    // 更新方法 / 清理工作树单选取
    children.push(widgets::label_box(
        elem("update-method-label"),
        "更新方法:",
        0.,
        645.,
        96.,
        16.,
        s,
        s.text,
        13.,
    ));
    {
        let click_state = Rc::clone(state);
        let click_weak = weak.clone();
        children.push(widgets::radio_row(
            elem("update-method-merge"),
            "合并",
            105.,
            645.,
            update_method == "merge",
            true,
            s,
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                click_state.borrow_mut().update_method = "merge".to_string();
                let _ = click_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    {
        let click_state = Rc::clone(state);
        let click_weak = weak.clone();
        children.push(widgets::radio_row(
            elem("update-method-rebase"),
            "变基",
            190.,
            645.,
            update_method == "rebase",
            true,
            s,
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                click_state.borrow_mut().update_method = "rebase".to_string();
                let _ = click_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    children.push(widgets::label_box(
        elem("save-policy-label"),
        "使用以下方法清理工作树:",
        0.,
        674.,
        175.,
        16.,
        s,
        s.text,
        13.,
    ));
    {
        let click_state = Rc::clone(state);
        let click_weak = weak.clone();
        children.push(widgets::radio_row(
            elem("save-policy-stash"),
            "隐藏",
            185.,
            674.,
            save_policy == "stash",
            true,
            s,
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                click_state.borrow_mut().save_policy = "stash".to_string();
                let _ = click_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    {
        let click_state = Rc::clone(state);
        let click_weak = weak.clone();
        children.push(widgets::radio_row(
            elem("save-policy-shelve"),
            "搁置",
            260.,
            674.,
            save_policy == "shelve",
            true,
            s,
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                click_state.borrow_mut().save_policy = "shelve".to_string();
                let _ = click_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }

    // incoming strategy 两个复选
    {
        let click_state = Rc::clone(state);
        let click_weak = weak.clone();
        let auto_checked = incoming == "fetch";
        children.push(widgets::checkbox_row(
            elem("auto-fetch"),
            "自动提取远程更改",
            0.,
            703.,
            auto_checked,
            true,
            s,
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                {
                    let mut st = click_state.borrow_mut();
                    st.incoming = if st.incoming == "fetch" {
                        "ls_remote".to_string()
                    } else {
                        "fetch".to_string()
                    };
                }
                let _ = click_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    {
        let click_state = Rc::clone(state);
        let click_weak = weak.clone();
        let checked = incoming != "none";
        let enabled = incoming != "fetch";
        children.push(widgets::checkbox_row(
            elem("check-remote"),
            "检查远程是否有传入更改",
            0.,
            732.,
            checked,
            enabled,
            s,
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                {
                    let mut st = click_state.borrow_mut();
                    st.incoming = if st.incoming == "none" {
                        "ls_remote".to_string()
                    } else {
                        "none".to_string()
                    };
                }
                let _ = click_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    {
        let click_state = Rc::clone(state);
        let click_weak = weak.clone();
        children.push(widgets::checkbox_row(
            elem("sync-branches"),
            "在所有根上执行分支操作",
            0.,
            761.,
            root_sync == "sync",
            true,
            s,
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                {
                    let mut st = click_state.borrow_mut();
                    st.root_sync = if st.root_sync == "sync" {
                        "dont_sync".to_string()
                    } else {
                        "sync".to_string()
                    };
                }
                let _ = click_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }

    // Stash 比较单选取
    {
        let click_state = Rc::clone(state);
        let click_weak = weak.clone();
        children.push(widgets::radio_row(
            elem("stash-compare-local"),
            "与文件的本地版本",
            24.,
            938.,
            stash_local,
            true,
            s,
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                click_state.borrow_mut().stash_local = true;
                let _ = click_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    {
        let click_state = Rc::clone(state);
        let click_weak = weak.clone();
        children.push(widgets::radio_row(
            elem("stash-compare-head"),
            "与父提交",
            200.,
            938.,
            !stash_local,
            true,
            s,
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                click_state.borrow_mut().stash_local = false;
                let _ = click_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    div()
        .relative()
        .w(px(PAGE_WIDTH))
        .h(px(PAGE_HEIGHT))
        .children(children)
        .into_any_element()
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<IdeaSettingsPages>,
    init: PageInitContext,
) -> Box<dyn SettingsPageModule<IdeaSettingsPages>> {
    let _ = keys().register(init.settings.as_ref());
    let loaded = keys().load_all(init.settings.as_ref());
    let auto_path = detect_git_path();
    let gpg_root = init
        .project
        .as_ref()
        .and_then(Project::root)
        .is_some_and(|root| root.join(".git").exists());
    let baseline = GitBaseline::from_loaded(&loaded);
    let state = Rc::new(RefCell::new(GitUiState {
        path_text: baseline.path_text.clone(),
        override_checked: baseline.override_checked,
        protected_text: baseline.protected_text.clone(),
        protected_error: None,
        update_method: baseline.update_method.clone(),
        save_policy: baseline.save_policy.clone(),
        incoming: baseline.incoming.clone(),
        root_sync: baseline.root_sync.clone(),
        stash_local: baseline.stash_local,
        test_result: None,
        auto_path: auto_path.clone(),
        gpg_root,
        baseline,
    }));
    let placeholder = SharedString::from(format!("自动检测: {auto_path}"));
    let path_text = state.borrow().path_text.clone();
    let protected_text = state.borrow().protected_text.clone();
    let path_input = cx.new(|cx| {
        InputState::new(window, cx)
            .default_value(SharedString::from(path_text))
            .placeholder(placeholder)
    });
    let protected_input =
        cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(protected_text)));
    let sub_state = Rc::clone(&state);
    let sub_path = path_input.clone();
    let sub_weak = cx.weak_entity();
    let path_sub = cx.subscribe(&path_input, move |_this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            let text = sub_path.read(cx).value().to_string();
            let mut st = sub_state.borrow_mut();
            st.path_text = text;
            st.test_result = None;
            drop(st);
            let _ = sub_weak.update(cx, |_, cx| cx.notify());
        }
    });
    let sub_state2 = Rc::clone(&state);
    let sub_protected = protected_input.clone();
    let sub_weak2 = cx.weak_entity();
    let protected_sub = cx.subscribe(&protected_input, move |_this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            let text = sub_protected.read(cx).value().to_string();
            let mut st = sub_state2.borrow_mut();
            st.protected_text = text;
            st.protected_error = None;
            drop(st);
            let _ = sub_weak2.update(cx, |_, cx| cx.notify());
        }
    });
    let weak = cx.weak_entity();
    let spec = build_spec(
        Rc::clone(&state),
        path_input,
        protected_input,
        init.settings.clone(),
        weak,
        vec![path_sub, protected_sub],
    );
    Box::new(FormPageModule::new(window, cx, init, spec))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_helpers_path_patterns_validation_and_detection() {
        assert_eq!(parse_patterns("main;;release;"), vec!["main", "release"]);
        assert_eq!(parse_patterns("a;;a;b"), vec!["a", "a", "b"]);
        assert_eq!(parse_patterns(" master; bad "), vec![" master", " bad "]);
        assert_eq!(patterns_text(&json!(["master", "main"])), "master;main");
        assert!(validate_pattern("main").is_ok());
        assert!(validate_pattern("release/*").is_ok());
        let error = validate_pattern("[").unwrap_err();
        assert!(error.contains("跳过无效的受保护分支模式 '[':"), "{error}");
        assert!(validate_null_or_string(&Value::Null).is_ok());
        assert!(validate_null_or_string(&json!("git")).is_ok());
        assert!(validate_null_or_string(&json!(1)).is_err());
        assert!(validate_pattern_array(&json!(["a", "b"])).is_ok());
        assert!(validate_pattern_array(&json!([1])).is_err());
        assert!(validate_limit(&json!(1)).is_ok());
        assert!(validate_limit(&json!(100_000)).is_ok());
        assert!(validate_limit(&json!(0)).is_err());
        assert!(validate_limit(&json!(100_001)).is_err());
        let loaded = keys().load_all(None);
        let baseline = GitBaseline::from_loaded(&loaded);
        assert!(!baseline.override_checked);
        assert_eq!(baseline.protected_text, "master;main");
        assert_eq!(baseline.update_method, "merge");
        assert_eq!(baseline.save_policy, "shelve");
        assert_eq!(baseline.incoming, "ls_remote");
        assert_eq!(baseline.root_sync, "not_decided");
        assert!(baseline.stash_local);
        assert!(!detect_git_path().is_empty());
        let (_, missing) = run_git_test("definitely-missing-git-binary", "git");
        assert!(
            missing.starts_with("无法识别 Git 可执行文件 definitely-missing-git-binary 的版本")
        );
    }
}
