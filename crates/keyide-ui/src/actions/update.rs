//! 后台动作更新会话（UIF-1）：`ActionUpdateThread::Background` 经平台 `Runtime` 在后台执行，
//! 结果按代际回到主线程；`cancel`/新会话使旧结果被丢弃。
//!
//! 平台句柄（`Application`/`Project` 等）是主线程 `Rc` 类型，不能跨线程；后台更新只接收
//! `SendDataContext`（`Send + Sync` 值的不可变快照），动作通过 `AnAction::background_update`
//! 提供 `Send` 安全更新函数。旧式 `CommandContribution` 适配器使用 `Ui` 线程更新。

use std::any::Any;
use std::cell::Cell;
use std::collections::HashMap;
use std::future::Future;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use keyide_platform::runtime::{Runtime, RuntimeTask};
use keyide_platform::ui::action::{AnAction, BackgroundUpdateFn, Presentation};
use keyide_platform::ui::data::{ACTION_PLACE, DataKey, DataProvider};

/// `Send + Sync` 的只读数据快照，供后台更新函数使用。
#[derive(Clone, Default)]
pub struct SendDataContext {
    values: HashMap<String, Arc<dyn Any + Send + Sync>>,
}

impl SendDataContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn put<T: Send + Sync + 'static>(&mut self, key: DataKey<T>, value: T) -> &mut Self {
        self.values.insert(key.id().to_string(), Arc::new(value));
        self
    }

    pub fn with<T: Send + Sync + 'static>(mut self, key: DataKey<T>, value: T) -> Self {
        self.put(key, value);
        self
    }

    pub fn contains_key(&self, key_id: &str) -> bool {
        self.values.contains_key(key_id)
    }
}

impl DataProvider for SendDataContext {
    fn get_data(&self, data_id: &str) -> Option<&(dyn Any + 'static)> {
        let value = self.values.get(data_id)?;
        Some(value.as_ref() as &(dyn Any + 'static))
    }
}

struct ResultSlot<T> {
    value: Mutex<Option<T>>,
    waker: Mutex<Option<Waker>>,
    closed: AtomicBool,
}

struct ResultSender<T> {
    slot: Arc<ResultSlot<T>>,
    sent: bool,
}

impl<T> ResultSender<T> {
    fn send(mut self, value: T) {
        if let Ok(mut slot) = self.slot.value.lock() {
            *slot = Some(value);
        }
        self.sent = true;
        if let Ok(mut waker) = self.slot.waker.lock()
            && let Some(waker) = waker.take()
        {
            waker.wake();
        }
    }
}

impl<T> Drop for ResultSender<T> {
    fn drop(&mut self) {
        if self.sent {
            return;
        }
        self.slot.closed.store(true, Ordering::SeqCst);
        if let Ok(mut waker) = self.slot.waker.lock()
            && let Some(waker) = waker.take()
        {
            waker.wake();
        }
    }
}

fn wait_result<T: Send + 'static>(slot: Arc<ResultSlot<T>>) -> impl Future<Output = Option<T>> {
    std::future::poll_fn(move |cx: &mut Context<'_>| {
        {
            let mut value = slot.value.lock().expect("result slot poisoned");
            if let Some(value) = value.take() {
                return Poll::Ready(Some(value));
            }
        }
        if slot.closed.load(Ordering::SeqCst) {
            return Poll::Ready(None);
        }
        {
            let mut waker = slot.waker.lock().expect("waker slot poisoned");
            *waker = Some(cx.waker().clone());
        }
        let mut value = slot.value.lock().expect("result slot poisoned");
        if let Some(value) = value.take() {
            Poll::Ready(Some(value))
        } else {
            Poll::Pending
        }
    })
}

/// 后台更新会话：同一时刻只接受最新代际的结果；旧代际与取消后的结果被丢弃。
pub struct ActionUpdateSession {
    runtime: Runtime,
    generation: Rc<Cell<u64>>,
    background: Option<RuntimeTask>,
    foreground: Option<RuntimeTask>,
}

