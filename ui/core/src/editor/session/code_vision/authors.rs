use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use keyide_platform::application::Project;
use keyide_platform::tasks::CancelToken;
use keyide_platform::vcs::{self, VcsAnnotationLine, VcsProvider};

use super::Declaration;

pub(super) struct AuthorSource {
    project_root: PathBuf,
    providers: Vec<Arc<dyn VcsProvider>>,
}

pub(super) fn source(project: &Project, path: &Path) -> Option<AuthorSource> {
    if !project.is_trusted() {
        return None;
    }
    let project_root = project.root()?;
    path.strip_prefix(project_root).ok()?;
    let providers: Vec<Arc<dyn VcsProvider>> = vcs::providers(project.application())
        .into_iter()
        .filter(|provider| provider.capabilities().annotate)
        .collect();
    if providers.is_empty() {
        return None;
    }
    Some(AuthorSource {
        project_root: project_root.to_path_buf(),
        providers,
    })
}

impl AuthorSource {
    pub(super) fn collect(
        self,
        path: &Path,
        text: &str,
        declarations: &[Declaration],
        cancel: &CancelToken,
    ) -> BTreeMap<usize, String> {
        if declarations.is_empty() {
            return BTreeMap::new();
        }
        // Probe on the worker, nearest ancestor first for nested repositories/worktrees.
        let found = path
            .ancestors()
            .skip(1)
            .take_while(|directory| {
                !cancel.is_cancelled() && directory.starts_with(&self.project_root)
            })
            .find_map(|directory| {
                self.providers
                    .iter()
                    .find(|provider| provider.can_handle(directory))
                    .map(|provider| (directory, Arc::clone(provider)))
            });
        let Some((root, provider)) = found else {
            return BTreeMap::new();
        };
        let Ok(annotations) = provider.annotate(root, path, cancel) else {
            return BTreeMap::new();
        };
        authors_for_snapshot(text, declarations, &annotations, cancel)
    }
}

fn authors_for_snapshot(
    text: &str,
    declarations: &[Declaration],
    annotations: &[VcsAnnotationLine],
    cancel: &CancelToken,
) -> BTreeMap<usize, String> {
    // Blame describes the working tree, not the editor buffer. Verify all lines before
    // using any attribution: even repeated lines can appear to match at shifted positions.
    let mut lines = text.lines();
    for (index, annotation) in annotations.iter().enumerate() {
        if cancel.is_cancelled()
            || annotation.line as usize != index + 1
            || lines.next() != Some(annotation.content.as_str())
        {
            return BTreeMap::new();
        }
    }
    if lines.next().is_some() {
        return BTreeMap::new();
    }

    let mut authors = BTreeMap::new();
    let mut votes = HashMap::<&str, usize>::new();
    for declaration in declarations {
        let Some(lines) = annotations.get(declaration.line..=declaration.end_line) else {
            continue;
        };
        votes.clear();
        for annotation in lines {
            if cancel.is_cancelled() {
                return BTreeMap::new();
            }
            let author = annotation.author.trim();
            if !author.is_empty() && !annotation.revision.bytes().all(|byte| byte == b'0') {
                *votes.entry(author).or_default() += 1;
            }
        }
        // A tie goes to the lexically first name, independent of map iteration and line order.
        if let Some((&author, _)) =
            votes
                .iter()
                .max_by(|(left, left_count), (right, right_count)| {
                    left_count.cmp(right_count).then_with(|| right.cmp(left))
                })
        {
            authors.insert(declaration.line, author.to_owned());
        }
    }
    if cancel.is_cancelled() {
        return BTreeMap::new();
    }
    authors
}

#[cfg(test)]
mod tests {
    use keyide_platform::language::LineColumn;

    use super::*;

    const COMMIT: &str = "aabbccddaabbccddaabbccddaabbccddaabbccdd";

    fn annotation(line: u32, revision: &str, author: &str, content: &str) -> VcsAnnotationLine {
        VcsAnnotationLine {
            line,
            revision: revision.into(),
            author: author.into(),
            email: String::new(),
            timestamp: 0,
            timezone: String::new(),
            summary: String::new(),
            content: content.into(),
        }
    }

