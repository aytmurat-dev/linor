//! A demonstration over the internet: one stream goes to one computer of the room, and that
//! computer passes it on over the local network (6.6.6, 6.6.7).

use crate::app::App;
use crate::engine::State;
use crate::error::{AppError, Result};
use crate::screens::lock;
use crate::way::Path;
use linor_core::consts::GRANT_MS;
use linor_core::crypto::Pk;
use linor_core::doc::{sign_doc, DocKind, GrantDoc};
use linor_core::proto::{DemoArgs, RelayStartArgs, RelayStartData, StatusData};
use linor_core::time::now_ms;
use linor_net::rpc::{RpcClient, RpcError};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The distributor looks for the others and connects to them before it answers.
const START_LIMIT: Duration = Duration::from_secs(15);
const STOP_LIMIT: Duration = Duration::from_secs(3);
/// The streams of their own end in this time before a new choice.
const END_LIMIT: Duration = Duration::from_secs(10);
/// So many new computers on the internet are worth a new choice.
const CROWD: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Way {
    /// Every computer gets its own stream.
    #[default]
    Direct,
    /// Computers on the internet wait.
    Choosing,
    Through {
        distributor: Pk,
        others: HashSet<Pk>,
    },
}

/// How the pictures of one demonstration travel.
#[derive(Debug, Default)]
pub struct Share {
    demo_id: Uuid,
    way: Way,
    /// Computers that have got a stream of their own. They keep it: `demo.stop` would come
    /// between the messages of a distributor.
    direct: HashSet<Pk>,
    /// While choosing: these streams end first, because everybody takes part.
    anew: bool,
    /// Computers on the internet that took part in the last choice. The ones that it could not
    /// help, for example at home, must not cause another one.
    tried: HashSet<Pk>,
}

impl Share {
    pub fn new(demo_id: Uuid, on_internet: usize) -> Self {
        Self {
            demo_id,
            way: if on_internet >= 2 {
                Way::Choosing
            } else {
                Way::Direct
            },
            ..Self::default()
        }
    }

    /// Too many computers have come over the internet after the last choice.
    fn is_crowded(&self, on_internet: impl Iterator<Item = Pk>) -> bool {
        let new = on_internet.filter(|pk| !self.tried.contains(pk));
        self.way != Way::Choosing && new.take(CROWD).count() == CROWD
    }

    /// This computer gets its pictures from another one.
    pub fn covers(&self, pk: &Pk) -> bool {
        matches!(&self.way, Way::Through { others, .. } if others.contains(pk))
    }

    /// It says itself that it shows the pictures: the word of the distributor is not enough.
    pub fn shows(&self, pk: &Pk, demo: Option<Uuid>) -> bool {
        self.covers(pk) && demo == Some(self.demo_id)
    }

    /// The stream to this computer goes on to others, so its tiles are sealed.
    pub fn seals(&self, pk: &Pk) -> bool {
        matches!(&self.way, Way::Through { distributor, .. } if distributor == pk)
    }

    /// This computer gets a stream from here now.
    pub fn allows(&self, pk: &Pk, path: Path) -> bool {
        match &self.way {
            Way::Choosing if self.anew => path != Path::Net,
            _ if self.direct.contains(pk) => true,
            Way::Choosing => path != Path::Net,
            _ => !self.covers(pk),
        }
    }

    pub fn started(&mut self, pk: &Pk) {
        if !self.seals(pk) {
            self.direct.insert(pk.clone());
        }
    }

    pub fn ended(&mut self, pk: &Pk) {
        self.direct.remove(pk);
    }
}

/// Computers of this demonstration that are connected over the internet.
pub fn on_internet(state: &State, demo_id: Uuid) -> Vec<(Pk, RpcClient)> {
    let Some(lesson) = &state.lesson else {
        return Vec::new();
    };
    let Some(demo) = lesson.desired.demo.as_ref() else {
        return Vec::new();
    };
    if demo.demo_id != demo_id {
        return Vec::new();
    }
    let links = state.links.iter();
    links
        .filter(|(pk, l)| {
            l.path() == Path::Net && demo.is_for(pk) && state.owns(pk, lesson.lesson_id)
        })
        .filter_map(|(pk, l)| Some((pk.clone(), l.rpc.clone()?)))
        .collect()
}

fn set(app: &App, demo_id: Uuid, way: Way) {
    let mut share = lock(&app.demo.share);
    // A newer demonstration has its own.
    if share.demo_id == demo_id {
        share.anew = false;
        share.way = way;
    }
    drop(share);
    app.engine.changed.send_replace(());
}

