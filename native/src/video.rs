use super::*;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use windows::{
    core::{implement, Interface, BSTR},
    Win32::Media::MediaFoundation::*,
};
type Result<T> = windows::core::Result<T>;
static STARTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
pub unsafe fn init() -> Result<()> {
    if !*STARTED.get_or_init(|| MFStartup(MF_VERSION, MFSTARTUP_FULL).is_ok()) {
        return Err(E_FAIL.into());
    }
    Ok(())
}
pub unsafe fn shutdown() {
    if STARTED.get() == Some(&true) {
        GPU.with(|g| g.borrow_mut().take());
        let _ = MFShutdown();
    }
}
pub const EVENT: u32 = WM_APP + 38;
struct Signals {
    since: Instant,
    first: AtomicU64,
    metadata: AtomicU64,
    playing: AtomicU64,
    error: AtomicU32,
    routes: AtomicU32,
    waits: AtomicU32,
    stalls: AtomicU32,
    format: AtomicU32,
    bytes: Arc<AtomicU64>,
    owner: usize,
}
#[implement(IMFMediaEngineNotify)]
struct Notify(Arc<Signals>);
impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, _: usize, p: u32) -> Result<()> {
        match MF_MEDIA_ENGINE_EVENT(event as i32) {
            MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA | MF_MEDIA_ENGINE_EVENT_PLAYING => {
                let stamp = if MF_MEDIA_ENGINE_EVENT(event as i32) == MF_MEDIA_ENGINE_EVENT_PLAYING
                {
                    &self.0.playing
                } else {
                    &self.0.metadata
                };
                let _ = stamp.compare_exchange(
                    0,
                    self.0.since.elapsed().as_millis() as u64 + 1,
                    Relaxed,
                    Relaxed,
                );
            }
            MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY => {
                let _ = self.0.first.compare_exchange(
                    0,
                    self.0.since.elapsed().as_micros() as u64 + 1,
                    Relaxed,
                    Relaxed,
                );
            }
            MF_MEDIA_ENGINE_EVENT_ERROR => self.0.error.store(p.max(1), Relaxed),
            MF_MEDIA_ENGINE_EVENT_CANPLAY | MF_MEDIA_ENGINE_EVENT_SEEKED => {}
            MF_MEDIA_ENGINE_EVENT_FORMATCHANGE => {
                self.0.format.fetch_add(1, Relaxed);
            }
            MF_MEDIA_ENGINE_EVENT_AUDIOENDPOINTCHANGE => {
                self.0.routes.fetch_add(1, Relaxed);
                return Ok(());
            }
            MF_MEDIA_ENGINE_EVENT_WAITING => {
                self.0.waits.fetch_add(1, Relaxed);
            }
            MF_MEDIA_ENGINE_EVENT_STALLED | MF_MEDIA_ENGINE_EVENT_BUFFERINGSTARTED => {
                self.0.stalls.fetch_add(1, Relaxed);
            }
            _ => return Ok(()),
        }
        unsafe {
            let _ = PostMessageW(HWND(self.0.owner as _), EVENT, WPARAM(0), LPARAM(0));
        }
        Ok(())
    }
}