impl ActionUpdateSession {
    pub fn new(runtime: Runtime) -> Self {
        Self {
            runtime,
            generation: Rc::new(Cell::new(0)),
            background: None,
            foreground: None,
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation.get()
    }

    /// 取消当前后台更新并推进代际（旧结果不会再回调）。
    pub fn cancel(&mut self) {
        self.generation.set(self.generation.get().saturating_add(1));
        self.background = None;
        self.foreground = None;
    }

    /// 在 `Runtime` 后台执行 `update`，在主线程回调最新结果；返回本次代际。
    pub fn spawn_update<F>(
        &mut self,
        update: BackgroundUpdateFn,
        snapshot: SendDataContext,
        on_result: F,
    ) -> u64
    where
        F: FnOnce(Presentation) + 'static,
    {
        let generation = self.generation.get().saturating_add(1);
        self.generation.set(generation);

        let slot = Arc::new(ResultSlot {
            value: Mutex::new(None),
            waker: Mutex::new(None),
            closed: AtomicBool::new(false),
        });
        let sender = ResultSender {
            slot: Arc::clone(&slot),
            sent: false,
        };
        let background = self.runtime.spawn_background(async move {
            let presentation = update(&snapshot);
            sender.send(presentation);
        });

        let current_generation = Rc::clone(&self.generation);
        let foreground = self.runtime.spawn_foreground(async move {
            let result = wait_result(slot).await;
            if current_generation.get() != generation {
                return;
            }
            if let Some(presentation) = result {
                on_result(presentation);
            }
        });
        self.background = Some(background);
        self.foreground = Some(foreground);
        generation
    }

    /// 若动作提供 `background_update` 函数，则在后台执行并返回 `true`；否则返回 `false`
    /// （调用方回退到主线程 `AnAction::update`）。
    pub fn spawn_action_update<F>(
        &mut self,
        action: &dyn AnAction,
        place: &str,
        mut snapshot: SendDataContext,
        on_result: F,
    ) -> bool
    where
        F: FnOnce(Presentation) + 'static,
    {
        let Some(update) = action.background_update() else {
            return false;
        };
        let template = action.template_presentation();
        snapshot.put(ACTION_PLACE, place.to_string());
        let wrapped: BackgroundUpdateFn = Arc::new(move |context| {
            let mut presentation = update(context);
            if presentation.text.is_none() {
                presentation.text = template.text.clone();
            }
            if presentation.icon.is_none() {
                presentation.icon = template.icon.clone();
            }
            if presentation.description.is_none() {
                presentation.description = template.description.clone();
            }
            presentation
        });
        self.spawn_update(wrapped, snapshot, on_result);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::GpuiRuntime;
    use gpui_kit::TestAppContext;
    use keyide_platform::ui::action::{AnActionEvent, Presentation};
    use keyide_platform::ui::data::DataContextExt;
    use std::time::Duration;

    struct BackgroundProbe {
        text: String,
    }

    impl AnAction for BackgroundProbe {
        fn template_presentation(&self) -> Presentation {
            Presentation::default().with_text(self.text.clone())
        }

        fn update(&self, event: &mut AnActionEvent<'_>) {
            event.presentation_mut().set_checked(true);
        }

        fn background_update(&self) -> Option<BackgroundUpdateFn> {
            Some(Arc::new(|context| {
                let checked = context
                    .data(ACTION_PLACE)
                    .map(|place: &String| place == "MainMenu")
                    .unwrap_or(false);
                Presentation::default()
                    .with_text("from-background")
                    .with_checked(checked)
                    .with_enabled(checked)
            }))
        }
    }

    #[gpui_kit::test]
    fn ui_update_runs_on_main_thread_and_mutates_copy(_cx: &mut TestAppContext) {
        let snapshot = SendDataContext::new();
        let action = BackgroundProbe { text: "ui".into() };
        let mut event = AnActionEvent::new("MainMenu", &snapshot, action.template_presentation());
        action.update(&mut event);
        let presentation = event.into_presentation();
        assert!(presentation.checked);
        assert_eq!(presentation.text.as_deref(), Some("ui"));
    }

    #[gpui_kit::test]
    fn background_update_returns_result_on_foreground(cx: &mut TestAppContext) {
        let runtime = cx.update(|app| GpuiRuntime::runtime(app));
        let mut session = ActionUpdateSession::new(runtime);
        let action = BackgroundProbe {
            text: "background".into(),
        };
        let seen = Rc::new(Cell::new(None::<Presentation>));
        let seen_clone = Rc::clone(&seen);
        let started = session.spawn_action_update(
            &action,
            "MainMenu",
            SendDataContext::new().with(ACTION_PLACE, "MainMenu".to_string()),
            move |presentation| seen_clone.set(Some(presentation)),
        );
        assert!(started);
        cx.run_until_parked();
        let result = seen.take().expect("后台更新应回主线程");
        assert!(result.enabled && result.checked);
        assert_eq!(result.text.as_deref(), Some("from-background"));
    }

    #[gpui_kit::test]
    fn stale_generation_result_is_dropped(cx: &mut TestAppContext) {
        let runtime = cx.update(|app| GpuiRuntime::runtime(app));
        let mut session = ActionUpdateSession::new(runtime);
        let seen = Rc::new(std::cell::RefCell::new(Vec::<u32>::new()));

        let seen_first = Rc::clone(&seen);
        let first: BackgroundUpdateFn = Arc::new(|_| {
            std::thread::sleep(Duration::from_millis(30));
            Presentation::default().with_text("first")
        });
        session.spawn_update(first, SendDataContext::new(), move |presentation| {
            seen_first
                .borrow_mut()
                .push(if presentation.text.as_deref() == Some("first") {
                    1
                } else {
                    99
                });
        });
        let seen_second = Rc::clone(&seen);
        let second: BackgroundUpdateFn = Arc::new(|_| Presentation::default().with_text("second"));
        session.spawn_update(second, SendDataContext::new(), move |presentation| {
            seen_second
                .borrow_mut()
                .push(if presentation.text.as_deref() == Some("second") {
                    2
                } else {
                    98
                });
        });
        cx.run_until_parked();
        assert_eq!(*seen.borrow(), vec![2], "旧代际结果必须被丢弃");
        assert_eq!(session.generation(), 2);
    }

    #[gpui_kit::test]
    fn cancel_drops_pending_result(cx: &mut TestAppContext) {
        let runtime = cx.update(|app| GpuiRuntime::runtime(app));
        let mut session = ActionUpdateSession::new(runtime);
        let called = Rc::new(Cell::new(false));
        let called_clone = Rc::clone(&called);
        let update: BackgroundUpdateFn = Arc::new(|_| {
            std::thread::sleep(Duration::from_millis(20));
            Presentation::default().with_text("cancelled")
        });
        session.spawn_update(update, SendDataContext::new(), move |_| {
            called_clone.set(true);
        });
        session.cancel();
        cx.run_until_parked();
        assert!(!called.get(), "取消后不得回调");
    }
}
