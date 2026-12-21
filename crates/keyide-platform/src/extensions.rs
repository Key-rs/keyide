//! 通用扩展点注册表：插件声明扩展点，别的插件贡献带类型的值。
//!
//! 语义：应用级 / 工程级 area、排序、动态读取；实现用 Rust 类型句柄 + `Rc<dyn Any>` 存储。不缓存消费者结果：每次 `items` 现算并返回
//! 当前快照，贡献顺序按 `(order, 注册序号)` 升序。

use std::any::{Any, type_name};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;

use crate::plugin::PluginId;

/// 扩展点归属的作用域。应用级跟着 Application 走；工程级属于工程。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExtensionArea {
    Application,
    Project,
}

impl fmt::Display for ExtensionArea {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Application => f.write_str("application"),
            Self::Project => f.write_str("project"),
        }
    }
}

/// 带类型的扩展点句柄：`id` 全局唯一，`T` 是贡献值的类型。
pub struct ExtensionPoint<T: 'static> {
    id: &'static str,
    area: ExtensionArea,
    _marker: PhantomData<fn() -> T>,
}

impl<T: 'static> Copy for ExtensionPoint<T> {}

impl<T: 'static> Clone for ExtensionPoint<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> ExtensionPoint<T> {
    pub const fn new(id: &'static str, area: ExtensionArea) -> Self {
        Self {
            id,
            area,
            _marker: PhantomData,
        }
    }

    pub const fn id(&self) -> &'static str {
        self.id
    }

    pub const fn area(&self) -> ExtensionArea {
        self.area
    }
}

/// 一条已注册贡献的视图。`value` 是贡献值句柄，`plugin` 是贡献者 id。
#[derive(Clone, Debug)]
pub struct ExtensionEntry<T: 'static> {
    pub plugin: PluginId,
    pub order: i32,
    pub value: Rc<T>,
}

/// 扩展点声明（诊断用）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionPointDescriptor {
    pub id: &'static str,
    pub area: ExtensionArea,
    pub type_name: &'static str,
}

/// 扩展点运行期诊断：声明 + 当前贡献条数（应用/工程分层）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionPointDiagnostic {
    pub id: &'static str,
    pub area: ExtensionArea,
    pub type_name: &'static str,
    pub contributions: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtensionError {
    DuplicatePoint {
        id: &'static str,
        area: ExtensionArea,
    },
    UnknownPoint {
        id: &'static str,
        area: ExtensionArea,
    },
    TypeMismatch {
        id: &'static str,
    },
}

impl fmt::Display for ExtensionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicatePoint { id, area } => {
                write!(f, "扩展点重复声明: {id} ({area})")
            }
            Self::UnknownPoint { id, area } => {
                write!(f, "扩展点未声明: {id} ({area})")
            }
            Self::TypeMismatch { id } => {
                write!(f, "扩展点贡献值类型不匹配: {id}")
            }
        }
    }
}

impl std::error::Error for ExtensionError {}

struct StoredEntry<T: 'static> {
    seq: u64,
    plugin: PluginId,
    order: i32,
    value: Rc<T>,
}

struct TypedPoint<T: 'static> {
    entries: RefCell<Vec<StoredEntry<T>>>,
    next_seq: Cell<u64>,
}

impl<T: 'static> TypedPoint<T> {
    fn new() -> Self {
        Self {
            entries: RefCell::new(Vec::new()),
            next_seq: Cell::new(0),
        }
    }

    fn sorted_entries(&self) -> Vec<ExtensionEntry<T>> {
        let entries = self.entries.borrow();
        let mut sorted: Vec<&StoredEntry<T>> = entries.iter().collect();
        sorted.sort_by_key(|entry| (entry.order, entry.seq));
        sorted
            .into_iter()
            .map(|entry| ExtensionEntry {
                plugin: entry.plugin,
                order: entry.order,
                value: entry.value.clone(),
            })
            .collect()
    }

    fn remove_plugin(&self, plugin: PluginId) -> usize {
        let mut entries = self.entries.borrow_mut();
        let before = entries.len();
        entries.retain(|entry| entry.plugin != plugin);
        before - entries.len()
    }
}

