//! Lesson ownership of one computer (1.4.5). Kept in memory only.

use linor_core::crypto::Pk;
use linor_core::proto::LessonState;
use std::time::{Duration, Instant};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lesson {
    pub lesson_id: Uuid,
    pub owner_pk: Pk,
    pub owner_name: String,
    pub until: Instant,
    pub class: Option<String>,
}

impl Lesson {
    pub fn expired(&self, now: Instant) -> bool {
        now >= self.until
    }

    /// Wire form; the remaining time is converted to wall-clock time.
    pub fn to_state(&self, now: Instant, now_ms: i64) -> LessonState {
        let left = self.until.saturating_duration_since(now);
        LessonState {
            lesson_id: self.lesson_id,
            owner_pk: self.owner_pk.clone(),
            owner_name: self.owner_name.clone(),
            until_ms: now_ms.saturating_add(i64::try_from(left.as_millis()).unwrap_or(i64::MAX)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    Release,
    Expired,
    Takeover,
}

impl EndReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Expired => "expired",
            Self::Takeover => "takeover",
        }
    }
}

/// What a claim does to the current lesson.
#[derive(Debug, PartialEq, Eq)]
pub enum Claim {
    /// No lesson: create one.
    New,
    /// The caller already owns the lesson: replace its id and extend it.
    Replace,
    /// An admin takes the room from another owner.
    Takeover,
    /// Somebody else owns the lesson.
    Busy,
}

/// `current` must not be expired.
pub fn decide_claim(current: Option<&Lesson>, caller: &Pk, force: bool, admin: bool) -> Claim {
    match current {
        None => Claim::New,
        Some(l) if l.owner_pk == *caller => Claim::Replace,
        Some(_) if force && admin => Claim::Takeover,
        Some(_) => Claim::Busy,
    }
}

pub fn deadline(now: Instant, ttl: Duration) -> Instant {
    now + ttl
}

#[cfg(test)]
mod tests {
    use super::*;
    use linor_core::crypto::KeyPair;

    #[test]
    fn claim_rules() {
        let a = KeyPair::generate().unwrap().public();
        let b = KeyPair::generate().unwrap().public();
        let now = Instant::now();
        let lesson = Lesson {
            lesson_id: Uuid::new_v4(),
            owner_pk: a.clone(),
            owner_name: "A".into(),
            until: deadline(now, Duration::from_secs(1)),
            class: None,
        };
        assert_eq!(decide_claim(None, &a, false, false), Claim::New);
        assert_eq!(
            decide_claim(Some(&lesson), &a, false, false),
            Claim::Replace
        );
        assert_eq!(decide_claim(Some(&lesson), &b, false, true), Claim::Busy);
        assert_eq!(decide_claim(Some(&lesson), &b, true, false), Claim::Busy);
        assert_eq!(decide_claim(Some(&lesson), &b, true, true), Claim::Takeover);
        assert!(!lesson.expired(now));
        assert!(lesson.expired(now + Duration::from_secs(1)));
        assert_eq!(lesson.to_state(now, 1000).until_ms, 2000);
    }
}
