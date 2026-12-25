#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]
//! Native messaging host: the browser starts it and talks to the agent through it (5.2).

#[cfg_attr(not(windows), allow(dead_code))]
mod relay;

#[cfg(windows)]
fn main() {
    use linor_core::consts::NMH_PIPE_FILE;
    use linor_win::pipe::BlockingPipe;
    use linor_win::process::{browser_of, restrict_dll_search};
    use std::io::{stdin, stdout};

    let _ = restrict_dll_search();
    let open = || -> Result<BlockingPipe, String> {
        let exe = std::env::current_exe().map_err(|e| format!("own path: {e}"))?;
        let name = std::fs::read_to_string(exe.with_file_name(NMH_PIPE_FILE));
        let name = name.map_err(|e| format!("{NMH_PIPE_FILE}: {e}"))?;
        let pipe = BlockingPipe::connect(name.trim()).map_err(|e| format!("connect: {e}"))?;
        // Session 0: only services live there, never a program of the student.
        match pipe.server_session_id().map_err(|e| e.to_string())? {
            0 => Ok(pipe),
            session => Err(format!("the pipe belongs to session {session}")),
        }
    };
    let pipe = match open() {
        Ok(pipe) => pipe,
        Err(reason) => {
            keep_reason(&reason);
            let _ = relay::agent_down(stdout());
            return;
        }
    };
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let _ = relay::to_browser(&pipe, stdout());
            // The other thread waits for the browser and cannot be woken.
            std::process::exit(0);
        });
        let browser = browser_of(std::process::id()).unwrap_or("chrome");
        let _ = relay::to_agent(stdin(), &pipe, browser);
        std::process::exit(0);
    });
}

/// The agent cannot be told, so the reason stays with the user of the browser: one small file with
/// the last one, `%LOCALAPPDATA%\Linor\nmh-error.txt` (H10-05). Its own time tells when.
#[cfg(windows)]
fn keep_reason(reason: &str) {
    let Some(dir) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let dir = std::path::Path::new(&dir).join("Linor");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("nmh-error.txt"), reason);
}

#[cfg(not(windows))]
fn main() {}
