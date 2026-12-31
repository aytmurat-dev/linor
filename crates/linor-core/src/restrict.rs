//! Restrictions of Windows for students (Phase 11): which registry values they need, and how
//! the values from before come back.

use crate::consts::{PUBLIC_DIR, REG_POLICY_SYSTEM, SETTINGS_PAGES};
use crate::policy::base::WindowsPolicy;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Data {
    Dword(u32),
    Text(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// In the registry of the student and not of the computer.
    pub user: bool,
    pub key: &'static str,
    pub name: &'static str,
}

const EXPLORER: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer";
const DESKTOP: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\ActiveDesktop";
const STORE: &str = r"SOFTWARE\Policies\Microsoft\WindowsStore";

const fn student(key: &'static str, name: &'static str) -> Place {
    Place {
        user: true,
        key,
        name,
    }
}

const NO_WALLPAPER: Place = student(DESKTOP, "NoChangingWallPaper");
const NO_THEMES: Place = student(EXPLORER, "NoThemesTab");
const WALLPAPER: Place = student(REG_POLICY_SYSTEM, "Wallpaper");
const WALLPAPER_STYLE: Place = student(REG_POLICY_SYSTEM, "WallpaperStyle");
const PAGES: Place = student(EXPLORER, "SettingsPageVisibility");
/// With no list beside it: no page of the old control panel is shown.
const NO_PANEL: Place = student(EXPLORER, "RestrictCpl");
const NO_PASSWORD: Place = student(REG_POLICY_SYSTEM, "DisableChangePassword");
const NO_STORE: Place = student(STORE, "RemoveWindowsStore");
/// 0: a request for the rights of an administrator is refused without a question. It matters
/// to ordinary users only.
const CONSENT: Place = Place {
    user: false,
    key: REG_POLICY_SYSTEM,
    name: "ConsentPromptBehaviorUser",
};

/// Everything that a restriction may set.
const ALL: [Place; 9] = [
    NO_WALLPAPER,
    NO_THEMES,
    WALLPAPER,
    WALLPAPER_STYLE,
    PAGES,
    NO_PANEL,
    NO_PASSWORD,
    NO_STORE,
    CONSENT,
];

/// Who is logged on to Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveUser {
    pub sid: String,
    /// Also while User Account Control keeps these rights back.
    pub admin: bool,
}

/// The picture of the room: its file, and how it fills the screen in the words of Windows.
#[derive(Debug, Clone, Copy)]
pub struct Picture<'a> {
    pub path: &'a str,
    pub style: &'static str,
}

pub type Wanted = Vec<(Place, Data)>;

pub fn wanted(policy: &WindowsPolicy, picture: Option<Picture>) -> Wanted {
    let one = Data::Dword(1);
    let mut list = Vec::new();
    if policy.wallpaper_locked {
        list.push((NO_WALLPAPER, one.clone()));
        list.push((NO_THEMES, one.clone()));
        if let Some(picture) = picture {
            list.push((WALLPAPER, Data::Text(picture.path.into())));
            list.push((WALLPAPER_STYLE, Data::Text(picture.style.into())));
        }
    }
    if policy.settings_limited {
        let pages = format!("showonly:{}", SETTINGS_PAGES.join(";"));
        list.push((PAGES, Data::Text(pages)));
        list.push((NO_PANEL, one.clone()));
    }
    if policy.password_locked {
        list.push((NO_PASSWORD, one.clone()));
    }
    if policy.store_off {
        list.push((NO_STORE, one));
    }
    if policy.installs_locked {
        list.push((CONSENT, Data::Dword(0)));
    }
    list
}

/// Nobody has decided this value: it is missing, off, or as Windows comes.
fn is_free(place: &Place, now: Option<&Data>) -> bool {
    match now {
        None => true,
        Some(Data::Dword(value)) if *place == CONSENT => matches!(value, 1 | 3),
        Some(Data::Dword(value)) => *value == 0,
        // A frozen computer may have an older picture of Linor in its registry.
        Some(Data::Text(path)) if *place == WALLPAPER => {
            path.contains(&format!("\\{PUBLIC_DIR}\\"))
        }
        Some(Data::Text(_)) => *place == WALLPAPER_STYLE,
    }
}

