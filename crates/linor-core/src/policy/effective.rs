//! The part of a lesson layer that the base policy lets through (2.5.2).

use super::base::{BasePolicy, MayAllow};
use super::layer::{Layer, LayerMode};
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
    fn dev_mode() {
        let of = |may: bool, on: bool| {
            run(json!({"may_dev_mode": may}), json!({"dev_mode": on})).dev_mode
        };
        assert!(of(true, true));
        assert!(!of(true, false) && !of(false, true) && !of(false, false));
    }
}