use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::{Direct3D::D3D_DRIVER_TYPE_HARDWARE, Direct3D11::*};
thread_local! { static GPU:RefCell<Option<(ID3D11Device,IMFDXGIDeviceManager)>>=const{RefCell::new(None)}; }
// Query only an existing device. A diagnostic tick must never start the GPU.
pub fn local_budget() -> Option<(u64, u64)> {
    use windows::Win32::Graphics::Dxgi::*;
    GPU.with(|g| unsafe {
        let guard = g.borrow();
        let device = guard.as_ref()?.0.cast::<IDXGIDevice>().ok()?;
        let adapter = device.GetAdapter().ok()?.cast::<IDXGIAdapter3>().ok()?;
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        adapter
            .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info)
            .ok()?;
        (info.Budget > 0).then_some((info.CurrentUsage, info.Budget))
    })
}
unsafe fn dxgi() -> Result<IMFDXGIDeviceManager> {
    if let Some((device, manager)) = GPU.with(|g| g.borrow().clone()) {
        if device.GetDeviceRemovedReason().is_ok() {
            return Ok(manager);
        }
        GPU.with(|g| g.borrow_mut().take());
    }
    let mut device = None;
    D3D11CreateDevice(
        None,
        D3D_DRIVER_TYPE_HARDWARE,
        None,
        D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        None,
        D3D11_SDK_VERSION,
        Some(&mut device),
        None,
        None,
    )?;
    let device = device.ok_or(E_FAIL)?;
    let mt: ID3D11Multithread = device.cast()?;
    let _ = mt.SetMultithreadProtected(true);
    let mut token = 0;
    let mut manager = None;
    MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
    let manager = manager.ok_or(E_FAIL)?;
    manager.ResetDevice(&device, token)?;
    GPU.with(|g| *g.borrow_mut() = Some((device, manager.clone())));
    Ok(manager)
}
struct Composition {
    device: IDCompositionDesktopDevice,
    target: IDCompositionTarget,
    connected: bool,
}
impl Composition {
    unsafe fn new(hwnd: HWND) -> Result<Self> {
        let device: IDCompositionDesktopDevice = DCompositionCreateDevice2(None)?;
        let target = device.CreateTargetForHwnd(hwnd, true)?;
        Ok(Self {
            device,
            target,
            connected: false,
        })
    }
    unsafe fn connect(&mut self, mf: &IMFMediaEngineEx) -> Result<()> {
        let handle = mf.GetVideoSwapchainHandle()?;
        if handle.is_invalid() {
            return Err(E_FAIL.into());
        }
        let content = self.device.CreateSurfaceFromHandle(handle);
        let _ = CloseHandle(handle);
        let visual = self.device.CreateVisual()?;
        visual.SetContent(&content?)?;
        self.target.SetRoot(&visual)?;
        self.device.Commit()?;
        self.connected = true;
        Ok(())
    }
}
struct Surface(HWND);
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
pub struct Video {
    fixed: bool,
    endpoint: Option<HSTRING>,
    pub mf: IMFMediaEngineEx,
    composition: Option<Composition>,
    surface: Surface,
    parent: HWND,
    signals: Arc<Signals>,
    pub cue: Arc<Cue>,
    pub start: Instant,
    pub first: Option<u128>,
    pub ended: bool,
    pub warm: bool,
    pub restarted: bool,
    start_guard: bool,
    pub io: (u64, u64),
    pub rendered_ms: Option<u128>,
    baseline_frames: u32,
    start_at: f64,
    seek_pending: bool,
    play_requested: bool,
    shown: bool,
    revealed: bool,
    format: u32,
    layout: (i32, i32, u32, u32),
}
impl Drop for Video {
    fn drop(&mut self) {
        unsafe {
            let _ = self.mf.Shutdown();
        }
    }
}
unsafe fn output_id() -> Result<HSTRING> {
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };

    let devices: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
    let id = devices
        .GetDefaultAudioEndpoint(eRender, eMultimedia)?
        .GetId()?;
    let result = PCWSTR(id.0).to_hstring();
    CoTaskMemFree(Some(id.0 as _));
    result
}
impl Video {
    pub fn route_events(&self) -> u32 {
        self.signals.routes.load(Relaxed)
    }
    pub fn bound(&self) -> bool {
        self.endpoint.is_some()
    }
    // Only rebind a silent, never-started player. Never change a live clock.
    pub unsafe fn refresh_route(&mut self) -> bool {
        if self.shown {
            return false;
        }
        if !self.fixed || self.endpoint.is_none() {
            return true;
        }
        let Ok(current) = output_id() else {
            // A transient failure to query Windows does not prove a route change.
            return true;
        };
        if self.endpoint.as_ref() == Some(&current) {
            return true;
        }
        let Ok(route) = self.mf.cast::<IMFMediaEngineAudioEndpointId>() else {
            return false;
        };
        if route.SetAudioEndpointId(&current).is_err() {
            return false;
        }
        self.endpoint = Some(current);
        self.error() == 0
    }
    pub fn simulate_open_error(&self) {
        self.signals.error.store(E_FAIL.0 as u32, Relaxed);
    }
    pub fn simulate_missing_play(&mut self) {
        self.play_requested = false;
    }
    pub fn engine_id(&self) -> usize {
        self.mf.as_raw() as usize
    }
    pub unsafe fn open(cue: Arc<Cue>, parent: HWND, owner: HWND, fixed: bool) -> Result<Self> {
        if std::env::var_os("KADR_VIDEO_LEGACY").is_none() {
            if let Ok(p) = Self::create(cue.clone(), parent, owner, true, fixed) {
                return Ok(p);
            }
        }
        Self::create(cue, parent, owner, false, fixed)
    }
    unsafe fn create(
        cue: Arc<Cue>,
        parent: HWND,
        owner: HWND,
        dcomp: bool,
        fixed: bool,
    ) -> Result<Self> {
        let since = Instant::now();
        init()?;
        let size = size(parent);
        let surface = Surface(CreateWindowExW(
            WS_EX_NOPARENTNOTIFY,
            w!("STATIC"),
            None,
            WS_CHILD | WS_CLIPSIBLINGS | WS_DISABLED,
            0,
            0,
            size.right.max(1),
            size.bottom.max(1),
            parent,
            None,
            None,
            None,
        )?);
        let factory: IMFMediaEngineClassFactory =
            CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
        let signals = Arc::new(Signals {
            since,
            first: 0.into(),
            metadata: 0.into(),
            playing: 0.into(),
            error: 0.into(),
            routes: 0.into(),
            waits: 0.into(),
            stalls: 0.into(),
            format: 0.into(),
            bytes: Arc::default(),
            owner: owner.0 as usize,
        });
        let callback: IMFMediaEngineNotify = Notify(signals.clone()).into();
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 3)?;
        let attr = attributes.unwrap();
        attr.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &callback)?;
        let composition = if dcomp {
            Some(Composition::new(surface.0)?)
        } else {
            None
        };
        if composition.is_some() {
            attr.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &dxgi()?)?;
            attr.SetGUID(
                &MF_MEDIA_ENGINE_BROWSER_COMPATIBILITY_MODE,
                &MF_MEDIA_ENGINE_BROWSER_COMPATIBILITY_MODE_IE_EDGE,
            )?;
        }
        if composition.is_none() {
            attr.SetUINT64(&MF_MEDIA_ENGINE_PLAYBACK_HWND, surface.0 .0 as u64)?;
        }
        let mf: IMFMediaEngineEx = factory.CreateInstance(0, &attr)?.cast()?;

        // Do not rebuild the playback clock on recurring default endpoint notifications.
        let endpoint = if fixed {
            mf.cast::<IMFMediaEngineAudioEndpointId>()
                .ok()
                .and_then(|route| {
                    let id = output_id().ok()?;
                    route.SetAudioEndpointId(&id).ok()?;
                    Some(id)
                })
        } else {
            None
        };
        let mut v = Self {
            fixed,
            endpoint,
            composition,
            mf,
            surface,
            parent,
            signals,
            start: since,
            first: None,
            ended: false,
            warm: false,
            restarted: false,
            start_guard: false,
            io: disk::io_bytes(),
            rendered_ms: None,
            baseline_frames: 0,
            start_at: cue.start,
            seek_pending: cue.start > 0.,
            cue,
            play_requested: false,
            shown: false,
            revealed: false,
            format: 0,
            layout: (0, 0, 0, 0),
        };
        v.mf.SetAutoPlay(false)?;
        v.mf.SetMuted(true)?;
        v.mf.SetPreload(MF_MEDIA_ENGINE_PRELOAD_AUTOMATIC)?;
        if let Some((path, base, len, ext)) = v.cue.video_range() {
            let stream = segment::open(path, base, len, v.signals.bytes.clone())?;
            let bs = MFCreateMFByteStreamOnStream(&stream)?;
            let name = if matches!(ext, "mp4" | "m4v" | "mov" | "wmv" | "avi" | "webm") {
                ext
            } else {
                "mp4"
            };
            v.mf.SetSourceFromByteStream(&bs, &BSTR::from(format!("kadr-stream.{name}")))?;
        } else {
            let path = v.cue.path().map_err(|_| E_FAIL)?;
            let url = std::path::absolute(path).map_err(|_| E_FAIL)?;
            v.mf.SetSource(&BSTR::from(url.to_string_lossy().as_ref()))?;
        }

        if v.composition.is_none() {
            v.resize();
        }
        Ok(v)
    }
    pub unsafe fn visibility(&self, on: bool) {
        let _ = ShowWindow(self.surface.0, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
    pub unsafe fn resize(&mut self) {
        if self.composition.is_some() && self.mf.GetReadyState() < 1 {
            return;
        }
        let r = size(self.parent);
        let (w, h) = (r.right, r.bottom);
        if w < 1 || h < 1 {
            return;
        }
        let format = self.signals.format.load(Relaxed);
        if self.layout.0 == w
            && self.layout.1 == h
            && self.layout.2 > 0
            && self.layout.3 > 0
            && self.format == format
        {
            return;
        }
        self.format = format;
        let (mut x, mut y) = (0, 0);
        let _ = self.mf.GetNativeVideoSize(Some(&mut x), Some(&mut y));
        if self.layout == (w, h, x, y) {
            return;
        }
        let _ = SetWindowPos(
            self.surface.0,
            HWND_TOP,
            0,
            0,
            w,
            h,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
        let mut dst = r;
        if x > 0 && y > 0 {
            let k = (w as f64 / x as f64).min(h as f64 / y as f64);
            let (a, b) = ((k * x as f64) as i32, (k * y as f64) as i32);
            dst = ui::rect((w - a) / 2, (h - b) / 2, a, b);
        }
        if self.mf.UpdateVideoStream(None, Some(&dst), None).is_ok() {
            self.layout = (w, h, x, y);
        }
    }
    pub fn error(&self) -> u32 {
        self.signals.error.load(Relaxed)
    }
    pub fn bytes(&self) -> u64 {
        self.signals.bytes.load(Relaxed)
    }
    pub fn renderer(&self) -> &'static str {
        if self.composition.is_some() {
            "DComp"
        } else {
            "HWND"
        }
    }
    pub fn metadata_ms(&self) -> Option<u64> {
        self.signals.metadata.load(Relaxed).checked_sub(1)
    }
    pub fn playing_ms(&self) -> Option<u64> {
        self.signals
            .playing
            .load(Relaxed)
            .checked_sub(1)
            .map(|t| self.take_latency(t as u128) as u64)
    }
    pub fn ready_ms(&self) -> Option<u128> {
        self.signals
            .first
            .load(Relaxed)
            .checked_sub(1)
            .map(|v| v as u128 / 1000)
    }
    fn take_latency(&self, ms: u128) -> u128 {
        // A replacement engine may be created after the original take.
        ms.saturating_add(
            self.signals
                .since
                .saturating_duration_since(self.start)
                .as_millis(),
        )
        .saturating_sub(
            self.start
                .saturating_duration_since(self.signals.since)
                .as_millis(),
        )
    }
    pub fn frame_ms(&self) -> Option<u128> {
        self.ready_ms().map(|t| self.take_latency(t))
    }
    pub fn frames(&self, dropped: bool) -> Option<u32> {
        unsafe {
            self.mf
                .GetStatistics(if dropped {
                    MF_MEDIA_ENGINE_STATISTIC_FRAMES_DROPPED
                } else {
                    MF_MEDIA_ENGINE_STATISTIC_FRAMES_RENDERED
                })
                .ok()
                .and_then(|v| u32::try_from(&v).ok())
        }
    }
    pub fn ready(&self) -> bool {
        unsafe {
            self.error() == 0
                && self.composition.as_ref().is_none_or(|c| c.connected)
                && !self.seek_pending
                && !self.mf.IsSeeking().as_bool()
                && self.mf.GetReadyState() >= 2
        }
    }
    // Only switch renderers before the first Play. Never restart a live cue automatically.
    unsafe fn fallback(&mut self) -> Result<()> {
        let mut other = Self::create(
            self.cue.clone(),
            self.parent,
            HWND(self.signals.owner as _),
            false,
            self.fixed,
        )?;
        other.mf.SetLoop(self.mf.GetLoop())?;
        other.mf.SetVolume(self.mf.GetVolume())?;
        other.mf.SetMuted(self.mf.GetMuted())?;
        other.play_requested = self.play_requested;
        other.start = self.start;
        other.io = self.io;
        other.resume_from(self.start_at);
        other.shown = self.shown;
        other.start_guard = self.start_guard;
        other.restarted = self.restarted;

        *self = other;
        Ok(())
    }
    pub unsafe fn update(&mut self) {
        if self.composition.as_ref().is_some_and(|c| !c.connected) {
            if self.error() != 0 {
                if self.fallback().is_ok() {
                    self.update();
                }
                return;
            }
            if self.mf.GetReadyState() < 1 {
                return;
            }
            let init = (|| -> Result<()> {
                self.mf.EnableWindowlessSwapchainMode(true)?;
                self.layout = (0, 0, 0, 0);
                self.resize();
                self.composition.as_mut().unwrap().connect(&self.mf)
            })();
            if let Err(e) = init {
                if self.fallback().is_err() {
                    self.signals.error.store(e.code().0 as u32, Relaxed);
                    return;
                }
            }
        }
        if self.seek_pending && self.mf.GetReadyState() >= 1 {
            self.seek_pending = false;
            if (self.duration() > 0. && self.start_at >= self.duration())
                || self.mf.SetCurrentTime(self.start_at).is_err()
            {
                self.play_requested = false;
                self.signals.error.store(1, Relaxed);
                return;
            }
        }
        if self.play_requested && !self.seek_pending {
            self.play_requested = false;
            if self.mf.Play().is_err() {
                self.signals.error.store(1, Relaxed);
            }
        }
        // Resize events are handled by WM_SIZE/paint. Do not query the parent
        // or Media Foundation again for a stable, paused preload on every tick.
        if self.layout.2 <= 0
            || self.layout.3 <= 0
            || self.format != self.signals.format.load(Relaxed)
        {
            self.resize();
        }
        if self.shown
            && self.rendered_ms.is_none()
            && self
                .frames(false)
                .is_some_and(|n| n > 0 && n != self.baseline_frames)
        {
            self.rendered_ms = Some(self.start.elapsed().as_millis());
        }
        self.present();
    }
    pub fn revealed(&self) -> bool {
        self.revealed
    }
    pub fn events(&self) -> (u32, u32) {
        (
            self.signals.waits.load(Relaxed),
            self.signals.stalls.load(Relaxed),
        )
    }
    unsafe fn present(&mut self) {
        if !self.shown || self.revealed || self.error() != 0 || self.mf.IsSeeking().as_bool() {
            return;
        }
        // HWND renderers can need visibility before counting the first present.
        if self.rendered_ms.is_none()
            && !(self.ready()
                && (self.composition.is_none()
                    || (self.playing_ms().is_some() && self.start.elapsed().as_millis() >= 1000)))
        {
            return;
        }
        self.revealed = SetWindowPos(
            self.surface.0,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOACTIVATE,
        )
        .is_ok();
    }
    pub fn resume_from(&mut self, t: f64) {
        if t > self.cue.start && (self.cue.end == 0. || t < self.cue.end) {
            self.start_at = t;
            self.seek_pending = true;
        }
    }
    pub unsafe fn activate(&mut self, gain: f32) -> Result<()> {
        self.start = Instant::now();
        self.warm = self.ready();
        self.baseline_frames = self.frames(false).unwrap_or(0);
        self.mf.SetVolume(gain.clamp(0., 1.) as f64)?;
        self.mf.SetMuted(gain == 0.)?;
        self.resize();
        self.play_requested = true;
        self.update();
        if self.error() != 0 {
            return Err(E_FAIL.into());
        }
        self.shown = true;
        self.start_guard = true;
        self.present();
        Ok(())
    }
    // Only the program player may retry, once, before any playback.
    // Pausing, seeking, or observing playback permanently disarms this take.
    pub unsafe fn guard_start(&mut self) {
        if !self.start_guard {
            return;
        }
        if self.rendered_ms.is_some()
            || self.playing_ms().is_some()
            || self.first.is_some()
            || self.error() != 0
            || self.ended
        {
            self.start_guard = false;
            return;
        }
        let elapsed = self.start.elapsed().as_millis();
        if elapsed < 1500 {
            return;
        }
        if self.position() > self.start_at + 0.02 {
            self.start_guard = false;
            return;
        }
        if self.restarted {
            if elapsed >= 6000 {
                self.signals.error.store(0x800705B4, Relaxed);
            }
            return;
        }
        let gain = if self.mf.GetMuted().as_bool() {
            0.
        } else {
            self.mf.GetVolume() as f32
        };
        let attempt = (|| -> Result<Self> {
            // Do not carry a stale Windows endpoint into the rescue player.
            let mut other = Self::open(
                self.cue.clone(),
                self.parent,
                HWND(self.signals.owner as _),
                self.fixed,
            )?;
            if self.playing_ms().is_some() || self.position() > self.start_at + 0.02 {
                self.start_guard = false;
                return Err(E_FAIL.into());
            }
            self.mf.SetMuted(true)?;
            self.play_requested = false;
            let _ = self.mf.Pause();
            other.resume_from(self.start_at);
            other.activate(gain)?;
            other.restarted = true;
            other.start = self.start;
            other.io = self.io;
            Ok(other)
        })();
        match attempt {
            Ok(other) => *self = other,
            Err(e) if self.start_guard => self.signals.error.store(e.code().0 as u32, Relaxed),
            Err(_) => {}
        }
    }
    pub unsafe fn pause(&mut self) -> Result<()> {
        self.start_guard = false;
        self.play_requested = false;
        self.mf.Pause()
    }
    pub unsafe fn resume(&mut self) -> Result<()> {
        if self.seek_pending || self.composition.as_ref().is_some_and(|c| !c.connected) {
            self.play_requested = true;
            Ok(())
        } else {
            self.mf.Play()
        }
    }
    pub fn playing(&self) -> bool {
        self.play_requested
            || unsafe { !self.mf.IsPaused().as_bool() && !self.mf.IsEnded().as_bool() }
    }
    pub fn position(&self) -> f64 {
        unsafe { self.mf.GetCurrentTime().max(0.) }
    }
    pub fn duration(&self) -> f64 {
        unsafe { self.mf.GetDuration().max(0.) }
    }
    pub fn seek(&mut self, t: f64) -> Result<()> {
        unsafe {
            self.mf.SetCurrentTime(t.max(0.))?;
        }
        self.start_guard = false;
        self.ended = false;
        Ok(())
    }
}
