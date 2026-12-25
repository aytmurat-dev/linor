//! Sites, programs and the sound for the whole class (7.5).

use crate::app::App;
use crate::commands::{check, empty, owned_lesson, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use linor_core::proto::{
    AppCloseArgs, AppRunArgs, ErrCode, HelperMsg, SiteOpenArgs, SoundMuteArgs, UiMsg, NO_USER,
};
use serde_json::Value;

pub async fn site_open(app: &App, args: Value) -> Reply {
    let args: SiteOpenArgs = parse(args)?;
    check(args.check())?;
    let url = args.url;
    app.files.order(|rid| UiMsg::Open { rid, url }).await?;
    empty()
}

/// Only programs that the administrator has put into the policy.
pub async fn app_run(app: &App, args: Value) -> Reply {
    let id = parse::<AppRunArgs>(args)?.launcher_id;
    let policy = app.guard.policy();
    let mut launchers = policy.iter().flat_map(|p| &p.base.settings.apps.launchers);
    let launcher = launchers.find(|l| l.id == id);
    let launcher = launcher.ok_or_else(|| CmdError::new(ErrCode::NotFound, "launcher"))?;
    let (path, args) = (launcher.path.clone(), launcher.args.clone());
    let run = |rid| UiMsg::Run { rid, path, args };
    app.files.order(run).await?;
    empty()
}

pub fn app_close(app: &App, args: Value) -> Reply {
    let args: AppCloseArgs = parse(args)?;
    check(args.check())?;
    let exe = args.exe.to_lowercase();
    if app.helper.send(HelperMsg::AppClose { exe }) {
        return empty();
    }
    Err(CmdError::new(ErrCode::NotFound, NO_USER))
}

pub fn sound_mute(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: SoundMuteArgs = parse(args)?;
    let mut inner = app.inner();
    // Checked together with the action: an ended lesson must not leave a silent computer.
    owned_lesson(app, &mut inner, ctx, "sound.mute")?;
    app.set_mute(&mut inner, args.on);
    empty()
}