    fn declaration(line: usize, end_line: usize) -> Declaration {
        Declaration {
            line,
            end_line,
            anchor: line + 10,
            position: LineColumn::new(line as u32, 0),
        }
    }

    #[test]
    fn selects_dominant_author_from_inclusive_declaration_lines() {
        let annotations = [
            annotation(1, COMMIT, "Ada", "fn outer() {"),
            annotation(2, COMMIT, "Zoe", "    fn nested() {}"),
            annotation(3, COMMIT, "Zoe", "}"),
            annotation(4, COMMIT, "Ada", "fn next() {}"),
        ];
        let declarations = [declaration(0, 2), declaration(1, 1), declaration(3, 3)];
        let authors = authors_for_snapshot(
            "fn outer() {\r\n    fn nested() {}\r\n}\r\nfn next() {}",
            &declarations,
            &annotations,
            &CancelToken::new(),
        );
        assert_eq!(
            authors,
            BTreeMap::from([(0, "Zoe".into()), (1, "Zoe".into()), (3, "Ada".into())]),
        );
    }

    #[test]
    fn ignores_uncommitted_revisions_and_missing_authors() {
        let annotations = [
            annotation(1, &"0".repeat(40), "Unknown", "a"),
            annotation(2, &"0".repeat(64), "Unknown", "b"),
            annotation(3, "", "Unknown", "c"),
            annotation(4, COMMIT, " ", "d"),
            annotation(5, COMMIT, "Ada", "e"),
        ];
        let authors = authors_for_snapshot(
            "a\nb\nc\nd\ne\n",
            &[declaration(0, 4), declaration(1, 3)],
            &annotations,
            &CancelToken::new(),
        );
        assert_eq!(authors, BTreeMap::from([(0, "Ada".into())]));
    }

    #[test]
    fn breaks_ties_by_name_regardless_of_attribution_order() {
        for [first, second] in [["Zoe", "Ada"], ["Ada", "Zoe"]] {
            let annotations = [
                annotation(1, COMMIT, first, "a"),
                annotation(2, COMMIT, second, "b"),
            ];
            let authors = authors_for_snapshot(
                "a\nb\n",
                &[declaration(0, 1)],
                &annotations,
                &CancelToken::new(),
            );
            assert_eq!(authors, BTreeMap::from([(0, "Ada".into())]));
        }
    }

    #[test]
    fn rejects_changed_or_shifted_snapshots_even_when_declaration_lines_match() {
        let annotations = [
            annotation(1, COMMIT, "Ada", "fn repeated() {}"),
            annotation(2, COMMIT, "Zoe", "fn repeated() {}"),
            annotation(3, COMMIT, "Zoe", "// Note"),
        ];
        let declarations = [declaration(0, 0)];
        let cancel = CancelToken::new();
        for text in [
            "fn repeated() {}\nfn repeated() {}\n// Changed\n",
            "fn repeated() {}\nfn repeated() {}\n// Note \n",
            "fn repeated() {}\nfn repeated() {}\n// Note\n\n",
            "fn repeated() {}\nfn repeated() {}\nfn repeated() {}\n// Note\n",
            "fn repeated() {}\nfn repeated() {}\n",
        ] {
            assert!(
                authors_for_snapshot(text, &declarations, &annotations, &cancel).is_empty(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn rejects_duplicate_annotation_line_numbers() {
        let annotations = [
            annotation(1, COMMIT, "Ada", "a"),
            annotation(1, COMMIT, "Zoe", "b"),
        ];
        let authors = authors_for_snapshot(
            "a\nb",
            &[declaration(0, 0)],
            &annotations,
            &CancelToken::new(),
        );
        assert!(authors.is_empty());
    }

    #[test]
    fn discards_attribution_when_cancelled() {
        let cancel = CancelToken::new();
        cancel.cancel();
        let authors = authors_for_snapshot(
            "fn work() {}",
            &[declaration(0, 0)],
            &[annotation(1, COMMIT, "Ada", "fn work() {}")],
            &cancel,
        );
        assert!(authors.is_empty());
    }
}
