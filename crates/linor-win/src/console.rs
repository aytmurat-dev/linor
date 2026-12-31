//! The console window of a program: a hidden line and the end of the window.

use std::io;
use std::sync::OnceLock;
use windows::core::BOOL;
use windows::Win32::System::Console::{
    GetConsoleMode, GetStdHandle, SetConsoleCtrlHandler, SetConsoleMode, CONSOLE_MODE,
    ENABLE_ECHO_INPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING, STD_ERROR_HANDLE, STD_INPUT_HANDLE,
    STD_OUTPUT_HANDLE,
};

/// One line of the input without its end. What is typed is not shown; without a console the
/// line is read as it is.
pub fn read_hidden() -> io::Result<String> {
    let mut mode = CONSOLE_MODE::default();
    // SAFETY: no pointers are kept; the handle belongs to the process and is not closed.
    let input = unsafe {
        let input = GetStdHandle(STD_INPUT_HANDLE).map_err(io::Error::other)?;
        GetConsoleMode(input, &mut mode).is_ok().then_some(input)
    };
    let set = |mode| match input {
        // SAFETY: as above.
        Some(input) => unsafe { SetConsoleMode(input, mode) }.map_err(io::Error::other),
        None => Ok(()),
    };
    set(mode & !ENABLE_ECHO_INPUT)?;
    let mut line = String::new();
    let read = io::stdin().read_line(&mut line);
    set(mode)?;
    read?;
    line.truncate(line.trim_end_matches(['\r', '\n']).len());
    Ok(line)
}

/// Whether colour codes may be printed: the output and the errors go to a console that knows them.
pub fn colors() -> bool {
    [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].into_iter().all(|id| {
        let mut mode = CONSOLE_MODE::default();
        // SAFETY: no pointers are kept; the handle belongs to the process and is not closed.
        unsafe {
            GetStdHandle(id).is_ok_and(|out| {
                GetConsoleMode(out, &mut mode).is_ok()
                    && SetConsoleMode(out, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING).is_ok()
            })
        }
    })
}

static ON_END: OnceLock<fn()> = OnceLock::new();

extern "system" fn ended(_event: u32) -> BOOL {
    if let Some(run) = ON_END.get() {
        run();
    }
    // The system then ends the program as usual.
    false.into()
}

/// `run` is called when the person closes the window or presses Ctrl+C, on a thread of its own.
/// Windows waits about five seconds for it. Only the first call has an effect.
pub fn on_end(run: fn()) -> io::Result<()> {
    if ON_END.set(run).is_ok() {
        // SAFETY: the handler is a function of this program and never goes away.
        unsafe { SetConsoleCtrlHandler(Some(ended), true) }.map_err(io::Error::other)?;
    }
    Ok(())
}
