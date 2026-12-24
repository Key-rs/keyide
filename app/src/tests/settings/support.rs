#![allow(dead_code)]

//! 设置页集成测试公共底座：装配工程/应用、打开 SettingsView 窗口、驱动输入、
//! 读取持久化设置与断言页面几何。新页面测试复用本模块，旧页面测试保持各自模板。

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_kit::component::input::InputState;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _,
    Render, Styled as _, TestAppContext, Window, div, px, size,
};
use keyide_platform::serde_json::Value;
use keyide_platform::settings::SettingScope;
use keyide_ui::api::host::{host_application, host_project};
use keyide_ui::api::settings::pages::{
    SettingsPagesHost as IdeaSettingsPages,
    SettingsPagesHostController as IdeaSettingsPagesController,
};
use keyide_ui::api::settings::ui::{SettingsPagesController as _, SettingsView};

/// 相对/绝对矩形 `(x, y, w, h)`，供几何断言复用。
pub type Rect = (f32, f32, f32, f32);

/// 并发生成唯一临时目录后缀计数。
static NEXT: AtomicUsize = AtomicUsize::new(0);

/// 设置页测试窗口底座。`cleanup` 需显式调用（不实现 `Drop`，以便 `open_again`
/// 在同一目录下重开窗口）。
pub struct SettingsHarness {
    pub handle: AnyWindowHandle,
    pub view: Entity<SettingsView>,
    pub pages: Entity<IdeaSettingsPages>,
    pub base: PathBuf,
    pub page_id: &'static str,
    pub width: f32,
    pub height: f32,
    pub root_id: String,
}

struct HarnessRoot {
    view: Entity<SettingsView>,
}

impl Render for HarnessRoot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

impl SettingsHarness {
    /// 装配独立工程/配置目录，打开设置窗口并选中 `page_id`。
    pub fn open(cx: &mut TestAppContext, page_id: &'static str, width: f32, height: f32) -> Self {
        Self::open_inner(cx, page_id, width, height, "")
    }

    /// 同 [`Self::open`]，但用 `tag` 标识临时目录，便于同测试内多实例区分。
    pub fn open_with_tag(
        cx: &mut TestAppContext,
        page_id: &'static str,
        width: f32,
        height: f32,
        tag: &str,
    ) -> Self {
        Self::open_inner(cx, page_id, width, height, tag)
    }

    /// 同 [`Self::open_with_tag`]，并直接指定页面根元素 id。
    pub fn open_with_root_id(
        cx: &mut TestAppContext,
        page_id: &'static str,
        width: f32,
        height: f32,
        tag: &str,
        root_id: &str,
    ) -> Self {
        Self::open_with_tag(cx, page_id, width, height, tag).with_root_id(root_id)
    }

    /// 覆盖页面根元素 id（旧页面根 id 与默认 `settings-<page>-page` 不同时使用）。
    pub fn with_root_id(mut self, root_id: &str) -> Self {
        self.root_id = root_id.to_string();
        self
    }

    /// 在当前工程/配置目录下重开一个设置窗口并选中同一页，不重新装配、不删除目录。
    pub fn open_again(&self, cx: &mut TestAppContext) -> Self {
        Self::mount_window(
            cx,
            self.base.clone(),
            self.page_id,
            self.width,
            self.height,
            Some(self.root_id.clone()),
        )
    }

