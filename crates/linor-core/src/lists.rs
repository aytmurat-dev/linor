//! Category lists: up to hundreds of thousands of domains under one name (5.4).

use crate::policy::{normalize_rule, Rule, RuleError};
use fst::Set;
use std::sync::Arc;

/// Lists that come with the teacher application.
pub const BUILTIN: [(&str, &str); 4] = [
    ("ai", include_str!("../../../lists/builtin/ai.txt")),
    ("bypass", include_str!("../../../lists/builtin/bypass.txt")),
    ("doh", include_str!("../../../lists/builtin/doh.txt")),
    ("games", include_str!("../../../lists/builtin/games.txt")),
];

/// `0.0.0.0 <domain>` or `127.0.0.1 <domain>`, also with a comment behind it.
fn hosts_line(line: &str) -> Option<&str> {
    let mut words = line.split_whitespace();
    if !["0.0.0.0", "127.0.0.1"].contains(&words.next()?) {
        return None;
    }
    let domain = words.next()?;
    words
        .next()
        .is_none_or(|w| w.starts_with('#'))
        .then_some(domain)
}

const COSMETIC: [&str; 4] = ["##", "#@#", "#?#", "#$#"];

/// The rules of a text file in the three formats of 2.7.4: plain domains, `hosts` and
/// `||domain^`, each with the number of its line. Empty lines and comments are left out.
pub fn parse_rules(text: &str) -> impl Iterator<Item = (usize, Result<Rule, RuleError>)> + '_ {
    text.trim_start_matches('\u{feff}')
        .lines()
        .zip(1..)
        .map(|(line, n)| (n, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with(['#', '!']))
        .map(|(n, line)| {
            // "Hide this part of the site" of an Adblock list says nothing about the site.
            if COSMETIC.iter().any(|mark| line.contains(mark)) {
                return (n, Err(RuleError::Domain));
            }
            (n, normalize_rule(hosts_line(line).unwrap_or(line)))
        })
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct DomainList {
    pub domains: Vec<String>,
    /// Lines that are not a domain.
    pub bad: usize,
}

pub fn parse_domain_list(text: &str) -> DomainList {
    let mut list = DomainList::default();
    for (_, rule) in parse_rules(text) {
        match rule {
            Ok(Rule::Domain(domain)) => list.domains.push(domain),
            _ => list.bad += 1,
        }
    }
    list
}

/// Bytes of a list file.
pub fn build_fst(mut domains: Vec<String>) -> Result<Vec<u8>, fst::Error> {
    domains.sort_unstable();
    domains.dedup();
    Ok(Set::from_iter(domains)?.into_fst().into_inner())
}

/// A loaded list; copies share the memory.
#[derive(Debug, Clone)]
pub struct CategoryList(Arc<Set<Vec<u8>>>);

impl CategoryList {
    /// Damaged bytes are an error here, so that searching them never fails later.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, fst::Error> {
        let set = Set::new(bytes)?;
        set.as_fst().verify()?;
        Ok(Self(Arc::new(set)))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The host itself or a domain above it is in the list. `host` is in lower case.
    pub fn contains_host(&self, host: &str) -> bool {
        self.labels(host) > 0
    }

    /// Number of labels of the most specific domain that matches; 0 without one.
    pub fn labels(&self, host: &str) -> usize {
        let mut suffix = Some(host);
        while let Some(name) = suffix {
            if self.0.contains(name) {
                return name.split('.').count();
            }
            suffix = name.split_once('.').map(|(_, rest)| rest);
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(domains: &[&str]) -> CategoryList {
        let domains = domains.iter().map(|d| (*d).to_owned()).collect();
        CategoryList::from_bytes(build_fst(domains).unwrap()).unwrap()
    }

    #[test]
    fn hosts_match_at_label_borders() {
        let list = list(&["example.com", "a.b.uz", "example.com"]);
        assert_eq!(list.len(), 2);
        for host in [
            "example.com",
            "sub.example.com",
            "x.y.example.com",
            "a.b.uz",
        ] {
            assert!(list.contains_host(host), "{host}");
        }
        for host in ["notexample.com", "example.co", "com", "b.uz", "", "."] {
            assert!(!list.contains_host(host), "{host}");
        }
    }

    #[test]
    fn three_formats() {
        let text = "\u{feff}# c\r\n! c\n\nB.uz\n0.0.0.0 a.uz # note\n127.0.0.1\tc.uz\n\
                    ||d.uz^\nd.uz/path\n0.0.0.0 x.uz y.uz\nnot a domain\n\
                    e.uz##.promo\nf.uz#@#.ad\ng.uz#?#div\nh.uz#$#x\n";
        let got = parse_domain_list(text);
        assert_eq!(got.domains, ["b.uz", "a.uz", "c.uz", "d.uz"]);
        assert_eq!(got.bad, 7);
    }

    #[test]
    fn damaged_bytes() {
        let good = build_fst(vec!["a.uz".into(), "b.uz".into()]).unwrap();
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0x55;
            assert!(CategoryList::from_bytes(bad).is_err(), "byte {i}");
        }
        assert!(CategoryList::from_bytes(Vec::new()).is_err());
        assert!(CategoryList::from_bytes(good).is_ok());
    }

    #[test]
    fn builtin_lists() {
        for (name, text) in BUILTIN {
            let list = parse_domain_list(text);
            assert_eq!(list.bad, 0, "{name}");
            assert!(list.domains.len() >= 30, "{name}");
            let bytes = build_fst(list.domains.clone()).unwrap();
            let built = CategoryList::from_bytes(bytes).unwrap();
            assert_eq!(built.len(), list.domains.len(), "{name}: repeated domain");
        }
    }
}
