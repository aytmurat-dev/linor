#![forbid(unsafe_code)]
#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Teacher application.

mod admin;
mod agents;
mod app;
mod audio;
mod backup;
mod commands;
mod db;
mod demo;
mod discovery;
mod engine;
mod error;
mod events;
mod exam;
#[cfg(test)]
mod exam_tests;
mod files;
#[cfg(test)]
mod files_tests;
mod freeze;
#[cfg(test)]
mod freeze_tests;
mod input;
#[cfg(test)]
mod input_tests;
mod installs;
#[cfg(test)]
mod installs_tests;
mod internet;
#[cfg(test)]
mod internet_tests;
mod journal;
mod keys;
mod known;
mod layer;
mod lesson;
#[cfg(test)]
mod lesson_tests;
mod link;
mod lists;
#[cfg(test)]
mod lists_tests;
mod org;
mod pace;
mod pairing;
mod permits;
#[cfg(test)]
mod permits_tests;
mod policy;
#[cfg(test)]
mod policy_tests;
mod quiz;
#[cfg(test)]
mod quiz_tests;
mod refusals;
mod reports;
#[cfg(test)]
mod reports_tests;
mod revocations;
#[cfg(test)]
mod revocations_tests;
#[cfg(test)]
mod room_tests;
mod rooms;
mod roster;
mod rotation;
#[cfg(test)]
mod rotation_tests;
mod saved;
mod scan;
mod screens;
#[cfg(test)]
mod screens_tests;
mod seats;
mod share;
mod soft;
#[cfg(test)]
mod soft_tests;
mod students;
mod templates;
#[cfg(test)]
mod testing;
mod update;
#[cfg(test)]
mod update_tests;
mod view;
mod wallpaper;
#[cfg(test)]
mod wallpaper_tests;
mod way;
mod winget;

use anyhow::Context;
use app::App;
use linor_core::consts::{LOGS_DIR, TEACHER_DIR};
use linor_net::endpoint::build_lan_endpoint;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Manager, WindowEvent};

/// `%LOCALAPPDATA%\Linor\Teacher`
fn data_dir(app: &tauri::App) -> anyhow::Result<PathBuf> {
    let parts: PathBuf = TEACHER_DIR.split('\\').collect();
    let old = app.path().data_dir()?.join(&parts);
    Ok(moved(old, app.path().local_data_dir()?.join(parts)))
}

/// Versions up to 0.9.1 kept the data in the roaming profile, which a school may copy between
/// its computers. The folder moves once; until that succeeds it stays in use.
fn moved(old: PathBuf, new: PathBuf) -> PathBuf {
    if new.exists() || !old.exists() {
        return new;
    }
    let parent = new.parent().map_or(Ok(()), std::fs::create_dir_all);
    match parent.and_then(|()| std::fs::rename(&old, &new)) {
        Ok(()) => new,
        Err(_) => old,
    }
}

fn setup(tauri_app: &tauri::App) -> anyhow::Result<()> {
    let dir = data_dir(tauri_app)?;
    std::fs::create_dir_all(&dir)?;
    // Writes the last lines when it is dropped, so it lives as long as the application.
    let log = linor_core::logging::init(&dir.join(LOGS_DIR), "teacher.log", false)?;
    tauri_app.manage(log);
    let app = Arc::new(App::open(&dir)?);
    let discovery = tauri::async_runtime::block_on(async {
        let endpoint = build_lan_endpoint(&app.teacher.seed(), 0).await?;
        app.engine
            .endpoint
            .set(endpoint)
            .map_err(|_| anyhow::anyhow!("endpoint is set twice"))?;
        anyhow::Ok(discovery::Discovery::start(app.clone()).await?)
    })
    .context("network")?;
    tauri::async_runtime::block_on(async { saved::restore(&app) })?;
    tauri_app.manage(app.clone());
    tauri_app.manage(discovery);
    let handle = tauri_app.handle().clone();
    tauri::async_runtime::spawn(events::run(handle, app.clone()));
    tauri::async_runtime::spawn(link::manage_loop(app.clone()));
    tauri::async_runtime::spawn(saved::save_loop(app.clone()));
    tauri::async_runtime::spawn(internet::keep_loop(app.clone()));
    tauri::async_runtime::spawn(internet::sync_loop(app.clone()));
    tauri::async_runtime::spawn(roster::sync_loop(app.clone()));
    tauri::async_runtime::spawn(rotation::sync_loop(app.clone()));
    tauri::async_runtime::spawn(revocations::sync_loop(app.clone()));
    tauri::async_runtime::spawn(share::share_loop(app.clone()));
    tauri::async_runtime::spawn(policy::queue_loop(app.clone()));
    tauri::async_runtime::spawn(templates::sync_loop(app.clone()));
    tauri::async_runtime::spawn(lists::sync_loop(app.clone()));
    tauri::async_runtime::spawn(update::watch_loop(app.clone()));
    tauri::async_runtime::spawn(update::version_loop(app.clone()));
    tauri::async_runtime::spawn(soft::soft_loop(app.clone()));
    tauri::async_runtime::spawn(wallpaper::sync_loop(app.clone()));
    tauri::async_runtime::spawn(screens::speed_loop(app.clone()));
    tauri::async_runtime::spawn(journal::keep_loop(app));
    Ok(())
}

/// The window is there, but nothing that it could show.
fn not_started(app: &tauri::App, error: &anyhow::Error) {
    tracing::error!("start: {error:#}");
    let known = error.downcast_ref::<error::AppError>();
    app.manage(commands::StartFailure {
        code: known.map(|e| e.code.clone()),
        error: format!("{error:#}"),
        dir: data_dir(app).unwrap_or_default(),
    });
}

