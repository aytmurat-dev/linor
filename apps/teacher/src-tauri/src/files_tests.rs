//! Files between the application and real agents (7.4). The student UI is a fake one.

use crate::files::{collect, open, push, status, Count};
use crate::lesson;
use crate::lesson_tests::{Pc, Room, ALL};
use linor_agent::pipes::serve_ui;
use linor_core::proto::UiMsg;
use linor_net::frame::{read_bin, read_json, write_bin, write_json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

type Saved = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

/// Keeps what it gets and answers a collection with `works`.
fn fake_ui(pc: &Pc, works: Vec<(&'static str, &'static [u8])>) -> Saved {
    let (mut pipe, theirs) = tokio::io::duplex(1 << 20);
    let app = pc.app.clone();
    let rx = app.ui.attach();
    tokio::spawn(async move { serve_ui(&app, theirs, rx).await.map_err(|_| ()) });
    let saved = Saved::default();
    let list = saved.clone();
    tokio::spawn(async move {
        let mut open: HashMap<Uuid, (String, Vec<u8>)> = HashMap::new();
        while let Ok(msg) = read_json::<_, UiMsg>(&mut pipe).await {
            let rid = match msg {
                UiMsg::FileSave {
                    rid, name, folder, ..
                } => {
                    open.insert(rid, (format!("{folder}/{name}"), Vec::new()));
                    rid
                }
                UiMsg::FileChunk { rid } => {
                    let bytes = read_bin(&mut pipe).await.unwrap();
                    open.get_mut(&rid).unwrap().1.extend(bytes);
                    continue;
                }
                UiMsg::FileEnd { rid, commit } => {
                    let file = open.remove(&rid).unwrap();
                    if commit {
                        list.lock().unwrap().push(file);
                    }
                    rid
                }
                UiMsg::FileCollect { rid, .. } => {
                    for (name, bytes) in &works {
                        let file = UiMsg::FileData {
                            rid,
                            rel_path: (*name).into(),
                            size: bytes.len() as u64,
                        };
                        write_json(&mut pipe, &file).await.unwrap();
                        write_json(&mut pipe, &UiMsg::FileChunk { rid })
                            .await
                            .unwrap();
                        write_bin(&mut pipe, bytes).await.unwrap();
                    }
                    rid
                }
                _ => continue,
            };
            let re = UiMsg::Re {
                rid,
                ok: true,
                msg: String::new(),
                count: 0,
                skipped: 1,
            };
            write_json(&mut pipe, &re).await.unwrap();
        }
    });
    saved
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn files_go_out_and_works_come_back() {
    let room = Room::new().await;
    let app = &room.app;
    let pc1 = room.add("PC-01").await;
    let pc2 = room.add("PC-02").await;
    room.wait_pcs("connected", |p| p.connected).await;
    lesson::start(app, room.room_id, None).await.unwrap();
    let saved = fake_ui(&pc1, vec![("ish.txt", b"1"), ("x/a.txt", b"2")]);

    let big = vec![9u8; (1 << 20) + 5];
    let (a, b) = (room.dir.path().join("a.bin"), room.dir.path().join("b"));
    std::fs::write(&a, &big).unwrap();
    std::fs::write(&b, "").unwrap();
    let paths = vec![a, b];
    let results = push(app, &ALL, paths.clone(), "Dars".into()).await;
    let results = results.unwrap();
    let of = |pc: &Pc| results.pcs.iter().find(|r| r.agent_pk == pc.pk).unwrap();
    assert_eq!((of(&pc1).error.as_deref(), of(&pc1).count.files), (None, 2));
    let size = big.len() as u64;
    assert!(!results.running && results.size == size && results.bytes == size);
    assert_eq!(status(app), results);
    // Nobody is logged on there.
    assert_eq!(of(&pc2).error.as_deref(), Some("no_student_ui"));
    let expected = [
        ("Dars/a.bin".to_owned(), big),
        ("Dars/b".to_owned(), vec![]),
    ];
    assert_eq!(*saved.lock().unwrap(), expected);
    let refused = push(app, &ALL, paths, "../x".into()).await.unwrap_err();
    assert_eq!(refused.code, "file_name");

    let root = room.dir.path().join("Linor");
    let day = "2026-12-23";
    let time = "10-35";
    let collected = collect(app, &ALL, "Topshiriq".into(), &root, day, time);
    let collected = collected.await.unwrap();
    // The lesson has no class.
    let works = collected.dir.clone().unwrap();
    assert_eq!(works, root.join("R").join(day).join(time));
    let one = collected.pcs.iter().find(|r| r.agent_pk == pc1.pk).unwrap();
    let count = Count {
        files: 2,
        skipped: 1,
        unmarked: 0,
        bytes: 2,
    };
    assert_eq!((one.error.as_deref(), one.count), (None, count));
    let dir = works.join("PC-01");
    assert_eq!(text(&dir.join("ish.txt")), "1");
    assert_eq!(text(&dir.join("x").join("a.txt")), "2");
    assert!(!works.join("PC-02").exists());

    // The same work is not stored twice and another one does not replace it.
    fake_ui(&pc1, vec![("ish.txt", b"1"), ("x/a.txt", b"new")]);
    let again = collect(app, &ALL, "Topshiriq".into(), &root, day, time).await;
    again.unwrap();
    assert!(!dir.join("ish (2).txt").exists());
    assert_eq!(text(&dir.join("x").join("a.txt")), "2");
    assert_eq!(text(&dir.join("x").join("a (2).txt")), "new");
    assert_eq!(std::fs::read_dir(dir.join("x")).unwrap().count(), 2);

    // A dangerous path does not come out of the folder.
    fake_ui(&pc1, vec![("good.txt", b"1"), ("../../evil.txt", b"1")]);
    let bad = collect(app, &ALL, "Topshiriq".into(), &root, day, time).await;
    let bad = bad.unwrap();
    let one = bad.pcs.iter().find(|r| r.agent_pk == pc1.pk).unwrap();
    assert_eq!(one.error.as_deref(), Some("internal"));
    // What came before the failure is told.
    assert_eq!(one.count.files, 1);
    assert!(!root.join("R").join("evil.txt").exists());

    for other in [room.dir.path().to_owned(), root.join("..")] {
        assert_eq!(open(&root, &other).unwrap_err().code, "not_found");
    }
    lesson::end(app).await.unwrap();
    assert!(status(app).pcs.is_empty());
}
