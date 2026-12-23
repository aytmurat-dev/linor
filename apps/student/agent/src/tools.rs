//! Sites, programs and the sound for the whole class (7.5).

use crate::app::App;
use crate::commands::{check, empty, owned_lesson, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use linor_core::proto::{
    AppCloseArgs, AppRunArgs, ErrCode, HelperMsg, SiteOpenArgs, SoundMuteArgs, UiMsg,
};
use serde_json::Value;

fn tell_ui(app: &App, msg: UiMsg) -> Reply {
    if app.ui.send(msg) {
        return empty();
    }
    let msg = "student UI is not running";
    Err(CmdError::new(ErrCode::NotFound, msg))
}

pub fn site_open(app: &App, args: Value) -> Reply {
    let args: SiteOpenArgs = parse(args)?;
    check(args.check())?;
    tell_ui(app, UiMsg::Open { url: args.url })
}

/// Only programs that the administrator has put into the policy.
pub fn app_run(app: &App, args: Value) -> Reply {
    let id = parse::<AppRunArgs>(args)?.launcher_id;
    let policy = app.guard.policy();
    let launchers = policy.iter().flat_map(|p| &p.base.settings.apps.launchers);
    let launcher = launchers.into_iter().find(|l| l.id == id);
    let launcher = launcher.ok_or_else(|| CmdError::new(ErrCode::NotFound, "launcher"))?;
    tell_ui(
        app,
        UiMsg::Run {
            path: launcher.path.clone(),
            args: launcher.args.clone(),
        },
    )
}

pub fn app_close(app: &App, args: Value) -> Reply {
    let args: AppCloseArgs = parse(args)?;
    check(args.check())?;
    let exe = args.exe.to_lowercase();
    if app.helper.send(HelperMsg::AppClose { exe }) {
        return empty();
    }
    Err(CmdError::new(ErrCode::NotFound, "nobody is logged on"))
}

pub fn sound_mute(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    let args: SoundMuteArgs = parse(args)?;
    let mut inner = app.inner();
    // Checked together with the action: an ended lesson must not leave a silent computer.
    owned_lesson(app, &mut inner, ctx, "sound.mute")?;
    app.set_mute(&mut inner, args.on);
    empty()
}
