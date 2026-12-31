//! The restrictions of Windows in the real registry (Phase 11).

use crate::error::{Result, WinError};
use crate::registry;
use linor_core::restrict::{Changes, Data, Place, Registry, Wanted};
use linor_core::state::{atomic_write, read_json_opt};
use std::path::Path;

struct Real;

impl Registry for Real {
    type Error = WinError;

    fn get(&self, user: Option<&str>, place: &Place) -> Result<Option<Data>> {
        let Place { key, name, .. } = *place;
        // Asking for the wrong type is an error of Windows, so the other one is tried then.
        let dword = match user {
            Some(sid) => registry::user_dword(sid, key, name),
            None => registry::get_dword(key, name),
        };
        if let Ok(value) = dword {
            return Ok(value.map(Data::Dword));
        }
        let text = match user {
            Some(sid) => registry::user_string(sid, key, name),
            None => registry::get_string(key, name),
        };
        Ok(text?.map(Data::Text))
    }

    fn set(&mut self, user: Option<&str>, place: &Place, data: Option<&Data>) -> Result<()> {
        let Place { key, name, .. } = *place;
        match (user, data) {
            (Some(sid), Some(Data::Dword(v))) => registry::set_user_dword(sid, key, name, *v),
            (Some(sid), Some(Data::Text(v))) => registry::set_user_string(sid, key, name, v),
            (Some(sid), None) => registry::delete_user_value(sid, key, name),
            (None, Some(Data::Dword(v))) => registry::set_dword(key, name, *v),
            (None, Some(Data::Text(v))) => registry::set_string(key, name, v),
            (None, None) => registry::delete_value(key, name),
        }
    }
}

fn load(file: &Path) -> Result<Changes> {
    let changes = read_json_opt(file).map_err(|e| WinError::Other(e.to_string()))?;
    Ok(changes.unwrap_or_default())
}

/// `user`: SID of the student who is logged on. `file` keeps the values from before. Returns
/// whether the group policy of the school has decided a wanted value.
pub fn apply(file: &Path, user: Option<&str>, wanted: &Wanted) -> Result<bool> {
    load(file)?.apply(&mut Real, user, wanted, |changes| {
        let bytes = serde_json::to_vec(changes).map_err(|e| WinError::Other(e.to_string()))?;
        atomic_write(file, &bytes).map_err(|e| WinError::Other(e.to_string()))
    })
}

/// Gives everybody the values from before, also users who are not logged on.
pub fn restore(file: &Path) -> Result<()> {
    let mut changes = load(file)?;
    let users: Vec<String> = changes.users().map(str::to_owned).collect();
    let loaded = registry::logged_on_users()?;
    let (nothing, mut result) = (Wanted::new(), Ok(()));
    for user in std::iter::once(None).chain(users.iter().map(Some)) {
        let mut one = || -> Result<()> {
            let _guard = match user {
                Some(sid) if !loaded.contains(sid) => match registry::load_user(sid)? {
                    Some(guard) => Some(guard),
                    // The account is gone, and its registry with it.
                    None => return Ok(()),
                },
                _ => None,
            };
            let sid = user.map(String::as_str);
            changes.apply(&mut Real, sid, &nothing, |_| Ok(()))?;
            Ok(())
        };
        if let Err(e) = one() {
            result = Err(e);
        }
    }
    result
}