fn main() -> anyhow::Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|handle, _, _| {
            if let Some(window) = handle.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::start_failure,
            commands::start_folder,
            commands::start_quit,
            commands::app_status,
            commands::org_create,
            commands::org_restore,
            commands::backup_export,
            commands::recovery_create,
            commands::org_rotate,
            commands::org_key_info,
            commands::diag_save,
            commands::admin_unlock,
            commands::admin_set_password,
            commands::admin_change_password,
            commands::permit_ask,
            commands::permit_join,
            commands::permit_renew,
            commands::permit_candidate,
            commands::permit_issue,
            commands::permit_extend,
            commands::permit_list,
            commands::permit_revoke,
            commands::former_keep,
            commands::permit_renew_mine,
            commands::revocations_reissue,
            commands::revocations_waiting,
            commands::admin_lock,
            commands::audit_list,
            commands::room_list,
            commands::room_create,
            commands::room_rename,
            commands::room_classes,
            commands::room_delete,
            commands::room_export,
            commands::settings_get,
            commands::settings_set,
            commands::room_select,
            commands::room_state,
            commands::relay_retry,
            commands::lesson_start,
            commands::lesson_end,
            commands::lesson_go_on,
            commands::lock_set,
            commands::msg_send,
            commands::power_send,
            commands::app_quit,
            commands::thumbs_open,
            commands::view_window,
            commands::view_turn,
            commands::view_open,
            commands::view_refresh,
            commands::input_start,
            commands::input_send,
            commands::input_stop,
            commands::demo_start,
            commands::demo_stop,
            commands::audio_start,
            commands::audio_packet,
            commands::audio_stop,
            commands::agent_list,
            commands::agent_approve,
            commands::agent_approve_all,
            commands::agent_reject,
            commands::agent_restore,
            commands::agent_rename,
            commands::agent_remove,
            commands::scan_ranges_get,
            commands::scan_ranges_set,
            commands::scan_now,
            commands::pair_start,
            commands::pair_stop,
            commands::rule_normalize,
            commands::exe_normalize,
            commands::folder_normalize,
            commands::policy_options,
            commands::list_import,
            commands::policy_draft_get,
            commands::policy_draft_set,
            commands::policy_import_rules,
            commands::policy_publish,
            commands::policy_accept,
            commands::policy_status,
            commands::policy_copy_from,
            commands::layer_set,
            commands::layer_clear,
            commands::request_refuse,
            commands::template_save,
            commands::template_list,
            commands::template_delete,
            commands::template_apply,
            commands::logs_query,
            commands::report_people,
            commands::report_sittings,
            commands::report_sites,
            commands::report_blocked,
            commands::report_apps,
            commands::report_lessons,
            commands::report_export,
            commands::freeze_status,
            commands::freeze_set,
            commands::internet_info,
            commands::internet_check,
            commands::internet_save,
            commands::internet_set,
            commands::pc_seat_set,
            commands::seats_get,
            commands::seats_set,
            commands::student_assign,
            commands::student_logout,
            commands::site_open,
            commands::exam_start,
            commands::exam_end,
            commands::exam_extend,
            commands::exam_close,
            commands::exam_export,
            commands::exam_saved,
            commands::exam_save,
            commands::quiz_start,
            commands::quiz_next,
            commands::quiz_stop,
            commands::quiz_close,
            commands::quiz_past,
            commands::quiz_delete,
            commands::quiz_results,
            commands::quiz_export,
            commands::quiz_list,
            commands::quiz_load,
            commands::quiz_save,
            commands::launchers_get,
            commands::app_run,
            commands::app_close,
            commands::sound_mute,
            commands::files_push,
            commands::files_collect,
            commands::files_open,
            commands::files_status,
            commands::files_sizes,
            commands::files_cancel,
            commands::students_list,
            commands::student_add,
            commands::student_edit,
            commands::student_set_active,
            commands::student_delete,
            commands::class_move,
            commands::students_import,
            commands::students_make_pins,
            commands::roster_publish,
            commands::roster_info,
            commands::thumbs_visible,
            commands::update_load_package,
            commands::update_status,
            commands::update_push,
            commands::update_auto_set,
            commands::update_go_on,
            commands::update_stop,
            commands::soft_state,
            commands::soft_programs,
            commands::soft_winget,
            commands::soft_search,
            commands::soft_fetch,
            commands::soft_link,
            commands::soft_check_latest,
            commands::soft_add_file,
            commands::soft_set_item,
            commands::soft_run,
            commands::soft_cancel,
            commands::soft_forget,
            commands::installs_count,
            commands::installs_list,
            commands::installs_answer,
            commands::wallpaper_info,
            commands::wallpaper_picture,
            commands::wallpaper_set,
            commands::wallpaper_restyle,
            commands::wallpaper_previous,
            commands::wallpaper_remove,
        ])
        .setup(|app| {
            setup(app).unwrap_or_else(|e| not_started(app, &e));
            Ok(())
        })
        .on_window_event(|window, event| {
            // The start has failed.
            let Some(app) = window.try_state::<Arc<App>>() else {
                return;
            };
            let view = view::is_view(window.label());
            match event {
                WindowEvent::CloseRequested { api, .. } if !view && app.engine.lesson_active() => {
                    api.prevent_close();
                    events::ask_close(window.app_handle());
                }
                WindowEvent::Destroyed if view => {
                    // In this order: `input::start` looks whether the window is open.
                    if let Some(pk) = app.views.close(window.label()) {
                        app.inputs.stop(&pk);
                    }
                    audio::window_closed(&app, window.label());
                }
                // The windows of the students' screens do not stay alone.
                WindowEvent::Destroyed => window.app_handle().exit(0),
                _ => {}
            }
        })
        .run(tauri::generate_context!())?;
    Ok(())
}