    fn open_inner(
        cx: &mut TestAppContext,
        page_id: &'static str,
        width: f32,
        height: f32,
        tag: &str,
    ) -> Self {
        let (base, root, config) = fresh_base(page_id, tag);
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[])
                .unwrap_or_else(|error| panic!("设置测试装配失败: {error:?}"));
        });
        cx.run_until_parked();
        Self::mount_window(cx, base, page_id, width, height, None)
    }

    fn mount_window(
        cx: &mut TestAppContext,
        base: PathBuf,
        page_id: &'static str,
        width: f32,
        height: f32,
        root_id: Option<String>,
    ) -> Self {
        let mut slot: Option<Entity<SettingsView>> = None;
        let handle: AnyWindowHandle = cx
            .open_window(size(px(width), px(height)), |window, cx| {
                let view = cx.new(|cx| SettingsView::new(window, cx));
                slot = Some(view.clone());
                let content = cx.new(|_| HarnessRoot { view });
                gpui_kit::component::Root::new(content, window, cx)
            })
            .into();
        let view = slot.unwrap_or_else(|| panic!("打开设置窗口时未创建 SettingsView"));
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |view, cx| view.select_page(page_id, true, cx));
            assert_eq!(
                view.read(cx).selected_page(),
                page_id,
                "设置页 {page_id} 不存在或未能选中"
            );
            window.render_frame(cx);
        })
        .unwrap_or_else(|error| panic!("初始化设置页 {page_id} 的窗口失败: {error:?}"));
        let controller = view.read_with(cx, |view, _| view.pages_controller());
        let pages = {
            let controller = controller.borrow();
            let idea = controller
                .as_any()
                .downcast_ref::<IdeaSettingsPagesController>()
                .unwrap_or_else(|| panic!("设置页控制器不是 IdeaSettingsPagesController"));
            idea.pages_entity()
        };
        let root_id =
            root_id.unwrap_or_else(|| format!("settings-{}-page", page_id.replace('.', "-")));
        Self {
            handle,
            view,
            pages,
            base,
            page_id,
            width,
            height,
            root_id,
        }
    }

    /// 在设置窗口上下文中执行闭包；闭包可访问 `&Self` 以直接读取 `view`/`pages`。
    pub fn update_window<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut Window, &mut App, &Self) -> R,
    ) -> R {
        let handle = self.handle;
        let page_id = self.page_id;
        cx.update_window(handle, |_, window, cx| f(window, cx, self))
            .unwrap_or_else(|error| panic!("操作设置页 {page_id} 窗口失败: {error:?}"))
    }

    /// 切换到指定页面并渲染一帧；页面不存在（或当前页脏导致未切换）时失败。
    pub fn select_page(&self, cx: &mut TestAppContext, page_id: &str) {
        self.update_window(cx, |window, cx, harness| {
            harness
                .view
                .update(cx, |view, cx| view.select_page(page_id, true, cx));
            assert_eq!(
                harness.view.read(cx).selected_page(),
                page_id,
                "设置页 {page_id} 不存在、当前页有未保存修改或未能选中"
            );
            window.render_frame(cx);
        });
    }

    /// 设置输入框文本并渲染一帧。
    pub fn set_input_value(&self, cx: &mut TestAppContext, input: Entity<InputState>, value: &str) {
        self.update_window(cx, |window, cx, _| {
            input.update(cx, |input, cx| input.set_value(value, window, cx));
            window.render_frame(cx);
        });
    }

    /// 读取输入框当前文本。
    pub fn input_value(&self, cx: &mut TestAppContext, input: &Entity<InputState>) -> String {
        cx.read(|cx| input_value_in(cx, input))
    }

    /// 页面根元素绝对 bounds `(x, y, w, h)`。
    pub fn page_bounds(&self, window: &Window) -> Rect {
        let bounds = window
            .try_find(self.root_id.clone())
            .unwrap_or_else(|| panic!("缺少设置页根控件 {}", self.root_id))
            .bounds();
        (
            f32::from(bounds.origin.x),
            f32::from(bounds.origin.y),
            f32::from(bounds.size.width),
            f32::from(bounds.size.height),
        )
    }

    /// 页面根元素绝对原点 `(x, y)`。
    pub fn page_origin(&self, window: &Window) -> (f32, f32) {
        let (x, y, _, _) = self.page_bounds(window);
        (x, y)
    }

    /// 控件 bounds 相对页面原点的 `(x, y, w, h)`；缺失时 panic 并包含 `id`。
    pub fn rel_bounds(&self, window: &Window, id: &str) -> (f32, f32, f32, f32) {
        relative_bounds(window, self.page_origin(window), id)
    }

    /// 表驱动断言控件相对页面几何；失败消息包含控件 id、期望与实际元组。
    pub fn assert_geometry(&self, window: &Window, expected: &[(&str, Rect)]) {
        let origin = self.page_origin(window);
        for (id, want) in expected {
            let id = *id;
            let actual = relative_bounds(window, origin, id);
            assert_eq!(
                actual, *want,
                "控件 {id} 相对页面几何不匹配：期望 {want:?}，实际 {actual:?}"
            );
        }
    }

    /// 表驱动断言控件相对页面几何（逐分量允许 `tol` 绝对误差）。
    pub fn assert_geometry_tol(&self, window: &Window, expected: &[(&str, Rect)], tol: f32) {
        assert!(tol >= 0.0, "几何断言容差必须非负: {tol}");
        let origin = self.page_origin(window);
        for (id, want) in expected {
            let id = *id;
            let want = *want;
            let actual = relative_bounds(window, origin, id);
            let within = |a: f32, b: f32| (a - b).abs() <= tol;
            assert!(
                within(actual.0, want.0)
                    && within(actual.1, want.1)
                    && within(actual.2, want.2)
                    && within(actual.3, want.3),
                "控件 {id} 相对页面几何超出容差 {tol}：期望 {want:?}，实际 {actual:?}"
            );
        }
    }

    /// 页脚设置消息文本；控件不存在时返回 `None`，不 panic。
    pub fn view_message(&self, window: &Window) -> Option<String> {
        window
            .try_find("settings-message")
            .and_then(|snapshot| snapshot.label().map(str::to_string))
    }

    /// 当前页面 `form_field_value` 展示值（框架字段/旧页面通用）。
    pub fn field(&self, cx: &mut TestAppContext, name: &str) -> String {
        let page_id = self.page_id;
        self.update_window(cx, |_window, cx, h| {
            h.pages
                .read(cx)
                .form_field_value(page_id, name)
                .unwrap_or_default()
        })
    }

    /// 元素 aria/label 文本；元素不存在返回 `None`。
    pub fn label(&self, cx: &mut TestAppContext, id: &str) -> Option<String> {
        self.update_window(cx, |window, _, _| {
            window
                .try_find(id.to_string())
                .and_then(|snapshot| snapshot.label().map(str::to_string))
        })
    }

    /// 元素是否存在。
    pub fn exists(&self, cx: &mut TestAppContext, id: &str) -> bool {
        self.update_window(cx, |window, _, _| window.try_find(id.to_string()).is_some())
    }

    /// 渲染一帧（不触发点击）。
    pub fn render(&self, cx: &mut TestAppContext) {
        self.update_window(cx, |window, cx, _| window.render_frame(cx));
    }

    /// 点击元素并渲染一帧。
    pub fn click(&self, cx: &mut TestAppContext, id: &str) {
        self.update_window(cx, |window, cx, _| {
            window.click(id.to_string(), cx);
            window.render_frame(cx);
        });
    }

    /// 设置当前页面文本/数字输入框的值并渲染一帧。
    pub fn set_page_input(&self, cx: &mut TestAppContext, field: &str, value: &str) {
        let page_id = self.page_id;
        self.update_window(cx, |window, cx, h| {
            let input = h
                .pages
                .read(cx)
                .form_input(page_id, field)
                .unwrap_or_else(|| panic!("缺少输入框 {field}"));
            input.update(cx, |input, cx| input.set_value(value, window, cx));
            window.render_frame(cx);
        });
    }

    /// 读取当前页面输入框文本。
    pub fn input_text(&self, cx: &mut TestAppContext, field: &str) -> String {
        let page_id = self.page_id;
        self.update_window(cx, |window, cx, h| {
            let input = h
                .pages
                .read(cx)
                .form_input(page_id, field)
                .unwrap_or_else(|| panic!("缺少输入框 {field}"));
            window.render_frame(cx);
            input.read(cx).value().to_string()
        })
    }

    /// 页面脏态。
    pub fn dirty(&self, cx: &mut TestAppContext) -> bool {
        let page_id = self.page_id;
        self.update_window(cx, |_window, cx, h| {
            h.view
                .read(cx)
                .pages_controller()
                .borrow()
                .page_dirty(page_id, cx)
        })
    }

    /// 点击 Apply 并返回页脚消息。
    pub fn apply(&self, cx: &mut TestAppContext) -> Option<String> {
        self.click(cx, "settings-apply");
        self.update_window(cx, |window, _, h| h.view_message(window))
    }

    /// 放弃当前页面草稿并渲染一帧。
    pub fn discard(&self, cx: &mut TestAppContext) {
        let page_id = self.page_id;
        self.update_window(cx, |window, cx, h| {
            h.view
                .read(cx)
                .pages_controller()
                .borrow_mut()
                .discard_page(page_id, window, cx);
            window.render_frame(cx);
        });
    }

    /// 读取 Project 作用域显式持久化的 raw 值。
    pub fn raw_project(&self, cx: &mut TestAppContext, key: &str) -> Option<Value> {
        self.update_window(cx, |_window, cx, _| persisted_in_project(cx, key))
    }

    /// 读取 Application 作用域显式持久化的 raw 值。
    pub fn raw_application(&self, cx: &mut TestAppContext, key: &str) -> Option<Value> {
        self.update_window(cx, |_window, cx, _| persisted_in_application(cx, key))
    }

    /// 读取 Workspace 作用域显式持久化的 raw 值。
    pub fn raw_workspace(&self, cx: &mut TestAppContext, key: &str) -> Option<Value> {
        self.update_window(cx, |_window, cx, _| {
            raw_explicit_in(cx, key, SettingScope::Workspace)
        })
    }

    /// 写入 Project 作用域 raw 值（经设置服务 schema 校验）。
    pub fn write_raw_project(&self, cx: &mut TestAppContext, key: &str, value: Value) {
        self.update_window(cx, |_window, cx, _| {
            write_raw_explicit(cx, key, SettingScope::Project, value);
        });
    }

    /// 写入 Application 作用域 raw 值（经设置服务 schema 校验）。
    pub fn write_raw_application(&self, cx: &mut TestAppContext, key: &str, value: Value) {
        self.update_window(cx, |_window, cx, _| {
            write_raw_explicit(cx, key, SettingScope::Application, value);
        });
    }

    /// 写入 Workspace 作用域 raw 值（经设置服务 schema 校验）。
    pub fn write_raw_workspace(&self, cx: &mut TestAppContext, key: &str, value: Value) {
        self.update_window(cx, |_window, cx, _| {
            write_raw_explicit(cx, key, SettingScope::Workspace, value);
        });
    }

    /// 删除本底座创建的临时目录；不自动调用，需在测试结束时显式清理。
    pub fn cleanup(&self) {
        std::fs::remove_dir_all(&self.base).ok();
    }

    /// 消耗底座并删除临时目录。
    pub fn finish(self) {
        self.cleanup();
    }
}

