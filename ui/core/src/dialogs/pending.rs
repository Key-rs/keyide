//! 对话框确认回调表：把确认后的业务动作登记到按 `DialogId` 索引的回调表，
//! 由 [`DialogRuntime`](super::DialogRuntime) 在 GPUI 应用上下文里回调。

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::{App, Global};
use keyide_platform::dialogs::{DialogId, DialogOutcome, DialogRequest};

type PendingAction = Rc<RefCell<Option<Box<dyn FnOnce(&mut App)>>>>;

#[derive(Default)]
struct PendingDialogActions {
    actions: RefCell<HashMap<DialogId, PendingAction>>,
}

impl Global for PendingDialogActions {}

/// 安装/重置回调表（组合根 bootstrap 阶段调用）。
pub fn install(cx: &mut App) {
    cx.set_global(PendingDialogActions::default());
}

fn with_actions<R>(cx: &mut App, f: impl FnOnce(&PendingDialogActions) -> R) -> R {
    if cx.try_global::<PendingDialogActions>().is_none() {
        cx.set_global(PendingDialogActions::default());
    }
    let state = cx
        .try_global::<PendingDialogActions>()
        .expect("回调表刚安装或已存在");
    f(state)
}

/// 经平台 `DialogService` 打开确认框；仅当用户确认时在 GPUI 上下文执行 `on_confirm`。
/// 取消/Esc/无内核时清理登记并返回 `None`。
pub fn open_confirm(
    cx: &mut App,
    request: DialogRequest,
    on_confirm: impl FnOnce(&mut App) + 'static,
) -> Option<DialogId> {
    let dialogs = crate::host::host_application(cx)?.dialogs();
    let id = dialogs.open(request).ok()?;
    let action: PendingAction = Rc::new(RefCell::new(Some(Box::new(on_confirm))));
    with_actions(cx, |state| {
        state.actions.borrow_mut().insert(id, action);
    });
    Some(id)
}

/// 通用对话框响应回调：取出登记动作，仅在 `Confirmed` 时执行（取消时丢弃）。
pub fn handle_outcome(outcome: &DialogOutcome, cx: &mut App) {
    let action = cx
        .try_global::<PendingDialogActions>()
        .and_then(|pending| pending.actions.borrow_mut().remove(&outcome.id));
    if outcome.is_confirmed()
        && let Some(action) = action
        && let Some(callback) = action.borrow_mut().take()
    {
        callback(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;
    use keyide_platform::dialogs::DialogResponse;
    use std::cell::Cell;

    #[gpui_kit::test]
    fn missing_application_degrades_without_panicking(cx: &mut TestAppContext) {
        cx.update(|cx| {
            install(cx);
            let opened = open_confirm(cx, DialogRequest::confirm("t", "m", "ok", "cancel"), |_| {});
            assert!(opened.is_none());
        });
    }

    #[gpui_kit::test]
    fn confirmed_outcome_runs_registered_action_once(cx: &mut TestAppContext) {
        let base =
            std::env::temp_dir().join(format!("keyide-dialog-pending-{}", std::process::id()));
        let application = keyide_platform::Application::new(&base);
        let dialogs = application.dialogs();
        let calls = Rc::new(Cell::new(0));
        let calls_for_action = calls.clone();
        let request = DialogRequest::confirm("t", "m", "ok", "cancel");
        let id = dialogs.open(request.clone()).expect("打开对话框");
        let action: PendingAction = Rc::new(RefCell::new(Some(Box::new(move |_| {
            calls_for_action.set(calls_for_action.get() + 1);
        }))));
        cx.update(|cx| {
            install(cx);
            with_actions(cx, |state| {
                state.actions.borrow_mut().insert(id, action);
            });
            handle_outcome(
                &DialogOutcome {
                    id,
                    request: request.clone(),
                    response: DialogResponse::Cancelled,
                },
                cx,
            );
        });
        assert_eq!(calls.get(), 0, "取消不应执行业务回调");
        let calls_for_confirmed = calls.clone();
        let action: PendingAction = Rc::new(RefCell::new(Some(Box::new(move |_| {
            calls_for_confirmed.set(calls_for_confirmed.get() + 1);
        }))));
        cx.update(|cx| {
            with_actions(cx, |state| {
                state.actions.borrow_mut().insert(id, action);
            });
            let outcome = DialogOutcome {
                id,
                request,
                response: DialogResponse::Confirmed,
            };
            handle_outcome(&outcome, cx);
            handle_outcome(&outcome, cx);
        });
        assert_eq!(calls.get(), 1, "确认只执行一次");
    }
}
