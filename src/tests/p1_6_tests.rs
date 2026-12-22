//! INF-P1.6 产品侧消费测试：通过平台 `test-support` 夹具验证诊断包
//! 包含布局、扩展点、设置摘要、最近错误与崩溃记录，并验证导出文件。

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, TestAppContext, px, size};
use keyide_platform::crash::CrashReporter;
use keyide_platform::diagnostics::DIAGNOSTIC_BUNDLE_SCHEMA_VERSION;
use keyide_platform::test_support::TempProject;

#[gpui_kit::test]
fn product_diagnostic_bundle_includes_layout_extensions_settings_errors_and_crashes(
    cx: &mut TestAppContext,
) {
    let temp = TempProject::new("product-diag");
    temp.write("README.md", "# demo\n");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, temp.root(), temp.config_dir().to_path_buf(), &[])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });

    let handle: AnyWindowHandle = cx
        .open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("渲染工作区");
    cx.run_until_parked();

    let _ =
        application
            .logs()
            .error_with_fields("index", "最近索引错误", [("path", "src/main.rs")]);
    let reporter = CrashReporter::new(
        temp.config_dir().join("crashes"),
        &application.logs(),
        &application.notifications(),
        "keyide",
    );
    let crash = reporter
        .report("索引线程崩溃", Some("src/main.rs:1:1".to_string()))
        .expect("写崩溃报告");
    assert_eq!(crash.component, "keyide");
    assert!(temp.base_dir().join("config/crashes").exists());

    let bundle = cx.update(|cx| crate::app::diagnostic_bundle(cx).expect("产品诊断包"));
    assert_eq!(bundle.schema_version, DIAGNOSTIC_BUNDLE_SCHEMA_VERSION);
    assert!(
        bundle.state["layout"].as_array().is_some(),
        "产品诊断包应带真实停靠布局摘要: {}",
        bundle.state
    );
    let extensions = bundle.state["extensions"].as_array().expect("扩展点列表");
    assert!(
        extensions
            .iter()
            .any(|point| point["id"] == "keyide.command"
                && point["contributions"].as_u64().is_some()),
        "诊断包应列出扩展点与贡献条数"
    );
    let settings = bundle.state["settings"].as_array().expect("设置摘要");
    assert!(
        settings
            .iter()
            .any(|setting| setting["key"] == "appearance.settings"),
        "诊断包应包含已注册设置摘要"
    );
    assert!(
        bundle
            .recent_errors
            .iter()
            .any(|record| record.message == "最近索引错误"),
        "recent_errors 应包含最近错误日志"
    );
    assert_eq!(bundle.crashes.len(), 1);
    assert_eq!(bundle.crashes[0].message, "索引线程崩溃");
    assert!(bundle.logs.iter().any(|record| record.target == "crash"));

    let files = cx
        .update(|cx| {
            crate::app::export_diagnostics(cx, &temp.base_dir().join("diag")).expect("导出诊断包")
        })
        .expect("写出文件");
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&files.report).expect("读报告"))
            .expect("解析报告");
    assert_eq!(report["schema_version"], DIAGNOSTIC_BUNDLE_SCHEMA_VERSION);
    assert_eq!(report["crashes"][0]["message"], "索引线程崩溃");
    assert!(files.logs.exists() && files.notifications.exists());
}
