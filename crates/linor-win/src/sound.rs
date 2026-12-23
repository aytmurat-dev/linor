//! The sound of the computer.

use crate::error::{Ctx, Result};
use crate::util::ComThread;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

/// Turns the default output device off or on. The device may have changed since the last call.
pub fn set_mute(on: bool) -> Result<()> {
    let _com = ComThread::new();
    let volume = volume()?;
    // SAFETY: the interface is valid while `volume` lives; no event context is given.
    unsafe { volume.SetMute(on, std::ptr::null()) }.ctx("SetMute")
}

fn volume() -> Result<IAudioEndpointVolume> {
    // SAFETY: COM is ready on this thread; the results are owned interfaces.
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ctx("MMDeviceEnumerator")?;
        let device = devices
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ctx("GetDefaultAudioEndpoint")?;
        device.Activate(CLSCTX_ALL, None).ctx("Activate")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mute_and_back() {
        let muted = || {
            let _com = ComThread::new();
            // SAFETY: as in `set_mute`.
            unsafe { volume()?.GetMute() }.ctx("GetMute")
        };
        let Ok(before) = muted() else {
            eprintln!("skipped: no sound device");
            return;
        };
        for on in [!before.as_bool(), before.as_bool()] {
            set_mute(on).unwrap();
            assert_eq!(muted().unwrap().as_bool(), on);
        }
    }
}
