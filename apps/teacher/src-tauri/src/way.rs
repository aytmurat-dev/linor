//! Which network leads to one computer: the local one first, the internet as a reserve (6.3).
//! Pure rules; `link` does what they say.

use serde::Serialize;
use std::time::Duration;

/// After a failed attempt over the internet.
pub const NET_RETRY: Duration = Duration::from_secs(15);
/// Growth of the pause after every failure in a row.
const LAN_GROWTH: [u32; 4] = [1, 2, 4, 10];
const NET_GROWTH: [u32; 3] = [1, 2, 4];

/// The pause after `failed` failures in a row. `random` spreads the computers of a room, which
/// all fail together, by a fifth to both sides.
pub fn grown(pause: Duration, path: Path, failed: u32, random: u8) -> Duration {
    let steps: &[u32] = if path == Path::Net {
        &NET_GROWTH
    } else {
        &LAN_GROWTH
    };
    let at = usize::try_from(failed.max(1) - 1).unwrap_or(usize::MAX);
    let times = steps[at.min(steps.len() - 1)];
    pause * times * (80 + u32::from(random) * 40 / 255) / 100
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Path {
    #[default]
    None,
    Lan,
    Net,
}

/// What the replies to the discovery say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sight {
    No,
    /// The last reply came before the last failure on the local network, so it proves nothing.
    Old,
    Fresh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Tick {
        sight: Sight,
        /// The room has a relay, and this application can use it.
        relay: bool,
        /// The pauses after the last attempts are over.
        lan_due: bool,
        net_due: bool,
    },
    /// The connection is open and has said `hello`.
    Opened(Path),
    /// An attempt has not succeeded.
    Failed(Path),
    /// The open connection is gone.
    Lost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Open(Path),
    /// Ends the connection, or the attempt, over this network.
    Close(Path),
    /// No attempt over this network until the pause is over.
    Wait(Path, Duration),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Way {
    /// Network of the open connection.
    pub on: Path,
    /// Network of the running attempt.
    pub opening: Path,
    /// The local connection was lost: it gets one more attempt before the internet.
    pub again: bool,
}

/// `retry` is the usual pause between attempts.
pub fn next(way: Way, event: Event, retry: Duration) -> (Way, Vec<Action>) {
    let mut to = way;
    let mut actions = Vec::new();
    match event {
        Event::Tick {
            sight,
            relay,
            lan_due,
            net_due,
        } => {
            // An attempt is not cut because the local network answers: the computer may answer
            // there and still not open a connection. The local one is tried after it.
            if way.opening == Path::Net && !relay {
                actions.push(Action::Close(Path::Net));
                to.opening = Path::None;
            }
            if way.on == Path::Net && !relay {
                actions.push(Action::Close(Path::Net));
                to.on = Path::None;
            }
            if sight == Sight::No && !relay {
                // Switched off.
                to.again = false;
            }
            let want = match (to.on, sight) {
                (Path::Lan, _) => Path::None,
                (_, Sight::Fresh) => Path::Lan,
                (Path::Net, _) => Path::None,
                (Path::None, _) if to.again => Path::Lan,
                (Path::None, _) if relay => Path::Net,
                (Path::None, Sight::Old) => Path::Lan,
                (Path::None, Sight::No) => Path::None,
            };
            let due = match want {
                Path::None => false,
                Path::Lan => lan_due,
                Path::Net => net_due,
            };
            if due && to.opening == Path::None {
                actions.push(Action::Open(want));
                to.opening = want;
            }
        }
        Event::Opened(path) => {
            if way.on != Path::None && way.on != path {
                actions.push(Action::Close(way.on));
            }
            to = Way {
                on: path,
                ..Way::default()
            };
        }
        Event::Failed(path) => {
            to.opening = Path::None;
            if path == Path::Lan {
                actions.push(Action::Wait(Path::Lan, retry));
                if way.again {
                    actions.push(Action::Wait(Path::Net, Duration::ZERO));
                }
                to.again = false;
            } else {
                actions.push(Action::Wait(Path::Net, NET_RETRY));
            }
        }
        Event::Lost => {
            to.on = Path::None;
            to.again = way.on == Path::Lan;
            actions.push(Action::Wait(way.on, retry));
        }
    }
    (to, actions)
}

#[cfg(test)]
mod tests {
    use super::Action::{Close, Open, Wait};
    use super::Event::{Failed, Lost, Opened};
    use super::Path::{Lan, Net, None};
    use super::*;

    const RETRY: Duration = Duration::from_secs(3);

    fn way(on: Path, opening: Path, again: bool) -> Way {
        Way { on, opening, again }
    }

    fn tick(sight: Sight, relay: bool) -> Event {
        Event::Tick {
            sight,
            relay,
            lan_due: true,
            net_due: true,
        }
    }

    #[test]
    fn pauses_grow() {
        let pause = |path, failed| grown(RETRY, path, failed, 128).as_secs();
        assert_eq!([1, 2, 3, 4, 90].map(|n| pause(Lan, n)), [3, 6, 12, 30, 30]);
        assert_eq!([0, 1, 2, 3, 90].map(|n| pause(Net, n)), [3, 3, 6, 12, 12]);
        let one = Duration::from_secs(10);
        assert_eq!(grown(one, Lan, 1, 0), Duration::from_secs(8));
        assert_eq!(grown(one, Lan, 1, 255), Duration::from_secs(12));
        assert_eq!(grown(Duration::ZERO, Net, 5, 9), Duration::ZERO);
    }

    #[test]
    fn transitions() {
        use Sight::{Fresh, No, Old};
        let idle = way(None, None, false);
        let not_yet = |sight| Event::Tick {
            sight,
            relay: true,
            lan_due: false,
            net_due: false,
        };
        let now = Duration::ZERO;
        let table = [
            // Nothing is open.
            (
                idle,
                tick(Fresh, true),
                way(None, Lan, false),
                vec![Open(Lan)],
            ),
            (idle, tick(No, true), way(None, Net, false), vec![Open(Net)]),
            (idle, tick(No, false), idle, vec![]),
            (
                idle,
                tick(Old, true),
                way(None, Net, false),
                vec![Open(Net)],
            ),
            (
                idle,
                tick(Old, false),
                way(None, Lan, false),
                vec![Open(Lan)],
            ),
            (idle, not_yet(Fresh), idle, vec![]),
            (idle, not_yet(No), idle, vec![]),
            // An attempt is running.
            (
                way(None, Lan, false),
                tick(Fresh, true),
                way(None, Lan, false),
                vec![],
            ),
            (
                way(None, Net, false),
                tick(No, true),
                way(None, Net, false),
                vec![],
            ),
            (
                way(None, Net, false),
                tick(Fresh, true),
                way(None, Net, false),
                vec![],
            ),
            (
                way(None, Net, false),
                tick(No, false),
                idle,
                vec![Close(Net)],
            ),
            // Its result.
            (
                way(None, Lan, false),
                Opened(Lan),
                way(Lan, None, false),
                vec![],
            ),
            (
                way(None, Net, false),
                Opened(Net),
                way(Net, None, false),
                vec![],
            ),
            (
                way(None, Lan, false),
                Failed(Lan),
                idle,
                vec![Wait(Lan, RETRY)],
            ),
            (
                way(None, Net, false),
                Failed(Net),
                idle,
                vec![Wait(Net, NET_RETRY)],
            ),
            // Over the internet until the local network appears.
            (
                way(Net, None, false),
                tick(No, true),
                way(Net, None, false),
                vec![],
            ),
            (
                way(Net, None, false),
                tick(Old, true),
                way(Net, None, false),
                vec![],
            ),
            (
                way(Net, None, false),
                tick(Fresh, true),
                way(Net, Lan, false),
                vec![Open(Lan)],
            ),
            (
                way(Net, Lan, false),
                Opened(Lan),
                way(Lan, None, false),
                vec![Close(Net)],
            ),
            (
                way(Net, Lan, false),
                Failed(Lan),
                way(Net, None, false),
                vec![Wait(Lan, RETRY)],
            ),
            (way(Net, None, false), Lost, idle, vec![Wait(Net, RETRY)]),
            (
                way(Net, None, false),
                tick(No, false),
                idle,
                vec![Close(Net)],
            ),
            // The local connection is lost: once more, then the internet.
            (
                way(Lan, None, false),
                tick(No, true),
                way(Lan, None, false),
                vec![],
            ),
            (
                way(Lan, None, false),
                Lost,
                way(None, None, true),
                vec![Wait(Lan, RETRY)],
            ),
            (
                way(None, None, true),
                not_yet(Old),
                way(None, None, true),
                vec![],
            ),
            (
                way(None, None, true),
                tick(No, true),
                way(None, Lan, true),
                vec![Open(Lan)],
            ),
            (
                way(None, Lan, true),
                Failed(Lan),
                idle,
                vec![Wait(Lan, RETRY), Wait(Net, now)],
            ),
            (
                way(None, Lan, true),
                Opened(Lan),
                way(Lan, None, false),
                vec![],
            ),
            (way(None, None, true), tick(No, false), idle, vec![]),
        ];
        for (from, event, to, actions) in table {
            assert_eq!(
                next(from, event, RETRY),
                (to, actions),
                "{from:?} {event:?}"
            );
        }
    }
}