/// `user`: SID of the student; without it the value is in the registry of the computer.
pub trait Registry {
    type Error;
    fn get(&self, user: Option<&str>, place: &Place) -> Result<Option<Data>, Self::Error>;
    /// `None` deletes the value.
    fn set(
        &mut self,
        user: Option<&str>,
        place: &Place,
        data: Option<&Data>,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Change {
    before: Option<Data>,
    set: Data,
}

/// What Linor has set. An entry stays after its restriction is off: a frozen computer forgets
/// the registry with every restart, but not this file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Changes(BTreeMap<String, BTreeMap<String, Change>>);

/// Name of the computer among the users.
const COMPUTER: &str = "";

impl Changes {
    fn id(place: &Place) -> String {
        format!("{}\\{}", place.key, place.name)
    }

    /// Sets what is wanted and gives back what is not wanted any more, for the computer and for
    /// this student. `save` runs before a change of the registry. Returns whether somebody else,
    /// such as the group policy of the school, has decided a wanted value: that one stays.
    pub fn apply<R: Registry>(
        &mut self,
        registry: &mut R,
        user: Option<&str>,
        wanted: &Wanted,
        mut save: impl FnMut(&Self) -> Result<(), R::Error>,
    ) -> Result<bool, R::Error> {
        let mut foreign = false;
        for place in &ALL {
            let who = if place.user { user } else { None };
            if place.user && who.is_none() {
                continue;
            }
            let owner = who.unwrap_or(COMPUTER);
            let now = registry.get(who, place)?;
            let old = self.0.get(owner).and_then(|o| o.get(&Self::id(place)));
            let ours = old.filter(|c| now.as_ref() == Some(&c.set));
            match wanted.iter().find(|(p, _)| p == place) {
                Some((_, data)) if now.as_ref() == Some(data) => {}
                Some((_, data)) => {
                    if ours.is_none() && !is_free(place, now.as_ref()) {
                        foreign = true;
                        continue;
                    }
                    let before = ours.map_or(now.clone(), |c| c.before.clone());
                    let set = data.clone();
                    let own = self.0.entry(owner.to_owned()).or_default();
                    own.insert(Self::id(place), Change { before, set });
                    save(self)?;
                    registry.set(who, place, Some(data))?;
                }
                None => {
                    if let Some(change) = ours {
                        registry.set(who, place, change.before.as_ref())?;
                    }
                }
            }
        }
        Ok(foreign)
    }

    /// Whose registry has been changed.
    pub fn users(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str).filter(|u| *u != COMPUTER)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;

    #[derive(Default)]
    struct Fake(BTreeMap<(String, String), Data>);

    fn at(user: Option<&str>, place: &Place) -> (String, String) {
        (user.unwrap_or("").to_owned(), Changes::id(place))
    }

    impl Registry for Fake {
        type Error = Infallible;
        fn get(&self, user: Option<&str>, place: &Place) -> Result<Option<Data>, Infallible> {
            Ok(self.0.get(&at(user, place)).cloned())
        }
        fn set(
            &mut self,
            user: Option<&str>,
            place: &Place,
            data: Option<&Data>,
        ) -> Result<(), Infallible> {
            match data {
                Some(data) => self.0.insert(at(user, place), data.clone()),
                None => self.0.remove(&at(user, place)),
            };
            Ok(())
        }
    }

    fn everything() -> WindowsPolicy {
        WindowsPolicy {
            wallpaper_locked: true,
            settings_limited: true,
            password_locked: true,
            store_off: true,
            installs_locked: true,
        }
    }

    fn picture(path: &str) -> Option<Picture<'_>> {
        Some(Picture { path, style: "10" })
    }

    fn run(changes: &mut Changes, fake: &mut Fake, user: Option<&str>, wanted: &Wanted) -> bool {
        changes.apply(fake, user, wanted, |_| Ok(())).unwrap()
    }

    #[test]
    fn one_switch_does_not_touch_the_others() {
        assert!(wanted(&WindowsPolicy::default(), picture("x")).is_empty());
        let on = |change: fn(&mut WindowsPolicy)| {
            let mut policy = WindowsPolicy::default();
            change(&mut policy);
            let list = wanted(&policy, picture("x"));
            list.iter().map(|(p, _)| p.name).collect::<Vec<_>>()
        };
        assert_eq!(
            on(|p| p.wallpaper_locked = true),
            [
                "NoChangingWallPaper",
                "NoThemesTab",
                "Wallpaper",
                "WallpaperStyle"
            ]
        );
        assert_eq!(
            on(|p| p.settings_limited = true),
            ["SettingsPageVisibility", "RestrictCpl"]
        );
        assert_eq!(on(|p| p.password_locked = true), ["DisableChangePassword"]);
        assert_eq!(on(|p| p.store_off = true), ["RemoveWindowsStore"]);
        assert_eq!(
            on(|p| p.installs_locked = true),
            ["ConsentPromptBehaviorUser"]
        );
        let all = wanted(&everything(), picture("x"));
        assert!(all.iter().all(|(p, _)| ALL.contains(p)) && all.len() == ALL.len());
        // The network, the accounts and the time must not be among the pages.
        assert!(!SETTINGS_PAGES.iter().any(|p| p.starts_with("network")));
    }

    #[test]
    fn values_come_back_for_every_user() {
        let (mut changes, mut fake) = (Changes::default(), Fake::default());
        fake.set(None, &CONSENT, Some(&Data::Dword(3))).unwrap();
        fake.set(Some("A"), &NO_STORE, Some(&Data::Dword(0)))
            .unwrap();
        let before = fake.0.clone();
        let all = wanted(&everything(), picture(r"C:\x\public\1.jpg"));
        assert!(!run(&mut changes, &mut fake, Some("A"), &all));
        assert_eq!(fake.0.len(), ALL.len());
        assert!(!run(&mut changes, &mut fake, Some("B"), &all));
        assert_eq!(changes.users().collect::<Vec<_>>(), ["A", "B"]);
        // The next picture, and then nothing is wanted.
        let next = wanted(&everything(), picture(r"C:\x\public\2.jpg"));
        assert!(!run(&mut changes, &mut fake, Some("A"), &next));
        let nothing = Vec::new();
        run(&mut changes, &mut fake, Some("A"), &nothing);
        run(&mut changes, &mut fake, Some("B"), &nothing);
        assert_eq!(fake.0, before);

        // The registry of a frozen computer still has the old values.
        let stored: Changes =
            serde_json::from_str(&serde_json::to_string(&changes).unwrap()).unwrap();
        assert_eq!(stored, changes);
        fake.set(Some("A"), &NO_PASSWORD, Some(&Data::Dword(1)))
            .unwrap();
        run(&mut changes, &mut fake, Some("A"), &nothing);
        assert_eq!(fake.0, before);
    }

    #[test]
    fn values_of_the_school_stay() {
        let (mut changes, mut fake) = (Changes::default(), Fake::default());
        let hide = Data::Text("hide:windowsupdate".into());
        fake.set(Some("A"), &PAGES, Some(&hide)).unwrap();
        fake.set(None, &CONSENT, Some(&Data::Dword(0))).unwrap();
        let mut saves = 0;
        let all = wanted(&everything(), None);
        let foreign = changes.apply(&mut fake, Some("A"), &all, |_| {
            saves += 1;
            Ok(())
        });
        assert!(foreign.unwrap());
        // No picture, one value of the school, and one that was already right.
        assert_eq!(saves, ALL.len() - 4);
        assert_eq!(fake.get(Some("A"), &PAGES).unwrap(), Some(hide.clone()));
        run(&mut changes, &mut fake, Some("A"), &Vec::new());
        assert_eq!(fake.get(Some("A"), &PAGES).unwrap(), Some(hide));
        assert_eq!(fake.get(None, &CONSENT).unwrap(), Some(Data::Dword(0)));
        // Without a student only the computer is looked at.
        let mut empty = Fake::default();
        run(&mut Changes::default(), &mut empty, None, &all);
        assert_eq!(empty.0.len(), 1);
    }
}