/// 控件 bounds 相对给定页面原点的 `(x, y, w, h)`；缺失时 panic 并包含 `id`。
pub fn rel_bounds(window: &Window, origin: (f32, f32), id: &str) -> (f32, f32, f32, f32) {
    relative_bounds(window, origin, id)
}

/// 读取 Project 作用域显式持久化的 raw 值；未写入返回 `None`。
pub fn persisted_in_project(cx: &mut App, key: &str) -> Option<Value> {
    let project = host_project(cx).unwrap_or_else(|| panic!("读取工程设置 {key} 需要已打开工程"));
    project
        .settings_service()
        .get_raw_in(key, SettingScope::Project)
        .unwrap_or_else(|error| panic!("读取工程设置 {key} 失败: {error}"))
}

/// 读取 Application 作用域显式持久化的 raw 值；未写入返回 `None`。
pub fn persisted_in_application(cx: &mut App, key: &str) -> Option<Value> {
    let application =
        host_application(cx).unwrap_or_else(|| panic!("读取应用设置 {key} 需要已初始化应用"));
    application
        .settings_service()
        .get_raw_in(key, SettingScope::Application)
        .unwrap_or_else(|error| panic!("读取应用设置 {key} 失败: {error}"))
}

/// 读取指定作用域显式持久化的 raw 值（静态 helper，便于在 `update_window`
/// 闭包内直接调用）。
pub fn raw_explicit_in(cx: &mut App, key: &str, scope: SettingScope) -> Option<Value> {
    if matches!(scope, SettingScope::Application) {
        let application =
            host_application(cx).unwrap_or_else(|| panic!("读取应用设置 {key} 需要已初始化应用"));
        return application
            .settings_service()
            .get_raw_in(key, scope)
            .unwrap_or_else(|error| panic!("读取设置 {key}（{scope}）失败: {error}"));
    }
    let project = host_project(cx).unwrap_or_else(|| panic!("读取工程设置 {key} 需要已打开工程"));
    project
        .settings_service()
        .get_raw_in(key, scope)
        .unwrap_or_else(|error| panic!("读取设置 {key}（{scope}）失败: {error}"))
}

