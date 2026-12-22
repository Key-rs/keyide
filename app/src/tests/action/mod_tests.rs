use super::*;
use crate::action::{ActionRegistry, Entry, Group, Kind, Member, Place, present};
use gpui_kit::{ReadGlobal as _, TestAppContext};
use keyide_platform::commands::CommandToggle;
use keyide_platform::ui::action::ActionId as PlatformActionId;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = action, no_json)]
struct Probe;

fn with_registry(cx: &mut TestAppContext, build: impl FnOnce(&mut ActionRegistry)) {
    cx.update(|cx| {
        let mut registry = ActionRegistry::default();
        build(&mut registry);
        cx.set_global(registry);
    });
}

#[gpui_kit::test]
fn product_catalog_dtos_are_registered_and_presented_through_action_manager(
    cx: &mut TestAppContext,
) {
    cx.update(crate::app::init);
    cx.read(|cx| {
        let application = keyide_ui::api::host::current_application(cx).expect("application");
        let action_entries = application
            .extensions()
            .items(&keyide_platform::ui::action::ACTION_EP);
        assert!(
            action_entries
                .iter()
                .any(|entry| entry.value.id.as_str() == "Exit"),
            "产品目录动作应注册到 ACTION_EP"
        );
        let group_entries = application
            .extensions()
            .items(&keyide_platform::ui::action::ACTION_GROUP_EP);
        assert!(
            group_entries
                .iter()
                .any(|entry| entry.value.id.as_str() == "FileMenu"),
            "产品目录组应注册到 ACTION_GROUP_EP"
        );
        let registry = ActionRegistry::global(cx);
        assert!(registry.manager.contains(&PlatformActionId::new("Exit")));
        assert!(
            registry
                .manager
                .contains_group(&PlatformActionId::new("FileMenu"))
        );
        let menu = present(ActionId::new("Exit"), Place::MainMenu, cx);
        let search = present(ActionId::new("Exit"), Place::ActionSearch, cx);
        assert!(menu.visible && !menu.enabled, "占位动作可见且恒灰");
        assert_eq!(search.text, menu.text);
        assert!(search.visible);
    });
}

#[gpui_kit::test]
fn readiness_gate_disables_run_and_test_actions_until_ready(cx: &mut TestAppContext) {
    cx.update(crate::app::init);
    cx.update(|cx| {
        let project = crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone();
        let guard = project
            .readiness()
            .begin(keyide_platform::readiness::ReadinessKind::Importing);
        assert!(
            !present(
                ActionId::new("RunActiveConfigAction"),
                Place::ActionSearch,
                cx
            )
            .enabled,
            "工程未就绪时运行动作禁用"
        );
        assert!(
            !present(ActionId::new("RunTestsAction"), Place::ActionSearch, cx).enabled,
            "工程未就绪时测试动作禁用"
        );
        assert!(
            present(ActionId::new("SaveAll"), Place::ActionSearch, cx).enabled,
            "未声明就绪要求的动作不受影响"
        );
        drop(guard);
        assert!(
            present(
                ActionId::new("RunActiveConfigAction"),
                Place::ActionSearch,
                cx
            )
            .enabled
        );
        assert!(present(ActionId::new("RunTestsAction"), Place::ActionSearch, cx).enabled);
    });
}

#[gpui_kit::test]
fn present_hides_an_unregistered_id_but_still_returns_its_text(cx: &mut TestAppContext) {
    with_registry(cx, |_| {});
    cx.read(|cx| {
        let p = present(ActionId::new("Nope"), Place::MainMenu, cx);
        assert!(!p.visible);
        assert!(!p.enabled);
        assert_eq!(p.text, "Nope");
    });
}

#[gpui_kit::test]
fn a_stub_is_grey_but_visible_only_where_its_places_say(cx: &mut TestAppContext) {
    with_registry(cx, |r| {
        r.register(
            ActionId::new("Exit"),
            Entry::stub("退出(X)", &[Place::MainMenu]),
        );
    });
    cx.read(|cx| {
        let bar = present(ActionId::new("Exit"), Place::MainMenu, cx);
        assert!(bar.visible);
        assert!(!bar.enabled, "Stub 永远点不动");
        let search = present(ActionId::new("Exit"), Place::ActionSearch, cx);
        assert!(!search.visible, "places 里没有的位不该出现");
    });
}

