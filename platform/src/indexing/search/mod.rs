//! 统一搜索模型（INF-P0.4b）：`SearchScope`、文件/文本/符号搜索 API、Search Everywhere contributor 扩展点。
//!
//! 公共契约保持平台中性：搜索结果是纯数据（标题/副标题/高亮字符区间/动作载荷），
//! 取消通过 [`CancelToken`] 协作；产品 UI 只负责把统一结果渲染为命令面板行并执行动作。

mod file_search;
pub use file_search::{
    DEFAULT_FILE_SEARCH_MAX_FILES, DEFAULT_FILE_SEARCH_MAX_RESULTS, FileSearchError,
    FileSearchFile, FileSearchMatch, FileSearchPlan, FileSearchQuery, FileSearchResponse,
};

#[cfg(test)]
mod tests;

use std::any::Any;
use std::path::{Path, PathBuf};

use crate::application::{Application, Project};
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::index::{FileIndexEntry, IndexService, SymbolIndexEntry, TextSearchHit};
use crate::language::{OutlineKind, TextRange};
use crate::plugin::PluginHost;
use crate::tasks::CancelToken;

/// 单个 contributor 的结果上限，与命令面板既有口径一致。
pub const SEARCH_EVERYWHERE_LIMIT: usize = 30;

/// 搜索作用域：整个工程 / 指定目录子树 / 明确文件集合。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SearchScope {
    #[default]
    Project,
    Directory(PathBuf),
    Files(Vec<PathBuf>),
}

impl SearchScope {
    pub fn project() -> Self {
        Self::Project
    }

    pub fn directory(path: impl Into<PathBuf>) -> Self {
        Self::Directory(path.into())
    }

    pub fn files(paths: impl IntoIterator<Item = impl Into<PathBuf>>) -> Self {
        Self::Files(paths.into_iter().map(Into::into).collect())
    }

    /// 路径是否落在本作用域内；搜索结果在截断前先经过此过滤。
    pub fn contains(&self, path: &Path) -> bool {
        match self {
            Self::Project => true,
            Self::Directory(dir) => path.starts_with(dir),
            Self::Files(files) => files.iter().any(|file| file == path),
        }
    }
}

/// 标题高亮区间（按字符计，边界不含 end）；与 UI 文本渲染解耦。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchHighlight {
    pub start: usize,
    pub end: usize,
}

/// 统一结果动作载荷；产品适配层据此派发动作/打开文件/打开设置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchAction {
    None,
    /// 执行产品命令/动作 id（动作表或插件命令适配后的入口）。
    Command(String),
    /// 打开文件并定位到零基行列或指定选区。
    OpenFile {
        path: PathBuf,
        line: Option<u32>,
        column: Option<u32>,
        range: Option<TextRange>,
    },
    /// 打开设置窗口并可选定位到页面/预填搜索词。
    OpenSettings {
        page: Option<String>,
        query: Option<String>,
    },
}

/// 统一搜索结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub highlights: Vec<SearchHighlight>,
    pub action: SearchAction,
    pub enabled: bool,
    /// Present for symbol results so the UI can distinguish classes from members.
    pub symbol_kind: Option<OutlineKind>,
}

impl SearchResult {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: String::new(),
            highlights: Vec::new(),
            action: SearchAction::None,
            enabled: true,
            symbol_kind: None,
        }
    }

    pub fn with_subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = subtitle.into();
        self
    }

    pub fn with_highlights(mut self, highlights: Vec<SearchHighlight>) -> Self {
        self.highlights = highlights;
        self
    }

    pub fn highlighted_for(mut self, query: &str) -> Self {
        self.highlights = highlight_ranges(&self.title, query);
        self
    }

    pub fn with_action(mut self, action: SearchAction) -> Self {
        self.action = action;
        self
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    pub fn with_symbol_kind(mut self, kind: OutlineKind) -> Self {
        self.symbol_kind = Some(kind);
        self
    }
}

/// Whether an outline symbol belongs in the `Classes` tab.
pub fn is_class_symbol_kind(kind: OutlineKind) -> bool {
    matches!(
        kind,
        OutlineKind::Class
            | OutlineKind::Struct
            | OutlineKind::Enum
            | OutlineKind::Interface
            | OutlineKind::Type
    )
}

/// 一个 contributor 产出的分组。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchGroup {
    pub contributor_id: String,
    pub contributor_title: String,
    pub results: Vec<SearchResult>,
}

/// 一次 Search Everywhere 查询结果：分组结果 + 取消标记；空态由 `state()` 推导。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResponse {
    pub query: String,
    pub scope: SearchScope,
    pub groups: Vec<SearchGroup>,
    pub cancelled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchState {
    Results,
    Empty,
    Cancelled,
}

