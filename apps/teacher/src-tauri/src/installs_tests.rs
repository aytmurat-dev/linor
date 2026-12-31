//! Programs that students ask for, against a real agent core (Phase 12).

use crate::installs::{answer, count, list, Answer, Asked, InstallAsk};
use crate::lesson_tests::{Pc, Room};
use crate::{policy, rotation};
use linor_agent::pipes::serve_ui;
use linor_core::installs::InstallStep;
use linor_core::proto::UiMsg;
use linor_net::frame::{read_json, write_bin, write_json};
use std::time::Duration;
use tokio::io::DuplexStream;
use tokio::time::timeout;
use uuid::Uuid;

const BYTES: &[u8] = b"MZ Nullsoft.NSIS";

fn ui(pc: &Pc) -> DuplexStream {
    let (ours, theirs) = tokio::io::duplex(1 << 20);
    let (app, rx) = (pc.app.clone(), pc.app.ui.attach());
    tokio::spawn(async move { serve_ui(&app, theirs, rx).await.map_err(|_| ()) });
    ours
}

/// The next state of the request, or the text of a refusal.
async fn told(ui: &mut DuplexStream) -> Result<InstallStep, String> {
    loop {
        let msg = timeout(Duration::from_secs(10), read_json(ui)).await;
        match msg.unwrap().unwrap() {
            UiMsg::InstallState(state) => return Ok(state.step),
            UiMsg::Re { ok: false, msg, .. } => return Err(msg),
            _ => {}
        }
    }
}

async fn asks(ui: &mut DuplexStream) {
    let rid = Uuid::new_v4();
    let (name, size) = ("a.exe".to_owned(), BYTES.len() as u64);
    write_json(ui, &UiMsg::InstallAsk { rid, name, size })
        .await
        .unwrap();
    write_json(ui, &UiMsg::FileChunk { rid }).await.unwrap();
    write_bin(ui, BYTES).await.unwrap();
    assert_eq!(told(ui).await, Ok(InstallStep::Waiting));
}

/// The computer as the last discovery has shown it.
fn see(room: &Room, pc: &Pc) {
    room.see(pc);
    let asks = pc.app.here(1).asks_install;
    let mut state = room.app.engine.state();
    state.seen.get_mut(&pc.pk).unwrap().asks_install = asks;
}

fn asked(ask: &InstallAsk) -> Asked {
    Asked {
        agent_pk: ask.agent_pk.clone(),
        request_id: ask.request_id,
        sha256: ask.sha256.clone(),
        file: ask.file.clone(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_administrator_answers_a_student() {
    let room = Room::new().await;
    let app = &room.app;
    let path = room.dir.path().join("r.lnrrecovery");
    rotation::create(app, &path, "tiklash-kaliti-7").unwrap();
    let pc = room.add("PC-01").await;
    let mut draft = linor_core::policy::base::PolicySettings::default();
    draft.windows.installs_locked = true;
    policy::set_draft(app, room.room_id, &draft).unwrap();
    see(&room, &pc);
    policy::publish(app, room.room_id, true).await.unwrap();
    let mut ui = ui(&pc);
    asks(&mut ui).await;
    see(&room, &pc);
    assert_eq!(count(app).unwrap(), 1);
    let ask = list(app).await.unwrap().remove(0);
    assert_eq!(
        (ask.file.as_str(), ask.args.as_deref()),
        ("a.exe", Some("/S"))
    );
    assert_eq!((ask.signer.clone(), ask.code.clone()), (None, None));

    let args = String::from("/S");
    let wanted = Answer::Code { args: args.clone() };
    let given = answer(app, asked(&ask), wanted).await.unwrap().unwrap();
    assert_eq!(told(&mut ui).await, Ok(InstallStep::Code));
    // The page may be opened again.
    assert_eq!(list(app).await.unwrap()[0].code.as_ref(), Some(&given));
    let rid = Uuid::new_v4();
    let code = given.code.to_lowercase();
    write_json(&mut ui, &UiMsg::InstallCode { rid, code })
        .await
        .unwrap();
    let ended = loop {
        match told(&mut ui).await {
            Ok(InstallStep::Installing) => {}
            other => break other,
        }
    };
    // The installer of the fake computer has nothing to add.
    assert_eq!(ended, Ok(InstallStep::Failed));

    let late = answer(app, asked(&ask), Answer::Allow { args }).await;
    assert_eq!(late.unwrap_err().code, "install_gone");
    see(&room, &pc);
    assert_eq!(count(app).unwrap(), 0);

    // Nobody answers while the section is closed, but the request is seen.
    asks(&mut ui).await;
    see(&room, &pc);
    let ask = list(app).await.unwrap().remove(0);
    app.admin.lock();
    assert_eq!(count(app).unwrap(), 1);
    let reason = String::from(" yo'q ");
    let refuse = || Answer::Refuse {
        reason: reason.clone(),
    };
    let locked = answer(app, asked(&ask), refuse()).await;
    assert_eq!(locked.unwrap_err().code, "admin_locked");
    assert_eq!(list(app).await.unwrap_err().code, "admin_locked");
}