/// 在 `App` 上下文内读取输入框当前文本。
pub fn input_value_in(cx: &App, input: &Entity<InputState>) -> String {
    input.read(cx).value().to_string()
}

fn write_raw_explicit(cx: &mut App, key: &str, scope: SettingScope, value: Value) {
    if matches!(scope, SettingScope::Application) {
        let application =
            host_application(cx).unwrap_or_else(|| panic!("写入应用设置 {key} 需要已初始化应用"));
        application
            .settings_service()
            .set_raw(key, scope, value)
            .unwrap_or_else(|error| panic!("写入设置 {key}（{scope}）失败: {error}"));
        return;
    }
    let project = host_project(cx).unwrap_or_else(|| panic!("写入工程设置 {key} 需要已打开工程"));
    project
        .settings_service()
        .set_raw(key, scope, value)
        .unwrap_or_else(|error| panic!("写入设置 {key}（{scope}）失败: {error}"));
}

fn relative_bounds(window: &Window, origin: (f32, f32), id: &str) -> (f32, f32, f32, f32) {
    let bounds = window
        .try_find(id.to_string())
        .unwrap_or_else(|| panic!("缺少控件 {id}"))
        .bounds();
    (
        f32::from(bounds.origin.x) - origin.0,
        f32::from(bounds.origin.y) - origin.1,
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
    )
}

fn fresh_base(page_id: &str, tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let slug = page_id.replace('.', "-");
    let counter = NEXT.fetch_add(1, Ordering::Relaxed);
    let tagged = if tag.is_empty() {
        String::new()
    } else {
        format!("{}-", sanitize_tag(tag))
    };
    let base = std::env::temp_dir().join(format!(
        "keyide-settings-harness-{}-{}-{}{}",
        std::process::id(),
        slug,
        tagged,
        counter
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root)
        .unwrap_or_else(|error| panic!("创建设置测试工程目录失败 {}: {error}", root.display()));
    std::fs::create_dir_all(&config)
        .unwrap_or_else(|error| panic!("创建设置测试配置目录失败 {}: {error}", config.display()));
    (base, root, config)
}

fn sanitize_tag(tag: &str) -> String {
    tag.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect()
}
