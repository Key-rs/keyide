use super::*;
use gpui_kit::{AppContext as _, TestAppContext};
use keyide_platform::project_model::{ContentRoot, Module, ModuleKind, ProjectModelSnapshot};

#[gpui_kit::test]
fn selected_target_is_marked_and_clickable_target_rows_expose_ids(cx: &mut TestAppContext) {
    let base = std::env::temp_dir().join(format!(
        "keyide-targets-panel-{}-select",
        std::process::id()
    ));
    let root = base.join("project");
    std::fs::create_dir_all(root.join("src")).expect("建 src");
    let config = base.join("config");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    project.model().replace(ProjectModelSnapshot {
        modules: vec![Module::new(
            "app",
            "demo_app",
            ModuleKind::Executable,
            vec![ContentRoot::new(root.join("src"), Vec::new())],
        )],
        ..Default::default()
    });
    cx.run_until_parked();
    let build = cx.update(|cx| crate::workspace_session::build(cx).expect("构建运行时"));
    cx.update(|cx| {
        build
            .update(cx, |runtime, cx| {
                runtime.select_target(&project, Some("app"), cx)
            })
            .expect("选择目标");
    });
    let facts = PanelFacts {
        name: crate::plugin::PanelName("targets"),
        title: "目标",
        hint: "",
        closable: true,
    };
    let panel = cx.update(|cx| cx.new(|cx| TargetsPanel::new(facts, cx)));
    cx.read(|cx| {
        let (_, rows) = panel.read(cx).rows(cx);
        let target = rows
            .iter()
            .find(|row| row.target.as_deref() == Some("app"))
            .expect("目标行应携带 module id");
        assert!(target.label.contains("demo_app"));
        assert!(
            target
                .detail
                .as_deref()
                .is_some_and(|detail| detail.contains("当前目标")),
            "选中目标应标记当前目标: {:?}",
            target.detail
        );
    });
    std::fs::remove_dir_all(&base).ok();
}
