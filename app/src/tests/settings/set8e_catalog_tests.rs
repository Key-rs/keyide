//! SET-8E：用真实产品装配及 SettingsView 验收 SET-8B/C/D 目录。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::ui::settings::SettingsPlacement;
use keyide_ui::api::settings::builtin::{
    BUILTIN_PAGES, BuiltinOwner,
    BuiltinOwner::{Ide, Plugin},
    GENERIC_PAGE_FACTORY_KEY,
};
use keyide_ui::api::settings::catalog::build_snapshot;
use keyide_ui::api::settings::ui::tree::{self, NodeKind};

// Stable KeyIDE page ID, production owner, and IDEA descriptor ID. The inventory
// follows PLAN §4 and the descriptor/spec evidence in the pixel measurements, not
// the output of the catalog under test.
type Page = (&'static str, BuiltinOwner, &'static str);
const IDE: BuiltinOwner = Ide("platform.ide.impl");
const LANG: BuiltinOwner = Ide("platform.lang.impl");
const EXEC: BuiltinOwner = Ide("platform.execution.impl");

// SET-8C, measurements §§28, 63–65.
const CORE: &[Page] = &[
    ("accessibility", IDE, "preferences.accessibility"),
    ("look-feel", IDE, "preferences.lookFeel"),
    ("menus-toolbars", IDE, "preferences.customizations"),
    (
        "file-colors",
        LANG,
        "reference.settings.ide.settings.file-colors",
    ),
    ("scopes", LANG, "project.scopes"),
    (
        "notifications",
        IDE,
        "reference.settings.ide.settings.notifications",
    ),
    (
        "system-settings.updates",
        Ide("platform.ide.updateChecker"),
        "preferences.updates",
    ),
    ("system-settings.privacy", IDE, "consents"),
    ("system-settings.date-format", IDE, "ide.date.format"),
    ("system-settings.certificates", IDE, "http.certificates"),
    (
        "system-settings.http-proxy",
        Ide("platform.ide"),
        "http.proxy",
    ),
    (
        "system-settings.passwords",
        Ide("platform.credentialStore.ui"),
        "application.passwordSafe",
    ),
    (
        "system-settings.language-region",
        IDE,
        "preferences.language.and.region",
    ),
    ("editor.general.breadcrumbs", IDE, "editor.breadcrumbs"),
    ("editor.general.console", LANG, "Console"),
    ("editor.general.sticky-lines", IDE, "editor.stickyLines"),
    ("editor.code.folding", LANG, "editor.preferences.folding"),
    ("editor.general.import", LANG, "editor.preferences.import"),
    ("editor.live-templates", LANG, "editing.templates"),
    (
        "editor.console-font",
        IDE,
        "reference.settingsdialog.IDE.editor.colors.ConsoleFont",
    ),
    ("tools.actions-on-save", IDE, "actions.on.save"),
    ("tools.external-tools", EXEC, "preferences.externalTools"),
    ("plugins", IDE, "preferences.pluginManager"),
    ("advanced-settings", IDE, "advanced.settings"),
    ("keymap", IDE, "preferences.keymap"),
    (
        "data-editors",
        Ide("platform.ide"),
        "database.data.views.appearance",
    ),
    ("quick-lists", IDE, "reference.idesettings.quicklists"),
    ("required-plugins", IDE, "preferences.externalDependencies"),
    ("trusted-locations", IDE, "trusted.hosts"),
    ("path-variables", IDE, "preferences.pathVariables"),
    (
        "presentation-assistant",
        Ide("platform.ide.presentationAssistant"),
        "platform.platform.ide.impl.presentationAssistant.PresentationAssistantConfigurable",
    ),
];

