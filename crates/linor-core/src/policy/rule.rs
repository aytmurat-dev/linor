//! Rule syntax (F.3).

use idna::uts46::{AsciiDenyList, DnsLength, Hyphens, Uts46};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use thiserror::Error;

const MAX_DOMAIN: usize = 253;
const MAX_PATH: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RuleError {
    #[error("invalid domain")]
    Domain,
    #[error("invalid path")]
    Path,
}

/// A rule in canonical form; JSON holds it as a string.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum Rule {
    Domain(String),
    Path { domain: String, path: String },
}

impl Rule {
    pub fn is_path(&self) -> bool {
        matches!(self, Self::Path { .. })
    }
}

/// The text of a path with its `%xx` parts decoded, in lower case and with single slashes: many
/// servers open `//games` as `/games`. A path that is not valid UTF-8 is not decoded.
fn plain_path(path: &str) -> String {
    let mut out = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let [first, tail @ ..] = rest {
        let hex = |b: &u8| char::from(*b).to_digit(16);
        let code = match tail {
            [a, b, ..] if *first == b'%' => hex(a).zip(hex(b)).map(|(a, b)| a * 16 + b),
            _ => None,
        };
        let code = code.and_then(|c| u8::try_from(c).ok());
        out.push(code.unwrap_or(*first));
        rest = if code.is_some() { &tail[2..] } else { tail };
    }
    let mut text = match String::from_utf8(out) {
        Ok(text) => text.to_lowercase(),
        Err(_) => path.to_lowercase(),
    };
    while text.contains("//") {
        text = text.replace("//", "/");
    }
    text
}

impl Rule {
    /// F.3, step 3: a path rule and the page of a browser. `path` begins with `/`.
    pub fn matches_page(&self, host: &str, path: &str) -> bool {
        let Self::Path { domain, path: rule } = self else {
            return false;
        };
        let in_domain = host
            .strip_suffix(domain.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'));
        in_domain
            && plain_path(path)
                .strip_prefix('/')
                .and_then(|page| page.strip_prefix(&plain_path(rule)))
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Domain(domain) => f.write_str(domain),
            Self::Path { domain, path } => write!(f, "{domain}/{path}"),
        }
    }
}

impl From<Rule> for String {
    fn from(rule: Rule) -> Self {
        rule.to_string()
    }
}

impl TryFrom<String> for Rule {
    type Error = RuleError;

    fn try_from(text: String) -> Result<Self, RuleError> {
        text.parse()
    }
}

/// Accepts the canonical form only; text typed by people goes through [`normalize_rule`].
impl FromStr for Rule {
    type Err = RuleError;

    fn from_str(text: &str) -> Result<Self, RuleError> {
        let (domain, path) = match text.split_once('/') {
            Some((domain, path)) => (domain, Some(path)),
            None => (text, None),
        };
        if !valid_domain(domain) {
            return Err(RuleError::Domain);
        }
        let domain = domain.to_owned();
        match path {
            None => Ok(Self::Domain(domain)),
            Some(path) if valid_path(path) => Ok(Self::Path {
                domain,
                path: path.to_owned(),
            }),
            Some(_) => Err(RuleError::Path),
        }
    }
}

fn valid_domain(domain: &str) -> bool {
    (1..=MAX_DOMAIN).contains(&domain.len())
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        })
}

fn valid_path(path: &str) -> bool {
    (1..=MAX_PATH).contains(&path.chars().count())
        && !path.starts_with('/')
        && !path.ends_with('/')
        && !path
            .chars()
            .any(|c| matches!(c, '?' | '#') || c.is_whitespace())
}

/// Zones of two labels below which anybody has a site.
/// shortcut: only the ones likely in these schools, take the public suffix list when others appear.
const PUBLIC_ZONES: &[&str] = &[
    "ac.uz",
    "co.uz",
    "com.uz",
    "edu.uz",
    "gov.uz",
    "net.uz",
    "org.uz",
    "com.ru",
    "co.uk",
    "ac.uk",
    "gov.uk",
    "org.uk",
    "com.tr",
    "edu.tr",
    "gov.tr",
    "com.kz",
    "edu.kz",
    "gov.kz",
    "org.kz",
    "com.ua",
    "edu.ru",
    "gov.ru",
    "github.io",
];

