//! The sound of the computer.

use crate::error::{Ctx, Result};
use crate::util::ComThread;
use windows::core::HSTRING;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};

/// The output devices that were turned off. Headphones that were plugged in meanwhile are the
/// default device now, but the other one must get its sound back too (V04C-01).
#[derive(Default)]
pub struct Mute(Vec<String>);

impl Mute {
    /// `true` turns the default output device off, `false` turns every one of them on again.
    pub fn set(&mut self, on: bool) -> Result<()> {
        let _com = ComThread::new();
        let devices = devices()?;
        if on {
            let device = default_device(&devices)?;
            set_mute(&device, true)?;
            let id = device_id(&device)?;
            if !self.0.contains(&id) {
                self.0.push(id);
            }
            return Ok(());
        }
        for id in std::mem::take(&mut self.0) {
            // SAFETY: the text is zero-terminated and outlives the call.
            let device = unsafe { devices.GetDevice(&HSTRING::from(id)) }.ctx("GetDevice");
            // A device that was unplugged cannot be reached.
            let _ = device.and_then(|d| set_mute(&d, false));
        }
        Ok(())
    }
}

fn devices() -> Result<IMMDeviceEnumerator> {
    // SAFETY: COM is ready on this thread; the result is an owned interface.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ctx("MMDeviceEnumerator")
}

fn default_device(devices: &IMMDeviceEnumerator) -> Result<IMMDevice> {
    // SAFETY: the interface is valid.
    unsafe { devices.GetDefaultAudioEndpoint(eRender, eMultimedia) }.ctx("GetDefaultAudioEndpoint")
}

fn device_id(device: &IMMDevice) -> Result<String> {
    // SAFETY: the text belongs to this function, which copies it and frees it once.
    unsafe {
        let id = device.GetId().ctx("GetId")?;
        let text = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0.cast()));
        Ok(text)
    }
}

fn volume(device: &IMMDevice) -> Result<IAudioEndpointVolume> {
    // SAFETY: COM is ready on this thread; the result is an owned interface.
    unsafe { device.Activate(CLSCTX_ALL, None) }.ctx("Activate")
}

fn set_mute(device: &IMMDevice, on: bool) -> Result<()> {
    // SAFETY: the interface is valid during the call; no event context is given.
    unsafe { volume(device)?.SetMute(on, std::ptr::null()) }.ctx("SetMute")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Changes the sound, so it runs only on a disposable computer.
    #[test]
    fn mute_and_back() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            eprintln!("skipped: changes the sound of this computer");
            return;
        }
        let muted = || {
            let _com = ComThread::new();
            // SAFETY: as in `set_mute`.
            unsafe { volume(&default_device(&devices()?)?)?.GetMute() }.ctx("GetMute")
        };
        let Ok(before) = muted() else {
            eprintln!("skipped: no sound device");
            return;
        };
        let mut mute = Mute::default();
        for on in [true, false] {
            mute.set(on).unwrap();
            assert_eq!(muted().unwrap().as_bool(), on);
        }
        if before.as_bool() {
            mute.set(true).unwrap();
        }
    }
}
