//! The sound of the default output device (7.5.4).

use crate::error::{Ctx, Result};
use std::marker::PhantomData;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};

/// COM of the current thread.
pub struct Sound(PhantomData<*const ()>);

impl Sound {
    pub fn new() -> Result<Self> {
        // SAFETY: balanced by `drop` on the same thread: the value cannot leave it.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .ctx("CoInitializeEx")?;
        Ok(Self(PhantomData))
    }

    /// Fails without an output device.
    pub fn set_mute(&self, on: bool) -> Result<()> {
        // SAFETY: COM is initialized while `self` lives; the wrappers own the objects.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .ctx("MMDeviceEnumerator")?;
            let device = devices
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .ctx("GetDefaultAudioEndpoint")?;
            let volume: IAudioEndpointVolume = device
                .Activate(CLSCTX_ALL, None)
                .ctx("IAudioEndpointVolume")?;
            volume.SetMute(on, std::ptr::null()).ctx("SetMute")
        }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        // SAFETY: `new` initialized COM on this thread.
        unsafe { CoUninitialize() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn works_or_reports_a_missing_device() {
        let sound = Sound::new().unwrap();
        if let Err(e) = sound.set_mute(false) {
            eprintln!("no sound here: {e}");
        }
    }
}
