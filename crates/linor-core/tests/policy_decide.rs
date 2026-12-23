//! Table of decisions (F.4). `categories` and `relay` are given only where a case needs them.

use linor_core::lists::{build_fst, CategoryList};
use linor_core::policy::decide::CategoryLists;
use linor_core::policy::{Action, BasePolicy, Engine, Layer};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    base: Value,
    layer: Option<Layer>,
    host: String,
    action: Action,
    reason: Option<String>,
    #[serde(default)]
    categories: BTreeMap<String, Vec<String>>,
    relay: Option<String>,
}

#[test]
fn policy_decide_cases() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("decide_cases.json")).unwrap();
    assert!(cases.len() >= 40, "{}", cases.len());
    let mut by_step: HashMap<char, usize> = HashMap::new();
    for case in &cases {
        let name = &case.name;
        *by_step.entry(name.chars().next().unwrap()).or_default() += 1;
        let mut base = case.base.clone();
        base["serial"] = json!(1);
        base["room_id"] = json!(Uuid::nil());
        base["issued_ms"] = json!(0);
        let base: BasePolicy = serde_json::from_value(base).unwrap();
        assert_eq!(base.validate(), Ok(()), "{name}");
        if let Some(layer) = &case.layer {
            assert_eq!(layer.validate(), Ok(()), "{name}");
        }
        let lists: CategoryLists = case
            .categories
            .iter()
            .map(|(category, hosts)| {
                let bytes = build_fst(hosts.clone()).unwrap();
                (category.clone(), CategoryList::from_bytes(bytes).unwrap())
            })
            .collect();
        let engine =
            Engine::with_categories(&base, case.layer.as_ref(), case.relay.as_deref(), &lists);
        let decision = engine.decide(&case.host);
        assert_eq!(decision.action, case.action, "{name}");
        assert_eq!(decision.reason.as_deref(), case.reason.as_deref(), "{name}");
    }
    for step in '1'..='9' {
        assert!(by_step.get(&step).copied().unwrap_or(0) >= 3, "step {step}");
    }
}