impl SearchResponse {
    pub fn total(&self) -> usize {
        self.groups.iter().map(|group| group.results.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    pub fn state(&self) -> SearchState {
        if self.cancelled {
            SearchState::Cancelled
        } else if self.is_empty() {
            SearchState::Empty
        } else {
            SearchState::Results
        }
    }

    /// 按 contributor 顺序展平结果，保留所属分组标题。
    pub fn results(&self) -> Vec<(&SearchGroup, &SearchResult)> {
        self.groups
            .iter()
            .flat_map(|group| group.results.iter().map(move |result| (group, result)))
            .collect()
    }
}

/// contributor 元数据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchContributorDescriptor {
    pub id: String,
    pub title: String,
}

impl SearchContributorDescriptor {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
        }
    }
}

/// contributor 查询请求；`cancel` 为协作取消令牌，长查询应周期性检查。
pub struct SearchRequest<'a> {
    pub query: &'a str,
    pub scope: &'a SearchScope,
    pub limit: usize,
    pub cancel: CancelToken,
    pub application: &'a Application,
    pub project: Option<&'a Project>,
    /// Selected Search Everywhere tab id (`classes`, `files`, `symbols`, ...), or `None` for All.
    pub tab: Option<&'a str>,
    /// Whether non-project items (for example open external documents) may be returned.
    pub include_non_project: bool,
    /// 产品宿主可选暴露的原生应用句柄（插件契约不应依赖；内置产品 contributor 用于动作/设置查询）。
    pub native_app: Option<&'a dyn Any>,
}

/// Search Everywhere 类别贡献契约；插件经 [`SEARCH_EVERYWHERE_EP`] 接入新类别。
pub trait SearchEverywhereContributor {
    fn descriptor(&self) -> SearchContributorDescriptor;
    fn search(&self, request: &SearchRequest<'_>) -> Vec<SearchResult>;
}

pub type SearchContributor = Box<dyn SearchEverywhereContributor>;

/// Search Everywhere 类别扩展点（应用级，插件在 `Plugin::contribute` 里注册）。
pub const SEARCH_EVERYWHERE_EP: ExtensionPoint<SearchContributor> =
    ExtensionPoint::new("keyide.searchEverywhere", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&SEARCH_EVERYWHERE_EP)
}

pub fn contribute(host: &mut PluginHost<'_>, contributor: SearchContributor) {
    host.register_extension(&SEARCH_EVERYWHERE_EP, 0, contributor);
}

pub fn contribute_with_order(
    host: &mut PluginHost<'_>,
    order: i32,
    contributor: SearchContributor,
) {
    host.register_extension(&SEARCH_EVERYWHERE_EP, order, contributor);
}

/// 查询宿主上下文：产品适配层实现，提供工程/应用与可选原生句柄。
pub trait SearchHost {
    fn application(&self) -> &Application;
    fn project(&self) -> Option<&Project>;
    fn native_app(&self) -> Option<&dyn Any> {
        None
    }
}

/// Project 级搜索服务：封装带作用域的索引查询与 contributor 聚合。
#[derive(Clone)]
pub struct SearchService {
    index: IndexService,
}

impl SearchService {
    pub fn new(index: IndexService) -> Self {
        Self { index }
    }

    pub fn index(&self) -> &IndexService {
        &self.index
    }

    pub fn search_files(
        &self,
        query: &str,
        scope: &SearchScope,
        limit: usize,
    ) -> Vec<FileIndexEntry> {
        self.search_files_with_cancel(query, scope, limit, &CancelToken::new())
    }

    pub fn search_files_with_cancel(
        &self,
        query: &str,
        scope: &SearchScope,
        limit: usize,
        cancel: &CancelToken,
    ) -> Vec<FileIndexEntry> {
        self.index.query_snapshot(|snapshot| {
            snapshot.search_files_scoped(query, limit, |path| scope.contains(path), Some(cancel))
        })
    }

    pub fn search_text(
        &self,
        query: &str,
        scope: &SearchScope,
        limit: usize,
    ) -> Vec<TextSearchHit> {
        self.search_text_with_cancel(query, scope, limit, &CancelToken::new())
    }

    pub fn search_text_with_cancel(
        &self,
        query: &str,
        scope: &SearchScope,
        limit: usize,
        cancel: &CancelToken,
    ) -> Vec<TextSearchHit> {
        self.index.query_snapshot(|snapshot| {
            snapshot.search_text_scoped(query, limit, |path| scope.contains(path), Some(cancel))
        })
    }

    pub fn search_symbols(
        &self,
        query: &str,
        scope: &SearchScope,
        limit: usize,
    ) -> Vec<SymbolIndexEntry> {
        self.search_symbols_with_cancel(query, scope, limit, &CancelToken::new())
    }

    pub fn search_symbols_with_cancel(
        &self,
        query: &str,
        scope: &SearchScope,
        limit: usize,
        cancel: &CancelToken,
    ) -> Vec<SymbolIndexEntry> {
        self.index.query_snapshot(|snapshot| {
            snapshot.search_symbols_scoped(query, limit, |path| scope.contains(path), Some(cancel))
        })
    }

