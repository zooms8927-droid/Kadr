use std::time::{Duration, Instant};
type Handle = usize;
#[repr(C)]
struct Value {
    status: u32,
    number: f64,
}
#[repr(C)]
struct Item {
    name: *const u16,
    value: Value,
}

extern "system" {
    fn PdhOpenQueryW(src: *const u16, user: usize, q: *mut Handle) -> u32;
    fn PdhAddEnglishCounterW(q: Handle, path: *const u16, user: usize, c: *mut Handle) -> u32;
    fn PdhCollectQueryData(q: Handle) -> u32;
    fn PdhGetFormattedCounterArrayW(
        c: Handle,
        fmt: u32,
        size: *mut u32,
        count: *mut u32,
        buf: *mut Item,
    ) -> u32;
    fn PdhCloseQuery(q: Handle) -> u32;
}
fn query(with_gpu: bool) -> Option<(Handle, Handle, Handle)> {
    let (mut q, mut c) = (0, 0);
    let path: Vec<_> = r"\PhysicalDisk(*)\% Idle Time"
        .encode_utf16()
        .chain([0])
        .collect();
    unsafe {
        if PdhOpenQueryW(std::ptr::null(), 0, &mut q) != 0 {
            return None;
        }
        if PdhAddEnglishCounterW(q, path.as_ptr(), 0, &mut c) != 0 {
            PdhCloseQuery(q);
            return None;
        }
        let mut gpu = 0;
        let path: Vec<_> = r"\GPU Engine(*)\Utilization Percentage"
            .encode_utf16()
            .chain([0])
            .collect();
        if !with_gpu || PdhAddEnglishCounterW(q, path.as_ptr(), 0, &mut gpu) != 0 {
            gpu = 0;
        }
        PdhCollectQueryData(q);
        Some((q, c, gpu))
    }
}
// PDH returns an array followed by the UTF-16 instance names in the same buffer.
fn measure(c: Handle, pid: Option<&str>, buf: &mut [u64]) -> Option<i32> {
    if c == 0 {
        return None;
    }

    let mut bytes = (buf.len() * 8) as u32;
    let mut count = 0;
    let p = buf.as_mut_ptr().cast::<Item>();
    unsafe {
        if PdhGetFormattedCounterArrayW(c, 0x200, &mut bytes, &mut count, p) != 0
            || count as usize > buf.len() * 8 / std::mem::size_of::<Item>()
        {
            return None;
        }
        std::slice::from_raw_parts(p, count as usize)
            .iter()
            .filter_map(|i| {
                if i.value.status > 1 || !i.value.number.is_finite() || i.name.is_null() {
                    return None;
                }
                if let Some(prefix) = pid {
                    let name = windows::core::PCWSTR(i.name).to_string().ok()?;
                    if !name.starts_with(prefix) || !name.contains("engtype_VideoDecode") {
                        return None;
                    }
                    Some((i.value.number * 100.).round() as i32)
                } else if (48..=57).contains(&*i.name) {
                    Some((100. - i.value.number).clamp(0., 100.).round() as i32)
                } else {
                    None
                }
            })
            .max()
    }
}
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::*};
static BUSY: AtomicI32 = AtomicI32::new(-1);
pub static PLAY: AtomicBool = AtomicBool::new(false);
pub fn pace() {
    let delay = match (BUSY.load(Relaxed), PLAY.load(Relaxed)) {
        (85.., true) => 200,
        (85.., _) => 75,
        (_, true) => 45,
        (60.., _) => 25,
        _ => 4,
    };
    std::thread::sleep(Duration::from_millis(delay))
}
#[derive(Default)]
struct Monitor {
    rx: Option<std::sync::mpsc::Receiver<(i32, i32)>>,
    last: (i32, i32),
    detailed: bool,
}
impl Monitor {
    fn sample(&mut self, detailed: bool) -> (i32, i32) {
        if self.detailed != detailed {
            self.rx = None;
            self.detailed = detailed;
        }
        if self.rx.is_none() {
            let (tx, rx) = std::sync::mpsc::sync_channel(2);
            self.rx = Some(rx);
            self.last = (-1, -1);
            std::thread::spawn(move || {
                let Some((q, disk, gpu)) = query(detailed) else {
                    return;
                };
                let mut db = vec![0u64; 8192];
                let mut gb = vec![0u64; if detailed { 262144 } else { 0 }];
                let pid = format!("pid_{}_", std::process::id());
                loop {
                    std::thread::sleep(Duration::from_millis(if detailed { 300 } else { 750 }));
                    let sample = if unsafe { PdhCollectQueryData(q) } == 0 {
                        (
                            measure(disk, None, &mut db).unwrap_or(-1),
                            measure(gpu, Some(&pid), &mut gb).unwrap_or(-1),
                        )
                    } else {
                        (-1, -1)
                    };
                    if tx.send(sample).is_err() {
                        break;
                    }
                }
                unsafe {
                    PdhCloseQuery(q);
                }
            });
        }
        if let Some(sample) = self.rx.as_ref().unwrap().try_iter().last() {
            self.last = sample;
        }
        self.last
    }
}
#[repr(C)]
#[derive(Default)]
struct Io {
    reads: u64,
    writes: u64,
    other: u64,
    read_bytes: u64,
    write_bytes: u64,
    other_bytes: u64,
}
extern "system" {
    fn GetProcessIoCounters(h: isize, io: *mut Io) -> i32;
}
pub fn io_bytes() -> (u64, u64) {
    let mut io = Io::default();
    unsafe {
        GetProcessIoCounters(-1, &mut io);
    }
    (io.read_bytes, io.write_bytes)
}
#[derive(Default)]
pub struct Stats {
    pressure: Option<Instant>,
    previous: Option<(Instant, u32, u32, u32, u32)>,
    resets: u32,
    pub test_minute: bool,
    pub active: bool,
    pub samples: Vec<String>,
    last: Option<Instant>,
    monitor: Monitor,
    run: usize,
    started: Option<Instant>,
    pub disk: i32,
    pub gpu: i32,
    pub memory: Option<(u64, u64)>,
    pub fps: Option<f64>,
    pub dropped: Option<u32>,
    rate: Option<(Instant, Instant, u32)>,
    budget_at: Option<Instant>,
}
fn number<T: ToString>(v: Option<T>) -> String {
    v.map(|n| n.to_string()).unwrap_or_default()
}
impl Stats {
    pub fn memory_pressure(&self) -> bool {
        self.memory
            .is_some_and(|(used, budget)| used >= budget - budget / 8)
    }
    fn sample_rate(&mut self, start: Instant, now: Instant, rendered: u32) {
        if let Some((id, t, n)) = self.rate {
            if id == start && rendered >= n {
                let dt = now.saturating_duration_since(t).as_secs_f64();
                if dt < 1.0 {
                    return;
                }
                self.fps = Some((rendered - n) as f64 / dt);
                self.rate = Some((start, now, rendered));
                return;
            }
        }
        self.fps = None;
        self.rate = Some((start, now, rendered));
    }
    pub fn defer_preload(&self) -> bool {
        self.memory_pressure()
            || self.disk >= 80
            || self.gpu >= 8500
            || self
                .pressure
                .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
    }
    fn observe(&mut self, start: Instant, f: u32, d: u32, (w, b): (u32, u32)) -> Option<u32> {
        let mut delta = None;
        if let Some((_, pf, pd, pw, pb)) = self.previous.filter(|prev| prev.0 == start) {
            if pf > f || pd > d {
                self.resets += 1;
            } else {
                delta = Some(d - pd);
            }
            if delta.unwrap_or_default() >= 2 || b > pb || w > pw || pf > f || pd > d {
                self.pressure = Some(Instant::now());
            }
        } else {
            self.resets = 0;
            self.pressure = None;
        }
        self.previous = Some((start, f, d, w, b));
        delta
    }
    pub fn tick(&mut self, p: Option<&super::Video>, preparing: bool) {
        PLAY.store(p.is_some_and(|p| p.playing()), Relaxed);
        if p.is_none() {
            self.rate = None;
            self.fps = None;
            self.dropped = None;
        }
        if !self.active && p.is_none() && !preparing {
            self.memory = None;
            self.budget_at = None;
            self.pressure = None;
            self.previous = None;
            self.disk = -1;
            self.gpu = -1;
            self.monitor = Monitor::default();
            BUSY.store(-1, Relaxed);
            return;
        }
        if self
            .last
            .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
        {
            return;
        }
        self.last = Some(Instant::now());
        if self
            .budget_at
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            self.memory = super::video::local_budget();
            self.budget_at = self.last;
        }
        // Use the same load guard with the diagnostics strip hidden.
        (self.disk, self.gpu) = self.monitor.sample(self.active || p.is_some());
        BUSY.store(self.disk, Relaxed);
        let counters = p.and_then(|v| Some((v.frames(false)?, v.frames(true)?)));
        self.dropped = counters.map(|(_, d)| d);
        if let Some((video, (f, _))) = p.zip(counters) {
            self.sample_rate(video.start, Instant::now(), f);
        } else {
            self.fps = None;
            self.rate = None;
        }
        let delta = p
            .zip(counters)
            .and_then(|(v, (f, d))| self.observe(v.start, f, d, v.events()));
        if !self.active {
            return;
        }
        let Some(p) = p.filter(|p| p.start.elapsed().as_secs() < 60) else {
            return;
        };
        if self.started != Some(p.start) {
            self.run += 1;
            self.started = Some(p.start);
        }
        let now = io_bytes();
        let gpu = if self.gpu < 0 {
            String::new()
        } else {
            format!("{:.2}", self.gpu as f64 / 100.)
        };
        let (waits, stalls) = p.events();
        if self.samples.len() >= 12000 {
            self.samples.drain(..240);
        }
        self.samples.push(format!(
            "{};{};{};{};0;{};{};{};{};{};{};{};{};{};{};{};{};{};{};{};{};{};{};{};{};{};{};{};{};{};{};{}",
            p.start.elapsed().as_millis(),
            number(p.first),
            (p.position() * 1000.) as u64,
            self.disk,
            self.run,
            p.warm as u8,
            number(p.ready_ms()),
            number(p.frame_ms()),
            number(p.rendered_ms),
            number(counters.map(|v| v.0)),
            number(counters.map(|v| v.1)),
            gpu,
            p.bytes(),
            now.0.saturating_sub(p.io.0),
            now.1.saturating_sub(p.io.1),
            preparing as u8,
            p.renderer(),
            number(p.metadata_ms()),
            number(p.playing_ms()),
            number(delta),
            self.resets,
            waits,
            stalls,
            self.defer_preload() as u8,
            p.revealed() as u8,
            p.bound() as u8,
            p.route_events(),
            number(self.fps.map(|v| format!("{v:.1}"))),
            number(self.memory.map(|m| m.0)),
            number(self.memory.map(|m| m.1)),
            p.restarted as u8
        ));
    }
    pub fn csv(&self) -> String {
        format!("elapsed_ms;position_response_ms;position_ms;disk_busy_percent;extracting;run;preloaded;open_to_frame_ms;take_to_frame_ms;render_observed_ms;frames;dropped;gpu_decode_percent;archive_bytes;process_read_bytes;process_write_bytes;next_open;renderer;open_to_metadata_ms;take_to_playing_ms;dropped_delta;counter_resets;waiting;stall_or_buffer;defer_preload;revealed;output_fixed;endpoint_events;render_fps;gpu_local_bytes;gpu_budget_bytes;startup_retry\r\n{}",self.samples.join("\r\n"))
    }
}

