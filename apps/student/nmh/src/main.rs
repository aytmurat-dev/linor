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
    let open = || -> Option<BlockingPipe> {
        let exe = std::env::current_exe().ok()?;
        let name = std::fs::read_to_string(exe.with_file_name(NMH_PIPE_FILE)).ok()?;
        let pipe = BlockingPipe::connect(name.trim()).ok()?;
        // Session 0: only services live there, never a program of the student.
        (pipe.server_session_id().ok()? == 0).then_some(pipe)
    };
    let Some(pipe) = open() else {
        let _ = relay::agent_down(stdout());
        return;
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

#[cfg(not(windows))]
fn main() {}
