//! The decision for one host (F.4).

use super::base::{BasePolicy, CategoryLevel, GuardMode, MayAllow};
use super::effective::effective_path_rules;
use super::layer::{Layer, LayerMode};
use super::matcher::DomainSet;
use super::rule::Rule;
use super::safesearch::SafeSearch;
use crate::consts::SYSTEM_ALLOW;
use crate::lists::CategoryList;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Allow,
    Block,
}

/// `reason` explains a block; an allowed host has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub action: Action,
    pub reason: Option<Cow<'static, str>>,
}

impl Decision {
    const ALLOW: Self = Self {
        action: Action::Allow,
        reason: None,
    };

    fn block(reason: impl Into<Cow<'static, str>>) -> Self {
        Self {
            action: Action::Block,
            reason: Some(reason.into()),
        }
    }
}

/// Domain lists by category name.
pub type CategoryLists = BTreeMap<String, CategoryList>;

struct Lists {
    allow: DomainSet,
    block: DomainSet,
}

impl Lists {
    /// `layer_decision` of F.4: the more specific rule wins, a block wins a tie.
    fn decide(&self, host: &str) -> Option<Action> {
        let labels = |set: &DomainSet| set.best_match(host).map_or(0, |(_, labels)| labels);
        match (labels(&self.allow), labels(&self.block)) {
            (0, 0) => None,
            (allow, block) if block >= allow => Some(Action::Block),
            _ => Some(Action::Allow),
        }
    }
}

struct LessonLists {
    lists: Lists,
    allowlist: bool,
}

/// Rules prepared for fast decisions; a new one is built after every change.
pub struct Engine {
    hard: DomainSet,
    hard_categories: Vec<(String, CategoryList)>,
    system: DomainSet,
    categories: Vec<(String, CategoryList)>,
    base: Lists,
    base_allowlist: bool,
    may_allow: MayAllow,
    lesson: Option<LessonLists>,
    safe_search: SafeSearch,
    paths: Vec<Rule>,
}

impl Engine {
    pub fn build(base: &BasePolicy, layer: Option<&Layer>, relay_host: Option<&str>) -> Self {
        Self::with_categories(base, layer, relay_host, &CategoryLists::new())
    }

    pub fn with_categories(
        base: &BasePolicy,
        layer: Option<&Layer>,
        relay_host: Option<&str>,
        lists: &CategoryLists,
    ) -> Self {
        let (guard, lesson) = (&base.settings.guard, &base.settings.lesson);
        let of_level = |level: CategoryLevel| -> Vec<(String, CategoryList)> {
            guard
                .categories
                .iter()
                .filter(|(_, l)| **l == level)
                .filter_map(|(name, _)| Some((name.clone(), lists.get(name)?.clone())))
                .collect()
        };
        let mut categories = of_level(CategoryLevel::Block);
        if let Some(layer) = layer {
            categories.retain(|(name, _)| {
                !(layer.open_categories.contains(name) && lesson.may_open_categories.contains(name))
            });
        }
        Self {
            hard: DomainSet::new(&guard.hard),
            hard_categories: of_level(CategoryLevel::Hard),
            system: DomainSet::from_names(SYSTEM_ALLOW.iter().copied().chain(relay_host)),
            categories,
            base: Lists {
                allow: DomainSet::new(&guard.allow),
                block: DomainSet::new(&guard.block),
            },
            base_allowlist: guard.mode == GuardMode::Allowlist,
            may_allow: lesson.may_allow,
            lesson: layer.map(|layer| LessonLists {
                lists: Lists {
                    allow: DomainSet::new(&layer.allow),
                    block: DomainSet::new(&layer.block),
                },
                allowlist: layer.mode == LayerMode::Allowlist && lesson.may_allowlist,
            }),
            safe_search: SafeSearch::new(guard.safe_search, guard.youtube),
            paths: effective_path_rules(base, layer),
        }
    }

    /// `host` is in lower case and has no trailing dot.
    pub fn decide(&self, host: &str) -> Decision {
        let category = |lists: &[(String, CategoryList)]| {
            lists
                .iter()
                .find(|(_, list)| list.contains_host(host))
                .map(|(name, _)| name.clone())
        };
        // 1
        if self.hard.matches(host) {
            return Decision::block("hard");
        }
        if let Some(name) = category(&self.hard_categories) {
            return Decision::block(format!("hard_cat:{name}"));
        }
        // 2
        if self.system.matches(host) {
            return Decision::ALLOW;
        }
        // 3-6: `base` is the reason of a block by the base policy.
        let base: Option<Cow<'static, str>> = match self.base.decide(host) {
            Some(Action::Block) => Some("base".into()),
            Some(Action::Allow) => None,
            None => match category(&self.categories) {
                Some(name) => Some(format!("base_cat:{name}").into()),
                None if self.base_allowlist => Some("base_allowlist".into()),
                None => None,
            },
        };
        // 7
        if let Some(lesson) = &self.lesson {
            match lesson.lists.decide(host) {
                Some(Action::Block) => return Decision::block("lesson"),
                Some(Action::Allow) => {
                    return match base {
                        Some(reason) if self.may_allow == MayAllow::None => Decision::block(reason),
                        _ => Decision::ALLOW,
                    }
                }
                None if lesson.allowlist => return Decision::block("lesson_allowlist"),
                None => {}
            }
        }
        // 8, 9
        base.map_or(Decision::ALLOW, Decision::block)
    }

    /// The decision for a page of a browser: the host first, then the path rules (5.2.9).
    pub fn decide_page(&self, host: &str, path: &str) -> Decision {
        let decision = self.decide(host);
        if decision.action == Action::Allow
            && self.paths.iter().any(|rule| rule.matches_page(host, path))
        {
            return Decision::block("path");
        }
        decision
    }

    pub fn path_rules(&self) -> &[Rule] {
        &self.paths
    }

    /// The mode in force: a lesson can only make it stricter.
    pub fn mode(&self) -> GuardMode {
        if self.base_allowlist || self.lesson.as_ref().is_some_and(|l| l.allowlist) {
            GuardMode::Allowlist
        } else {
            GuardMode::Blocklist
        }
    }

    /// Host whose addresses replace those of `host` (step 6 of the DNS answer).
    pub fn safe_search_target(&self, host: &str) -> Option<&'static str> {
        self.safe_search.target(host)
    }
}
