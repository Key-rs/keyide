//! 设置「高级设置」页（INF-P2.3）：凭据存储后端、遥测开关、更新器频道/静默更新与检查、
//! 崩溃上报摘要与远程开发接口边界状态；全部状态实时读平台服务和产品设置。

use keyide_platform::updater::UpdateChannel;
use keyide_ui::api::kit::{
    AnyElement, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};

use super::IdeaSettingsPages;
use super::plugins_page::key_value_line;
use keyide_ui::api::design::Settings;
use keyide_ui::api::settings::schema::CredentialBackendKind;
use keyide_ui::api::settings::ui::forms::{group_card, paragraph};
use keyide_ui::api::settings::ui::tree::TreeNode;

impl IdeaSettingsPages {
    pub(super) fn operations_page(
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
                .child(paragraph(
                    s,
                    "Application 尚未装配，无法查看安全与运维选项。",
                ))
                .into_any_element();
        };
        let credential_backend =
            keyide_ui::api::settings::ui::operations::credential_backend(&application);
        let telemetry = application.telemetry().snapshot();
        let updater = application.updater();
        let update_settings = updater.settings();
        let update_state = updater.state();
        let (crash_count, latest_crash) =
            keyide_ui::api::settings::ui::operations::recent_crash_summary(&application);
        let (remote_providers, remote_targets) =
            keyide_ui::api::settings::ui::operations::remote_summary(&application);

        let credential_rows: Vec<AnyElement> = vec![
            key_value_line(
                s,
                SharedString::from("settings-ops-credential-store"),
                "当前后端",
                credential_backend.label(),
            ),
            div()
                .flex()
                .flex_row()
                .gap_2()
                .child(operation_button(
                    s,
                    "settings-ops-credential-system",
                    CredentialBackendKind::System.label(),
                    credential_backend == CredentialBackendKind::System,
                    {
                        let application = application.clone();
                        move |_| {
                            let _ =
                                keyide_ui::api::settings::ui::operations::set_credential_backend(
                                    &application,
                                    CredentialBackendKind::System,
                                );
                        }
                    },
                    cx,
                ))
                .child(operation_button(
                    s,
                    "settings-ops-credential-encrypted",
                    CredentialBackendKind::EncryptedFile.label(),
                    credential_backend == CredentialBackendKind::EncryptedFile,
                    {
                        let application = application.clone();
                        move |_| {
                            let _ =
                                keyide_ui::api::settings::ui::operations::set_credential_backend(
                                    &application,
                                    CredentialBackendKind::EncryptedFile,
                                );
                        }
                    },
                    cx,
                ))
                .into_any_element(),
        ];

        let telemetry_label = if telemetry.enabled {
            "已开启"
        } else {
            "已关闭"
        };
        let telemetry_rows: Vec<AnyElement> = vec![
            key_value_line(
                s,
                SharedString::from("settings-ops-telemetry-status"),
                "遥测",
                telemetry_label,
            ),
            key_value_line(
                s,
                SharedString::from("settings-ops-telemetry-counts"),
                "统计",
                &format!(
                    "已记录 {} · 已抑制 {} · 待上传 {}",
                    telemetry.recorded, telemetry.suppressed, telemetry.pending
                ),
            ),
            div()
                .flex()
                .flex_row()
                .gap_2()
                .child(operation_button(
                    s,
                    "settings-ops-telemetry-toggle",
                    if telemetry.enabled {
                        "关闭遥测"
                    } else {
                        "开启遥测"
                    },
                    telemetry.enabled,
                    {
                        let application = application.clone();
                        move |_| {
                            let _ = keyide_ui::api::settings::ui::operations::set_telemetry_enabled(
                                &application,
                                !telemetry.enabled,
                            );
                        }
                    },
                    cx,
                ))
                .into_any_element(),
        ];

        let mut channel_row = div().flex().flex_row().gap_2();
        for (channel, id) in [
            (UpdateChannel::Stable, "settings-ops-channel-stable"),
            (UpdateChannel::Beta, "settings-ops-channel-beta"),
            (UpdateChannel::Nightly, "settings-ops-channel-nightly"),
        ] {
            channel_row = channel_row.child(operation_button(
                s,
                id,
                channel.label(),
                update_settings.channel == channel,
                {
                    let application = application.clone();
                    move |_| {
                        let _ = keyide_ui::api::settings::ui::operations::set_update_channel(
                            &application,
                            channel,
                        );
                    }
                },
                cx,
            ));
        }
        let silent_label = if update_settings.silent_updates {
            "静默更新: 已开启"
        } else {
            "静默更新: 已关闭"
        };
        let updater_rows: Vec<AnyElement> = vec![
            key_value_line(
                s,
                SharedString::from("settings-ops-updater-channel"),
                "更新通道",
                update_settings.channel.label(),
            ),
            channel_row.into_any_element(),
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(operation_button(
                    s,
                    "settings-ops-silent-toggle",
                    silent_label,
                    update_settings.silent_updates,
                    {
                        let application = application.clone();
                        move |_| {
                            let _ = keyide_ui::api::settings::ui::operations::set_silent_updates(
                                &application,
                                !update_settings.silent_updates,
                            );
                        }
                    },
                    cx,
                ))
                .child(operation_button(
                    s,
                    "settings-ops-update-check",
                    "检查更新",
                    false,
                    {
                        let application = application.clone();
                        move |_| {
                            let _ = keyide_ui::api::settings::ui::operations::check_for_updates(
                                &application,
                            );
                        }
                    },
                    cx,
                ))
                .into_any_element(),
            key_value_line(
                s,
                SharedString::from("settings-ops-update-state"),
                "状态",
                &update_state.label(),
            ),
        ];

