//! Lesson layer (F.2).

use super::rule::Rule;
use super::{ensure, is_protected, valid_category, valid_exe, InvalidField};
use crate::consts::{LAYER_MAX_RULES, LAYER_MIN_MS, LESSON_LAYER_MAX_MS};
use crate::crypto::Pk;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use ts_rs::TS;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum LayerMode {
    #[default]
    Inherit,
    Allowlist,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct Layer {
    pub mode: LayerMode,
    #[ts(type = "Array<string>")]
    pub allow: Vec<Rule>,
    #[ts(type = "Array<string>")]
    pub block: Vec<Rule>,
    #[ts(type = "number")]
    pub duration_ms: i64,
    pub open_categories: Vec<String>,
    pub block_exe: Vec<String>,
    /// Only `allow_exe` may be in use; Windows and Linor always may.
    pub only_exe: bool,
    pub allow_exe: Vec<String>,
    pub dev_mode: bool,
    pub sticky: bool,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            mode: LayerMode::default(),
            allow: Vec::new(),
            block: Vec::new(),
            duration_ms: LESSON_LAYER_MAX_MS,
            open_categories: Vec::new(),
            block_exe: Vec::new(),
            only_exe: false,
            allow_exe: Vec::new(),
            dev_mode: false,
            sticky: false,
        }
    }
}

impl Layer {
    pub fn validate(&self) -> Result<(), InvalidField> {
        ensure(
            self.allow.len() <= LAYER_MAX_RULES && !self.allow.iter().any(Rule::is_path),
            "allow",
        )?;
        ensure(self.block.len() <= LAYER_MAX_RULES, "block")?;
        ensure(
            (LAYER_MIN_MS..=LESSON_LAYER_MAX_MS).contains(&self.duration_ms),
            "duration_ms",
        )?;
        ensure(
            self.open_categories.iter().all(|name| valid_category(name)),
            "open_categories",
        )?;
        ensure(
            self.block_exe.iter().all(|name| valid_exe(name)),
            "block_exe",
        )?;
        ensure(
            self.allow_exe.iter().all(|name| valid_exe(name)),
            "allow_exe",
        )
    }

    /// The lesson does not allow this program to be in use.
    pub fn is_strange(&self, exe: &str) -> bool {
        let exe = exe.to_lowercase();
        self.only_exe && !self.allow_exe.contains(&exe) && !is_protected(&exe)
    }
}

/// Contents of `state\policy_lesson.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredLayer {
    pub layer: Layer,
    pub owner_pk: Pk,
    pub owner_name: String,
    pub lesson_id: Uuid,
    pub template_id: Option<Uuid>,
    pub applied_ms: i64,
    pub until_ms: i64,
}

impl StoredLayer {
    /// The rest of its time. Never more than the whole of it: the clock may have been ahead
    /// when the layer was applied.
    pub fn left(&self, now_ms: i64) -> Duration {
        let whole = self.until_ms.saturating_sub(self.applied_ms);
        let left = self.until_ms.saturating_sub(now_ms).min(whole);
        Duration::from_millis(u64::try_from(left).unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn a_layer_never_lasts_longer_than_its_time() {
        let stored = StoredLayer {
            layer: Layer::default(),
            owner_pk: crate::crypto::KeyPair::generate().unwrap().public(),
            owner_name: String::new(),
            lesson_id: Uuid::nil(),
            template_id: None,
            applied_ms: 1_000_000,
            until_ms: 1_060_000,
        };
        // The third clock was ahead and has been put right.
        for (now, left) in [(1_010_000, 50_000), (1_070_000, 0), (5_000, 60_000)] {
            assert_eq!(stored.left(now).as_millis(), left);
        }
    }

    fn check(value: Value) -> Result<(), InvalidField> {
        serde_json::from_value::<Layer>(value).unwrap().validate()
    }

    #[test]
    fn defaults_and_limits() {
        let layer: Layer = serde_json::from_value(json!({})).unwrap();
        assert_eq!(layer, Layer::default());
        assert_eq!(layer.duration_ms, LESSON_LAYER_MAX_MS);
        assert_eq!(layer.validate(), Ok(()));

        let many = |n: usize| (0..n).map(|i| format!("d{i}.com")).collect::<Vec<_>>();
        assert_eq!(
            check(json!({"allow": many(500), "block": many(500)})),
            Ok(())
        );
        assert_eq!(
            check(json!({"block": ["youtube.com/shorts"], "duration_ms": 60_000})),
            Ok(())
        );
        for (value, field) in [
            (json!({"allow": many(501)}), "allow"),
            (json!({"allow": ["a.com/b"]}), "allow"),
            (json!({"block": many(501)}), "block"),
            (json!({"duration_ms": 59_999}), "duration_ms"),
            (
                json!({"duration_ms": LESSON_LAYER_MAX_MS + 1}),
                "duration_ms",
            ),
            (json!({"open_categories": ["a b"]}), "open_categories"),
            (json!({"block_exe": ["a"]}), "block_exe"),
            (json!({"block_exe": ["Explorer.exe"]}), "block_exe"),
            (json!({"allow_exe": ["Paint"]}), "allow_exe"),
        ] {
            assert_eq!(check(value), Err(InvalidField(field)));
        }
    }

    #[test]
    fn stored_layer_has_the_documented_shape() {
        let stored = StoredLayer {
            layer: Layer::default(),
            owner_pk: crate::crypto::KeyPair::generate().unwrap().public(),
            owner_name: "Sadikov K.".into(),
            lesson_id: Uuid::nil(),
            template_id: None,
            applied_ms: 1,
            until_ms: 2,
        };
        let value = serde_json::to_value(&stored).unwrap();
        assert_eq!(value["template_id"], Value::Null);
        assert_eq!(value["layer"]["mode"], "inherit");
        assert_eq!(value["until_ms"], 2);
        assert_eq!(
            serde_json::from_value::<StoredLayer>(value).unwrap(),
            stored
        );
    }
}