// SET-8D, measurements §§66–72. The two provider-excluded descriptors are below.
const MIGRATED: &[Page] = &[
    (
        "editor.code.completion.popup",
        LANG,
        "editor.preferences.completion.popup",
    ),
    (
        "editor.general.appearance",
        LANG,
        "editor.preferences.appearance",
    ),
    ("editor.general.tabs", LANG, "editor.preferences.tabs"),
    (
        "editor.general.gutter-icons",
        LANG,
        "editor.preferences.gutterIcons",
    ),
    (
        "editor.code.postfix",
        LANG,
        "reference.settingsdialog.IDE.editor.postfix.templates",
    ),
    (
        "editor.code-editing",
        LANG,
        "preferences.editor.code.editing",
    ),
    ("editor.font", IDE, "editor.preferences.fonts.default"),
    ("editor.code-style", LANG, "preferences.sourceCode"),
    ("editor.inspections", LANG, "Errors"),
    ("editor.templates", LANG, "fileTemplates"),
    ("editor.encoding", LANG, "File.Encoding"),
    ("editor.file-types", LANG, "preferences.fileTypes"),
    ("editor.inlay-hints", LANG, "inlay.hints"),
    ("editor.intentions", LANG, "preferences.intentionPowerPack"),
    (
        "editor.language-injection",
        Ide("platform.langInjection.backend"),
        "IntelliLang.Configuration",
    ),
    (
        "build.tools",
        Ide("platform.externalSystem.impl"),
        "build.tools",
    ),
    (
        "build.debugger",
        Ide("platform.debugger.impl.ui"),
        "project.propDebugger",
    ),
    ("build.run-widget", EXEC, "run.toolbar.configurable.title"),
    (
        "language.default-exclusions",
        LANG,
        "analysis.ignore.defaults",
    ),
    (
        "language.template-data-languages",
        Ide("platform.customization.min"),
        "Template Data Languages",
    ),
    (
        "tools.external-diff-tools",
        Ide("platform.diff.impl"),
        "diff.external",
    ),
    ("tools.startup-tasks", EXEC, "preferences.startup.tasks"),
    (
        "tools.web-browsers.live-preview",
        IDE,
        "reference.settings.ide.settings.web.browsers.live.preview",
    ),
];

// SET-8B B1–B4, measurements §§60–62 and §74.
const RESTORED: &[Page] = &[
    (
        "language.default-xml-schemas",
        Plugin("xml"),
        "xml.defaultSchemas",
    ),
    (
        "language.json-schema",
        Plugin("json"),
        "settings.json.schema",
    ),
    (
        "language.json-schema.remote",
        Plugin("json"),
        "settings.json.schema.catalog",
    ),
    ("language.xml.catalog", Plugin("xml"), "xml.catalog"),
    (
        "editor.spelling",
        Plugin("grazi"),
        "reference.settings.ide.settings.spelling",
    ),
    (
        "editor.grazi",
        Plugin("grazi"),
        "reference.settingsdialog.project.grazie",
    ),
    (
        "editor.code.smart-keys.html-css",
        Plugin("xml"),
        "editor.preferences.webOptions",
    ),
    (
        "editor.code.smart-keys.json",
        Plugin("json"),
        "editor.preferences.jsonOptions",
    ),
    (
        "editor.code.smart-keys.markdown",
        Plugin("markdown"),
        "Settings.Markdown.SmartKeys",
    ),
    (
        "editor.code.smart-keys.yaml",
        Plugin("yaml"),
        "editor.preferences.yamlOptions",
    ),
    ("language.mermaid", Plugin("mermaid"), "Settings.Mermaid"),
];
const INLINE: Page = (
    "editor.code.completion.inline",
    LANG,
    "editor.preferences.completion.inline",
);

const EXCLUDED: &[&str] = &[
    // D2: no Ultimate run targets module or supported deployment ServerType.
    "build.run-targets",
    "build.clouds",
    // B4: MCP pages remain deferred to the next B4 stage.
    "ai.mcp-server",
    "ai.mcp-server.tools",
    // Permanently removed, including the explicit Backup and Sync exclusion.
    "run",
    "debug",
    "test",
    "build.debugger.dap",
    "build.debugger.server",
    "build.debugger.profiles",
    "language.servers",
    "backup-sync",
];

fn expected_provider(id: &str) -> Option<&'static str> {
    match id {
        "notifications"
        | "required-plugins"
        | "editor.inspections"
        | "editor.templates"
        | "editor.encoding"
        | "editor.inlay-hints"
        | "editor.intentions"
        | "build.debugger"
        | "build.run-widget"
        | "language.default-exclusions" => Some("platform.settings.available"),
        "tools.actions-on-save" => Some(concat!(
            "platform.ide.actionsOnSave.impl.",
            "ActionsOnSaveConfigurable$ActionsOnSaveConfigurableProvider",
        )),
        "tools.startup-tasks" => Some(concat!(
            "platform.execution.startup.",
            "ProjectStartupConfigurable$ProjectStartupConfigurableProvider",
        )),
        _ => None,
    }
}

fn assert_descriptor_source(id: &str, source: &str) {
    let descriptor = BUILTIN_PAGES
        .iter()
        .find(|descriptor| descriptor.id == id)
        .unwrap_or_else(|| panic!("{id} has no built-in descriptor"));
    assert_eq!(descriptor.source_id, Some(source), "{id} IDEA source");
}