        let crash_label = if crash_count == 0 {
            "无".to_string()
        } else {
            format!("{crash_count} 条")
        };
        let mut crash_rows: Vec<AnyElement> = vec![key_value_line(
            s,
            SharedString::from("settings-ops-crashes"),
            "最近崩溃",
            &crash_label,
        )];
        if let Some(crash) = latest_crash {
            crash_rows.push(
                div()
                    .id("settings-ops-crash-latest")
                    .aria_label(format!("最新崩溃: {}", crash.message))
                    .test_support()
                    .text_size(px(12.))
                    .text_color(s.text_muted)
                    .child(format!("最新：{} · {}", crash.component, crash.message))
                    .into_any_element(),
            );
        }

        let remote_label = if remote_providers == 0 {
            "未安装提供者（接口边界）".to_string()
        } else {
            format!(
                "已注册 {remote_providers} 个提供者，{} 个目标",
                remote_targets.len()
            )
        };
        let mut remote_rows: Vec<AnyElement> = vec![key_value_line(
            s,
            SharedString::from("settings-ops-remote"),
            "远程开发",
            &remote_label,
        )];
        if !remote_targets.is_empty() {
            let names = remote_targets
                .iter()
                .map(|target| format!("{} ({})", target.name, target.kind.as_str()))
                .collect::<Vec<_>>()
                .join("、");
            remote_rows.push(
                div()
                    .id("settings-ops-remote-targets")
                    .aria_label(format!("可用目标: {names}"))
                    .test_support()
                    .text_size(px(12.))
                    .text_color(s.text_muted)
                    .child(format!("可用目标：{names}"))
                    .into_any_element(),
            );
        }

        div()
            .id("settings-operations-page")
            .test_support()
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .child(group_card(
                s,
                node.title.as_str(),
                Some(node.description.as_str()),
                vec![
                    group_section(
                        credential_rows,
                        "凭据存储",
                        "秘密只经 CredentialStore 存取，不写入普通设置 JSON；加密文件保险库使用系统用户作用域加密。",
                        s,
                    ),
                    group_section(
                        telemetry_rows,
                        "遥测",
                        "默认关闭；开启后仅记录低敏事件名用于计数，不包含路径、源码、凭据或用户输入。",
                        s,
                    ),
                    group_section(
                        updater_rows,
                        "更新器",
                        "从本地更新源检查更新并按频道过滤；静默更新开启时发现更新只暂存不提醒。",
                        s,
                    ),
                    group_section(
                        crash_rows,
                        "崩溃上报",
                        "崩溃报告写入配置目录 crashes/，进入诊断包；开启遥测时同时记录崩溃事件名。",
                        s,
                    ),
                    group_section(
                        remote_rows,
                        "远程开发",
                        "本阶段仅提供远程开发提供者扩展点与目标/连接委托边界，不包含传输实现。",
                        s,
                    ),
                ],
                None,
            ))
            .into_any_element()
    }
}

fn group_section(
    rows: Vec<AnyElement>,
    title: &str,
    description: &str,
    s: &Settings,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(keyide_ui::api::kit::FontWeight::SEMIBOLD)
                        .text_color(s.text)
                        .child(title.to_string()),
                )
                .child(paragraph(s, description)),
        )
        .children(rows)
        .into_any_element()
}

fn operation_button(
    s: &Settings,
    id: &'static str,
    label: &'static str,
    active: bool,
    action: impl Fn(&mut keyide_ui::api::kit::App) + 'static,
    cx: &mut Context<IdeaSettingsPages>,
) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .aria_label(label)
        .test_support()
        .h(px(24.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(if active { s.link } else { s.border })
        .bg(if active { s.content_bg } else { s.input_bg })
        .text_size(px(12.))
        .text_color(s.text)
        .cursor_pointer()
        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
            action(cx);
            cx.notify();
        }))
        .child(label)
        .into_any_element()
}
