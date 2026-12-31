//! The picture of a room, against real agent cores (11.6).

use crate::lesson;
use crate::lesson_tests::{Pc, Room};
use crate::wallpaper::{info, picture, previous, remove, restyle, set, sync_loop};
use linor_core::crypto::sha256_hex;
use linor_core::wallpaper::WallpaperStyle::{Fill, Fit};
use std::time::Duration;

fn jpeg(mark: u8) -> Vec<u8> {
    vec![
        0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8, 0, 9, 0, 16, 1, 1, 0x11, 0, mark,
    ]
}

/// The computer has this picture; empty: none.
async fn has(pc: &Pc, sha256: &str) {
    for _ in 0..200 {
        let there = pc.app.desktop.wallpaper().map(|w| w.sha256);
        if there.as_deref() == Some(sha256) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{:?} instead of {sha256}", pc.app.desktop.wallpaper());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_whole_room_has_the_newest_picture() {
    let room = Room::new().await;
    let (one, two) = (jpeg(1), jpeg(2));
    let a = room.add("PC-1").await;
    tokio::spawn(sync_loop(room.app.clone()));
    assert_eq!(set(&room.app, &one, Fill).unwrap_err().code, "no_lesson");
    room.wait_pcs("connected", |p| p.connected).await;
    lesson::start(&room.app, room.room_id, None).await.unwrap();
    room.wait_pcs("the lesson", |p| p.in_lesson).await;
    let bad = set(&room.app, b"GIF89a", Fill).unwrap_err();
    assert_eq!(bad.code, "picture_bad");

    set(&room.app, &one, Fill).unwrap();
    has(&a, &sha256_hex(&one)).await;
    assert!(!info(&room.app).unwrap().previous);
    set(&room.app, &two, Fit).unwrap();
    has(&a, &sha256_hex(&two)).await;
    previous(&room.app).unwrap();
    has(&a, &sha256_hex(&one)).await;
    restyle(&room.app, Fit).unwrap();
    let now = info(&room.app).unwrap();
    assert!(now.previous);
    let shown = now.now.unwrap();
    assert_eq!((shown.style, shown.by.as_str()), (Fit, "Ustoz"));
    assert_eq!(picture(&room.app, &shown.sha256).unwrap(), one);
    assert!(picture(&room.app, "../teacher").is_err());

    // A computer that comes later gets it as well.
    let b = room.add("PC-2").await;
    has(&b, &sha256_hex(&one)).await;
    room.wait("everybody tells", |_| info(&room.app).unwrap().have == 2)
        .await;

    // The application of another teacher learns it from the computers.
    lesson::end(&room.app).await.unwrap();
    let other = room.other("Hamkasb", false).await;
    for pc in [&a, &b] {
        let id = other.room_id;
        if other
            .app
            .db
            .agents()
            .unwrap()
            .iter()
            .all(|r| r.agent_pk != pc.pk)
        {
            other
                .app
                .db
                .insert_agent(&pc.pk, id, "PC", "active")
                .unwrap();
        }
        other.see(pc);
    }
    tokio::spawn(sync_loop(other.app.clone()));
    let sha256 = sha256_hex(&one);
    other
        .wait("the picture is learned", |_| {
            picture(&other.app, &sha256).is_ok()
        })
        .await;

    other.wait_pcs("connected", |p| p.connected).await;
    lesson::start(&other.app, other.room_id, None)
        .await
        .unwrap();
    other.wait_pcs("the lesson", |p| p.in_lesson).await;
    remove(&other.app).unwrap();
    has(&a, "").await;
    has(&b, "").await;
    assert_eq!(info(&other.app).unwrap().now, None);
    // It can still be brought back.
    assert!(info(&other.app).unwrap().previous);
}