#[gpui_kit::test]
fn a_live_entry_is_enabled_and_makes_its_action(cx: &mut TestAppContext) {
    with_registry(cx, |r| {
        r.register(
            ActionId::new("Probe"),
            Entry::live("探测", &[Place::MainMenu], || Box::new(Probe)),
        );
    });
    cx.read(|cx| {
        assert!(present(ActionId::new("Probe"), Place::MainMenu, cx).enabled);
    });
    let made = cx.read(|cx| {
        let entry = ActionRegistry::global(cx)
            .entry(ActionId::new("Probe"))
            .unwrap();
        match &entry.kind {
            Kind::Live { make, .. } => make(),
            Kind::Stub => panic!("上面登记的是 Live"),
        }
    });
    assert!(made.as_any().is::<Probe>());
}

#[gpui_kit::test]
fn register_rejects_a_duplicate_id_out_loud(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mut r = ActionRegistry::default();
        assert!(
            r.register(ActionId::new("X"), Entry::stub("一", &[]))
                .is_none()
        );
        let failure = r.register(ActionId::new("X"), Entry::stub("二", &[]));
        assert_eq!(failure, Some("动作 id 重复登记: X".to_string()));
        cx.set_global(r);
    });
}

#[gpui_kit::test]
fn contribute_refuses_a_group_that_references_an_unregistered_id(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mut r = ActionRegistry::default();
        let failure = r.contribute(Group::new(
            ActionId::new("FileMenu"),
            "文件(F)",
            true,
            vec![Member::Action(ActionId::new("Ghost"))],
        ));
        assert_eq!(
            failure,
            Some("组 FileMenu 引用了未登记的动作 id: Ghost".to_string())
        );
        assert!(r.groups().is_empty(), "失败的组不该留在表里");
        cx.set_global(r);
    });
}

#[gpui_kit::test]
fn contribute_recurses_into_a_child_group_and_names_the_unknown_id(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mut r = ActionRegistry::default();
        // 未登记的 id 埋在子组里：平铺那例一次进不了 `first_unknown` 的递归分支，专测它。
        let failure = r.contribute(Group::new(
            ActionId::new("FileMenu"),
            "文件(F)",
            true,
            vec![Member::Group(Group::new(
                ActionId::new("NewDir"),
                "新建(N)",
                true,
                vec![
                    Member::Separator,
                    Member::Action(ActionId::new("GhostDeep")),
                ],
            ))],
        ));
        let message = failure.expect("子组里的未登记 id 也要检出");
        assert!(
            message.contains("GhostDeep"),
            "原因里要点名那个 id，实际是：{message}"
        );
        assert!(r.groups().is_empty(), "检出的组不该留在表里");
        cx.set_global(r);
    });
}

#[gpui_kit::test]
fn contribute_lands_a_fully_registered_group_on_the_top_level(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mut r = ActionRegistry::default();
        let registered = r.register(
            ActionId::new("Exit"),
            Entry::stub("退出(X)", &[Place::MainMenu]),
        );
        assert!(registered.is_none());
        let group = Group::new(
            ActionId::new("FileMenu"),
            "文件(F)",
            true,
            vec![Member::Separator, Member::Action(ActionId::new("Exit"))],
        );
        assert!(r.contribute(group.clone()).is_none(), "子项全登记就该收下");
        assert_eq!(r.groups().len(), 1, "收下的组要落到顶层");
        assert_eq!(r.groups()[0].id, group.id, "落的正是这一棵");
        cx.set_global(r);
    });
}

#[gpui_kit::test]
fn a_live_entry_asks_its_enabled_closure_instead_of_hardcoded_true(cx: &mut TestAppContext) {
    // `Entry::live` 把 enabled 写死成恒真闭包，光靠正向断言分不出"跑了闭包"与"直接返回 true"，
    // 故这里绕过构造函数直接拼一行 Live 让闭包回假（构造函数签名不动，11·2/11·4 照现签名抄表）。
    with_registry(cx, |r| {
        r.register(
            ActionId::new("Gated"),
            Entry {
                text: "受控".into(),
                icon: None,
                shortcut: None,
                places: &[Place::MainMenu],
                kind: Kind::Live {
                    make: Rc::new(|| Box::new(Probe)),
                    enabled: Rc::new(|_| false),
                },
                availability: None,
                toggle: CommandToggle::None,
                readiness: None,
            },
        );
    });
    cx.read(|cx| {
        let p = present(ActionId::new("Gated"), Place::MainMenu, cx);
        assert!(!p.enabled, "enabled 闭包必须真的被调用");
        assert_eq!(p.text, "受控", "同一行的其余字段不受影响");
        assert!(p.visible, "places 命中就该可见");
    });
}
