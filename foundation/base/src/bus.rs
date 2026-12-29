use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

/// 带名字的消息主题；身份由 `(T, name)` 决定，复制不需要 `T: Clone`。
pub struct Topic<T: 'static> {
    name: &'static str,
    _event: PhantomData<fn() -> T>,
}

impl<T: 'static> Topic<T> {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            _event: PhantomData,
        }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }
}

impl<T: 'static> Copy for Topic<T> {}

impl<T: 'static> Clone for Topic<T> {
    fn clone(&self) -> Self {
        *self
    }
}

type TopicKey = (TypeId, &'static str);
type Callback<T> = Rc<dyn Fn(&T)>;

struct Subscriber {
    id: u64,
    callback: Rc<dyn Any>,
}

struct Inner {
    next_id: Cell<u64>,
    subscribers: RefCell<HashMap<TopicKey, Vec<Subscriber>>>,
}

impl Inner {
    fn unsubscribe(&self, key: TopicKey, id: u64) {
        // A callback can own other subscriptions to this bus. Drop it unlocked.
        let removed = {
            let mut subscribers = self.subscribers.borrow_mut();
            let Some(entries) = subscribers.get_mut(&key) else {
                return;
            };
            let Some(index) = entries.iter().position(|entry| entry.id == id) else {
                return;
            };
            let removed = entries.remove(index);
            if entries.is_empty() {
                subscribers.remove(&key);
            }
            removed
        };
        drop(removed);
    }
}

/// 轻量消息总线；克隆共享同一订阅表。
#[derive(Clone)]
pub struct MessageBus {
    inner: Rc<Inner>,
}

impl MessageBus {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(Inner {
                next_id: Cell::new(0),
                subscribers: RefCell::new(HashMap::new()),
            }),
        }
    }

    pub fn subscribe<T: 'static>(
        &self,
        topic: &Topic<T>,
        handler: impl Fn(&T) + 'static,
    ) -> Subscription {
        let key = (TypeId::of::<T>(), topic.name());
        let id = self.inner.next_id.get();
        self.inner.next_id.set(id + 1);
        let callback: Callback<T> = Rc::new(handler);
        let erased: Rc<dyn Any> = Rc::new(callback);
        self.inner
            .subscribers
            .borrow_mut()
            .entry(key)
            .or_default()
            .push(Subscriber {
                id,
                callback: erased,
            });
        Subscription {
            bus: Rc::downgrade(&self.inner),
            key,
            id,
        }
    }

    pub fn publish<T: 'static>(&self, topic: &Topic<T>, event: &T) {
        let key = (TypeId::of::<T>(), topic.name());
        let callbacks: Vec<Callback<T>> = {
            let subscribers = self.inner.subscribers.borrow();
            match subscribers.get(&key) {
                Some(entries) => entries
                    .iter()
                    .filter_map(|entry| entry.callback.clone().downcast::<Callback<T>>().ok())
                    .map(|callback| Rc::clone(&*callback))
                    .collect(),
                None => Vec::new(),
            }
        };
        for callback in callbacks {
            callback(event);
        }
    }
}

impl Default for MessageBus {
    fn default() -> Self {
        Self::new()
    }
}