    /// Symbol search with a per-symbol predicate, used by the `Classes` tab.
    pub fn search_symbols_filtered_with_cancel(
        &self,
        query: &str,
        scope: &SearchScope,
        limit: usize,
        cancel: &CancelToken,
        keep_symbol: impl Fn(&SymbolIndexEntry) -> bool,
    ) -> Vec<SymbolIndexEntry> {
        self.index.query_snapshot(|snapshot| {
            snapshot.search_symbols_scoped_filtered(
                query,
                limit,
                |path| scope.contains(path),
                keep_symbol,
                Some(cancel),
            )
        })
    }

    /// 运行所有已注册的 Search Everywhere contributor，按扩展点顺序分组返回。
    ///
    /// 每个 contributor 前/后都检查取消令牌；被取消时停止后续 contributor 并标记
    /// `cancelled = true`（空态/取消态由 [`SearchResponse::state`] 判定）。
    pub fn search_everywhere(
        &self,
        query: &str,
        scope: &SearchScope,
        limit: usize,
        cancel: &CancelToken,
        host: &dyn SearchHost,
    ) -> SearchResponse {
        self.search_everywhere_in_tab(query, scope, limit, cancel, host, None, false)
    }

    /// Search Everywhere with an explicit tab and non-project inclusion flag.
    #[allow(clippy::too_many_arguments)]
    pub fn search_everywhere_in_tab(
        &self,
        query: &str,
        scope: &SearchScope,
        limit: usize,
        cancel: &CancelToken,
        host: &dyn SearchHost,
        tab: Option<&str>,
        include_non_project: bool,
    ) -> SearchResponse {
        let application = host.application();
        let project = host.project();
        let entries = application.extensions().items(&SEARCH_EVERYWHERE_EP);
        let tab = tab
            .map(str::trim)
            .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("all"));
        let mut groups = Vec::new();
        let mut cancelled = false;
        for entry in entries {
            if cancel.is_cancelled() {
                cancelled = true;
                break;
            }
            let descriptor = entry.value.descriptor();
            if descriptor.id.trim().is_empty() {
                continue;
            }
            let contributes_to_tab = match tab {
                None => true,
                Some("classes") => descriptor.id == "symbols",
                Some("actions") => descriptor.id == "actions" || descriptor.id == "settings",
                Some(selected) => descriptor.id == selected,
            };
            if !contributes_to_tab {
                continue;
            }
            let request = SearchRequest {
                query,
                scope,
                limit,
                cancel: cancel.clone(),
                application,
                project,
                tab,
                include_non_project,
                native_app: host.native_app(),
            };
            let mut results = entry.value.search(&request);
            if cancel.is_cancelled() {
                cancelled = true;
                break;
            }
            results.truncate(limit);
            if !results.is_empty() {
                groups.push(SearchGroup {
                    contributor_id: descriptor.id,
                    contributor_title: descriptor.title,
                    results,
                });
            }
        }
        SearchResponse {
            query: query.to_owned(),
            scope: scope.clone(),
            groups,
            cancelled,
        }
    }
}

/// 计算标题中与查询词匹配的字符合集（忽略大小写；多词合并重叠区间）。
pub fn highlight_ranges(text: &str, query: &str) -> Vec<SearchHighlight> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|term| !term.is_empty())
        .collect();
    if terms.is_empty() {
        return Vec::new();
    }
    let lowered = text.to_lowercase();
    let max_chars = text.chars().count();
    let mut ranges = Vec::new();
    for term in terms {
        let mut cursor = 0usize;
        while cursor < lowered.len() {
            while cursor < lowered.len() && !lowered.is_char_boundary(cursor) {
                cursor += 1;
            }
            if cursor >= lowered.len() {
                break;
            }
            let Some(found) = lowered[cursor..].find(&term) else {
                break;
            };
            let start_byte = cursor + found;
            let end_byte = start_byte + term.len();
            let start = lowered[..start_byte].chars().count();
            let end = lowered[..end_byte].chars().count().min(max_chars);
            if start < end {
                ranges.push(SearchHighlight { start, end });
            }
            cursor = end_byte.max(start_byte + 1);
        }
    }
    ranges.sort_by_key(|range| (range.start, range.end));
    let mut merged: Vec<SearchHighlight> = Vec::new();
    for range in ranges {
        if let Some(last) = merged.last_mut()
            && range.start <= last.end
        {
            last.end = last.end.max(range.end);
        } else {
            merged.push(range);
        }
    }
    merged
}

pub(crate) fn install_project_services(context: &crate::application::ProjectInstallContext<'_>) {
    let index = context.require::<IndexService>();
    context
        .services
        .register(SearchService::new(index.as_ref().clone()));
}
