use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::disposer::Disposer;

/// 按类型索引的作用域服务容器；同类型后注册者覆盖先注册者。
///
/// 子容器（例如工程服务）可以挂到父容器（应用服务）上：`get`/`contains`/
/// `get_or_init` 先查自身再回退到父容器；注册永远落在调用容器自身，不覆盖父服务。
pub struct ServiceContainer {
    services: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
    disposer: Rc<Disposer>,
    parent: Option<Rc<ServiceContainer>>,
}

impl ServiceContainer {
    pub fn new(disposer: Rc<Disposer>) -> Self {
        Self {
            services: RefCell::new(HashMap::new()),
            disposer,
            parent: None,
        }
    }

    pub fn new_child(parent: Rc<ServiceContainer>, disposer: Rc<Disposer>) -> Self {
        Self {
            services: RefCell::new(HashMap::new()),
            disposer,
            parent: Some(parent),
        }
    }

    pub fn register<T: 'static>(&self, service: T) -> Rc<T> {
        self.register_rc(Rc::new(service))
    }

    pub fn register_rc<T: 'static>(&self, service: Rc<T>) -> Rc<T> {
        let erased: Rc<dyn Any> = service.clone();
        let previous = self.services.borrow_mut().insert(TypeId::of::<T>(), erased);
        drop(previous);
        service
    }

    /// 移除本容器中某类型的服务（不影响父容器回退解析），返回被移除的句柄。
    pub fn remove<T: 'static>(&self) -> Option<Rc<T>> {
        self.services
            .borrow_mut()
            .remove(&TypeId::of::<T>())
            .and_then(|service| service.downcast::<T>().ok())
    }

    /// 仅当本容器当前登记的实例与 `expected` 为同一句柄时移除，避免误删后来覆盖者。
    pub fn remove_if_ptr<T: 'static>(&self, expected: &Rc<T>) -> bool {
        let mut services = self.services.borrow_mut();
        let same = services
            .get(&TypeId::of::<T>())
            .and_then(|service| service.clone().downcast::<T>().ok())
            .is_some_and(|current| Rc::ptr_eq(&current, expected));
        if same {
            services.remove(&TypeId::of::<T>());
        }
        same
    }

    pub fn get<T: 'static>(&self) -> Option<Rc<T>> {
        let mut current = Some(self);
        while let Some(container) = current {
            let services = container.services.borrow();
            if let Some(service) = services.get(&TypeId::of::<T>()) {
                return Rc::clone(service).downcast::<T>().ok();
            }
            current = container.parent.as_deref();
        }
        None
    }

    pub fn get_or_init<T: 'static>(&self, init: impl FnOnce() -> T) -> Rc<T> {
        if let Some(service) = self.get::<T>() {
            return service;
        }
        let service = Rc::new(init());
        self.register_rc(service)
    }

    pub fn contains<T: 'static>(&self) -> bool {
        self.get::<T>().is_some()
    }

    pub fn contains_local<T: 'static>(&self) -> bool {
        self.services.borrow().contains_key(&TypeId::of::<T>())
    }

    pub fn parent(&self) -> Option<&Rc<ServiceContainer>> {
        self.parent.as_ref()
    }

    pub fn disposer(&self) -> &Rc<Disposer> {
        &self.disposer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn container() -> (Rc<Disposer>, ServiceContainer) {
        let disposer = Disposer::new();
        let services = ServiceContainer::new(Rc::clone(&disposer));
        (disposer, services)
    }

    #[test]
    fn registered_service_is_returned_by_get() {
        let (_disposer, services) = container();
        let handle = services.register(42usize);

        let fetched = services.get::<usize>().expect("service registered");

        assert_eq!(*handle, 42);
        assert!(Rc::ptr_eq(&handle, &fetched));
        assert!(services.contains::<usize>());
    }

    #[test]
    fn register_replaces_existing_service_of_same_type() {
        let (_disposer, services) = container();
        let old = services.register(1u32);
        let new = services.register(2u32);

        let fetched = services.get::<u32>().expect("service registered");

        assert!(Rc::ptr_eq(&new, &fetched));
        assert_eq!(*fetched, 2);
        assert_eq!(*old, 1);
        assert_eq!(services.get::<u64>(), None);
        assert!(!services.contains::<u64>());
    }

    #[test]
    fn register_rc_shares_the_existing_handle() {
        let (_disposer, services) = container();
        let shared = Rc::new(String::from("shared"));
        let returned = services.register_rc(Rc::clone(&shared));

        let fetched = services.get::<String>().expect("service registered");

        assert!(Rc::ptr_eq(&shared, &returned));
        assert!(Rc::ptr_eq(&shared, &fetched));
    }

    #[test]
    fn different_types_are_isolated() {
        let (_disposer, services) = container();
        services.register(7usize);
        services.register(String::from("seven"));

        assert_eq!(*services.get::<usize>().expect("usize registered"), 7);
        assert_eq!(
            *services.get::<String>().expect("String registered"),
            "seven"
        );
        assert!(!services.contains::<i64>());
    }

    #[test]
    fn get_or_init_initializes_only_once() {
        let (_disposer, services) = container();
        let init_calls = Rc::new(Cell::new(0));
        let init_calls_in_init = Rc::clone(&init_calls);

        let first = services.get_or_init(move || {
            init_calls_in_init.set(init_calls_in_init.get() + 1);
            String::from("initialized")
        });
        let init_calls_in_second = Rc::clone(&init_calls);
        let second = services.get_or_init(move || {
            init_calls_in_second.set(init_calls_in_second.get() + 100);
            String::from("should not run")
        });

        assert!(Rc::ptr_eq(&first, &second));
        assert_eq!(*second, "initialized");
        assert_eq!(init_calls.get(), 1);
    }

    #[test]
    fn get_or_init_returns_preexisting_service_without_calling_init() {
        let (_disposer, services) = container();
        let existing = services.register(10i32);
        let called = Rc::new(Cell::new(false));
        let called_in_init = Rc::clone(&called);

        let fetched = services.get_or_init(move || {
            called_in_init.set(true);
            99i32
        });

        assert!(Rc::ptr_eq(&existing, &fetched));
        assert!(!called.get());
    }

    #[test]
    fn get_or_init_can_read_other_services_from_init() {
        let (_disposer, services) = container();
        services.register(7usize);

        let label = services.get_or_init(|| {
            let number = services.get::<usize>().expect("usize registered");
            format!("n={number}")
        });

        assert_eq!(*label, "n=7");
        assert!(Rc::ptr_eq(
            &label,
            &services.get::<String>().expect("String registered")
        ));
    }

    #[test]
    fn disposer_accessor_returns_the_bound_disposer() {
        let (disposer, services) = container();

        assert!(Rc::ptr_eq(services.disposer(), &disposer));
    }

    #[test]
    fn child_container_falls_back_to_parent_and_can_override_locally() {
        let (app_disposer, app_services) = container();
        let app_services = Rc::new(app_services);
        app_services.register(7u32);
        let project_disposer = app_disposer.create_child();
        let project_services =
            ServiceContainer::new_child(Rc::clone(&app_services), Rc::clone(&project_disposer));

        assert_eq!(*project_services.get::<u32>().expect("回退父容器"), 7);
        assert!(project_services.contains::<u32>());
        assert!(!project_services.contains_local::<u32>());
        let inherited = project_services.get_or_init(|| 99u32);
        assert_eq!(*inherited, 7);

        project_services.register(9u32);
        assert_eq!(*project_services.get::<u32>().expect("工程覆盖"), 9);
        assert_eq!(*app_services.get::<u32>().expect("父容器不变"), 7);
        assert!(project_services.contains_local::<u32>());
        assert!(Rc::ptr_eq(
            project_services.parent().expect("有父容器"),
            &app_services
        ));
    }

    #[test]
    fn child_container_initializes_locally_when_parent_has_no_service() {
        let (app_disposer, app_services) = container();
        let app_services = Rc::new(app_services);
        let project_disposer = app_disposer.create_child();
        let project_services =
            ServiceContainer::new_child(Rc::clone(&app_services), Rc::clone(&project_disposer));

        let value = project_services.get_or_init(|| 77i32);

        assert_eq!(*value, 77);
        assert!(project_services.contains_local::<i32>());
        assert!(app_services.get::<i32>().is_none());
    }
}
