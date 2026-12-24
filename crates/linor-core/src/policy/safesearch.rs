//! Hosts that force filtered search results (table in F.4).

use super::base::YoutubeMode;
use std::collections::HashMap;

/// https://www.google.com/supported_domains
const GOOGLE_DOMAINS: &str = include_str!("../../../../lists/builtin/google_domains.txt");
const GOOGLE: &str = "forcesafesearch.google.com";
/// Search engines: both the name and its `www.` form are answered with the target.
const SEARCH: &[(&str, &str)] = &[
    ("bing.com", "strict.bing.com"),
    ("duckduckgo.com", "safe.duckduckgo.com"),
    ("yandex.ru", "familysearch.yandex.ru"),
    ("yandex.com", "familysearch.yandex.ru"),
    ("yandex.uz", "familysearch.yandex.ru"),
    ("yandex.kz", "familysearch.yandex.ru"),
    ("yandex.by", "familysearch.yandex.ru"),
    ("yandex.ua", "familysearch.yandex.ru"),
    ("yandex.com.tr", "familysearch.yandex.ru"),
    ("ya.ru", "familysearch.yandex.ru"),
];
const YOUTUBE: &[&str] = &[
    "www.youtube.com",
    "m.youtube.com",
    "youtubei.googleapis.com",
    "youtube.googleapis.com",
    "www.youtube-nocookie.com",
];

fn google_domains() -> impl Iterator<Item = &'static str> {
    GOOGLE_DOMAINS
        .lines()
        .map(|line| line.trim().trim_start_matches('.'))
        .filter(|line| !line.is_empty())
}

pub struct SafeSearch(HashMap<String, &'static str>);

impl SafeSearch {
    pub fn new(search: bool, youtube: YoutubeMode) -> Self {
        let mut map = HashMap::new();
        if search {
            let google = google_domains().map(|domain| (domain, GOOGLE));
            for (domain, target) in google.chain(SEARCH.iter().copied()) {
                map.insert(domain.to_owned(), target);
                map.insert(format!("www.{domain}"), target);
            }
        }
        let target = match youtube {
            YoutubeMode::Off => None,
            YoutubeMode::Moderate => Some("restrictmoderate.youtube.com"),
            YoutubeMode::Strict => Some("restrict.youtube.com"),
        };
        if let Some(target) = target {
            map.extend(YOUTUBE.iter().map(|host| ((*host).to_owned(), target)));
        }
        Self(map)
    }

    pub fn target(&self, host: &str) -> Option<&'static str> {
        self.0.get(host).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_file_is_a_list_of_domains() {
        let domains: Vec<_> = google_domains().collect();
        assert!(domains.contains(&"google.com") && domains.contains(&"google.co.uz"));
        assert!(domains.len() > 100, "{}", domains.len());
        for domain in domains {
            assert!(
                domain.starts_with("google.") && domain.parse::<super::super::Rule>().is_ok(),
                "{domain}"
            );
        }
    }

    #[test]
    fn exact_hosts_only() {
        let map = SafeSearch::new(true, YoutubeMode::Off);
        for (host, target) in [
            ("google.com", GOOGLE),
            ("www.google.co.uz", GOOGLE),
            ("www.bing.com", "strict.bing.com"),
            ("duckduckgo.com", "safe.duckduckgo.com"),
            ("www.ya.ru", "familysearch.yandex.ru"),
            ("yandex.uz", "familysearch.yandex.ru"),
        ] {
            assert_eq!(map.target(host), Some(target), "{host}");
        }
        for host in [
            "docs.google.com",
            "mail.yandex.ru",
            "www.youtube.com",
            "a.bing.com",
        ] {
            assert_eq!(map.target(host), None, "{host}");
        }
    }

    #[test]
    fn youtube_is_separate_from_search() {
        let strict = SafeSearch::new(false, YoutubeMode::Strict);
        assert_eq!(strict.target("www.google.com"), None);
        assert_eq!(strict.target("m.youtube.com"), Some("restrict.youtube.com"));
        assert_eq!(strict.target("youtube.com"), None);
        let moderate = SafeSearch::new(true, YoutubeMode::Moderate);
        for host in YOUTUBE {
            assert_eq!(moderate.target(host), Some("restrictmoderate.youtube.com"));
        }
    }
}
