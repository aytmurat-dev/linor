//! Policy engine (F.1-F.4): rules, the base policy, the lesson layer and the decision.

pub mod base;
pub mod decide;
pub mod effective;
pub mod layer;
pub mod matcher;
pub mod rule;
pub mod safesearch;

use crate::consts::PROTECTED_EXE;
use crate::files::valid_name;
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

/// The name of a program that Windows or Linor needs, in small letters. A student may give
/// any file such a name, so the place of the file decides as well (`linor-win`).
pub fn is_protected(name: &str) -> bool {
    name.starts_with("linor-") || PROTECTED_EXE.contains(&name)
}

/// File name of a program in small letters (5.6.3).
pub fn valid_exe(name: &str) -> bool {
    valid_name(name)
        && name.len() > ".exe".len()
        && name.ends_with(".exe")
        && *name == name.to_lowercase()
}
