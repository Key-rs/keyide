//! Declaration hints. The editor owns the row geometry; providers only supply data.

mod authors;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::input::{Rope, RopeExt as _, Spacer, SpacerProvider};
use gpui_kit::{App, Context, Entity, SharedString, Task};
use keyide_platform::language::router::run_lsp_request;
use keyide_platform::language::{DocumentSymbol, LineColumn, Location, OutlineKind};
use keyide_platform::tasks::CancelToken;

use super::{EditorSession, EditorState, EditorTab};

// Allow the existing didChange debounce to synchronize the server before asking.
const DEBOUNCE: Duration = Duration::from_millis(250);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
const QUERY_BATCH: usize = 6;
const LOOK_AHEAD_LINES: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VisionLine {
    pub line: usize,
    pub anchor: usize,
    pub usages: Option<Rc<[Location]>>,
    pub author: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Declaration {
    pub line: usize,
    pub end_line: usize,
    pub anchor: usize,
    pub position: LineColumn,
}

#[derive(Default)]
struct Layout(RefCell<Rc<[VisionLine]>>);

impl SpacerProvider for Layout {
    fn spacers(&self, range: Range<usize>, _: &App) -> Vec<Spacer> {
        let lines = self.0.borrow();
        let first = lines.partition_point(|line| line.line < range.start);
        lines[first..]
            .iter()
            .take_while(|line| line.line < range.end)
            .map(|line| Spacer::above(line.line, 1))
            .collect()
    }
}

struct AuthorJob {
    _task: Task<()>,
    cancel: CancelToken,
}

impl Drop for AuthorJob {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[derive(Default)]
pub(super) struct CodeVision {
    layout: Rc<Layout>,
    version: Option<u64>,
    declarations: Arc<[Declaration]>,
    reference_epoch: u64,
    references: BTreeMap<usize, Option<Rc<[Location]>>>,
    reference_task: Option<Task<()>>,
    authors: Option<BTreeMap<usize, SharedString>>,
    author_task: Option<AuthorJob>,
    show_usages: bool,
    show_authors: bool,
}

impl CodeVision {
    pub(super) fn attach(&self, editor: &Entity<EditorState>, cx: &mut App) {
        editor.update(cx, |state, cx| {
            state.set_spacer_provider(Some(self.layout.clone()), cx);
        });
    }

    pub(super) fn clear(&mut self, editor: &Entity<EditorState>, cx: &mut App) {
        self.version = None;
        self.declarations = Arc::default();
        self.references.clear();
        self.reference_task = None;
        self.authors = None;
        self.author_task = None;
        self.publish(editor, cx);
    }

    pub(super) fn set_outline(
        &mut self,
        version: u64,
        outline: &[DocumentSymbol],
        editor: &Entity<EditorState>,
        cx: &mut App,
    ) {
        let declarations = declarations(outline, editor.read(cx).text());
        if self.version == Some(version) && self.declarations.as_ref() == declarations {
            return;
        }
        self.clear(editor, cx);
        self.version = Some(version);
        self.declarations = declarations.into();
    }

    fn publish(&self, editor: &Entity<EditorState>, cx: &mut App) {
        let lines: Vec<_> = self
            .declarations
            .iter()
            .filter_map(|decl| {
                let usages = self
                    .show_usages
                    .then(|| {
                        self.references
                            .get(&decl.line)
                            .and_then(Option::as_ref)
                            .cloned()
                    })
                    .flatten();
                let author = self
                    .show_authors
                    .then(|| self.authors.as_ref()?.get(&decl.line).cloned())
                    .flatten();
                if usages.is_none() && author.is_none() {
                    return None;
                }
                Some(VisionLine {
                    line: decl.line,
                    anchor: decl.anchor,
                    usages,
                    author,
                })
            })
            .collect();
        let mut layout = self.layout.0.borrow_mut();
        if layout.as_ref() == lines {
            return;
        }
        let needs_layout = !layout
            .iter()
            .map(|line| line.line)
            .eq(lines.iter().map(|line| line.line));
        *layout = lines.into();
        drop(layout);
        if needs_layout {
            editor.update(cx, |state, cx| state.refresh_spacers(cx));
        }
    }

    pub(super) fn invalidate_authors(&mut self) {
        self.authors = None;
        self.author_task = None;
    }

    pub(super) fn lines(&self) -> Rc<[VisionLine]> {
        self.layout.0.borrow().clone()
    }
}

fn declarations(outline: &[DocumentSymbol], text: &Rope) -> Vec<Declaration> {
    fn visit(symbols: &[DocumentSymbol], text: &Rope, out: &mut Vec<Declaration>) {
        for symbol in symbols {
            if matches!(
                symbol.kind,
                OutlineKind::Function
                    | OutlineKind::Method
                    | OutlineKind::Struct
                    | OutlineKind::Enum
                    | OutlineKind::Class
                    | OutlineKind::Interface
                    | OutlineKind::Type
                    | OutlineKind::Module
                    | OutlineKind::Macro
                    | OutlineKind::Constant
                    | OutlineKind::Variable
            ) {
                let start = symbol.range.start;
                let end = symbol.range.end;
                let line = start.line as usize;
                let end_line = (end.line as usize)
                    .saturating_sub(usize::from(end.character == 0))
                    .max(line);
                let content = text.slice_line(line);
                let column = (start.character as usize).min(content.len_utf16());
                out.push(Declaration {
                    line,
                    end_line,
                    anchor: text.line_start_offset(line) + content.utf16_to_byte_idx(column),
                    position: symbol.selection_range.start,
                });
            }
            visit(&symbol.children, text, out);
        }
    }
    let mut out = Vec::new();
    visit(outline, text, &mut out);
    out.sort_by_key(|decl| (decl.line, decl.anchor));
    out.dedup_by_key(|decl| decl.line);
    out
}

impl EditorSession {
    pub(crate) fn refresh_project_trust(&mut self, cx: &mut Context<Self>) {
        for tab in &mut self.tabs {
            tab.code_vision.invalidate_authors();
            tab.code_vision.publish(&tab.editor, cx);
        }
        cx.notify();
    }

    pub(crate) fn code_vision_lines(&self) -> Rc<[VisionLine]> {
        self.active_tab()
            .map_or_else(Rc::default, |tab| tab.code_vision.lines())
    }

    pub(crate) fn sync_code_vision(
        &mut self,
        show_usages: bool,
        show_authors: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.active else {
            return;
        };
        let tab = &mut self.tabs[index];
        if tab.syntax_language.is_none() {
            return;
        }
        let document = tab.document.borrow();
        let version = document.version();
        let clean = !document.is_dirty();
        drop(document);
        let vision = &mut tab.code_vision;
        if vision.version != Some(version) {
            if vision.version.is_some() {
                vision.clear(&tab.editor, cx);
            }
            return;
        }
        if vision.declarations.is_empty() {
            return;
        }
        let epoch = self.code_vision_epoch;
        let show_authors = show_authors && clean;
        if (
            vision.reference_epoch,
            vision.show_usages,
            vision.show_authors,
        ) != (epoch, show_usages, show_authors)
        {
            if vision.reference_epoch != epoch {
                vision.reference_epoch = epoch;
                vision.references.clear();
                vision.reference_task = None;
            }
            if !show_usages {
                vision.reference_task = None;
            }
            if !show_authors {
                vision.author_task = None;
            }
            vision.show_usages = show_usages;
            vision.show_authors = show_authors;
            vision.publish(&tab.editor, cx);
        }
        self.start_code_vision_references(index, version, epoch, cx);
        self.start_code_vision_authors(index, version, cx);
    }

    fn start_code_vision_references(
        &mut self,
        index: usize,
        version: u64,
        epoch: u64,
        cx: &mut Context<Self>,
    ) {
        let tab = &mut self.tabs[index];
        if !tab.code_vision.show_usages || tab.code_vision.reference_task.is_some() {
            return;
        }
        let Some(service) = tab
            .language_service()
            .filter(|s| s.capabilities().references)
            .cloned()
        else {
            return;
        };
        let vision = &mut tab.code_vision;
        let state = tab.editor.read(cx);
        // The first paint has no layout yet. Query the top batch so a file
        // does not stay empty until the user scrolls once.
        let (first_line, last_line) = state
            .visible_row_range()
            .map_or((0, LOOK_AHEAD_LINES), |rows| (rows.start, rows.end));
        let first = vision
            .declarations
            .partition_point(|decl| decl.line < first_line);
        let batch: Vec<_> = vision.declarations[first..]
            .iter()
            .take_while(|decl| decl.line < last_line.saturating_add(LOOK_AHEAD_LINES))
            .filter(|decl| {
                (first_line == 0
                    || state
                        .display_map()
                        .buffer_line_to_display_row_range(decl.line)
                        .is_some())
                    && !vision.references.contains_key(&decl.line)
            })
            .take(QUERY_BATCH)
            .map(|decl| (decl.line, decl.position))
            .collect();
        if batch.is_empty() {
            return;
        }
        let tab_id = tab.id;
        let path = Arc::new(tab.path.clone());
        vision.reference_task = Some(cx.spawn(async move |weak, cx| {
            let executor = cx.background_executor().clone();
            executor.timer(DEBOUNCE).await;
            let requests: Vec<_> = batch
                .into_iter()
                .map(|(line, position)| {
                    let service = service.clone();
                    let path = path.clone();
                    let timeout = executor.timer(REQUEST_TIMEOUT);
                    executor.spawn(async move {
                        let hits =
                            run_lsp_request(service.references(&path, position, false), timeout)
                                .await
                                .ok()
                                .map(|mut hits| {
                                    // A server may return duplicates or the declaration despite the LSP flag.
                                    hits.retain(|hit| {
                                        hit.path != *path || hit.range.start != position
                                    });
                                    hits.sort_unstable_by(|a, b| {
                                        (&a.path, a.range.start, a.range.end).cmp(&(
                                            &b.path,
                                            b.range.start,
                                            b.range.end,
                                        ))
                                    });
                                    hits.dedup();
                                    hits
                                });
                        (line, hits)
                    })
                })
                .collect();
            let mut results = Vec::with_capacity(requests.len());
            for request in requests {
                results.push(request.await);
            }
            let _ = weak.update(cx, |session, cx| {
                if session.code_vision_epoch != epoch {
                    return;
                }
                let Some(tab) = current_tab(session, tab_id, version) else {
                    return;
                };
                let vision = &mut tab.code_vision;
                vision.reference_task = None;
                vision.references.extend(
                    results
                        .into_iter()
                        .map(|(line, hits)| (line, hits.map(Rc::from))),
                );
                vision.publish(&tab.editor, cx);
                cx.notify();
            });
        }));
    }

    fn start_code_vision_authors(&mut self, index: usize, version: u64, cx: &mut Context<Self>) {
        let tab = &self.tabs[index];
        let vision = &tab.code_vision;
        if !vision.show_authors || vision.authors.is_some() || vision.author_task.is_some() {
            return;
        }
        let Some(source) = self
            .project(cx)
            .as_ref()
            .and_then(|project| authors::source(project, &tab.path))
        else {
            self.tabs[index].code_vision.authors = Some(BTreeMap::new());
            return;
        };
        let declarations = vision.declarations.clone();
        let text = tab.text();
        let path = tab.path.clone();
        let tab_id = tab.id;
        let cancel = CancelToken::new();
        let worker_cancel = cancel.clone();
        let task = cx.spawn(async move |weak, cx| {
            let authors = cx
                .background_executor()
                .spawn(async move { source.collect(&path, &text, &declarations, &worker_cancel) })
                .await;
            let _ = weak.update(cx, |session, cx| {
                let Some(tab) = current_tab(session, tab_id, version) else {
                    return;
                };
                let vision = &mut tab.code_vision;
                vision.author_task = None;
                vision.authors = Some(
                    authors
                        .into_iter()
                        .map(|(line, author)| (line, author.into()))
                        .collect(),
                );
                vision.publish(&tab.editor, cx);
                cx.notify();
            });
        });
        self.tabs[index].code_vision.author_task = Some(AuthorJob {
            _task: task,
            cancel,
        });
    }
}

fn current_tab(session: &mut EditorSession, id: u64, version: u64) -> Option<&mut EditorTab> {
    session.tabs.iter_mut().find(|tab| {
        tab.id == id
            && tab.code_vision.version == Some(version)
            && tab.document.borrow().version() == version
    })
}
