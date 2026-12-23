//! Policy engine (F.1-F.4): rules, the base policy, the lesson layer and the decision.

pub mod base;
pub mod decide;
pub mod effective;
pub mod layer;
pub mod matcher;
pub mod rule;
pub mod safesearch;

pub use base::BasePolicy;
pub use decide::{Action, Decision, Engine};
pub use effective::{effective, effective_path_rules, Effective};
pub use layer::{Layer, StoredLayer};
pub use matcher::DomainSet;
pub use rule::{normalize_rule, Rule, RuleError};

/// Name of the first field that breaks a rule of F.1 or F.2.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid field: {0}")]
pub struct InvalidField(pub &'static str);

fn ensure(ok: bool, field: &'static str) -> Result<(), InvalidField> {
    if ok {
        Ok(())
    } else {
        Err(InvalidField(field))
    }
}

/// `^[a-z0-9_]{1,32}$`
fn valid_category(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_'))
}

/// `^[a-z0-9._-]{1,64}\.exe$`
fn valid_exe(name: &str) -> bool {
    name.strip_suffix(".exe").is_some_and(|stem| {
        (1..=64).contains(&stem.len())
            && stem
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-'))
    })
}
