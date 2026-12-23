//! Policy engine (F.1-F.4): rules, the base policy, the lesson layer and the decision.

pub mod base;
pub mod decide;
pub mod effective;
pub mod layer;
pub mod matcher;
pub mod rule;
pub mod safesearch;

use crate::consts::PROTECTED_EXE;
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
pub fn valid_category(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_'))
}

/// A program that Windows or Linor needs; the name is in small letters.
pub fn is_protected(name: &str) -> bool {
    name.starts_with("linor-") || PROTECTED_EXE.contains(&name)
}

/// `^[a-z0-9._-]{1,64}\.exe$`, and not a program that Windows or Linor needs (5.6.3).
pub fn valid_exe(name: &str) -> bool {
    if is_protected(name) {
        return false;
    }
    name.strip_suffix(".exe").is_some_and(|stem| {
        (1..=64).contains(&stem.len())
            && stem
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-'))
    })
}
