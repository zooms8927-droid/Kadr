use super::*;
use std::io::Write;
#[derive(Default)]
pub struct Trial {
    pub hardware: bool,
    copy: Option<outputs::Output>,
    pub duration: u64,
    next: u64,
    stage: u64,
    last: u64,
    peak: u32,
    loops: u64,
    failures: u64,
}
impl Trial {
    pub fn new(test: bool) -> Self {
        Self {
            hardware: test && std::env::var_os("KADR_TEST_HALL").is_some(),
            duration: if test {
                std::env::var("KADR_TEST_SOAK")
                    .ok()
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(0)
                    .min(14400)
            } else {
                0
            },
            ..Default::default()
        }
    }
    pub unsafe fn begin(&mut self, a: &mut App) {
        if self.hardware {
            println!("displays={}", GetSystemMetrics(SM_CMONITORS));
            if GetSystemMetrics(SM_CMONITORS) < 2 {
                self.hardware = false;
                return;
            }
            a.items = (1..=3)
                .map(|k| Arc::new(Cue::text(&format!("Проверка экрана · {k}"), "КАДР  0.5.0")))
                .collect();
            a.d.ctrl.prefs = json!({"fade":400});
            a.open_stage();
            let _ = ShowWindow(a.stage, SW_SHOWNOACTIVATE);
            if std::env::var_os("KADR_TEST_COPY").is_some() {
                let mut r = RECT::default();
                GetWindowRect(a.stage, &mut r).unwrap();
                self.copy = Some(
                    outputs::Output::new(ui::rect(r.left + 30, r.top + 30, 384, 216)).unwrap(),
                );
            }
            println!(
                "separate={} visible={} mic={:?}",
                MonitorFromWindow(a.main, MONITOR_DEFAULTTONEAREST)
                    != MonitorFromWindow(a.stage, MONITOR_DEFAULTTONEAREST),
                IsWindowVisible(a.stage).as_bool(),
                a.d.audio.start_mic(vec![], 1)
            );
        } else {
            let mut items = Vec::new();
            for i in 0..500 {
                items.push(Arc::new(Cue::text(&format!("Слайд {i}"), "Репетиция")));
            }
            items.extend(a.items.iter().filter(|c| c.kind == Kind::Video).cloned());
            a.items = items;
            assert!(a.items.len() > 500);
            println!("seconds={};cards={}", self.duration, a.items.len());
            println!("elapsed;cycles;errors;frames;dropped;disk;gpu_x100");
            a.d.stats.active = true;
        }
    }
    pub unsafe fn tick(&mut self, a: &mut App, ms: u64) -> bool {
        if self.hardware {
            self.peak = self.peak.max(a.d.audio.peak);
            if ms >= 6000 {
                a.d.audio.mic = None;
                println!(
                    "mic_peak={} fade_finished={}",
                    self.peak,
                    a.d.ctrl.fade.is_none()
                );
                return true;
            }
            if ms >= self.next {
                a.select(self.stage as usize);
                a.take().unwrap();
                if let Some(copy) = &mut self.copy {
                    assert!(copy.update(a.stage, HWND::default(), RECT::default(), true));
                    assert!(IsWindowVisible(copy.window()).as_bool());
                    println!("DWM copy {} OK", self.stage);
                }
                self.stage += 1;
                self.next = self.stage * 2000;
            }
            return false;
        }
        if ms / 1000 >= self.duration {
            println!("finished;{};{}", self.loops, self.failures);
            return true;
        }
        if ms >= self.next {
            if self.stage == 0 {
                let i = (self.loops * 37 % 500) as usize;
                a.select(i);
                a.take().unwrap();
                let r = size(a.main);
                let mut canvas = std::mem::take(&mut a.d.ctrl.graphics);
                let ok = canvas.paint(a.main, r, |dc| ui::paint(a, dc, r.right, r.bottom));
                a.d.ctrl.graphics = canvas;
                if self.loops == 0 {
                    println!("direct2d={ok}");
                }
                self.stage = 1;
                self.next = ms + 700;
            } else if self.stage == 1 {
                a.select(500 + self.loops as usize % (a.items.len() - 500));
                if a.take().is_err() {
                    self.failures += 1;
                }
                self.next = ms + 8500;
                self.stage = 2;
            } else {
                if a.player
                    .as_ref()
                    .is_none_or(|p| p.rendered_ms.is_none() || p.error() != 0 || p.position() < 1.)
                {
                    self.failures += 1;
                }
                a.black();
                self.loops += 1;
                self.stage = 0;
                self.next = ms + 200;
                a.d.stats.samples.clear();
            }
        }
        if ms >= self.last {
            self.last = ms + 5000;
            let (frames, drops) = a
                .player
                .as_ref()
                .map(|p| (p.frames(false).unwrap_or(0), p.frames(true).unwrap_or(0)))
                .unwrap_or_default();
            println!(
                "{};{};{};{};{};{};{}",
                ms, self.loops, self.failures, frames, drops, a.d.stats.disk, a.d.stats.gpu
            );
            let _ = std::io::stdout().flush();
        }
        false
    }
}