/// Everybody chooses again.
fn set_anew(app: &App, demo_id: Uuid) {
    let mut share = lock(&app.demo.share);
    if share.demo_id == demo_id {
        share.anew = true;
        share.way = Way::Choosing;
    }
    drop(share);
    app.engine.changed.send_replace(());
}

/// The demonstration that sends too many streams over the internet.
fn crowded(app: &App) -> Option<Uuid> {
    let state = app.engine.state();
    let share = lock(&app.demo.share);
    let list = on_internet(&state, share.demo_id).into_iter();
    share
        .is_crowded(list.map(|(pk, _)| pk))
        .then_some(share.demo_id)
}

/// Waits until a demonstration is crowded for some time: computers come one after another.
async fn crowd(app: &App) -> Uuid {
    loop {
        app.engine.until(|| crowded(app).is_some()).await;
        tokio::time::sleep(app.engine.timing.settle).await;
        if let Some(demo_id) = crowded(app) {
            return demo_id;
        }
    }
}

/// Stops an old distributor. It passes the pictures on until it hears this, also when only its
/// connection to the teacher was lost, and would take the students from the next one.
pub async fn quiet(app: &App, pk: &Pk, rpc: &RpcClient) {
    let Some(demo_id) = lock(&app.demo.stale).get(pk).copied() else {
        return;
    };
    let rpc = rpc.clone().with_timeout(STOP_LIMIT);
    match rpc.call::<Value>("relay.stop", &DemoArgs { demo_id }).await {
        Ok(_) | Err(RpcError::Remote { .. }) => {
            lock(&app.demo.stale).remove(pk);
        }
        // Asked again when it is connected again.
        Err(e) => tracing::info!(agent = %pk, "relay.stop: {e}"),
    }
}

/// The demonstration that waits for a distributor.
fn choosing(app: &App) -> Option<Uuid> {
    let share = lock(&app.demo.share);
    (share.way == Way::Choosing).then_some(share.demo_id)
}

/// Time of the answer to `status.get`. An older program does not know the seals.
async fn speed(rpc: &RpcClient) -> Option<Duration> {
    let start = Instant::now();
    let answer = rpc.call::<StatusData>("status.get", &json!({})).await;
    answer.ok()?.sealed_demo.then(|| start.elapsed())
}

async fn give(
    app: &App,
    demo_id: Uuid,
    distributor: &Pk,
    rpc: &RpcClient,
    targets: Vec<Pk>,
) -> Result<HashSet<Pk>> {
    let not_configured = || AppError::new("not_configured");
    let permit = app.db.my_permit()?.ok_or_else(not_configured)?;
    let selected = app.engine.state().selected;
    let grant = GrantDoc {
        demo_id,
        room_id: selected.ok_or_else(|| AppError::new("no_lesson"))?,
        distributor_pk: distributor.clone(),
        not_after_ms: now_ms() + GRANT_MS,
    };
    let args = RelayStartArgs {
        demo_id,
        targets: targets.clone(),
        grant: sign_doc(DocKind::Grant, &grant, &app.teacher, Some(permit))?,
    };
    let rpc = rpc.clone().with_timeout(START_LIMIT);
    let answer: RelayStartData = rpc.call("relay.start", &args).await?;
    tracing::info!(agent = %distributor, connected = answer.connected.len(),
        failed = answer.failed.len(), "distributor");
    // It names only computers that it was asked for.
    let connected = answer.connected.into_iter();
    Ok(connected.filter(|pk| targets.contains(pk)).collect())
}

