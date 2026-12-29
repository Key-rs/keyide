//! 工程级 Facet 检测：语言/框架内置包声明识别器，工程打开或刷新时产生活性 Facet。
//!
//! 平台只认识中性的 [`ProjectFacet`] 与检测扩展点，不认识具体语言或构建系统。语言运行时
//! 等消费者按需读取 Facet（例如服务器声明的 `required_facets`），避免打开任意工程就启动语言服务。

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use futures::StreamExt as _;
use futures::channel::mpsc;
use serde::{Deserialize, Serialize};

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionPoint};
use crate::plugin::PluginHost;

/// 工程级 Facet：某个语言/技术在当前工程中处于激活状态，并记录对应的工作区根目录。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProjectFacet {
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub root: PathBuf,
}

impl ProjectFacet {
    pub fn new(kind: impl Into<String>, name: impl Into<String>, root: impl Into<PathBuf>) -> Self {
        Self {
            kind: kind.into(),
            name: name.into(),
            root: root.into(),
        }
    }
}

/// 工程 Facet 识别器：内置语言包/扩展通过它声明自己何时应在某个工程中激活。
///
/// `detect` 只做轻量文件系统探测，不得启动外部进程或执行构建脚本。
pub trait ProjectFacetDetector: Send + Sync {
    fn detect(&self, project_root: &Path) -> Vec<ProjectFacet>;

    /// 该识别器关心的标记文件名；工程 VFS 变化时仅这些名称触发重新检测。
    fn marker_names(&self) -> &'static [&'static str] {
        &[]
    }
}

/// 扩展点值：包一层 `Arc`，便于应用/工程注册表保存和跨线程检测。
#[derive(Clone)]
pub struct ProjectFacetContribution {
    detector: Arc<dyn ProjectFacetDetector>,
}

impl ProjectFacetContribution {
    pub fn new(detector: Arc<dyn ProjectFacetDetector>) -> Self {
        Self { detector }
    }

    pub fn detector(&self) -> Arc<dyn ProjectFacetDetector> {
        self.detector.clone()
    }
}

pub const PROJECT_FACET_EP: ExtensionPoint<ProjectFacetContribution> =
    ExtensionPoint::new("keyide.projectFacet", ExtensionArea::Application);

/// 供内置包在 `Plugin::contribute` 之外直接注册工程识别器。
pub fn contribute(host: &mut PluginHost<'_>, order: i32, detector: Arc<dyn ProjectFacetDetector>) {
    host.register_extension(
        &PROJECT_FACET_EP,
        order,
        ProjectFacetContribution::new(detector),
    );
}

pub fn detectors(application: &Application) -> Vec<Arc<dyn ProjectFacetDetector>> {
    application
        .extensions()
        .items(&PROJECT_FACET_EP)
        .into_iter()
        .map(|entry| entry.value.detector())
        .collect()
}

/// 运行全部已注册识别器，对结果按 `(kind, root)` 去重排序。
pub fn detect(application: &Application, project_root: &Path) -> Vec<ProjectFacet> {
    let mut facets = Vec::new();
    for detector in detectors(application) {
        for facet in detector.detect(project_root) {
            if facet.kind.trim().is_empty() {
                continue;
            }
            if !facets.contains(&facet) {
                facets.push(facet);
            }
        }
    }
    facets.sort();
    facets.dedup();
    facets
}

/// 所有识别器关心的标记文件名（用于 VFS 变化时避免无意义刷新）。
pub fn watched_marker_names(application: &Application) -> BTreeSet<String> {
    detectors(application)
        .into_iter()
        .flat_map(|detector| detector.marker_names().iter().map(|name| name.to_string()))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectFacetChange {
    pub revision: u64,
    pub kinds: Vec<String>,
}

/// 工程 Facet 变更事件流；语言运行时据此停止/重启依赖 Facet 的服务器。
pub struct ProjectFacetEventStream {
    receiver: mpsc::UnboundedReceiver<ProjectFacetChange>,
}

impl ProjectFacetEventStream {
    pub async fn next(&mut self) -> Option<ProjectFacetChange> {
        self.receiver.next().await
    }
}

struct FacetState {
    application: Application,
    root: Option<PathBuf>,
    facets: Vec<ProjectFacet>,
    revision: u64,
    streams: Vec<mpsc::UnboundedSender<ProjectFacetChange>>,
}

/// Project 级 Facet 服务：持有识别结果、版本号和事件流。
#[derive(Clone)]
pub struct ProjectFacets {
    inner: Rc<RefCell<FacetState>>,
}

impl ProjectFacets {
    pub fn new(application: &Application, root: Option<&Path>) -> Self {
        let service = Self {
            inner: Rc::new(RefCell::new(FacetState {
                application: application.clone(),
                root: root.map(Path::to_path_buf),
                facets: Vec::new(),
                revision: 0,
                streams: Vec::new(),
            })),
        };
        service.refresh();
        service
    }

    /// 重新执行已注册识别器；结果变化时递增 revision 并向订阅者广播。
    pub fn refresh(&self) -> bool {
        let next = {
            let state = self.inner.borrow();
            state
                .root
                .as_deref()
                .map(|root| detect(&state.application, root))
                .unwrap_or_default()
        };
        let mut state = self.inner.borrow_mut();
        if state.facets == next {
            return false;
        }
        state.facets = next;
        state.revision = state.revision.wrapping_add(1);
        let change = ProjectFacetChange {
            revision: state.revision,
            kinds: state
                .facets
                .iter()
                .map(|facet| facet.kind.clone())
                .collect(),
        };
        for stream in &state.streams {
            let _ = stream.unbounded_send(change.clone());
        }
        true
    }

    pub fn facets(&self) -> Vec<ProjectFacet> {
        self.inner.borrow().facets.clone()
    }

    pub fn kinds(&self) -> Vec<String> {
        let state = self.inner.borrow();
        let mut kinds: Vec<String> = state
            .facets
            .iter()
            .map(|facet| facet.kind.clone())
            .collect();
        kinds.sort();
        kinds.dedup();
        kinds
    }

    pub fn has_kind(&self, kind: &str) -> bool {
        self.inner
            .borrow()
            .facets
            .iter()
            .any(|facet| facet.kind == kind)
    }

    pub fn has_all(&self, required: &[String]) -> bool {
        required.iter().all(|kind| self.has_kind(kind))
    }

    pub fn root_for_kind(&self, kind: &str) -> Option<PathBuf> {
        self.inner
            .borrow()
            .facets
            .iter()
            .find(|facet| facet.kind == kind)
            .map(|facet| facet.root.clone())
    }

    pub fn revision(&self) -> u64 {
        self.inner.borrow().revision
    }

    pub fn event_stream(&self) -> ProjectFacetEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.inner.borrow_mut().streams.push(sender);
        ProjectFacetEventStream { receiver }
    }
}
