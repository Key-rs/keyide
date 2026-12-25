use gpui_kit::TestAppContext;
use keyide_platform::file_types::FileTypeRegistry;
use keyide_platform::language::LanguageRegistry;
use keyide_platform::language::template_data::{MAPPINGS_KEY, PATTERNS_KEY, resolve};
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;
use std::path::Path;

use super::support::SettingsHarness;

const PAGE: &str = "language.template-data-languages";

fn id(suffix: &str) -> String {
    format!("settings-language-template-data-languages-{suffix}")
}

fn click(h: &SettingsHarness, cx: &mut TestAppContext, suffix: &str) {
    h.click(cx, &id(suffix));
}

fn add_path(h: &SettingsHarness, cx: &mut TestAppContext, keystrokes: &str) {
    click(h, cx, "add");
    cx.simulate_keystrokes(h.handle, keystrokes);
    h.render(cx);
    click(h, cx, "dialog-ok");
}

#[gpui_kit::test]
fn template_data_languages_page_applies_project_mapping_and_discards_edits(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    let root = h.base.join("project");
    std::fs::create_dir(root.join("src")).unwrap();
    std::fs::write(root.join("file"), "data").unwrap();
    assert!(h.exists(cx, &id("page")));
    assert!(h.exists(cx, &id("empty")));
    assert!(!h.dirty(cx));
    click(&h, cx, "remove");
    assert!(!h.exists(cx, &id("override-dialog")));
    add_path(&h, cx, "s r c");
    assert!(h.exists(cx, &id("language-0")));
    assert!(
        !h.dirty(cx),
        "a row without a language is not a persisted mapping"
    );
    h.discard(cx);
    assert!(h.exists(cx, &id("empty")));

    click(&h, cx, "project-language");
    assert_eq!(h.label(cx, &id("choice-json")).as_deref(), Some("JSON"));
    assert!(!h.exists(cx, &id("choice-freemarker")));
    click(&h, cx, "choice-json");

    add_path(&h, cx, "m i s s i n g");
    assert!(h.exists(cx, &id("dialog-ok-error")));
    click(&h, cx, "dialog-cancel");
    add_path(&h, cx, "s r c");
    assert!(!h.exists(cx, &id("dialog")));
    assert_eq!(
        h.label(cx, &id("language-0")).as_deref(),
        Some("JSON"),
        "new row inherits the project language"
    );
    add_path(&h, cx, "s r c");
    assert!(
        h.exists(cx, &id("dialog-ok-error")),
        "duplicate paths must not replace the original row"
    );
    click(&h, cx, "dialog-cancel");

    click(&h, cx, "path-0");
    click(&h, cx, "edit");
    cx.simulate_keystrokes(h.handle, "ctrl-a backspace f i l e");
    h.render(cx);
    click(&h, cx, "dialog-ok");
    click(&h, cx, "language-0");
    click(&h, cx, "choice-toml");
    assert!(h.dirty(cx));
    assert_eq!(
        h.raw_project(cx, MAPPINGS_KEY),
        None,
        "the resolver must not see a draft"
    );
    h.apply(cx);
    let path = h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).unwrap();
        let path = project.root().unwrap().join("file");
        assert_eq!(resolve(&project, &path).unwrap().id, "toml");
        path
    });
    assert_eq!(
        h.raw_project(cx, MAPPINGS_KEY),
        Some(json!({
            "project_language": "json",
            "paths": { (path.to_str().unwrap()): { "kind": "file", "language": "toml" } },
        }))
    );
    assert_eq!(h.raw_application(cx, MAPPINGS_KEY), None);
    assert!(!h.dirty(cx));

    let reopened = h.open_again(cx);
    assert_eq!(
        reopened.label(cx, &id("project-language")).as_deref(),
        Some("JSON")
    );
    assert_eq!(
        reopened.label(cx, &id("language-0")).as_deref(),
        Some("TOML")
    );
    click(&reopened, cx, "path-0");
    click(&reopened, cx, "remove");
    assert!(reopened.dirty(cx));
    assert!(reopened.exists(cx, &id("empty")));
    reopened.discard(cx);
    assert_eq!(
        reopened.label(cx, &id("language-0")).as_deref(),
        Some("TOML")
    );
    assert!(!reopened.dirty(cx));
    reopened.finish();
}

