//! Remote control with a real agent and a fake helper (7.8).

use crate::lesson_tests::Room;
use crate::{input, lesson};
use linor_core::proto::{HelperMsg, InputEvent, InputMode};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[tokio::test(flavor = "multi_thread")]
async fn control_from_the_window_of_a_screen() {
    let room = Room::new().await;
    let app = &room.app;
    let pc = room.add("PC-01").await;
    room.wait_pcs("connected", |p| p.connected).await;
    let ends = Arc::new(AtomicUsize::new(0));
    let start = |mode| {
        let ends = ends.clone();
        input::start(
            app,
            &pc.pk,
            mode,
            || true,
            move || {
                ends.fetch_add(1, Ordering::SeqCst);
            },
        )
    };
    let refused = async |mode| start(mode).await.unwrap_err().code;
    assert_eq!(refused(InputMode::Shared).await, "no_lesson");
    lesson::start(app, room.room_id, None).await.unwrap();
    assert_eq!(refused(InputMode::None).await, "bad_request");
    assert_eq!(refused(InputMode::Shared).await, "view_no_user");

    let mut helper = pc.app.helper.attach();
    let mut next = async || loop {
        let msg = tokio::time::timeout(Duration::from_secs(5), helper.recv());
        match msg.await.expect("no message").unwrap() {
            HelperMsg::InputEv(InputEvent::Wheel { dy: 0 }) => {}
            msg @ (HelperMsg::InputEv(_) | HelperMsg::InputMode { .. }) => return msg,
            _ => {}
        }
    };
    let mode = |mode| HelperMsg::InputMode { mode };
    start(InputMode::Shared).await.unwrap();
    assert_eq!(next().await, mode(InputMode::Shared));
    let key = |down| InputEvent::Key { vk: 0x41, down };
    let list = vec![InputEvent::Move { x: 1, y: 65535 }, key(true), key(false)];
    app.inputs.send(&pc.pk, list.clone()).unwrap();
    for event in list {
        assert_eq!(next().await, HelperMsg::InputEv(event));
    }
    let bad = vec![InputEvent::Key { vk: 0, down: true }];
    assert_eq!(
        app.inputs.send(&pc.pk, bad).unwrap_err().code,
        "bad_request"
    );

    // Another mode is a new control; the end of the old one does not touch it.
    start(InputMode::Exclusive).await.unwrap();
    loop {
        if next().await == mode(InputMode::Exclusive) {
            break;
        }
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    app.inputs.send(&pc.pk, vec![key(true)]).unwrap();
    assert_eq!(next().await, HelperMsg::InputEv(key(true)));
    assert_eq!(ends.load(Ordering::SeqCst), 0);

    app.inputs.stop(&pc.pk);
    assert_eq!(next().await, mode(InputMode::None));
    // The window was closed before the computer answered.
    let closed = input::start(app, &pc.pk, InputMode::Exclusive, || false, || {});
    closed.await.unwrap();
    assert_eq!(next().await, mode(InputMode::Exclusive));
    assert_eq!(next().await, mode(InputMode::None));
    start(InputMode::Exclusive).await.unwrap();
    assert_eq!(next().await, mode(InputMode::Exclusive));
    lesson::end(app).await.unwrap();
    assert_eq!(next().await, mode(InputMode::None));
    room.wait("the end", |_| ends.load(Ordering::SeqCst) == 1)
        .await;
}