/// Finds a distributor, the fastest computer first.
async fn choose(app: &App, demo_id: Uuid) -> Option<(Pk, RpcClient)> {
    let ended = app.engine.until(|| {
        let list = on_internet(&app.engine.state(), demo_id);
        let share = lock(&app.demo.share);
        !share.anew || list.iter().all(|(pk, _)| !share.direct.contains(pk))
    });
    let _ = tokio::time::timeout(END_LIMIT, ended).await;
    let mut list = on_internet(&app.engine.state(), demo_id);
    {
        let mut share = lock(&app.demo.share);
        share.tried = list.iter().map(|(pk, _)| pk.clone()).collect();
        let stale = lock(&app.demo.stale);
        list.retain(|(pk, _)| !share.direct.contains(pk) && !stale.contains_key(pk));
    }
    let speeds = futures_util::future::join_all(list.iter().map(|(_, rpc)| speed(rpc))).await;
    let mut ready: Vec<_> = speeds
        .into_iter()
        .zip(list)
        .filter_map(|(speed, pc)| Some((speed?, pc)))
        .collect();
    ready.sort_by_key(|(speed, _)| *speed);
    let ready: Vec<(Pk, RpcClient)> = ready.into_iter().map(|(_, pc)| pc).collect();
    if ready.len() >= 2 {
        for (pk, rpc) in &ready {
            let others = ready.iter().map(|(other, _)| other);
            let others = others.filter(|other| *other != pk).cloned().collect();
            match give(app, demo_id, pk, rpc, others).await {
                Ok(others) => {
                    let distributor = pk.clone();
                    set(
                        app,
                        demo_id,
                        Way::Through {
                            distributor,
                            others,
                        },
                    );
                    return Some((pk.clone(), rpc.clone()));
                }
                Err(e) => {
                    tracing::info!(agent = %pk, "not a distributor: {e}");
                    if e.is_network() {
                        // It may have started all the same.
                        lock(&app.demo.stale).insert(pk.clone(), demo_id);
                        quiet(app, pk, rpc).await;
                    }
                }
            }
        }
    }
    set(app, demo_id, Way::Direct);
    None
}

/// Finds a distributor for every demonstration that needs one, and another one when it is lost.
pub async fn share_loop(app: Arc<App>) {
    loop {
        tokio::select! {
            () = app.engine.until(|| choosing(&app).is_some()) => {}
            demo_id = crowd(&app) => set_anew(&app, demo_id),
        }
        let Some(demo_id) = choosing(&app) else {
            continue;
        };
        let Some((pk, rpc)) = choose(&app, demo_id).await else {
            continue;
        };
        let works = || {
            let list = on_internet(&app.engine.state(), demo_id);
            list.iter().any(|(p, _)| *p == pk)
        };
        let anew = tokio::select! {
            () = app.engine.until(|| !works()) => false,
            _ = crowd(&app) => true,
        };
        // It may be here still: the demonstration is over, or it is on the local network now.
        lock(&app.demo.stale).insert(pk.clone(), demo_id);
        quiet(&app, &pk, &rpc).await;
        let over = {
            let state = app.engine.state();
            let demo = state.lesson.as_ref().and_then(|l| l.desired.demo.as_ref());
            demo.is_none_or(|d| d.demo_id != demo_id)
        };
        match (over, anew) {
            (true, _) => set(&app, demo_id, Way::Direct),
            (false, true) => set_anew(&app, demo_id),
            (false, false) => set(&app, demo_id, Way::Choosing),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linor_core::crypto::KeyPair;

    #[test]
    fn who_gets_a_stream() {
        let pk = |n| KeyPair::from_seed(&[n; 32]).public();
        let mut share = Share::new(Uuid::nil(), 1);
        assert!(share.allows(&pk(1), Path::Net));
        share = Share::new(Uuid::nil(), 2);
        assert!(!share.allows(&pk(1), Path::Net) && share.allows(&pk(1), Path::Lan));
        share.way = Way::Through {
            distributor: pk(1),
            others: HashSet::from([pk(2)]),
        };
        // The third one was not found by the distributor.
        let allowed = [1, 2, 3].map(|n| share.allows(&pk(n), Path::Net));
        assert_eq!(allowed, [true, false, true]);
        assert!(share.covers(&pk(2)) && !share.covers(&pk(3)));
        share.started(&pk(1));
        share.started(&pk(3));
        // The distributor is lost: only the direct stream goes on.
        share.way = Way::Choosing;
        let allowed = [1, 2, 3].map(|n| share.allows(&pk(n), Path::Net));
        assert_eq!(allowed, [false, false, true]);
        // Everybody chooses again.
        share.anew = true;
        assert!(!share.allows(&pk(3), Path::Net) && share.allows(&pk(3), Path::Lan));
        share.anew = false;
        share.ended(&pk(3));
        assert!(!share.allows(&pk(3), Path::Net));
    }

    #[test]
    fn a_crowd_chooses_again() {
        let pk = |n| KeyPair::from_seed(&[n; 32]).public();
        let mut share = Share::new(Uuid::nil(), 1);
        let crowded = |share: &Share, list: &[u8]| share.is_crowded(list.iter().map(|n| pk(*n)));
        assert!(!crowded(&share, &[1]) && crowded(&share, &[1, 2]));
        // These are at home and nobody can help them.
        share.tried = HashSet::from([pk(1), pk(2)]);
        assert!(!crowded(&share, &[1, 2, 3]) && crowded(&share, &[1, 2, 3, 4]));
        share.way = Way::Choosing;
        assert!(!crowded(&share, &[1, 2, 3, 4]));
    }
}
