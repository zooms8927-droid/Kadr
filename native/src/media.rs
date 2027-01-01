use std::path::Path;
use windows::{
    core::{GUID, HSTRING, PROPVARIANT},
    Win32::{Foundation::HWND, Media::MediaFoundation::*},
};
pub struct Player {
    pub mf: IMFPMediaPlayer,

    pub ended: bool,
}
impl Player {
    pub unsafe fn new(path: &Path, window: HWND, gain: f32) -> windows::core::Result<Self> {
        let mut obj = None;
        MFPCreateMediaPlayer(
            &HSTRING::from(path.as_os_str()),
            false,
            MFP_CREATION_OPTIONS(0),
            None,
            window,
            Some(&mut obj),
        )?;
        let p = Self {
            mf: obj.unwrap(),

            ended: false,
        };
        p.mf.SetVolume(gain)?;
        Ok(p)
    }
    pub fn position(&self) -> f64 {
        unsafe {
            self.mf
                .GetPosition(&GUID::zeroed())
                .ok()
                .and_then(|p| i64::try_from(&p).ok())
                .unwrap_or(0) as f64
                / 1e7
        }
    }
    pub fn duration(&self) -> f64 {
        unsafe {
            self.mf
                .GetDuration(&GUID::zeroed())
                .ok()
                .and_then(|p| i64::try_from(&p).ok())
                .unwrap_or(0) as f64
                / 1e7
        }
    }
    pub fn seek(&mut self, time: f64) -> windows::core::Result<()> {
        unsafe {
            self.mf.SetPosition(
                &GUID::zeroed(),
                &PROPVARIANT::from((time.max(0.) * 1e7) as i64),
            )?;
        }
        self.ended = false;
        Ok(())
    }
    pub fn playing(&self) -> bool {
        unsafe { self.mf.GetState().ok() == Some(MFP_MEDIAPLAYER_STATE_PLAYING) }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            let _ = self.mf.Shutdown();
        }
    }
}
