//! State shared by all parts of the application.

use crate::admin::Admin;
use crate::audio::Audio;
use crate::db::{Db, M_ORG_PK};
use crate::demo::Demo;
use crate::engine::Engine;
use crate::error::{AppError, Result};
use crate::exam::Exams;
use crate::files::Transfers;
use crate::input::Inputs;
use crate::installs::Codes;
use crate::internet::Internet;
use crate::keys::load_teacher_key;
use crate::lists::Lists;
use crate::pace::NetPace;
use crate::pairing::Pairing;
use crate::quiz::Quizzes;
use crate::refusals::Refusals;
use crate::revocations::Revocations;
use crate::screens::{Screens, Traffic};
use crate::soft::Soft;
use crate::update::Update;
use crate::view::Views;
use crate::wallpaper::Wallpapers;
use linor_core::consts::{BUILD, LOGS_DIR, RELEASE_PKS, TEACHER_DB_FILE, UWF_OK};
use linor_core::crypto::{KeyPair, Pk};
use linor_core::diag;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::Duration;

const LISTS_RETRY: Duration = Duration::from_secs(600);

pub struct App {
    pub dir: PathBuf,
    pub db: Db,
    /// A computer of a room that this application does not know has answered: the permit for all
    /// rooms is older than the room.
    pub unknown_room: AtomicBool,
    /// Key of this application, also its network identity.
    pub teacher: KeyPair,
    pub admin: Admin,
    pub engine: Engine,
    /// Key of the update packages; tests use their own.
    pub release_pks: Vec<String>,
    /// Computers may be frozen; the tests switch it on.
    pub freeze_ok: bool,
    pub update: Update,
    pub soft: Soft,
    pub install_codes: Codes,
    pub screens: Screens,
    pub views: Views,
    pub inputs: Inputs,
    pub exams: Exams,
    pub demo: Demo,
    pub audio: Audio,
    pub traffic: Traffic,
    pub lists: Lists,
    pub internet: Internet,
    /// Computers that refused a policy (2.7.7) or a roster (7.1.6).
    pub policy_refused: Refusals,
    pub roster_refused: Refusals,
    /// Lists that did not get there; up to 64 MiB each, so not soon again.
    pub list_refused: Refusals,
    pub wallpapers: Wallpapers,
    pub wallpaper_refused: Refusals,
    pub revocations: Revocations,
    pub pairing: Pairing,
    pub quizzes: Quizzes,
    pub transfers: Transfers,
    /// Speed of the pictures over the internet.
    pub net_pace: Mutex<NetPace>,
}

impl App {
    /// Logs, versions and the state of the computers for the support (8.6.6).
    pub fn save_diag(&self, path: &Path, texts: &[(String, String)]) -> Result<()> {
        let agents = self.db.agents()?;
        let mut summary = format!(
            "app: {}, build {BUILD}\nwindows: {}\nrooms: {}\ncomputers: {}\n",
            env!("CARGO_PKG_VERSION"),
            linor_win::registry::windows_version(),
            self.db.rooms()?.len(),
            agents.len()
        );
        let state = self.engine.state();
        for agent in &agents {
            let link = state.links.get(&agent.agent_pk);
            summary += &format!(
                "{}: {}, version {}, connected {}, error {}",
                agent.pc_name,
                agent.state,
                agent.agent_ver.as_deref().unwrap_or("-"),
                link.is_some_and(|l| l.rpc.is_some()),
                link.and_then(|l| l.error.as_deref()).unwrap_or("-")
            );
            if let Some(l) = link {
                summary += &format!(
                    ", policy {:?}, frozen {}, disk_low {}, problems {:?}, lesson rules {:?}, \
                     not reached {:?}",
                    l.base_serial,
                    l.frozen,
                    l.disk_low,
                    l.problems,
                    l.layer.error,
                    l.unreachable.as_ref().map(|(_, e)| e)
                );
            }
            summary.push('\n');
        }
        drop(state);
        let logs = diag::log_files(&self.dir.join(LOGS_DIR));
        diag::write(path, &summary, &logs, texts).map_err(AppError::file)
    }

    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir).map_err(AppError::internal)?;
        Ok(Self {
            dir: dir.to_owned(),
            db: Db::open(&dir.join(TEACHER_DB_FILE))?,
            unknown_room: AtomicBool::default(),
            teacher: load_teacher_key(dir)?,
            admin: Admin::default(),
            engine: Engine::default(),
            release_pks: RELEASE_PKS.iter().map(ToString::to_string).collect(),
            freeze_ok: UWF_OK,
            update: Update::default(),
            soft: Soft::default(),
            install_codes: Codes::default(),
            screens: Screens::default(),
            views: Views::default(),
            inputs: Inputs::default(),
            exams: Exams::default(),
            demo: Demo::default(),
            audio: Audio::default(),
            traffic: Traffic::default(),
            lists: Lists::open(dir)?,
            internet: Internet::default(),
            policy_refused: Refusals::default(),
            roster_refused: Refusals::default(),
            list_refused: Refusals::every(LISTS_RETRY),
            wallpapers: Wallpapers::default(),
            wallpaper_refused: Refusals::default(),
            revocations: Revocations::default(),
            pairing: Pairing::default(),
            quizzes: Quizzes::default(),
            transfers: Transfers::default(),
            net_pace: Mutex::default(),
        })
    }

    pub fn org_pk(&self) -> Result<Option<Pk>> {
        Ok(self.db.meta(M_ORG_PK)?.map(Pk::new).transpose()?)
    }
}