/// 订阅句柄；drop 时自动退订。
pub struct Subscription {
    bus: Weak<Inner>,
    key: TopicKey,
    id: u64,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(inner) = self.bus.upgrade() {
            inner.unsubscribe(self.key, self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topic_is_copy_and_clone_without_event_clone() {
        struct NotClone;

        fn clone_value<T: Clone>(value: T) -> T {
            value.clone()
        }

        const TOPIC: Topic<NotClone> = Topic::new("not-clone");
        let topic = TOPIC;
        let copied = topic;
        let cloned = clone_value(topic);

        assert_eq!(TOPIC.name(), "not-clone");
        assert_eq!(copied.name(), "not-clone");
        assert_eq!(cloned.name(), "not-clone");
    }

    #[test]
    fn publish_reaches_only_subscribers_of_same_topic() {
        let bus = MessageBus::new();
        let alpha = Topic::<u32>::new("alpha");
        let beta = Topic::<u32>::new("beta");
        let alpha_log = Rc::new(RefCell::new(Vec::new()));
        let beta_log = Rc::new(RefCell::new(Vec::new()));
        let alpha_log_in_cb = Rc::clone(&alpha_log);
        let beta_log_in_cb = Rc::clone(&beta_log);
        let _alpha_sub = bus.subscribe(&alpha, move |value| {
            alpha_log_in_cb.borrow_mut().push(*value)
        });
        let _beta_sub = bus.subscribe(&beta, move |value| beta_log_in_cb.borrow_mut().push(*value));

        bus.publish(&alpha, &1);

        assert_eq!(*alpha_log.borrow(), vec![1]);
        assert!(beta_log.borrow().is_empty());
    }

    #[test]
    fn dropping_a_callback_can_unsubscribe_another_callback_on_the_same_bus() {
        let bus = MessageBus::new();
        let topic = Topic::<()>::new("nested-subscriptions");
        let calls = Rc::new(Cell::new(0));
        let nested = bus.subscribe(&topic, {
            let calls = calls.clone();
            move |_| calls.set(calls.get() + 1)
        });
        let outer = bus.subscribe(&topic, move |_| {
            let _keep_alive = &nested;
        });

        bus.publish(&topic, &());
        assert_eq!(calls.get(), 1);
        drop(outer);
        bus.publish(&topic, &());
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn topic_identity_includes_event_type() {
        let bus = MessageBus::new();
        let numbers_topic = Topic::<u32>::new("shared");
        let text_topic = Topic::<String>::new("shared");
        let numbers = Rc::new(RefCell::new(Vec::new()));
        let texts = Rc::new(RefCell::new(Vec::new()));
        let numbers_in_cb = Rc::clone(&numbers);
        let texts_in_cb = Rc::clone(&texts);
        let _numbers_sub = bus.subscribe(&numbers_topic, move |value| {
            numbers_in_cb.borrow_mut().push(*value);
        });
        let _texts_sub = bus.subscribe(&text_topic, move |value| {
            texts_in_cb.borrow_mut().push(value.clone());
        });

        bus.publish(&numbers_topic, &7);
        bus.publish(&text_topic, &String::from("hi"));

        assert_eq!(*numbers.borrow(), vec![7]);
        assert_eq!(*texts.borrow(), vec![String::from("hi")]);
    }

    #[test]
    fn topics_with_same_name_and_type_share_subscriptions() {
        let bus = MessageBus::new();
        let first = Topic::<u32>::new("shared");
        let second = Topic::<u32>::new("shared");
        let log = Rc::new(Cell::new(0));
        let log_in_cb = Rc::clone(&log);
        let _sub = bus.subscribe(&first, move |value| log_in_cb.set(*value));

        bus.publish(&second, &5);

        assert_eq!(log.get(), 5);
    }

    #[test]
    fn subscribers_are_called_in_registration_order() {
        let bus = MessageBus::new();
        let topic = Topic::<u32>::new("ordered");
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut subscriptions = Vec::new();
        for multiplier in [1u32, 2, 3] {
            let log = Rc::clone(&log);
            subscriptions.push(bus.subscribe(&topic, move |value| {
                log.borrow_mut().push(*value * multiplier);
            }));
        }

        bus.publish(&topic, &10);

        assert_eq!(*log.borrow(), vec![10, 20, 30]);
    }

    #[test]
    fn dropping_subscription_unsubscribes_only_that_handler() {
        let bus = MessageBus::new();
        let topic = Topic::<u32>::new("count");
        let dropped_log = Rc::new(RefCell::new(Vec::new()));
        let kept_log = Rc::new(RefCell::new(Vec::new()));
        let dropped_log_in_cb = Rc::clone(&dropped_log);
        let kept_log_in_cb = Rc::clone(&kept_log);
        let subscription = bus.subscribe(&topic, move |value| {
            dropped_log_in_cb.borrow_mut().push(*value);
        });
        let _kept = bus.subscribe(&topic, move |value| {
            kept_log_in_cb.borrow_mut().push(*value);
        });

        bus.publish(&topic, &1);
        drop(subscription);
        bus.publish(&topic, &2);

        assert_eq!(*dropped_log.borrow(), vec![1]);
        assert_eq!(*kept_log.borrow(), vec![1, 2]);
    }

    #[test]
    fn dropping_subscription_after_bus_is_safe() {
        let topic = Topic::<u32>::new("late-drop");
        let subscription = {
            let bus = MessageBus::new();
            bus.subscribe(&topic, |_| {})
        };

        drop(subscription);
    }

    #[test]
    fn subscribing_during_publish_applies_to_later_publishes_only() {
        let bus = MessageBus::new();
        let topic = Topic::<u32>::new("reentrant-subscribe");
        let log = Rc::new(RefCell::new(Vec::new()));
        let slot = Rc::new(RefCell::new(None));
        let log_in_first = Rc::clone(&log);
        let slot_in_first = Rc::clone(&slot);
        let bus_in_first = bus.clone();
        let _first = bus.subscribe(&topic, move |value| {
            log_in_first.borrow_mut().push(*value);
            if *value == 1 {
                let log_in_second = Rc::clone(&log_in_first);
                let second = bus_in_first.subscribe(&topic, move |value| {
                    log_in_second.borrow_mut().push(*value * 10);
                });
                *slot_in_first.borrow_mut() = Some(second);
            }
        });

        bus.publish(&topic, &1);
        assert_eq!(*log.borrow(), vec![1]);

        bus.publish(&topic, &2);
        assert_eq!(*log.borrow(), vec![1, 2, 20]);
    }

    #[test]
    fn unsubscribing_during_publish_skips_future_publishes_without_panicking() {
        let bus = MessageBus::new();
        let topic = Topic::<u32>::new("reentrant-unsubscribe");
        let slot: Rc<RefCell<Option<Subscription>>> = Rc::new(RefCell::new(None));
        let calls = Rc::new(Cell::new(0));
        let slot_in_cb = Rc::clone(&slot);
        let calls_in_cb = Rc::clone(&calls);
        let subscription = bus.subscribe(&topic, move |_| {
            calls_in_cb.set(calls_in_cb.get() + 1);
            *slot_in_cb.borrow_mut() = None;
        });
        *slot.borrow_mut() = Some(subscription);

        bus.publish(&topic, &1);
        bus.publish(&topic, &2);

        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn publishing_another_topic_during_callback_does_not_panic() {
        let bus = MessageBus::new();
        let outer = Topic::<u32>::new("outer");
        let inner = Topic::<u32>::new("inner");
        let log = Rc::new(RefCell::new(Vec::new()));
        let log_in_inner = Rc::clone(&log);
        let _inner_sub = bus.subscribe(&inner, move |value| {
            log_in_inner.borrow_mut().push(format!("inner:{value}"));
        });
        let log_in_outer = Rc::clone(&log);
        let bus_in_outer = bus.clone();
        let _outer_sub = bus.subscribe(&outer, move |value| {
            log_in_outer.borrow_mut().push(format!("outer:{value}"));
            bus_in_outer.publish(&inner, &(*value * 10));
        });

        bus.publish(&outer, &1);

        assert_eq!(
            *log.borrow(),
            vec![String::from("outer:1"), String::from("inner:10")]
        );
    }

    #[test]
    fn recursive_publish_on_same_topic_uses_fresh_snapshot() {
        let bus = MessageBus::new();
        let topic = Topic::<u32>::new("countdown");
        let log = Rc::new(RefCell::new(Vec::new()));
        let log_in_cb = Rc::clone(&log);
        let bus_in_cb = bus.clone();
        let _sub = bus.subscribe(&topic, move |value| {
            log_in_cb.borrow_mut().push(*value);
            if *value > 1 {
                bus_in_cb.publish(&topic, &(*value - 1));
            }
        });

        bus.publish(&topic, &3);

        assert_eq!(*log.borrow(), vec![3, 2, 1]);
    }
}
