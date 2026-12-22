//! 设置「插件」页（INF-P2.2b / Phase 4b）：统一列出内置插件与运行时插件清单
//! （同源于 `ExtensionHostService::unified_catalog`），运行插件提供 Extension Host 生命周期入口。

use std::collections::BTreeSet;

use keyide_platform::application::Application;
use keyide_platform::extension_host::{HostStatus, RuntimePluginDescriptor};
use keyide_platform::plugin::{CatalogDescriptor, PluginOrigin};
use keyide_ui::api::kit::{
    AnyElement, ClickEvent, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, div, px, relative,
};

use super::IdeaSettingsPages;
use keyide_ui::api::design::Settings;
use keyide_ui::api::settings::ui::forms::{group_card, paragraph};
use keyide_ui::api::settings::ui::tree::TreeNode;

impl IdeaSettingsPages {
    pub(super) fn plugins_page(
        &self,
        s: &Settings,
        node: &TreeNode,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(application) = self
            .application
            .clone()
            .or_else(|| keyide_ui::api::host::host_application(cx))
        else {
            return div()
                .flex()
                .flex_col()
                .w_full()
                .child(paragraph(s, "Application 尚未装配，无法查看运行时插件。"))
                .into_any_element();
        };
        let service = application.extension_hosts();
        let descriptors = service.descriptors();
        let hosts = service.hosts();
        let manifest_failures = service.manifest_failures();
        let disabled: BTreeSet<String> = application
            .disabled_plugin_ids()
            .unwrap_or_default()
            .into_iter()
            .collect();
        let resolution = service.resolve_default_with_application(&application, &disabled);
        let unified_catalog = service.unified_catalog(&application);
        let builtin_count = unified_catalog
            .descriptors()
            .iter()
            .filter(|descriptor| descriptor.origin == PluginOrigin::Builtin)
            .count();
        let count = |status: HostStatus| hosts.iter().filter(|host| host.status == status).count();
        let inactive = count(HostStatus::Inactive)
            + descriptors
                .iter()
                .filter(|descriptor| {
                    service.host(&descriptor.id).is_none() && !disabled.contains(&descriptor.id)
                })
                .count();
        let summary_text = format!(
            "已登记 {} 个运行时插件：运行中 {}，启动中 {}，未激活 {}，失败 {}，已停止 {}，已禁用 {}；另含内置插件 {} 个；清单加载失败 {} 条。",
            descriptors.len(),
            count(HostStatus::Running),
            count(HostStatus::Starting),
            inactive,
            count(HostStatus::Failed),
            count(HostStatus::Stopped),
            resolution.disabled.len(),
            builtin_count,
            manifest_failures.len()
        );
        let mut rows = vec![
            div()
                .id("settings-plugins-summary")
                .aria_label(summary_text.clone())
                .test_support()
                .text_size(px(13.))
                .line_height(relative(1.55))
                .text_color(s.text)
                .child(summary_text)
                .into_any_element(),
        ];
        if descriptors.is_empty() {
            rows.push(paragraph(
                s,
                "尚未在 <config>/extensions/*.json 发现运行时插件清单。",
            ));
        }
        for descriptor in &descriptors {
            rows.push(plugin_card(&application, descriptor, &disabled, cx));
        }
        for descriptor in unified_catalog
            .descriptors()
            .iter()
            .filter(|descriptor| descriptor.origin == PluginOrigin::Builtin)
        {
            rows.push(builtin_plugin_card(&application, descriptor, &disabled, cx));
        }
        if !manifest_failures.is_empty() {
            let text = format!(
                "清单加载失败：{}",
                manifest_failures
                    .iter()
                    .map(|failure| failure.to_string())
                    .collect::<Vec<_>>()
                    .join("；")
            );
            rows.push(paragraph(s, &text));
        }
        let mut resolution_notes: Vec<String> = resolution
            .disabled
            .iter()
            .map(|disabled| format!("{} 已禁用（{:?}）", disabled.id, disabled.reason))
            .collect();
        resolution_notes.extend(
            resolution
                .failures
                .iter()
                .map(|failure| format!("{} 解析失败: {}", failure.plugin, failure.message)),
        );
        if !resolution_notes.is_empty() {
            rows.push(paragraph(
                s,
                &format!("依赖/清单解析：{}", resolution_notes.join("；")),
            ));
        }
        div()
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .child(group_card(
                s,
                &node.title,
                Some(node.description.as_str()),
                rows,
                None,
            ))
            .into_any_element()
    }
}

