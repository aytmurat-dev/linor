//! The way over the internet with real agent cores; the relay is replaced by loopback
//! addresses (6.2, 6.3, 6.6).

use crate::demo::tests::fake;
use crate::error::AppError;
use crate::layer::{LayerChange, LayerList};
use crate::lesson_tests::{Pc, Room, ALL};
use crate::screens::lock;
use crate::way::Path;
use crate::{freeze, internet, layer, lesson, policy};
use linor_agent::demo::DemoOutput;
use linor_core::proto::{DemoMode, StatusData};
use serde_json::json;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicU16, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

const RELAY: &str = "https://relay.example.org";

fn code<T: std::fmt::Debug>(result: Result<T, AppError>) -> String {
    result.unwrap_err().code
}

/// Switches the internet on for the room and brings the document to every computer.
async fn internet_on(room: &Room) {
    let app = &room.app;
    internet::save_url(app, RELAY).unwrap();
    internet::set_room(app, room.room_id, true).unwrap();
    tokio::spawn(internet::keep_loop(app.clone()));
    internet::sync(app).await.unwrap();
    let info = internet::info(app).unwrap();
    assert!(info.rooms[0].on && info.rooms[0].synced == info.rooms[0].total);
    while !app.internet.is_up(RELAY) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The teacher is not in the local network of this computer any more.
fn leave(room: &Room, pc: &Pc) {
    let mut state = room.app.engine.state();
    state.seen.remove(&pc.pk);
    let link = state.links.get(&pc.pk);
    if let Some(rpc) = link.and_then(|l| l.rpc.clone()) {
        rpc.close();
    }
}

async fn on_path(room: &Room, path: Path) {
    let what = format!("{path:?}");
    room.wait_pcs(&what, |p| p.path == Some(path) && p.online)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn room_documents() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    assert_eq!(
        code(internet::set_room(app, room.room_id, true)),
        "bad_relay_url"
    );
    assert_eq!(
        code(internet::save_url(app, "http://x.uz")),
        "bad_relay_url"
    );
    internet::save_url(app, "https://Relay.Example.org/").unwrap();
    assert_eq!(internet::relay_of(app, room.room_id).unwrap(), None);
    internet_on(&room).await;
    let relay = || pc.app.room().unwrap().relay_url.clone();
    assert_eq!(relay().as_deref(), Some(RELAY));

    // Another address goes to the rooms that use the internet.
    internet::save_url(app, "https://other.example.org").unwrap();
    assert_eq!(internet::info(app).unwrap().rooms[0].synced, 0);
    internet::sync(app).await.unwrap();
    assert_eq!(relay().as_deref(), Some("https://other.example.org"));
    let old = app.db.room(room.room_id).unwrap().doc;
    internet::set_room(app, room.room_id, false).unwrap();
    internet::sync(app).await.unwrap();
    assert_eq!(relay(), None);

    // An application with an old copy of the document learns the newer one.
    let newest = app.db.room(room.room_id).unwrap().doc;
    let payload = old.verified_room().unwrap();
    app.db.update_room(&payload, &old).unwrap();
    internet::sync(app).await.unwrap();
    assert_eq!(relay(), None);
    assert_eq!(app.db.room(room.room_id).unwrap().doc, newest);

    app.admin.lock();
    let locked = "admin_locked";
    assert_eq!(code(internet::info(app)), locked);
    assert_eq!(code(internet::save_url(app, RELAY)), locked);
    assert_eq!(code(internet::set_room(app, room.room_id, true)), locked);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lesson_moves_between_the_networks() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    on_path(&room, Path::Lan).await;
    internet_on(&room).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    lesson::lock_set(app, &ALL, true, String::new())
        .await
        .unwrap();
    room.wait_pcs("locked", |p| p.locked).await;
    // From the local side, where nothing changes for this question.
    let (_endpoint, colleague) = room.colleague(&pc).await;
    let id = async || {
        let status: StatusData = colleague.call("status.get", &json!({})).await.unwrap();
        status.lesson.map(|l| l.lesson_id)
    };
    let lesson_id = id().await.unwrap();

    leave(&room, &pc);
    on_path(&room, Path::Net).await;
    room.wait_pcs("still locked", |p| p.locked).await;
    assert_eq!(id().await, Some(lesson_id));
    // The administration needs the local network.
    assert_eq!(code(app.engine.address(&pc.pk)), "lan_only");
    // Nobody hears of a new policy silently: the person sees the reason.
    let published = policy::publish(app, room.room_id, true).await.unwrap();
    assert_eq!(published[0].error.as_deref(), Some("lan_only"));
    let status = policy::status(app, room.room_id).unwrap();
    assert_eq!(status.pcs[0].error.as_deref(), Some("lan_only"));
    let frozen = freeze::status(app, room.room_id).await.unwrap();
    assert_eq!(frozen[0].error.as_deref(), Some("lan_only"));
    // Rules written by hand stay on the local network, a saved template works.
    let rule = LayerChange::Add {
        list: LayerList::Block,
        text: "example.com".into(),
    };
    let refused = layer::set(app, rule).await.unwrap();
    assert_eq!(refused[0].error.as_deref(), Some("lan_only"));
    layer::clear(app).await.unwrap();
    let opened = lesson::lock_set(app, &ALL, false, String::new()).await;
    assert_eq!(opened.unwrap()[0].error, None);

    // The local network is back: the lesson goes on there without a break.
    room.see(&pc);
    let mut lost = false;
    for _ in 0..200 {
        let pc = &room.snapshot().pcs[0];
        lost |= !pc.connected;
        if pc.path == Some(Path::Lan) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    on_path(&room, Path::Lan).await;
    assert!(!lost);
    assert_eq!(id().await, Some(lesson_id));
    room.wait_pcs("open", |p| !p.locked).await;
    let locked = lesson::lock_set(app, &ALL, true, String::new()).await;
    assert_eq!(locked.unwrap()[0].error, None);

    // Without the internet the lost computer is offline.
    internet::set_room(app, room.room_id, false).unwrap();
    leave(&room, &pc);
    room.wait_pcs("offline", |p| !p.online).await;
}

/// Addresses of the discovery that every computer of a test knows.
fn discovery_ports(count: usize) -> Vec<SocketAddrV4> {
    // Below the ports that the system gives to the other tests meanwhile.
    static NEXT: AtomicU16 = AtomicU16::new(20_000);
    std::iter::repeat_with(|| NEXT.fetch_add(1, Ordering::Relaxed))
        .map(|port| SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))
        .filter(|addr| UdpSocket::bind(addr).is_ok())
        .take(count)
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn one_stream_for_the_whole_room() {
    let room = Room::new().await;
    let app = &room.app;
    *lock(&app.demo.screen) = fake(Arc::new(AtomicU8::new(90)));
    let ports = discovery_ports(3);
    let peers: Vec<_> = ports.iter().map(|p| (*p).into()).collect();
    let mut pcs = Vec::new();
    for (n, port) in ports.iter().enumerate() {
        pcs.push(room.add_near(&format!("PC-{n}"), *port, &peers).await);
    }
    internet_on(&room).await;
    // A connection that is still being opened would come back over the local network.
    on_path(&room, Path::Lan).await;
    pcs.iter().for_each(|pc| leave(&room, pc));
    on_path(&room, Path::Net).await;
    lesson::start(app, room.room_id, None).await.unwrap();

    crate::demo::start(app, &ALL, DemoMode::Window)
        .await
        .unwrap();
    let _uis: Vec<_> = pcs.iter().map(|pc| pc.app.ui.attach()).collect();
    let shows = |pc: &Pc| DemoOutput::default().next(&pc.app.demo).is_some();
    let all_show = |s: &crate::engine::RoomSnapshot| {
        s.demo.as_ref().is_some_and(|d| d.shown == d.targets) && pcs.iter().all(shows)
    };
    room.wait("everybody sees it", all_show).await;
    // One stream goes out; the others get theirs from that computer.
    let own = || {
        let state = app.engine.state();
        let own = state.links.iter().filter(|(_, l)| l.demo);
        own.map(|(pk, _)| pk.clone()).collect::<Vec<_>>()
    };
    let first = own();
    assert_eq!(first.len(), 1);

    // The distributor is gone: another one takes its place.
    let gone = pcs.iter().position(|pc| pc.pk == first[0]).unwrap();
    pcs.remove(gone).stop().await;
    room.wait("a new distributor", |s| {
        let shown = s.demo.as_ref().map(|d| d.shown);
        shown == Some(2) && own().len() == 1 && own() != first && pcs.iter().all(shows)
    })
    .await;

    crate::demo::stop(app).await;
    room.wait("the end", |_| pcs.iter().all(|pc| !shows(pc)))
        .await;
}

/// The demonstration begins on the local network, and then everybody comes over the internet.
#[tokio::test(flavor = "multi_thread")]
async fn many_streams_become_one() {
    let room = Room::new().await;
    let app = &room.app;
    *lock(&app.demo.screen) = fake(Arc::new(AtomicU8::new(90)));
    let ports = discovery_ports(3);
    let peers: Vec<_> = ports.iter().map(|p| (*p).into()).collect();
    let mut pcs = Vec::new();
    for (n, port) in ports.iter().enumerate() {
        pcs.push(room.add_near(&format!("PC-{n}"), *port, &peers).await);
    }
    let _uis: Vec<_> = pcs.iter().map(|pc| pc.app.ui.attach()).collect();
    internet_on(&room).await;
    on_path(&room, Path::Lan).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    crate::demo::start(app, &ALL, DemoMode::Window)
        .await
        .unwrap();
    let streams = || {
        let state = app.engine.state();
        state.links.values().filter(|l| l.demo).count()
    };
    let shown = |s: &crate::engine::RoomSnapshot| s.demo.as_ref().map_or(0, |d| d.shown);
    room.wait("one stream for everybody", |s| {
        shown(s) == 3 && streams() == 3
    })
    .await;
    pcs.iter().for_each(|pc| leave(&room, pc));
    on_path(&room, Path::Net).await;
    room.wait("one stream", |s| shown(s) == 3 && streams() == 1)
        .await;
}