/// Turns text typed by a person into a canonical rule: the seven steps of F.3 in order.
pub fn normalize_rule(input: &str) -> Result<Rule, RuleError> {
    let lower = input.trim().to_lowercase();
    let text = lower.strip_prefix("||").unwrap_or(&lower);
    let text = text.strip_suffix('^').unwrap_or(text);
    let text = text
        .strip_prefix("http://")
        .or_else(|| text.strip_prefix("https://"))
        .unwrap_or(text);
    let text = text.split(['?', '#']).next().unwrap_or_default();
    let (domain, path) = text.split_once('/').unwrap_or((text, ""));
    let path = path.trim_end_matches('/');

    if domain.contains('@') {
        return Err(RuleError::Domain);
    }
    let domain = match domain.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => domain,
    };
    let domain = match domain.strip_prefix("www.") {
        // `www.uz` and `www.gov.uz` are sites; without `www.` they would mean the whole zone.
        Some(rest) if rest.contains('.') && !PUBLIC_ZONES.contains(&rest) => rest,
        _ => domain,
    };
    // Hyphens anywhere are part of F.3 and of real names such as `r3---sn-x.example.com`.
    let domain = Uts46::new()
        .to_ascii(
            domain.as_bytes(),
            AsciiDenyList::STD3,
            Hyphens::Allow,
            DnsLength::Verify,
        )
        .map_err(|_| RuleError::Domain)?;
    if path.is_empty() {
        domain.parse()
    } else {
        format!("{domain}/{path}").parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization() {
        let long_label = "a".repeat(63);
        let max_domain = format!("{0}.{0}.{0}.{1}", long_label, "b".repeat(61));
        assert_eq!(max_domain.len(), 253);
        let long_path = "p".repeat(200);
        let with_long_path = format!("example.com/{long_path}");
        let cases: &[(&str, &str)] = &[
            ("example.com", "example.com"),
            ("HTTPS://WWW.Example.com/", "example.com"),
            ("  example.com\t", "example.com"),
            ("http://example.com", "example.com"),
            ("youtube.com/shorts/", "youtube.com/shorts"),
            ("youtube.com/shorts///", "youtube.com/shorts"),
            ("||ads.example.com^", "ads.example.com"),
            ("||example.com/ads^", "example.com/ads"),
            ("example.com:8080/a?b=1#c", "example.com/a"),
            ("example.com:443", "example.com"),
            ("example.com?x=/y", "example.com"),
            ("example.com#top", "example.com"),
            ("example.com/A/B", "example.com/a/b"),
            ("www.docs.google.com", "docs.google.com"),
            ("www.uz", "www.uz"),
            ("https://www.gov.uz/ru", "www.gov.uz/ru"),
            ("www.my.gov.uz", "my.gov.uz"),
            ("мактаб.уз", "xn--80aad8ai2b.xn--g1ax"),
            ("bücher.example", "xn--bcher-kva.example"),
            ("xn--bcher-kva.example", "xn--bcher-kva.example"),
            ("r3---sn-abc.example.com", "r3---sn-abc.example.com"),
            ("192.168.1.10", "192.168.1.10"),
            ("localhost", "localhost"),
            (&max_domain, &max_domain),
            (&with_long_path, &with_long_path),
        ];
        for (input, expected) in cases {
            let rule = normalize_rule(input).unwrap_or_else(|e| panic!("{input}: {e}"));
            assert_eq!(rule.to_string(), *expected, "{input}");
            // The result is canonical and stays the same.
            assert_eq!(expected.parse(), Ok(rule.clone()), "{input}");
            assert_eq!(rule.is_path(), expected.contains('/'), "{input}");
        }
    }

    #[test]
    fn invalid_input() {
        let long_domain = format!("{0}.{0}.{0}.{1}", "a".repeat(63), "b".repeat(62));
        assert_eq!(long_domain.len(), 254);
        let long_path = format!("example.com/{}", "p".repeat(201));
        for input in [
            "a b.com",
            "user@host.com",
            "",
            "   ",
            "https://",
            "/path",
            &long_domain,
            &"a".repeat(64),
            ".example.com",
            "example.com.",
            "a..b",
            "under_score.com",
            "*.example.com",
            "example.com:80a",
            "ftp://example.com",
            "example.com//a",
            "example.com/a b",
            &long_path,
        ] {
            assert!(normalize_rule(input).is_err(), "{input}");
        }
    }

    #[test]
    fn pages_of_a_path_rule() {
        let is = |rule: &str, host: &str, path: &str| {
            rule.parse::<Rule>().unwrap().matches_page(host, path)
        };
        let shorts = "youtube.com/shorts";
        for path in ["/shorts", "/shorts/", "/Shorts/abc", "/%73horts/1"] {
            assert!(is(shorts, "youtube.com", path), "{path}");
            assert!(is(shorts, "m.youtube.com", path), "{path}");
            assert!(!is(shorts, "notyoutube.com", path), "{path}");
        }
        for path in ["/", "", "/shortsabc", "/a/shorts", "shorts", "/%", "/%7"] {
            assert!(!is(shorts, "youtube.com", path), "{path}");
        }
        assert!(!is("youtube.com", "youtube.com", "/shorts"));
        assert!(is("a.uz/ўйин", "a.uz", "/%D1%9E%D0%B9%D0%B8%D0%BD/1"));
        assert!(is("a.uz/100%", "a.uz", "/100%"));
        assert!(is("a.uz/%ff", "a.uz", "/%FF/x"));
    }

    #[test]
    fn json_accepts_only_the_canonical_form() {
        let rule: Rule = serde_json::from_str("\"youtube.com/shorts\"").unwrap();
        assert!(rule.is_path());
        assert_eq!(
            serde_json::to_string(&rule).unwrap(),
            "\"youtube.com/shorts\""
        );
        for bad in ["Example.com", "example.com/", "a b.com", "", "a.com/x?y"] {
            let json = serde_json::to_string(bad).unwrap();
            assert!(serde_json::from_str::<Rule>(&json).is_err(), "{bad}");
        }
    }
}
