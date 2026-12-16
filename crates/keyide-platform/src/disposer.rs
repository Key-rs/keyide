use std::cell::RefCell;
use std::rc::Rc;

/// 可释放资源；注册到 [`Disposer`] 后随其释放被调用一次。
pub trait Disposable {
    fn dispose(&mut self);
}

struct Inner {
    disposed: bool,
    cleanups: Vec<Box<dyn FnOnce()>>,
}

/// 释放树节点：LIFO 执行清理、幂等，已释放后注册的清理立即执行。
pub struct Disposer {
    inner: RefCell<Inner>,
}

impl Disposer {
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            inner: RefCell::new(Inner {
                disposed: false,
                cleanups: Vec::new(),
            }),
        })
    }

    pub fn is_disposed(&self) -> bool {
        self.inner.borrow().disposed
    }

    pub fn register(&self, cleanup: impl FnOnce() + 'static) {
        let mut inner = self.inner.borrow_mut();
        if inner.disposed {
            drop(inner);
            cleanup();
            return;
        }
        inner.cleanups.push(Box::new(cleanup));
    }

    pub fn register_disposable<T: Disposable + 'static>(&self, mut value: T) {
        self.register(move || value.dispose());
    }

    pub fn create_child(self: &Rc<Self>) -> Rc<Self> {
        let child = Self::new();
        let child_cleanup = Rc::clone(&child);
        self.register(move || child_cleanup.dispose());
        child
    }

    pub fn dispose(&self) {
        let mut cleanups = {
            let mut inner = self.inner.borrow_mut();
            if inner.disposed {
                return;
            }
            inner.disposed = true;
            std::mem::take(&mut inner.cleanups)
        };
        while let Some(cleanup) = cleanups.pop() {
            cleanup();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct TrackedDisposable {
        label: &'static str,
        log: Rc<RefCell<Vec<&'static str>>>,
        count: Rc<Cell<usize>>,
    }

    impl Disposable for TrackedDisposable {
        fn dispose(&mut self) {
            self.count.set(self.count.get() + 1);
            self.log.borrow_mut().push(self.label);
        }
    }

    #[test]
    fn cleanups_run_in_lifo_order() {
        let disposer = Disposer::new();
        let log = Rc::new(RefCell::new(Vec::new()));
        for label in ["first", "second", "third"] {
            let log = Rc::clone(&log);
            disposer.register(move || log.borrow_mut().push(label));
        }
        disposer.dispose();
        assert_eq!(*log.borrow(), vec!["third", "second", "first"]);
    }

    #[test]
    fn dispose_is_idempotent() {
        let disposer = Disposer::new();
        let calls = Rc::new(Cell::new(0));
        let calls_in_cleanup = Rc::clone(&calls);
        disposer.register(move || calls_in_cleanup.set(calls_in_cleanup.get() + 1));

        assert!(!disposer.is_disposed());
        disposer.dispose();
        assert!(disposer.is_disposed());
        disposer.dispose();
        disposer.dispose();

        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn registering_after_dispose_runs_cleanup_immediately() {
        let disposer = Disposer::new();
        disposer.dispose();
        let ran = Rc::new(Cell::new(false));
        let ran_in_cleanup = Rc::clone(&ran);
        disposer.register(move || ran_in_cleanup.set(true));

        assert!(ran.get());
    }

    #[test]
    fn registering_during_cleanup_runs_new_cleanup_immediately_and_once() {
        let disposer = Disposer::new();
        let log = Rc::new(RefCell::new(Vec::new()));
        let log_outer = Rc::clone(&log);
        let log_inner = Rc::clone(&log);
        let weak = Rc::downgrade(&disposer);
        disposer.register(move || {
            log_outer.borrow_mut().push("outer");
            let log_inner = Rc::clone(&log_inner);
            let weak = weak.clone();
            weak.upgrade()
                .expect("disposer alive while cleanup runs")
                .register(move || log_inner.borrow_mut().push("registered-during-dispose"));
        });

        disposer.dispose();
        assert_eq!(*log.borrow(), vec!["outer", "registered-during-dispose"]);

        disposer.dispose();
        assert_eq!(*log.borrow(), vec!["outer", "registered-during-dispose"]);
    }

    #[test]
    fn parent_dispose_cascades_to_child_in_lifo_order() {
        let parent = Disposer::new();
        let log = Rc::new(RefCell::new(Vec::new()));
        let log_before = Rc::clone(&log);
        parent.register(move || log_before.borrow_mut().push("parent-before-child"));
        let child = parent.create_child();
        let log_child = Rc::clone(&log);
        child.register(move || log_child.borrow_mut().push("child"));
        let log_after = Rc::clone(&log);
        parent.register(move || log_after.borrow_mut().push("parent-after-child"));

        parent.dispose();

        assert!(parent.is_disposed());
        assert!(child.is_disposed());
        assert_eq!(
            *log.borrow(),
            vec!["parent-after-child", "child", "parent-before-child"]
        );
    }

    #[test]
    fn disposing_child_leaves_parent_usable() {
        let parent = Disposer::new();
        let child = parent.create_child();
        let child_cleanups = Rc::new(Cell::new(0));
        let child_cleanups_in_cb = Rc::clone(&child_cleanups);
        child.register(move || child_cleanups_in_cb.set(child_cleanups_in_cb.get() + 1));

        child.dispose();
        child.dispose();

        assert!(child.is_disposed());
        assert!(!parent.is_disposed());
        assert_eq!(child_cleanups.get(), 1);

        let parent_cleanups = Rc::new(Cell::new(0));
        let parent_cleanups_in_cb = Rc::clone(&parent_cleanups);
        parent.register(move || parent_cleanups_in_cb.set(parent_cleanups_in_cb.get() + 1));
        parent.dispose();
        assert_eq!(parent_cleanups.get(), 1);
    }

    #[test]
    fn child_created_after_parent_dispose_is_already_disposed() {
        let parent = Disposer::new();
        parent.dispose();
        let child = parent.create_child();

        assert!(child.is_disposed());
        let ran = Rc::new(Cell::new(false));
        let ran_in_cleanup = Rc::clone(&ran);
        child.register(move || ran_in_cleanup.set(true));
        assert!(ran.get());
    }

    #[test]
    fn register_disposable_runs_lifo_and_only_once() {
        let disposer = Disposer::new();
        let log = Rc::new(RefCell::new(Vec::new()));
        let first_count = Rc::new(Cell::new(0));
        let second_count = Rc::new(Cell::new(0));
        disposer.register_disposable(TrackedDisposable {
            label: "first",
            log: Rc::clone(&log),
            count: Rc::clone(&first_count),
        });
        disposer.register_disposable(TrackedDisposable {
            label: "second",
            log: Rc::clone(&log),
            count: Rc::clone(&second_count),
        });

        disposer.dispose();
        disposer.dispose();

        assert_eq!(*log.borrow(), vec!["second", "first"]);
        assert_eq!(first_count.get(), 1);
        assert_eq!(second_count.get(), 1);
    }
}