struct PointSlot {
    value: Rc<dyn Any>,
    count: Rc<dyn Fn() -> usize>,
    fork: Rc<dyn Fn() -> PointSlot>,
    remove_plugin: Rc<dyn Fn(PluginId) -> usize>,
}

impl PointSlot {
    fn new<T: 'static>() -> Self {
        let typed = Rc::new(TypedPoint::<T>::new());
        let value: Rc<dyn Any> = typed.clone();
        let remove_typed = Rc::clone(&typed);
        let remove_plugin: Rc<dyn Fn(PluginId) -> usize> =
            Rc::new(move |plugin| remove_typed.remove_plugin(plugin));
        let count_typed = Rc::clone(&typed);
        let count: Rc<dyn Fn() -> usize> = Rc::new(move || count_typed.entries.borrow().len());
        let fork: Rc<dyn Fn() -> PointSlot> = Rc::new(PointSlot::new::<T>);
        Self {
            value,
            count,
            fork,
            remove_plugin,
        }
    }

    fn count(&self) -> usize {
        (self.count)()
    }

    fn fork(&self) -> Self {
        (self.fork)()
    }

    fn remove_plugin(&self, plugin: PluginId) -> usize {
        (self.remove_plugin)(plugin)
    }
}

#[derive(Default)]
struct AreaStorage {
    points: RefCell<HashMap<&'static str, PointSlot>>,
}

/// 扩展点注册表：保存声明与贡献。应用和工程各有一个 area，声明 id 全局唯一。
/// `revision` 在声明/贡献/撤回时递增，供设置目录等消费者按需重建快照。
#[derive(Default)]
pub struct ExtensionRegistry {
    application: AreaStorage,
    project: AreaStorage,
    descriptors: RefCell<Vec<ExtensionPointDescriptor>>,
    revision: Cell<u64>,
}