fn render_anchor(id: &str) -> String {
    // Most pages use their catalog slug; older panes retain their existing IDs.
    let slug = match id {
        "look-feel" => "appearance",
        "editor.general.breadcrumbs" => "breadcrumbs",
        "editor.general.console" => "console",
        "editor.general.sticky-lines" => "sticky-lines",
        "editor.live-templates" => "live-templates",
        "editor.console-font" => "console-font",
        "tools.actions-on-save" => "actions-on-save",
        "tools.external-tools" => "external-tools",
        "language.default-xml-schemas" => "default-xml-schemas",
        "language.json-schema" => "json-schema",
        "language.xml.catalog" => "xml-catalog",
        "language.default-exclusions" => return "settings-default-exclusions-list".into(),
        id => id.strip_prefix("system-settings.").unwrap_or(id),
    };
    format!("settings-{}-page", slug.replace('.', "-"))
}

#[gpui_kit::test]
fn production_settings_catalog_routes_every_set8_page_to_its_real_content(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, "look-feel", 884., 692.);
    h.update_window(cx, |window, cx, h| {
        let snapshot = {
            let settings = h.view.read(cx);
            build_snapshot(Some(settings.application().expect("production application")))
        };
        assert!(snapshot.diagnostics.is_empty(), "{:?}", snapshot.diagnostics);
        for id in EXCLUDED {
            assert!(snapshot.find(id).is_none(), "{id} leaked into the production catalog");
            assert!(tree::find(h.view.read(cx).tree(), id).is_none(), "{id} is visible in Settings");
        }
        for node in snapshot.pages() {
            assert_ne!(
                node.factory_key.as_deref(),
                Some(GENERIC_PAGE_FACTORY_KEY),
                "{} uses the generic fallback",
                node.id,
            );
        }

        for &(id, owner, source) in CORE.iter().chain(MIGRATED).chain(RESTORED).chain([&INLINE]) {
            assert_descriptor_source(id, source);
            let node = snapshot.find(id).unwrap_or_else(|| panic!("{id} missing from production"));
            let owner = owner.to_settings_owner();
            assert_eq!(node.owner, owner, "{id} owner");
            assert_eq!(node.provider.as_deref(), expected_provider(id), "{id} provider");
            if id.starts_with("editor.code.smart-keys.") {
                assert!(
                    matches!(&node.placement, SettingsPlacement::Slot { parent_id, slot }
                        if parent_id == "editor.code.smart-keys" && slot == "editorSmartKeysConfigurable"),
                    "{id} is not in the Smart Keys language slot"
                );
            }
            {
                let node = tree::find(h.view.read(cx).tree(), id)
                    .unwrap_or_else(|| panic!("{id} missing from SettingsView"));
                let factory = if id == "editor.general.sticky-lines" { "sticky-lines" } else { id };
                assert_eq!(node.kind, NodeKind::Page, "{id} is not a page");
                assert_eq!(node.owner.as_ref(), Some(&owner), "{id} projected owner");
                assert_eq!(node.factory_key.as_deref(), Some(factory), "{id} factory");
            }
            h.view.update(cx, |view, cx| view.select_page(id, false, cx));
            window.render_frame(cx);
            assert_eq!(h.view.read(cx).selected_page(), id);
            assert!(
                window.try_find(render_anchor(id)).is_some(),
                "{id} did not render its dedicated content"
            );
        }

        for (id, owner, source, parent, children) in [
            (
                "language.external-resources", Plugin("xml"), "preferences.externalResources", "group.language",
                &["language.default-xml-schemas", "language.json-schema", "language.json-schema.remote", "language.xml.catalog"][..],
            ),
            (
                "group.editor.proofread", Plugin("grazi"), "proofread", "group.editor",
                &["editor.spelling", "editor.grazi"][..],
            ),
        ] {
            assert_descriptor_source(id, source);
            let group = snapshot.find(id).unwrap_or_else(|| panic!("missing restored group {id}"));
            assert_eq!(group.owner, owner.to_settings_owner(), "{id} owner");
            assert!(group.provider.is_none(), "{id} should not require a provider");
            let path = tree::path_ids(h.view.read(cx).tree(), id).expect("restored group path");
            assert_eq!(path.iter().map(String::as_str).collect::<Vec<_>>(), [parent, id]);
            let group = tree::find(h.view.read(cx).tree(), id).expect("restored group");
            assert_eq!(group.kind, NodeKind::Group);
            assert!(group.factory_key.is_none(), "{id} must use the group overview");
            h.view.update(cx, |view, cx| view.select_page(id, false, cx));
            window.render_frame(cx);
            for child in children {
                assert!(window.try_find(format!("settings-link-{child}")).is_some(), "{id} overview missing {child}");
            }
        }
    });
    h.cleanup();
}
