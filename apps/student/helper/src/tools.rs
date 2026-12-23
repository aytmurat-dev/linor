//! Sound, programs, remote control and the clipboard (7.5, 7.8, 7.9). Everything ends with
//! the connection to the agent, which sends its wishes again to a new one.

use linor_core::tools::{InputEvent, InputMode};
use linor_win::audio::Sound;
use linor_win::input::{block_input, Injector};
use linor_win::process::{kill_named, session_of, session_programs};
use linor_win::{clipboard, window};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

/// How often the sound is turned off again.
const MUTE_EVERY: Duration = Duration::from_secs(2);
/// Time for a program to save its files.
const CLOSE_WAIT: Duration = Duration::from_secs(5);

/// Lives on the thread of the pipe: Windows ties the blocked input to its thread.
#[derive(Default)]
pub struct Tools {
    /// Its end is the end of the thread.
    sound: Option<Sender<bool>>,
    input: Option<(InputMode, Injector)>,
    pub guard_clipboard: bool,
}

impl Tools {
    pub fn mute(&mut self, on: bool) {
        if self.sound.as_ref().is_some_and(|s| s.send(on).is_ok()) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(on);
        let thread = std::thread::Builder::new().name("sound".into());
        if thread.spawn(move || keep_muted(&rx)).is_ok() {
            self.sound = Some(tx);
        }
    }

    pub fn input_mode(&mut self, mode: InputMode) {
        self.stop_input();
        if mode != InputMode::None {
            self.input = Some((mode, Injector::default()));
            self.every_second();
        }
    }

    fn stop_input(&mut self) {
        // The keys that are held down are let go here.
        if let Some((InputMode::Exclusive, _)) = self.input.take() {
            let _ = block_input(false);
        }
    }

    pub fn input(&mut self, event: &InputEvent) {
        if let Some((_, injector)) = &mut self.input {
            // Windows refuses events for the secure desktop.
            let _ = injector.send(event);
        }
    }

    pub fn every_second(&self) {
        // Ctrl+Alt+Del gives the student the mouse back; this takes it again.
        if let Some((InputMode::Exclusive, _)) = &self.input {
            let _ = block_input(true);
        }
        if self.guard_clipboard {
            let _ = clipboard::clear();
        }
    }
}

impl Drop for Tools {
    fn drop(&mut self) {
        self.stop_input();
    }
}

/// Ends when the other side of the channel is gone, with the sound on.
fn keep_muted(wishes: &mpsc::Receiver<bool>) {
    let Ok(sound) = Sound::new() else { return };
    let mut muted = false;
    loop {
        let next = if muted {
            wishes.recv_timeout(MUTE_EVERY)
        } else {
            wishes.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let on = match next {
            Ok(on) => on,
            Err(RecvTimeoutError::Timeout) => true,
            Err(RecvTimeoutError::Disconnected) => {
                if muted {
                    let _ = sound.set_mute(false);
                }
                return;
            }
        };
        // Fails without a sound device; one may be connected later.
        let _ = sound.set_mute(on);
        muted = on;
    }
}

/// Asks the programs of this session to close, and ends those that are still there later.
pub fn close_program(exe: String) {
    let work = move || {
        let Ok(session) = session_of(std::process::id()) else {
            return;
        };
        let mut list = session_programs(session).unwrap_or_default();
        list.retain(|p| p.name.eq_ignore_ascii_case(&exe));
        let pids: Vec<_> = list.iter().map(|p| p.pid).collect();
        window::close_windows(&pids);
        std::thread::sleep(CLOSE_WAIT);
        for pid in pids {
            // Fails for the ones that have closed.
            let _ = kill_named(pid, &exe);
        }
    };
    let _ = std::thread::Builder::new().name("close".into()).spawn(work);
}
