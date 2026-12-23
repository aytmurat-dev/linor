//! The part of a lesson layer that the base policy lets through (2.5.2).

use super::base::{BasePolicy, MayAllow};
use super::layer::{Layer, LayerMode};
use super::matcher::DomainSet;
use super::rule::Rule;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Effective {
    pub mode: LayerMode,
    pub may_allow: MayAllow,
    pub open_categories: Vec<String>,
    pub dev_mode: bool,
}

pub fn effective(base: &BasePolicy, layer: &Layer) -> Effective {
    let rights = &base.settings.lesson;
    Effective {
        mode: if rights.may_allowlist {
            layer.mode
        } else {
            LayerMode::Inherit
        },
        may_allow: rights.may_allow,
        open_categories: layer
            .open_categories
            .iter()
            .filter(|name| rights.may_open_categories.contains(name))
            .cloned()
            .collect(),
        dev_mode: layer.dev_mode && rights.may_dev_mode,
    }
}

/// Path rules in force (5.2.7). Only the browser extension carries them out.
pub fn effective_path_rules(base: &BasePolicy, layer: Option<&Layer>) -> Vec<Rule> {
    let guard = &base.settings.guard;
    // Sites that the teacher opened as a whole.
    let opened = match layer {
        Some(layer) if base.settings.lesson.may_allow != MayAllow::None => {
            DomainSet::new(&layer.allow)
        }
        _ => DomainSet::default(),
    };
    let kept = guard.block.iter().filter(|rule| match rule {
        Rule::Path { domain, .. } => !opened.matches(domain),
        Rule::Domain(_) => false,
    });
    let mut out: Vec<Rule> = Vec::new();
    for rule in guard
        .hard
        .iter()
        .chain(kept)
        .chain(layer.iter().flat_map(|l| &l.block))
    {
        if rule.is_path() && !out.contains(rule) {
            out.push(rule.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use uuid::Uuid;

    fn run(rights: Value, layer: Value) -> Effective {
        let base: BasePolicy = serde_json::from_value(json!({
            "serial": 1, "room_id": Uuid::nil(), "issued_ms": 0, "lesson": rights
        }))
        .unwrap();
        effective(&base, &serde_json::from_value(layer).unwrap())
    }

    #[test]
    fn mode() {
        let wanted = json!({"mode": "allowlist"});
        let of = |may: bool, layer: &Value| run(json!({"may_allowlist": may}), layer.clone()).mode;
        assert_eq!(of(true, &wanted), LayerMode::Allowlist);
        assert_eq!(of(false, &wanted), LayerMode::Inherit);
        assert_eq!(of(true, &json!({})), LayerMode::Inherit);
    }

    #[test]
    fn may_allow() {
        let of = |may: &str| run(json!({"may_allow": may}), json!({"allow": ["a.com"]})).may_allow;
        assert_eq!(of("soft"), MayAllow::Soft);
        assert_eq!(of("none"), MayAllow::None);
    }

    #[test]
    fn open_categories() {
        let got = run(
            json!({"may_open_categories": ["games", "video"]}),
            json!({"open_categories": ["video", "adult"]}),
        );
        assert_eq!(got.open_categories, ["video"]);
    }

    #[test]
    fn path_rules() {
        let of = |guard: Value, may: &str, layer: Option<Value>| -> Vec<String> {
            let base: BasePolicy = serde_json::from_value(json!({
                "serial": 1, "room_id": Uuid::nil(), "issued_ms": 0,
                "guard": guard, "lesson": {"may_allow": may}
            }))
            .unwrap();
            let layer: Option<Layer> = layer.map(|l| serde_json::from_value(l).unwrap());
            let rules = effective_path_rules(&base, layer.as_ref());
            rules.iter().map(Rule::to_string).collect()
        };
        let guard = || json!({"hard": ["a.uz/h", "a.uz"], "block": ["b.uz/x", "c.b.uz/y", "d.uz"]});
        let allow = |rule: &str| Some(json!({"allow": [rule]}));
        let all = ["a.uz/h", "b.uz/x", "c.b.uz/y"];
        assert!(of(json!({}), "soft", None).is_empty());
        assert_eq!(of(guard(), "soft", None), all);
        assert_eq!(of(guard(), "soft", Some(json!({}))), all);
        // An opened site also opens its pages, but never those of `hard`.
        assert_eq!(of(guard(), "soft", allow("b.uz")), ["a.uz/h"]);
        assert_eq!(of(guard(), "soft", allow("c.b.uz")), ["a.uz/h", "b.uz/x"]);
        assert_eq!(of(guard(), "soft", allow("a.uz")), all);
        assert_eq!(of(guard(), "soft", allow("other.uz")), all);
        assert_eq!(of(guard(), "none", allow("b.uz")), all);
        // Rules of the lesson are added, each once.
        let layer = json!({"block": ["e.uz/z", "b.uz/x", "e.uz"], "allow": ["e.uz"]});
        assert_eq!(
            of(guard(), "soft", Some(layer)),
            ["a.uz/h", "b.uz/x", "c.b.uz/y", "e.uz/z"]
        );
    }

    #[test]
    fn dev_mode() {
        let of = |may: bool, on: bool| {
            run(json!({"may_dev_mode": may}), json!({"dev_mode": on})).dev_mode
        };
        assert!(of(true, true));
        assert!(!of(true, false) && !of(false, true) && !of(false, false));
    }
}