#[test]
fn throttle_recovers_and_tracks_resets() {
    let mut s = Stats::default();
    let t = Instant::now();
    assert_eq!(s.observe(t, 512, 1, (0, 0)), None);
    assert_eq!(s.observe(t, 18, 0, (0, 0)), None);
    assert_eq!(s.resets, 1);
    assert!(s.defer_preload());
    s.pressure = Some(t - Duration::from_secs(3));
    assert!(!s.defer_preload());
    assert_eq!(s.observe(t, 38, 2, (0, 0)), Some(2));
    assert!(s.defer_preload());
    assert_eq!(s.observe(t + Duration::from_secs(1), 5, 0, (0, 0)), None);
    assert_eq!(s.resets, 0);
    assert!(!s.defer_preload());
    s.disk = 85;
    assert!(s.defer_preload());
    s.disk = 0;
    s.gpu = 8500;
    assert!(s.defer_preload());
}

#[test]
fn fps_resets_on_restart_and_counter_wrap() {
    let mut s = Stats::default();
    let t = Instant::now();
    let later = t + Duration::from_secs(1);
    s.sample_rate(t, t, 12);
    s.sample_rate(t, later, 72);
    assert_eq!(s.fps, Some(60.0));
    s.sample_rate(t, later, 4);
    assert!(s.fps.is_none());
    s.sample_rate(later, later, 10);
    assert!(s.fps.is_none());
    s.memory = Some((875, 1000));
    assert!(s.defer_preload());
    s.memory = Some((500, 1000));
    assert!(!s.defer_preload());
}
