//! State shared by all parts of the application.

use crate::admin::Admin;
use crate::db::{Db, M_ORG_PK};
use crate::demo::Demo;
use crate::engine::Engine;
use crate::error::Result;
use crate::keys::load_teacher_key;
use crate::lists::Lists;
use crate::screens::{Screens, Traffic};
use crate::update::Update;
use crate::view::Views;
use linor_core::consts::{RELEASE_PK, TEACHER_DB_FILE};
use linor_core::crypto::{KeyPair, Pk};
use std::path::{Path, PathBuf};

pub struct App {
    pub dir: PathBuf,
    pub db: Db,
    /// Key of this application, also its network identity.
    pub teacher: KeyPair,
    pub admin: Admin,
    pub engine: Engine,
    /// Key of the update packages; tests use their own.
    pub release_pk: String,
    pub update: Update,
    pub screens: Screens,
    pub views: Views,
    pub demo: Demo,
    pub traffic: Traffic,
    pub lists: Lists,
}

impl App {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir).map_err(crate::error::AppError::internal)?;
        Ok(Self {
            dir: dir.to_owned(),
            db: Db::open(&dir.join(TEACHER_DB_FILE))?,
            teacher: load_teacher_key(dir)?,
            admin: Admin::default(),
            engine: Engine::default(),
            release_pk: RELEASE_PK.into(),
            update: Update::default(),
            screens: Screens::default(),
            views: Views::default(),
            demo: Demo::default(),
            traffic: Traffic::default(),
            lists: Lists::open(dir)?,
        })
    }

    pub fn org_pk(&self) -> Result<Option<Pk>> {
        Ok(self.db.meta(M_ORG_PK)?.map(Pk::new).transpose()?)
    }
}
