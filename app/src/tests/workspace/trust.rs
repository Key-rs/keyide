use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, px, size};
use keyide_platform::project_trust::TRUSTED_LOCATIONS_KEY;
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;

use super::Workspace;

fn open_frame(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>) {
    let mut frame = None;
    let handle = cx.open_window(size(px(1000.), px(800.)), |window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        frame = Some(workspace.clone());
        gpui_kit::base::Root::new(workspace, window, cx)
    });
    (handle.into(), frame.unwrap())
}

fn expect_restricted(cx: &mut TestAppContext, handle: AnyWindowHandle, restricted: bool) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window
                .try_find("workspace-restricted-mode-banner")
                .is_some(),
            restricted,
        );
        assert_eq!(
            window.try_find("workspace-revoke-project-trust").is_some(),
            !restricted,
        );
    })
    .unwrap();
}

fn click(cx: &mut TestAppContext, handle: AnyWindowHandle, id: &'static str) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn project_trust_confirmation_and_revocation_follow_the_window_not_the_active_project(
    cx: &mut TestAppContext,
) {
    let base =
        std::env::temp_dir().join(format!("keyide-workspace-trust-ui-{}", std::process::id()));
    std::fs::remove_dir_all(&base).ok();
    let root = base.join("project");
    let nested_root = root.join("nested-project");
    std::fs::create_dir_all(&nested_root).unwrap();
    cx.update(|cx| {
        crate::app::launch_in(
            cx,
            crate::app::Startup::Restore {
                cli_folder: Some(root.clone()),
                env_folder: None,
            },
            base.join("config"),
            &[],
        );
    });
    let (first, _) = open_frame(cx);
    let (sibling, _) = open_frame(cx);
    let (nested, nested_frame) = open_frame(cx);
    cx.update_window(nested, |_, window, cx| {
        nested_frame.update(cx, |frame, cx| {
            frame.switch_folder(&nested_root, window, cx)
        });
    })
    .unwrap();
    cx.run_until_parked();

    let application = cx.read(|cx| keyide_ui::api::host::current_application(cx).unwrap());
    for handle in [first, sibling, nested] {
        expect_restricted(cx, handle, true);
    }

    click(cx, first, "workspace-trust-project");
    expect_restricted(cx, sibling, true);
    click(cx, first, "cancel");
    expect_restricted(cx, first, true);

    click(cx, first, "workspace-trust-project");
    click(cx, first, "ok");
    expect_restricted(cx, first, false);
    expect_restricted(cx, sibling, false);
    expect_restricted(cx, nested, true);

    cx.update(|_| {
        application
            .settings_service()
            .set_raw(
                TRUSTED_LOCATIONS_KEY,
                SettingScope::Application,
                json!([root]),
            )
            .unwrap();
    });
    cx.run_until_parked();
    expect_restricted(cx, nested, false);

    click(cx, sibling, "workspace-revoke-project-trust");
    expect_restricted(cx, first, true);
    expect_restricted(cx, sibling, true);
    expect_restricted(cx, nested, false);

    for handle in [first, sibling, nested] {
        cx.update_window(handle, |_, window, _| window.remove_window())
            .unwrap();
    }
    cx.run_until_parked();
    std::fs::remove_dir_all(base).ok();
}