fn builtin_plugin_card(
    application: &Application,
    descriptor: &CatalogDescriptor,
    disabled_by_user: &BTreeSet<String>,
    cx: &mut Context<IdeaSettingsPages>,
) -> AnyElement {
    let Some(s) = keyide_ui::api::design::current_settings(cx) else {
        return div().into_any_element();
    };
    let manifest_disabled = !descriptor.enabled;
    let user_disabled = disabled_by_user.contains(descriptor.id.0);
    let status_label = if manifest_disabled {
        "已禁用（清单）"
    } else if user_disabled {
        "已禁用"
    } else {
        "已启用"
    };
    let id = descriptor.id.0;
    let plugin_id = id.to_string();
    let dependencies = if descriptor.dependencies.is_empty() {
        "无".to_string()
    } else {
        descriptor
            .dependencies
            .iter()
            .map(|dependency| {
                let mut text = dependency.id.0.to_string();
                if dependency.optional {
                    text.push_str("（可选）");
                }
                match (&dependency.min_version, &dependency.max_version) {
                    (Some(min), Some(max)) => text.push_str(&format!(" [{min}, {max}]")),
                    (Some(min), None) => text.push_str(&format!(" >= {min}")),
                    (None, Some(max)) => text.push_str(&format!(" <= {max}")),
                    (None, None) => {}
                }
                text
            })
            .collect::<Vec<_>>()
            .join("、")
    };
    let mut lines = vec![
        key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-builtin-status-{id}")),
            "状态",
            status_label,
        ),
        key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-builtin-meta-{id}")),
            "版本",
            &format!("{} · 内置", descriptor.version),
        ),
        key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-builtin-deps-{id}")),
            "依赖",
            &dependencies,
        ),
    ];
    if let Some(error) = &descriptor.validation_error {
        lines.push(key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-builtin-diagnostic-{id}")),
            "诊断",
            error,
        ));
    }
    if !manifest_disabled {
        let actions = vec![host_button(
            &s,
            SharedString::from(format!("settings-plugin-builtin-toggle-{id}")),
            if user_disabled { "启用" } else { "禁用" },
            move |cx| {
                if let Some(host) = keyide_ui::api::host::settings_host(cx) {
                    host.set_plugin_enabled(cx, &plugin_id, user_disabled);
                }
            },
            cx,
        )];
        lines.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(div().flex().flex_row().gap_2().children(actions))
                .into_any_element(),
        );
    }
    group_card(
        &s,
        &format!("{} ({id})", descriptor.name),
        if application
            .plugin_catalog()
            .descriptors()
            .iter()
            .any(|entry| entry.id == descriptor.id)
        {
            Some("内置静态插件（编译期装载；启用状态下次启动生效）")
        } else {
            None
        },
        lines,
        None,
    )
}