#[gpui_kit::test]
fn template_data_languages_resolve_specificity_without_reclassifying_files(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    let outside = h.base.join("outside");
    std::fs::create_dir(&outside).unwrap();
    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).unwrap();
        let app = project.application();
        let settings = project.settings_service();
        let root = project.root().unwrap();
        let parent = root.join("group");
        let child = parent.join("nested");
        let specific = child.join("literal.rs");
        let sibling = root.join("group-other").join("file.rs");
        let outer_file = outside.join("file.rs");
        let external_dir = outside.join("explicit");
        std::fs::create_dir_all(&child).unwrap();
        std::fs::write(&specific, "fn main() {}").unwrap();
        settings
            .set_raw(
                MAPPINGS_KEY,
                SettingScope::Project,
                json!({
                    "project_language": "text",
                    "paths": {
                        (parent.to_str().unwrap()): {"kind": "directory", "language": "toml"},
                        (child.to_str().unwrap()): {"kind": "directory", "language": "markdown"},
                        (specific.to_str().unwrap()): {"kind": "file", "language": "json"},
                        (external_dir.to_str().unwrap()): {"kind": "directory", "language": "shell"}
                    }
                }),
            )
            .unwrap();
        app.settings_service()
            .set_raw(
                PATTERNS_KEY,
                SettingScope::Application,
                json!({
                    "*.rs": "c",
                    "literal.rs": "shell",
                }),
            )
            .unwrap();
        let expect = |path: &Path, id| {
            assert_eq!(
                resolve(&project, path)
                    .as_ref()
                    .map(|language| language.id.as_str()),
                Some(id)
            )
        };
        expect(&specific, "json");
        expect(&specific.join("not-a-file-child.rs"), "markdown");
        expect(&child.join("other.rs"), "markdown");
        expect(&parent.join("other.rs"), "toml");
        expect(&sibling, "text");
        expect(&outer_file, "c");
        expect(&outside.join("literal.rs"), "shell");
        expect(&external_dir.join("file.rs"), "shell");

        let second = app.open_folder(&outside).unwrap();
        assert!(
            second
                .settings_service()
                .get_raw_in(MAPPINGS_KEY, SettingScope::Project)
                .unwrap()
                .is_none()
        );
        assert_eq!(resolve(&second, &outer_file).unwrap().id, "c");
        assert!(
            settings
                .set_raw(
                    MAPPINGS_KEY,
                    SettingScope::Project,
                    json!({
                        "paths": { "relative": { "kind": "directory", "language": "text" } },
                    })
                )
                .is_err()
        );

        // Settings are for a data view of a known template, not a new file-type
        // association or an instruction to parse an ordinary Rust file as JSON.
        let types = app.services().get::<FileTypeRegistry>().unwrap();
        let languages = app.services().get::<LanguageRegistry>().unwrap();
        assert_eq!(types.classify(&specific).as_str(), "rust");
        assert_eq!(
            languages
                .descriptor_for_path_with_file_types(&specific, &types)
                .unwrap()
                .id,
            "rust"
        );
    });
    h.finish();
}

#[gpui_kit::test]
fn template_data_languages_directory_changes_offer_to_keep_or_replace_descendants(
    cx: &mut TestAppContext,
) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    let parent = h.base.join("project").join("tree");
    let child = parent.join("nested");
    std::fs::create_dir_all(&child).unwrap();
    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).unwrap();
        let parent = project.root().unwrap().join("tree");
        let child = parent.join("nested");
        project
            .settings_service()
            .set_raw(
                MAPPINGS_KEY,
                SettingScope::Project,
                json!({
                    "paths": {
                        (parent.to_str().unwrap()): { "kind": "directory", "language": "json" },
                        (child.to_str().unwrap()): { "kind": "directory", "language": "markdown" },
                    }
                }),
            )
            .unwrap();
    });
    let h = h.open_again(cx);
    for (option, parent_language, child_language) in [
        ("override-cancel", "JSON", Some("Markdown")),
        ("override-no", "TOML", Some("Markdown")),
        ("override-yes", "Plain Text", None),
    ] {
        click(&h, cx, "language-0");
        click(
            &h,
            cx,
            if option == "override-yes" {
                "choice-text"
            } else {
                "choice-toml"
            },
        );
        assert!(h.exists(cx, &id("override-dialog")));
        click(&h, cx, option);
        assert_eq!(
            h.label(cx, &id("language-0")).as_deref(),
            Some(parent_language)
        );
        assert_eq!(h.label(cx, &id("language-1")).as_deref(), child_language);
    }
    h.apply(cx);
    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).unwrap();
        let child = project.root().unwrap().join("tree/nested/file");
        assert_eq!(resolve(&project, &child).unwrap().id, "text");
    });
    h.finish();
}
