use super::*;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicU32, Ordering};
#[derive(Default)]
pub struct Audio {
    pub music: Option<Player>,
    pub pad: Option<Player>,
    pub tail: Option<Player>,
    fade: Option<Instant>,
    pub manual: bool,
    pub keys: bool,
    pub mic: Option<cpal::Stream>,
    pub level: Arc<AtomicU32>,
    pub voice: u8,
    pub peak: u32,
    pub gain: f32,
    pub low: f32,
    pub threshold: f32,
    pub seen: bool,
    pub volume: f32,
}
impl Audio {
    pub unsafe fn microphone(&mut self) -> Result<Option<(HMENU, popup::Picker)>, String> {
        if self.mic.take().is_some() {
            self.level.store(0, Ordering::Relaxed);
            return Ok(None);
        }
        let host = cpal::default_host();
        let devices = host
            .input_devices()
            .map_err(|e| e.to_string())?
            .collect::<Vec<_>>();
        let m = CreatePopupMenu().map_err(|e| e.to_string())?;
        let _ = AppendMenuW(m, MF_STRING, 1, w!("По умолчанию"));
        for (i, d) in devices.iter().enumerate() {
            let _ = AppendMenuW(
                m,
                MF_STRING,
                i + 2,
                &HSTRING::from(d.name().unwrap_or_else(|_| "Вход".into())),
            );
        }
        Ok(Some((m, popup::Picker::Mic(devices))))
    }
    pub fn start_mic(&mut self, devices: Vec<cpal::Device>, k: usize) -> Result<(), String> {
        let host = cpal::default_host();
        let d = if k == 1 {
            host.default_input_device()
        } else {
            devices.into_iter().nth(k - 2)
        }
        .ok_or("Нет микрофона")?;
        let c = d.default_input_config().map_err(|e| e.to_string())?;
        let level = self.level.clone();
        let stream = d
            .build_input_stream(
                &c.into(),
                move |v: &[f32], _| {
                    let rms = (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt();
                    level.fetch_max((rms * 1000.) as u32, Ordering::Relaxed);
                },
                |_| {},
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        self.mic = Some(stream);
        Ok(())
    }
    pub unsafe fn key(&self, n: usize) {
        if !self.keys {
            return;
        }
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        let key = [0xb1, 0xb3, 0xb0][n];
        keybd_event(key, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(key, 0, KEYEVENTF_KEYUP, 0)
    }
}
impl App {
    pub unsafe fn song(&mut self, idx: usize, pad: bool) -> Result<(), String> {
        let h = &self.d.doc.header;
        let b = &h[if pad { "pads" } else { "queue" }][idx];
        let c = self.d.doc.media(b).ok_or("Нет аудиофайла")?;
        let path = c.path().map_err(|e| e.to_string())?;
        let a = &mut self.d.audio;
        let cross = h["extras"]["audioPrefs"]["cross"].as_f64().unwrap_or(0.) > 0.
            && a.music.as_ref().is_some_and(Player::playing);
        let p = Player::new(
            path,
            self.d.sound,
            if pad {
                1.
            } else if cross {
                0.
            } else {
                a.gain
            },
        )
        .map_err(|e| e.to_string())?;
        p.mf.Play().map_err(|e| e.to_string())?;
        if pad {
            a.pad = Some(p)
        } else {
            if cross {
                a.tail = a.music.take();
                a.fade = Some(Instant::now())
            } else {
                a.tail = None;
                a.fade = None
            }
            a.music = Some(p);
            a.seen = false;
            self.d.doc.header["idx"] = json!(idx);
        }
        self.status = c.title;
        Ok(())
    }
    pub unsafe fn mix(&mut self) {
        let a = &mut self.d.audio;
        let current = a.level.swap(0, Ordering::Relaxed);
        if current / 10 != a.peak / 10 {
            repaint(self.main)
        }
        a.peak = current;
        if current as f32 > a.threshold {
            a.voice = 6
        } else {
            a.voice = a.voice.saturating_sub(1)
        }
        let h = &self.d.doc.header;
        let pref = &h["extras"]["audioPrefs"];
        let duck = a.manual
            || a.voice > 0
            || (pref["video"] == true
                && self.player.as_ref().is_some_and(Video::playing)
                && self.live.as_ref().is_some_and(|x| x.gain > 0.))
            || (pref["pad"] == true && a.pad.as_ref().is_some_and(Player::playing));
        let target = a.gain
            * if duck { a.low } else { 1. }
            * if self.d.hold {
                pref["pause"].as_f64().unwrap_or(100.).clamp(0., 100.) as f32 / 100.
            } else {
                1.
            };
        let step = 0.1 / pref["fade"].as_f64().unwrap_or(0.).clamp(0.1, 5.) as f32;
        a.volume += (target - a.volume).clamp(-step, step);
        let cross = pref["cross"].as_f64().unwrap_or(0.).clamp(0., 5.);
        let ratio = a.fade.map_or(1., |t| {
            (t.elapsed().as_secs_f64() / cross.max(0.01)).min(1.) as f32
        });
        if ratio >= 1. {
            a.tail = None;
            a.fade = None
        }
        if let Some(t) = &a.tail {
            let _ = t.mf.SetVolume(a.volume * (1. - ratio));
        }
        if let Some(p) = &a.music {
            let _ = p.mf.SetVolume(a.volume * ratio);
            if p.playing() {
                a.seen = true
            }
            let n = h["queue"].as_array().map_or(0, Vec::len);
            let i = h["idx"].as_u64().unwrap_or(0).min(n as u64) as usize;
            let ended = a.seen && p.mf.GetState().is_ok_and(|s| s.0 == 1);
            let blend = cross > 0.
                && n > 1
                && p.playing()
                && p.duration() > 2. * cross
                && p.duration() - p.position() <= cross
                && h["repeat"] != "one"
                && a.tail.is_none();
            if ended || blend {
                let next = if h["repeat"] == "one" {
                    Some(i)
                } else if i + 1 < n {
                    Some(i + 1)
                } else if h["repeat"] == "all" {
                    Some(0)
                } else {
                    None
                };
                if let Some(j) = next {
                    if let Err(e) = self.song(j, false) {
                        self.status = e;
                        self.d.audio.music = None
                    }
                } else if ended {
                    a.music = None
                }
            }
        }
    }
}
