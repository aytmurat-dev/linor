//! Matching a host against domain rules (F.3).

use super::rule::Rule;
use std::collections::HashSet;

/// Domain rules of one list. Path rules are left out: only the browser extension uses them.
#[derive(Debug, Clone, Default)]
pub struct DomainSet(HashSet<Box<str>>);

impl DomainSet {
    pub fn new<'a>(rules: impl IntoIterator<Item = &'a Rule>) -> Self {
        Self(
            rules
                .into_iter()
                .filter_map(|rule| match rule {
                    Rule::Domain(domain) => Some(domain.as_str().into()),
                    Rule::Path { .. } => None,
                })
                .collect(),
        )
    }

    pub fn from_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        Self(names.into_iter().map(Into::into).collect())
    }

    /// The most specific rule that matches `host` and its number of labels.
    pub fn best_match<'h>(&self, host: &'h str) -> Option<(&'h str, usize)> {
        let mut suffix = host;
        loop {
            if self.0.contains(suffix) {
                return Some((suffix, suffix.split('.').count()));
            }
            suffix = suffix.split_once('.')?.1;
        }
    }

    pub fn matches(&self, host: &str) -> bool {
        self.best_match(host).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longest_suffix_wins_at_label_borders() {
        let set = DomainSet::from_names(["google.com", "docs.google.com", "uz"]);
        assert_eq!(set.best_match("google.com"), Some(("google.com", 2)));
        assert_eq!(set.best_match("mail.google.com"), Some(("google.com", 2)));
        assert_eq!(
            set.best_match("a.docs.google.com"),
            Some(("docs.google.com", 3))
        );
        assert_eq!(set.best_match("maktab.uz"), Some(("uz", 1)));
        assert_eq!(set.best_match("notgoogle.com"), None);
        assert_eq!(set.best_match("com"), None);
        assert_eq!(set.best_match(""), None);
    }

    #[test]
    fn path_rules_are_ignored() {
        let rules = [
            "youtube.com/shorts".parse().unwrap(),
            "example.com".parse().unwrap(),
        ];
        let set = DomainSet::new(&rules);
        assert!(!set.matches("youtube.com"));
        assert!(set.matches("example.com"));
    }
}