impl ExtensionRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// 当前扩展注册表修订号；任何声明/贡献/撤回都会递增。
    pub fn revision(&self) -> u64 {
        self.revision.get()
    }

    fn bump_revision(&self) {
        self.revision.set(self.revision.get().saturating_add(1));
    }

    pub fn declare<T: 'static>(&self, point: &ExtensionPoint<T>) -> Result<(), ExtensionError> {
        if self.descriptors.borrow().iter().any(|d| d.id == point.id) {
            return Err(ExtensionError::DuplicatePoint {
                id: point.id,
                area: point.area,
            });
        }
        self.area(point.area)
            .points
            .borrow_mut()
            .insert(point.id, PointSlot::new::<T>());
        self.descriptors
            .borrow_mut()
            .push(ExtensionPointDescriptor {
                id: point.id,
                area: point.area,
                type_name: type_name::<T>(),
            });
        self.bump_revision();
        Ok(())
    }

    pub fn register<T: 'static>(
        &self,
        point: &ExtensionPoint<T>,
        plugin: PluginId,
        order: i32,
        value: T,
    ) -> Result<(), ExtensionError> {
        let storage = self.area(point.area);
        let stored = storage
            .points
            .borrow()
            .get(point.id)
            .map(|slot| Rc::clone(&slot.value));
        let stored = stored.ok_or(ExtensionError::UnknownPoint {
            id: point.id,
            area: point.area,
        })?;
        let typed = stored
            .downcast::<TypedPoint<T>>()
            .map_err(|_| ExtensionError::TypeMismatch { id: point.id })?;
        let seq = typed.next_seq.get();
        typed.next_seq.set(seq + 1);
        typed.entries.borrow_mut().push(StoredEntry {
            seq,
            plugin,
            order,
            value: Rc::new(value),
        });
        self.bump_revision();
        Ok(())
    }

    /// 现算某扩展点的当前贡献，按 `(order, 注册序号)` 升序。未声明或类型不符返回空表
    /// （声明/注册阶段的错误已在 `declare`/`register` 拦下；UI 查询路径不需要 Result）。
    pub fn items<T: 'static>(&self, point: &ExtensionPoint<T>) -> Vec<ExtensionEntry<T>> {
        let storage = self.area(point.area);
        let Some(stored) = storage
            .points
            .borrow()
            .get(point.id)
            .map(|slot| Rc::clone(&slot.value))
        else {
            return Vec::new();
        };
        let Some(typed) = stored.downcast::<TypedPoint<T>>().ok() else {
            return Vec::new();
        };
        typed.sorted_entries()
    }

    /// 按本注册表已声明的工程级扩展点创建一个空的工程注册表。
    ///
    /// 新注册表保留 Project-area 声明（类型与 id），但不携带任何贡献；各工程各自
    /// 持有自己的注册表，贡献互不可见。应用级声明/贡献不复制到工程注册表。
    pub fn fork_project(&self) -> ExtensionRegistry {
        let descriptors: Vec<ExtensionPointDescriptor> = self
            .descriptors
            .borrow()
            .iter()
            .filter(|descriptor| descriptor.area == ExtensionArea::Project)
            .cloned()
            .collect();
        let source = self.project.points.borrow();
        let mut points = HashMap::new();
        for descriptor in &descriptors {
            if let Some(slot) = source.get(descriptor.id) {
                points.insert(descriptor.id, slot.fork());
            }
        }
        ExtensionRegistry {
            application: AreaStorage::default(),
            project: AreaStorage {
                points: RefCell::new(points),
            },
            descriptors: RefCell::new(descriptors),
            revision: Cell::new(0),
        }
    }

    /// 撤销某个插件在指定扩展点上的全部贡献，返回移除条目数（其它扩展点不受影响）。
    pub fn remove_plugin_from<T: 'static>(
        &self,
        point: &ExtensionPoint<T>,
        plugin: PluginId,
    ) -> usize {
        let storage = self.area(point.area);
        let stored = storage
            .points
            .borrow()
            .get(point.id)
            .map(|slot| Rc::clone(&slot.value));
        let Some(stored) = stored else {
            return 0;
        };
        let Ok(typed) = stored.downcast::<TypedPoint<T>>() else {
            return 0;
        };
        let removed = typed.remove_plugin(plugin);
        if removed > 0 {
            self.bump_revision();
        }
        removed
    }

    /// 撤销某个插件的全部扩展贡献（应用级与工程级 area 都清），返回移除的条目数。
    /// 扩展点声明保留；其它插件的贡献保持原顺序。
    pub fn remove_plugin(&self, plugin: PluginId) -> usize {
        let application_removed: usize = {
            let points = self.application.points.borrow();
            points.values().map(|slot| slot.remove_plugin(plugin)).sum()
        };
        let project_removed: usize = {
            let points = self.project.points.borrow();
            points.values().map(|slot| slot.remove_plugin(plugin)).sum()
        };
        let total = application_removed + project_removed;
        if total > 0 {
            self.bump_revision();
        }
        total
    }

    pub fn descriptors(&self) -> Vec<ExtensionPointDescriptor> {
        self.descriptors.borrow().clone()
    }

    /// 当前声明与贡献条数快照（诊断包/管理 UI 用），顺序与声明顺序一致。
    pub fn diagnostics(&self) -> Vec<ExtensionPointDiagnostic> {
        self.descriptors
            .borrow()
            .iter()
            .map(|descriptor| {
                let contributions = self
                    .area(descriptor.area)
                    .points
                    .borrow()
                    .get(descriptor.id)
                    .map_or(0, |slot| slot.count());
                ExtensionPointDiagnostic {
                    id: descriptor.id,
                    area: descriptor.area,
                    type_name: descriptor.type_name,
                    contributions,
                }
            })
            .collect()
    }

    pub fn is_declared(&self, id: &str) -> bool {
        self.descriptors.borrow().iter().any(|d| d.id == id)
    }

    fn area(&self, area: ExtensionArea) -> &AreaStorage {
        match area {
            ExtensionArea::Application => &self.application,
            ExtensionArea::Project => &self.project,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRINGS: ExtensionPoint<String> =
        ExtensionPoint::new("test.strings", ExtensionArea::Application);
    const PROJECT_NUMBERS: ExtensionPoint<u32> =
        ExtensionPoint::new("test.numbers", ExtensionArea::Project);
    const TYPED: ExtensionPoint<TestValue> =
        ExtensionPoint::new("test.typed", ExtensionArea::Project);
    const OTHER_TYPED: ExtensionPoint<TestValue> =
        ExtensionPoint::new("test.typed.other", ExtensionArea::Application);

    #[derive(Debug, PartialEq, Eq)]
    struct TestValue(u32);

    #[test]
    fn contributions_are_returned_by_order_then_registration_sequence() {
        let registry = ExtensionRegistry::new();
        registry.declare(&STRINGS).expect("声明");
        registry
            .register(&STRINGS, PluginId("b"), 10, "ten".to_string())
            .expect("注册");
        registry
            .register(&STRINGS, PluginId("a"), -1, "first".to_string())
            .expect("注册");
        registry
            .register(&STRINGS, PluginId("c"), 10, "ten-again".to_string())
            .expect("注册");
        let items = registry.items(&STRINGS);
        let values: Vec<_> = items.iter().map(|entry| entry.value.as_str()).collect();
        assert_eq!(values, ["first", "ten", "ten-again"]);
        assert_eq!(items[1].plugin, PluginId("b"));
        assert_eq!(items[2].plugin, PluginId("c"));
    }

    #[test]
    fn items_are_computed_at_read_time_after_later_registration() {
        let registry = ExtensionRegistry::new();
        registry.declare(&STRINGS).expect("声明");
        assert!(registry.items(&STRINGS).is_empty());
        registry
            .register(&STRINGS, PluginId("late"), 0, "later".to_string())
            .expect("注册");
        assert_eq!(registry.items(&STRINGS).len(), 1);
    }

    #[test]
    fn duplicate_declaration_is_rejected() {
        let registry = ExtensionRegistry::new();
        registry.declare(&STRINGS).expect("首次声明");
        assert_eq!(
            registry.declare(&STRINGS),
            Err(ExtensionError::DuplicatePoint {
                id: "test.strings",
                area: ExtensionArea::Application
            })
        );
    }

    #[test]
    fn registering_on_an_undeclared_point_fails() {
        let registry = ExtensionRegistry::new();
        assert_eq!(
            registry.register(&STRINGS, PluginId("x"), 0, "value".to_string()),
            Err(ExtensionError::UnknownPoint {
                id: "test.strings",
                area: ExtensionArea::Application
            })
        );
    }

    #[test]
    fn register_checks_the_value_type_against_the_declaration() {
        let registry = ExtensionRegistry::new();
        registry.declare(&STRINGS).expect("声明");
        // 同一个 id 用错误的值类型注册：扩展点存的是声明时的 TypedPoint<String>。
        let wrong = ExtensionPoint::<u32>::new("test.strings", ExtensionArea::Application);
        assert_eq!(
            registry.register(&wrong, PluginId("x"), 0, 7),
            Err(ExtensionError::TypeMismatch { id: "test.strings" })
        );
    }

    #[test]
    fn application_and_project_areas_are_separate() {
        let registry = ExtensionRegistry::new();
        registry.declare(&STRINGS).expect("应用扩展点");
        registry.declare(&PROJECT_NUMBERS).expect("工程扩展点");
        registry
            .register(&STRINGS, PluginId("app"), 0, "app-value".to_string())
            .expect("应用贡献");
        registry
            .register(&PROJECT_NUMBERS, PluginId("proj"), 0, 9)
            .expect("工程贡献");

        assert_eq!(registry.items(&STRINGS).len(), 1);
        assert_eq!(*registry.items(&PROJECT_NUMBERS)[0].value, 9);
        // 同 id 跨 area 也不允许，避免诊断与迁移时歧义。
        let duplicate_in_project =
            ExtensionPoint::<String>::new("test.strings", ExtensionArea::Project);
        assert!(matches!(
            registry.declare(&duplicate_in_project),
            Err(ExtensionError::DuplicatePoint { .. })
        ));
    }

    #[test]
    fn descriptors_expose_declared_points_and_types() {
        let registry = ExtensionRegistry::new();
        registry.declare(&STRINGS).expect("声明");
        registry.declare(&TYPED).expect("声明");
        assert!(registry.is_declared("test.strings"));
        assert!(!registry.is_declared("test.missing"));
        let descriptors = registry.descriptors();
        assert_eq!(descriptors.len(), 2);
        assert_eq!(descriptors[0].id, "test.strings");
        assert!(
            descriptors[0].type_name.ends_with("String"),
            "{}",
            descriptors[0].type_name
        );
        assert_eq!(descriptors[1].area, ExtensionArea::Project);
    }

    #[test]
    fn remove_plugin_revokes_only_that_plugins_contributions_in_both_areas() {
        let registry = ExtensionRegistry::new();
        registry.declare(&STRINGS).expect("应用扩展点");
        registry.declare(&PROJECT_NUMBERS).expect("工程扩展点");
        registry
            .register(&STRINGS, PluginId("a"), 0, "a-app".to_string())
            .expect("a 应用贡献");
        registry
            .register(&STRINGS, PluginId("b"), 0, "b-app".to_string())
            .expect("b 应用贡献");
        registry
            .register(&PROJECT_NUMBERS, PluginId("a"), 0, 1)
            .expect("a 工程贡献");
        registry
            .register(&PROJECT_NUMBERS, PluginId("b"), 1, 2)
            .expect("b 工程贡献");

        assert_eq!(registry.remove_plugin(PluginId("a")), 2);
        assert_eq!(registry.remove_plugin(PluginId("a")), 0);
        let strings: Vec<_> = registry
            .items(&STRINGS)
            .into_iter()
            .map(|entry| entry.value.as_str().to_owned())
            .collect();
        assert_eq!(strings, ["b-app"]);
        let numbers: Vec<_> = registry
            .items(&PROJECT_NUMBERS)
            .into_iter()
            .map(|entry| *entry.value)
            .collect();
        assert_eq!(numbers, [2]);
        assert!(registry.is_declared("test.strings"));
    }

    #[test]
    fn separate_points_with_their_own_types_do_not_collide() {
        let registry = ExtensionRegistry::new();
        registry.declare(&TYPED).expect("声明");
        registry.declare(&OTHER_TYPED).expect("声明");
        registry
            .register(&TYPED, PluginId("p"), 2, TestValue(2))
            .expect("注册");
        registry
            .register(&OTHER_TYPED, PluginId("q"), 1, TestValue(1))
            .expect("注册");
        let project_items = registry.items(&TYPED);
        let app_items = registry.items(&OTHER_TYPED);
        assert_eq!(project_items[0].value.0, 2);
        assert_eq!(app_items[0].value.0, 1);
        assert_eq!(project_items[0].plugin, PluginId("p"));
    }

    #[test]
    fn revision_tracks_declare_register_and_withdrawal_mutations() {
        let registry = ExtensionRegistry::new();
        assert_eq!(registry.revision(), 0);
        registry.declare(&STRINGS).expect("声明扩展点");
        let after_declare = registry.revision();
        assert!(after_declare > 0);
        registry
            .register(&STRINGS, PluginId("a"), 0, "a".to_string())
            .expect("贡献");
        let after_register = registry.revision();
        assert!(after_register > after_declare);
        assert_eq!(
            registry.remove_plugin_from(&STRINGS, PluginId("b")),
            0,
            "未命中撤回不增加修订号"
        );
        assert_eq!(registry.revision(), after_register);
        assert_eq!(registry.remove_plugin_from(&STRINGS, PluginId("a")), 1);
        assert!(registry.revision() > after_register);
    }
}
