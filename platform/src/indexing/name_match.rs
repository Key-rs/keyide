//! IDEA-style name matching shared by file/symbol/text search.
//!
//! Matching is deliberately pure and allocation-light: queries are split into
//! whitespace terms, every term must match, and exact / prefix / substring
//! ranks stay in front of camel-hump initials and looser subsequences.

/// Split a query into non-empty lowercase terms.
pub(crate) fn terms(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|term| !term.is_empty())
        .collect()
}

/// Lower rank is a better match.
///
/// Ranks: 0 exact, 1 prefix, 2 substring, 3 camel-hump/initialism.
pub(crate) fn term_name_rank(term: &str, name: &str) -> Option<u8> {
    if term.is_empty() {
        return Some(2);
    }
    let lowered = name.to_lowercase();
    if lowered == term {
        return Some(0);
    }
    if lowered.starts_with(term) {
        return Some(1);
    }
    if lowered.contains(term) {
        return Some(2);
    }
    acronym_rank(term, name).map(|_| 3)
}

/// Every whitespace-separated term must match the name once.
pub(crate) fn query_name_rank(query: &str, name: &str) -> Option<u8> {
    let terms = terms(query);
    if terms.is_empty() {
        return Some(3);
    }
    let mut total = 0u16;
    for term in &terms {
        total += u16::from(term_name_rank(term, name)?);
    }
    Some(total.min(u16::from(u8::MAX)) as u8)
}

/// File matching: name first, then path segments; all query terms must match.
pub(crate) fn file_match_rank(query: &str, name: &str, path: &str) -> Option<u8> {
    let terms = terms(query);
    if terms.is_empty() {
        return Some(3);
    }
    let lowered_path = path.to_lowercase();
    let mut total = 0u16;
    for term in &terms {
        if let Some(rank) = term_name_rank(term, name) {
            total += u16::from(rank);
        } else if let Some(rank) = term_name_rank(term, &lowered_path) {
            total += u16::from(rank) + 4;
        } else if lowered_path
            .split(['/', '\\', '_', '-', '.'])
            .any(|part| part.starts_with(term.as_str()) || part.contains(term.as_str()))
        {
            total += 8;
        } else {
            return None;
        }
    }
    Some(total.min(u16::from(u8::MAX)) as u8)
}

/// Match all lowercase pattern chars against word/camel boundaries of `name`.
fn acronym_rank(pattern: &str, name: &str) -> Option<()> {
    let pattern = pattern.to_lowercase();
    let mut chars = pattern.chars();
    let mut wanted = chars.next()?;
    let raw: Vec<char> = name.chars().collect();
    for (index, &character) in raw.iter().enumerate() {
        if !is_boundary(&raw, index) {
            continue;
        }
        if character.to_lowercase().next() == Some(wanted) {
            match chars.next() {
                Some(next) => wanted = next,
                None => return Some(()),
            }
        }
    }
    None
}

fn is_boundary(raw: &[char], index: usize) -> bool {
    if index == 0 {
        return true;
    }
    let previous = raw[index - 1];
    let current = raw[index];
    if matches!(previous, '_' | '-' | '.' | '/' | '\\' | ' ' | '\t') {
        return true;
    }
    if current.is_uppercase() && (previous.is_lowercase() || previous.is_numeric()) {
        return true;
    }
    // Acronym followed by a new word (`HTTPServer` -> S).
    if current.is_uppercase()
        && previous.is_uppercase()
        && raw.get(index + 1).is_some_and(|next| next.is_lowercase())
    {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_exact_prefix_substring_and_camel_initials() {
        assert_eq!(term_name_rank("searchservice", "SearchService"), Some(0));
        assert_eq!(term_name_rank("search", "SearchService"), Some(1));
        assert_eq!(term_name_rank("service", "SearchService"), Some(2));
        assert_eq!(term_name_rank("ss", "SearchService"), Some(3));
        assert_eq!(term_name_rank("bt", "boundary_tests.rs"), Some(3));
        assert_eq!(term_name_rank("ms", "messages.rs"), None);
    }

    #[test]
    fn all_terms_must_match_name_or_path() {
        assert!(
            query_name_rank("search service", "SearchService").is_some(),
            "多词可分别命中"
        );
        assert!(
            query_name_rank("search missing", "SearchService").is_none(),
            "漏一个词就不命中"
        );
        assert_eq!(
            file_match_rank(
                "boundary tests",
                "boundary_tests.rs",
                "ui/core/src/boundary_tests.rs"
            ),
            Some(3)
        );
        assert_eq!(
            file_match_rank(
                "ui src",
                "boundary_tests.rs",
                "ui/core/src/boundary_tests.rs"
            ),
            Some(11)
        );
    }
}
