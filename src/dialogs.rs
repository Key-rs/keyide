//! 产品侧通用对话框入口（INF-P1.5c）：把确认后的业务动作登记到按 `DialogId` 索引的
//! 产品回调表，由 `keyide_ui::dialogs::DialogRuntime` 在 GPUI 应用上下文里回调。
//!
//! 平台 `DialogService` 负责队列/历史/事件，GPUI 呈现由 `keyide-ui` 完成；本模块只做
//! 产品动作登记与查找，不直接调用 gpui-kit 对话框 API。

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

pub(crate) fn install(cx: &mut App) {
    cx.set_global(PendingDialogActions::default());
}

/// 经平台 `DialogService` 打开确认框；仅当用户确认时在 GPUI 上下文执行 `on_confirm`。
/// 取消/Esc/无内核时清理登记并返回 `None`。
pub(crate) fn open_confirm(
    cx: &mut App,
    request: DialogRequest,
    on_confirm: impl FnOnce(&mut App) + 'static,
) -> Option<DialogId> {
    let dialogs = crate::kernel::application(cx)?.dialogs();
    let id = dialogs.open(request).ok()?;
    let action: PendingAction = Rc::new(RefCell::new(Some(Box::new(on_confirm))));
    if cx.try_global::<PendingDialogActions>().is_none() {
        cx.set_global(PendingDialogActions::default());
    }
    cx.try_global::<PendingDialogActions>()
        .expect("已安装回调表")
        .actions
        .borrow_mut()
        .insert(id, action);
    Some(id)
}

/// 通用对话框响应回调：取出登记动作，仅在 `Confirmed` 时执行（取消时丢弃）。
pub(crate) fn handle_outcome(outcome: &DialogOutcome, cx: &mut App) {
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