fn plugin_card(
    application: &Application,
    descriptor: &RuntimePluginDescriptor,
    disabled_by_user: &BTreeSet<String>,
    cx: &mut Context<IdeaSettingsPages>,
) -> AnyElement {
    let Some(s) = keyide_ui::api::design::current_settings(cx) else {
        return div().into_any_element();
    };
    let service = application.extension_hosts();
    let snapshot = service.host(&descriptor.id);
    let status = snapshot.as_ref().map(|host| host.status.clone());
    let manifest_disabled = !descriptor.enabled;
    let user_disabled = disabled_by_user.contains(&descriptor.id);
    let status_label = if manifest_disabled {
        "已禁用（清单）"
    } else if user_disabled {
        "已禁用"
    } else {
        status_label(status.as_ref())
    };
    let managed = keyide_ui::api::host::settings_host(cx)
        .is_some_and(|host| host.plugin_is_managed(cx, &descriptor.id));
    let plugin_id = descriptor.id.clone();

    let meta = format!(
        "{} · schema v{} · API v{} · 启动: {} {}",
        descriptor.version,
        descriptor.schema_version,
        descriptor.api_version,
        descriptor.entry.program,
        descriptor.entry.args.join(" ")
    );
    let activation = descriptor
        .effective_activation()
        .iter()
        .map(|rule| rule.display_label())
        .collect::<Vec<_>>()
        .join("；");
    let static_counts = descriptor.static_contribution_counts();
    let static_summary = format!(
        "命令 {} · 设置 {} · 语言 {} · 文件类型 {} · 调试适配器 {}",
        static_counts.commands,
        static_counts.settings,
        static_counts.languages,
        static_counts.file_types,
        static_counts.debug_adapters
    );
    let mut lines: Vec<AnyElement> = vec![
        key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-status-{}", descriptor.id)),
            "状态",
            status_label,
        ),
        key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-meta-{}", descriptor.id)),
            "版本",
            meta.trim_end(),
        ),
    ];
    if descriptor.is_v2() {
        lines.push(key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-activation-{}", descriptor.id)),
            "激活方式",
            activation.as_str(),
        ));
        lines.push(key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-static-{}", descriptor.id)),
            "静态贡献",
            &static_summary,
        ));
    }
    if let Some(update) = service.plugin_update(&descriptor.id) {
        lines.push(key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-update-{}", descriptor.id)),
            "更新",
            &format!("{} → {}", update.from_version, update.to_version),
        ));
    }
    if !descriptor.permissions.is_empty() {
        let permissions = descriptor
            .permissions
            .iter()
            .map(|permission| permission.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-permissions-{}", descriptor.id)),
            "权限",
            &permissions,
        ));
    }
    if let Some(snapshot) = &snapshot {
        let mut details = format!(
            "命令 {} · 设置 {} · 语言 {} · 调试适配器 {}",
            snapshot.command_count,
            snapshot.setting_count,
            snapshot.language_count,
            snapshot.debug_adapter_count
        );
        if snapshot.file_type_count > 0 {
            details = format!("{details} · 文件类型 {}", snapshot.file_type_count);
        }
        if let (Some(name), Some(version)) = (&snapshot.host_name, &snapshot.host_version) {
            details = format!("宿主 {name} {version} · {details}");
        }
        lines.push(key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-contributions-{}", descriptor.id)),
            "贡献",
            &details,
        ));
        if let Some(last_activation) = &snapshot.last_activation {
            lines.push(key_value_line(
                &s,
                SharedString::from(format!("settings-plugin-last-activation-{}", descriptor.id)),
                "最近激活",
                last_activation,
            ));
        }
    }
    if status == Some(HostStatus::Failed)
        && let Some(error) = snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.last_error.clone())
    {
        lines.push(
            div()
                .id(SharedString::from(format!(
                    "settings-plugin-error-{}",
                    descriptor.id
                )))
                .aria_label(format!("最近错误：{error}"))
                .test_support()
                .text_size(px(12.))
                .line_height(relative(1.5))
                .text_color(s.text_muted)
                .child(format!("最近错误：{error}"))
                .into_any_element(),
        );
    }

    let mut actions: Vec<AnyElement> = Vec::new();
    if !manifest_disabled {
        actions.push(host_button(
            &s,
            SharedString::from(format!("settings-plugin-toggle-{}", descriptor.id)),
            if user_disabled { "启用" } else { "禁用" },
            {
                let plugin_id = plugin_id.clone();
                move |cx| {
                    if let Some(host) = keyide_ui::api::host::settings_host(cx) {
                        host.set_plugin_enabled(cx, &plugin_id, user_disabled);
                    }
                }
            },
            cx,
        ));
    }
    if !user_disabled && !manifest_disabled {
        actions.push(host_button(
            &s,
            SharedString::from(format!("settings-plugin-restart-{}", descriptor.id)),
            if status == Some(HostStatus::Failed) {
                "重试"
            } else if managed || status == Some(HostStatus::Running) {
                "重启"
            } else {
                "启动"
            },
            {
                let plugin_id = plugin_id.clone();
                move |cx| {
                    if let Some(host) = keyide_ui::api::host::settings_host(cx) {
                        host.restart_plugin_host(cx, &plugin_id);
                    }
                }
            },
            cx,
        ));
        if managed {
            actions.push(host_button(
                &s,
                SharedString::from(format!("settings-plugin-stop-{}", descriptor.id)),
                "停止",
                {
                    let plugin_id = plugin_id.clone();
                    move |cx| {
                        if let Some(host) = keyide_ui::api::host::settings_host(cx) {
                            host.stop_plugin_host(cx, &plugin_id);
                        }
                    }
                },
                cx,
            ));
        }
    }
    if !actions.is_empty() {
        lines.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(div().flex().flex_row().gap_2().children(actions))
                .into_any_element(),
        );
    }

    let title = format!("{} ({})", descriptor.name, descriptor.id);
    let description = if descriptor.description.trim().is_empty() {
        None
    } else {
        Some(descriptor.description.as_str())
    };
    group_card(&s, &title, description, lines, None)
}

pub(super) fn key_value_line(
    s: &Settings,
    id: SharedString,
    label: &str,
    value: &str,
) -> AnyElement {
    div()
        .id(id)
        .aria_label(format!("{label}: {value}"))
        .test_support()
        .flex()
        .flex_row()
        .items_start()
        .gap_2()
        .text_size(px(12.))
        .line_height(relative(1.5))
        .child(
            div()
                .w(px(96.))
                .flex_none()
                .font_weight(FontWeight::MEDIUM)
                .text_color(s.text_muted)
                .child(label.to_string()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(s.text)
                .child(value.to_string()),
        )
        .into_any_element()
}

fn host_button(
    s: &Settings,
    id: SharedString,
    text: &'static str,
    action: impl Fn(&mut keyide_ui::api::kit::App) + 'static,
    cx: &mut Context<IdeaSettingsPages>,
) -> AnyElement {
    div()
        .id(id)
        .aria_label(text)
        .test_support()
        .h(px(24.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(s.border)
        .bg(s.input_bg)
        .text_size(px(12.))
        .text_color(s.text)
        .cursor_pointer()
        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
            action(cx);
            cx.notify();
        }))
        .child(text)
        .into_any_element()
}

fn status_label(status: Option<&HostStatus>) -> &'static str {
    match status {
        Some(HostStatus::Inactive) | None => "未激活",
        Some(HostStatus::Starting) => "启动中",
        Some(HostStatus::Running) => "运行中",
        Some(HostStatus::Failed) => "失败",
        Some(HostStatus::Stopped) => "已停止",
    }
}
