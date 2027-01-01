#![windows_subsystem = "windows"]
mod audio;
mod clicker;
mod control;
mod desk;
mod disk;
mod forms;
mod frames;
mod graphics;
mod media;
mod outputs;
mod segment;
mod trial;
mod video;
mod view;
use video::Video;
mod menu;
mod phone;
mod popup;
mod reliability;
mod slides;
mod stage;
use serde_json::{json, Value};
mod show;
mod ui;
use media::Player;
use show::{Cue, Kind};
use std::{
    cell::RefCell,
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    rc::Rc,
    sync::{mpsc, Arc},
    time::Instant,
};
use ui::Image;
use windows::{
    core::{w, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::{
            Gdi::*,
            GdiPlus::{GdiplusShutdown, GdiplusStartup, GdiplusStartupInput},
        },
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{
            Controls::Dialogs::*,
            HiDpi::*,
            Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture},
            Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP},
            WindowsAndMessaging::*,
        },
    },
};

#[derive(Clone, Copy)]
enum Action {
    Slider(usize),
    Group(usize),
    Menu,
    Cmd(usize),
    Open,
    Take,
    Next,
    Prev,
    Select(usize),
    Pause,
    Black,
    Seek(i32),
    Stage,
}
struct App {
    logo: Option<Rc<Image>>,
    d: desk::Desk,
    last_video: Option<(u64, bool, bool, Option<u128>)>,
    preparing: Option<Video>,
    booted: Instant,
    idle_since: Instant,
    warm_failed: std::sync::Weak<Cue>,
    main: HWND,
    stage: HWND,
    visible: bool,
    player: Option<Video>,
    preview: Option<Rc<Image>>,
    on_air: Option<Rc<Image>>,
    live: Option<Arc<Cue>>,
    items: Vec<Arc<Cue>>,
    selected: usize,
    top: usize,
    rows: usize,
    hits: Vec<(RECT, Action)>,
    status: String,
    test: bool,
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
unsafe fn repaint(h: HWND) {
    let _ = InvalidateRect(h, None, false);
}
unsafe fn size(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = GetClientRect(hwnd, &mut r);
    r
}
fn files(owner: HWND) -> Vec<PathBuf> {
    let mut buf = vec![0u16; 65536];
    let filter=HSTRING::from("Материалы КАДР\0*.kadr;*.mp4;*.mov;*.m4v;*.wmv;*.avi;*.webm;*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif;*.mp3;*.wav;*.m4a;*.ogg;*.aac;*.flac;*.pdf;*.ppt*;*.pps*;*.pot*;*.odp;*.otp;*.fodp;*.sxi;*.sti\0\0");
    let mut of = OPENFILENAMEW {
        hwndOwner: owner,
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        Flags: OFN_EXPLORER | OFN_ALLOWMULTISELECT | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut of) }.as_bool() {
        return Vec::new();
    }
    let mut parts = buf
        .split(|c| *c == 0)
        .take_while(|p| !p.is_empty())
        .map(|p| PathBuf::from(OsString::from_wide(p)));
    let Some(first) = parts.next() else {
        return vec![];
    };
    let mut paths: Vec<_> = parts.map(|p| first.join(p)).collect();
    if paths.is_empty() {
        paths.push(first)
    }
    paths
}
unsafe extern "system" fn monitors(m: HMONITOR, _: HDC, r: *mut RECT, data: LPARAM) -> BOOL {
    let list = &mut *(data.0 as *mut Vec<(HMONITOR, RECT)>);
    list.push((m, *r));
    true.into()
}
impl App {
    unsafe fn open_stage(&mut self) {
        if self.d.ctrl.disconnected {
            self.status = "Экран отключён · выберите выход в меню экранов".into();
            return;
        }
        if let Some(r) = self.stage_rect() {
            SetWindowLongPtrW(
                self.stage,
                GWL_STYLE,
                (WS_POPUP | WS_CLIPCHILDREN).0 as isize,
            );
            let _ = SetWindowPos(
                self.stage,
                HWND_TOPMOST,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_FRAMECHANGED | SWP_NOACTIVATE,
            );
        } else {
            SetWindowLongPtrW(
                self.stage,
                GWL_STYLE,
                (WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN).0 as isize,
            );
            let _ = SetWindowPos(
                self.stage,
                HWND_NOTOPMOST,
                70,
                80,
                720,
                445,
                SWP_FRAMECHANGED | SWP_NOACTIVATE,
            );
        }
        if !self.test && !self.d.ctrl.rehearsal {
            let _ = ShowWindow(self.stage, SW_SHOWNOACTIVATE);
        }
        self.d.ctrl.disconnected = false;
        self.visible = true;
        self.surfaces();
        repaint(self.stage);
    }
    unsafe fn load(&mut self, paths: Vec<PathBuf>) {
        self.import(paths)
    }
    unsafe fn choose(&mut self, i: usize) {
        if i >= self.items.len() {
            return;
        }
        self.select(i);
        if self.d.direct
            && !self.d.hold
            && !self.d.board
            && matches!(self.items[i].kind, Kind::Image | Kind::Text)
        {
            if let Err(e) = self.take() {
                self.status = e
            }
        }
        self.surfaces();
    }
    unsafe fn video_events(&mut self) {
        if let Some(p) = &mut self.preparing {
            p.update();
        }
        if let Some(p) = &mut self.d.preview_player {
            p.update();
            if p.error() != 0 {
                self.status = format!("Ошибка предпросмотра · {:08X}", p.error());
                self.d.preview_player = None;
                self.panel_surfaces();
                repaint(self.main);
            }
        }
        if let Some(p) = &mut self.d.break_player {
            p.update();
        }
        if let Some(p) = &mut self.player {
            p.update();
            p.guard_start();
            if p.revealed() && p.error() == 0 {
                self.d.ctrl.prior = None;
                self.d.ctrl.retiring = None;
            }
            if p.error() != 0 {
                self.status = format!("Ошибка воспроизведения · {:08X}", p.error());
                // Roll back a failed take to the last visible material. A
                // previous video stays paused until the operator resumes it.
                self.player = self.d.ctrl.retiring.take();
                if let Some(old) = &self.player {
                    let _ = old.mf.SetMuted(self.test || old.cue.gain == 0.);
                    self.live = Some(old.cue.clone());
                    self.on_air = None;
                } else if let Some((cue, pic)) = self.d.ctrl.prior.take() {
                    self.live = Some(cue);
                    self.on_air = pic;
                } else {
                    self.live = None;
                    self.on_air = None;
                }
                self.surfaces();
                repaint(self.stage);
                repaint(self.main);
            }
        }
    }
    unsafe fn prepare_next(&mut self) {
        // Release speculative decoder surfaces under memory pressure.
        if self.d.stats.memory_pressure() {
            self.preparing = None;
            self.idle_since = Instant::now();
            return;
        }
        if self.d.ctrl.retiring.is_some()
            || self.d.ctrl.check.is_some()
            || self.d.no_preload
            || self.d.hold
            || self.d.board
            || self.idle_since.elapsed().as_millis()
                < if self
                    .items
                    .get(self.selected)
                    .is_some_and(|c| c.kind == Kind::Video)
                {
                    90
                } else {
                    180
                }
            || self.d.preview_player.is_some()
            || self.d.pin.is_some()
            || self.d.export.is_some()
        {
            return;
        }
        let active = self.player.as_ref().map(|p| &p.cue);
        let target = self.items.iter().skip(self.selected).find(|c| {
            c.kind == Kind::Video
                && !c.raw["sourceCue"].is_object()
                && !active.is_some_and(|v| Arc::ptr_eq(c, v))
        });
        let Some(c) = target else {
            self.preparing = None;
            return;
        };
        if let Some(p) = &self.preparing {
            if Arc::ptr_eq(c, &p.cue) {
                if p.error() != 0 || (!p.ready() && p.start.elapsed().as_secs() >= 15) {
                    self.warm_failed = Arc::downgrade(c);
                    self.preparing = None;
                }
                return;
            }
        }
        self.preparing = None;
        if self.d.stats.defer_preload()
            || self.warm_failed.ptr_eq(&Arc::downgrade(c))
            || self
                .player
                .as_ref()
                .is_some_and(|p| p.rendered_ms.is_none() || p.start.elapsed().as_millis() < 1200)
        {
            return;
        }
        match Video::open(c.clone(), self.stage, self.main, !self.d.follow_audio) {
            Ok(p) => self.preparing = Some(p),
            Err(_) => self.warm_failed = Arc::downgrade(c),
        }
    }
    unsafe fn select(&mut self, i: usize) {
        self.d.ctrl.step = 0;
        self.d.ctrl.offset = 0;
        if let Some(item) = self.items.get(i) {
            self.d.preview_player = None;
            self.selected = i;
            if let Some(k) = self.d.doc.header["extras"]["blocks"]
                .as_array()
                .and_then(|b| b.iter().position(|x| x["id"] == item.raw["block"]))
            {
                self.d.folded.retain(|v| *v != k)
            }
            let start = self.span(i).0;
            let j = self
                .rows_for_view()
                .iter()
                .position(|row| matches!(row,desk::Row::Card(v) if *v==start))
                .unwrap_or(0);
            self.top = self.top.min(j).max((j + 1).saturating_sub(self.rows));
            self.idle_since = Instant::now();
            if item.kind == Kind::Video {
                self.preview = None;
                self.d.preview_source = Default::default();
                self.status = "Видео · запуск только по команде".into();
                return;
            }
            if self.preview.is_none() || !self.d.preview_source.ptr_eq(&Arc::downgrade(item)) {
                self.preview = Image::load(item);
                self.d.preview_source = Arc::downgrade(item);
            }
            self.status = match item.kind {
                Kind::Unsupported if item.raw["sourceCue"].is_object() => {
                    "Источник · подготовка через правую кнопку"
                }
                Kind::Unsupported => "Формат недоступен",
                Kind::Video => "Видео  ·  запуск только по команде",
                Kind::Image if self.preview.is_none() => "Не удалось открыть слайд",
                _ => "Готово к показу",
            }
            .into()
        }
    }
    unsafe fn take(&mut self) -> Result<(), String> {
        let cue = self
            .items
            .get(self.selected)
            .ok_or("Добавьте материал")?
            .clone();
        if cue.kind == Kind::Unsupported && !cue.raw["sourceCue"].is_object() {
            return Err("Материал не поддерживается".into());
        }
        if cue.kind == Kind::Image && self.preview.is_none() {
            return Err("Проверьте файл изображения".into());
        }
        if self.d.ctrl.disconnected {
            return Err("Экран отключён · выберите выход в меню экранов".into());
        }
        if !self.visible {
            self.open_stage()
        }
        self.d.preview_player = None;
        let cast = if cue.raw["sourceCue"].is_object() {
            let (_, hw) = self
                .d
                .ready
                .as_ref()
                .filter(|(c, hw)| Arc::ptr_eq(c, &cue) && IsWindow(*hw).as_bool())
                .ok_or("Сначала подготовьте окно на ПК")?;
            Some(stage::Mirror::new(self.stage, *hw).ok_or("Не удалось подключить окно")?)
        } else {
            None
        };
        let next = if cue.kind == Kind::Video {
            disk::PLAY.store(true, std::sync::atomic::Ordering::Relaxed);
            let started = Instant::now();
            let io = disk::io_bytes();
            let mut p =
                if self.preparing.as_mut().is_some_and(|p| {
                    Arc::ptr_eq(&p.cue, &cue) && p.error() == 0 && p.refresh_route()
                }) {
                    self.preparing.take().unwrap()
                } else {
                    self.preparing = None;
                    Video::open(cue.clone(), self.stage, self.main, !self.d.follow_audio)
                        .map_err(|e| format!("Ошибка открытия видео · {:08X}", e.code().0))?
                };
            if let Some((_, at)) = self
                .d
                .ctrl
                .resume
                .as_ref()
                .filter(|(c, _)| Arc::ptr_eq(c, &cue))
            {
                p.resume_from(*at);
            }
            p.activate(if self.test { 0. } else { cue.gain })
                .map_err(|e| e.to_string())?;
            self.d.ctrl.resume = None;
            p.start = started;
            p.io = io;
            self.idle_since = Instant::now();
            Some(p)
        } else {
            None
        };
        if self.d.cast.is_some() && cast.is_none() {
            self.d.pre = None;
            self.d.ready = None
        }
        self.d.break_player = None;
        self.d.cast = cast;
        self.d.screen = false;
        self.d.hold = false;
        self.d.board = false;
        if let Some(c) = self
            .live
            .as_ref()
            .filter(|c| matches!(c.kind, Kind::Text | Kind::Image))
        {
            self.d.previous = Some(c.clone())
        }
        if !self.d.marks.iter().any(|v| Arc::ptr_eq(v, &cue)) {
            self.d.marks.push(cue.clone())
        }
        // If a second take arrives during startup, keep the visible source,
        // not an intermediate player that has never presented a frame.
        let pending = self.player.as_ref().is_some_and(|p| !p.revealed());
        let prior = if pending {
            self.d.ctrl.prior.take()
        } else {
            None
        };
        self.stop_fade();
        if cue.kind == Kind::Video {
            self.d.ctrl.prior = prior;
            if let Some(old) = self
                .live
                .as_ref()
                .filter(|c| matches!(c.kind, Kind::Image | Kind::Text))
            {
                self.d.ctrl.prior = Some((old.clone(), self.on_air.clone()));
            }
        }
        if self.d.ctrl.fade_ms() > 0 && matches!(cue.kind, Kind::Image | Kind::Text) {
            if let Some(old) = self
                .live
                .as_ref()
                .filter(|c| matches!(c.kind, Kind::Image | Kind::Text) && !Arc::ptr_eq(c, &cue))
            {
                self.d.ctrl.prior = Some((old.clone(), self.on_air.clone()));
                self.d.ctrl.fade = Some(Instant::now());
                SetTimer(self.main, 4, 16, None);
            }
        }
        self.last_video = None;
        if let Some(mut old) = self.player.take() {
            if old.revealed() {
                let _ = old.mf.SetMuted(true);
                let _ = old.pause();
                self.d.ctrl.retiring = Some(old);
            }
        }
        if next.is_none() {
            if let Some(old) = self.d.ctrl.retiring.take() {
                if self.d.cast.is_none() && self.visible && !self.test {
                    self.replace_video(&old, &cue);
                }
            }
        }
        self.d.ctrl.view.revision += 1;
        self.d.ctrl.view.peek = None;
        self.d.ctrl.view.bmp = None;
        self.player = next;
        if !self.test && self.player.is_some() {
            SetTimer(self.main, 2, 15, None);
        }
        self.on_air = self.preview.clone();
        let advance = self.d.advance && matches!(cue.kind, Kind::Image | Kind::Text);
        self.live = Some(cue);
        if advance {
            self.select(self.selected + 1)
        }
        self.surfaces();
        self.status = "В эфире".into();
        repaint(self.stage);
        Ok(())
    }
    unsafe fn replace_video(&self, old: &Video, cue: &Cue) {
        // WS_CLIPCHILDREN excludes the video from WM_PAINT. Prepare pixels
        // before hiding it, then replace the uncovered client area in one blit.
        let r = size(self.stage);
        let dc = GetDC(self.stage);
        if dc.is_invalid() {
            return;
        }
        if let Some(buf) = ui::Buffer::new(dc, r.right, r.bottom) {
            ui::frame(buf.dc, r, Some(cue), self.preview.as_deref(), true);
            old.visibility(false);
            let _ = BitBlt(dc, 0, 0, r.right, r.bottom, buf.dc, 0, 0, SRCCOPY);
        }
        let _ = ReleaseDC(self.stage, dc);
    }
    unsafe fn black(&mut self) {
        self.stop_fade();
        self.d.ctrl.retiring = None;
        self.preparing = None;
        self.d.ctrl.view.peek = None;
        self.d.ctrl.view.bmp = None;
        self.d.break_player = None;
        if self.d.cast.is_some() {
            self.d.ready = None;
            self.d.pre = None
        }
        self.d.cast = None;
        self.d.screen = false;
        self.d.board = false;
        self.d.hold = false;
        self.d.timer = false;
        self.d.deadline = None;
        self.d.left = 0;
        self.player = None;
        self.live = None;
        self.on_air = None;
        self.status = "Эфир остановлен".into();
        repaint(self.stage)
    }
    unsafe fn action(&mut self, a: Action) {
        match a {
            Action::Group(i) => {
                if self.d.folded.contains(&i) {
                    self.d.folded.retain(|v| *v != i)
                } else {
                    self.d.folded.push(i)
                }
            }
            Action::Menu => {
                self.d.tools = !self.d.tools;
                if self.d.tools {
                    self.menu_motion()
                }
                self.d.flyout = menu::State::default();
                self.d.qr = false
            }
            Action::Cmd(n) => self.command(n),
            Action::Open => self.load(files(self.main)),
            Action::Select(i) => {
                self.d.ctrl.selection.clear();
                self.choose(i)
            }
            Action::Next => self.choose(self.selected + 1),
            Action::Prev => self.choose(self.selected.saturating_sub(1)),
            Action::Take => {
                if let Err(e) = self.take() {
                    self.status = e
                }
            }
            Action::Stage => {
                if self.visible || self.d.ctrl.disconnected {
                    if self.protect_show()
                        && !self.test
                        && !self.confirm("Остановить показ и закрыть экран зала?")
                    {
                        return;
                    }
                    self.close_stage();
                } else {
                    self.open_stage()
                }
            }
            Action::Black => self.black(),
            Action::Pause if self.d.ctrl.disconnected => {
                self.status = "Экран отключён · видео остаётся на паузе".into()
            }
            Action::Pause if self.d.hold => self.command(5),
            Action::Pause => {
                if let Some(p) = &mut self.player {
                    let result = if p.playing() {
                        p.pause()
                    } else {
                        if p.ended {
                            let _ = p.seek(self.live.as_ref().map_or(0., |c| c.start));
                        }
                        p.resume()
                    };
                    if let Err(e) = result {
                        self.status = e.to_string()
                    }
                }
            }
            Action::Slider(_) => {}
            Action::Seek(n) => {
                if let (Some(p), Some(cue)) = (&mut self.player, &self.live) {
                    let max = if cue.end > cue.start {
                        cue.end.min(p.duration())
                    } else {
                        p.duration()
                    };
                    let to = (p.position() + n as f64).min(max - 0.1).max(cue.start);
                    if let Err(e) = p.seek(to) {
                        self.status = e.to_string()
                    }
                }
            }
        }
        self.surfaces();
        repaint(self.main)
    }
    unsafe fn tick(&mut self) {
        self.finish_load();
        if self.d.thumbs.poll() {
            repaint(self.main);
        }
        self.tasks();
        let mut end = None;
        self.video_events();
        if !self.test {
            self.prepare_next();
        }
        if let (Some(p), Some(c)) = (&mut self.player, &self.live) {
            let pos = p.position();
            let before = p.ended;
            if p.first.is_none() && p.playing() && pos > c.start {
                p.first = Some(p.start.elapsed().as_millis());
            }
            if p.playing()
                && !p.ended
                && ((c.end > c.start && pos >= c.end)
                    || (p.duration() > 0.2 && pos >= p.duration() - 0.11))
            {
                let _ = p.pause();
                p.ended = true
            }
            if p.mf.IsEnded().as_bool() && !p.ended {
                p.ended = true
            }
            if self.d.edit.is_none()
                && self
                    .items
                    .get(self.selected)
                    .is_some_and(|i| Arc::ptr_eq(i, c))
            {
                self.status = if p.ended {
                    "Фрагмент завершён"
                } else if p.playing() && p.rendered_ms.is_none() {
                    "Запуск видео…"
                } else if p.playing() {
                    "Идёт видео"
                } else {
                    "Стоп-кадр"
                }
                .into();
            }
            if p.ended && !before {
                end = Some(c.clone())
            }
            let state = (pos as u64, p.playing(), p.ended, p.first);
            if self.last_video != Some(state) {
                self.last_video = Some(state);
                repaint(self.main)
            }
        }
        if let Some(c) = end {
            match c.raw["clip"]["end"].as_str() {
                Some("loop") => self.command(10),
                Some("pause") => self.command(5),
                Some("black") => self.action(Action::Black),
                Some(mode @ ("return" | "slide")) => {
                    let next = if mode == "slide" {
                        self.items
                            .iter()
                            .position(|v| Arc::ptr_eq(v, &c))
                            .map(|i| i + 1)
                    } else {
                        self.d
                            .previous
                            .as_ref()
                            .and_then(|v| self.items.iter().position(|x| Arc::ptr_eq(x, v)))
                    };
                    if let Some(i) = next.filter(|i| {
                        self.items
                            .get(*i)
                            .is_some_and(|x| matches!(x.kind, Kind::Image | Kind::Text))
                    }) {
                        self.select(i);
                        self.action(Action::Take)
                    }
                }
                _ => {}
            }
        }
    }
    unsafe fn menu_pick(&mut self, cmd: Option<usize>) {
        if let Some(n) = cmd {
            if !menu::enabled(&self.d, n) || !menu::children(n).is_empty() {
                repaint(self.main);
                return;
            }
        }
        self.d.tools = false;
        self.d.drag = None;
        self.panel_surfaces();
        repaint(self.main);
        if let Some(n) = cmd {
            self.command(n);
        }
    }
    unsafe fn draw(&mut self, h: HWND) {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut paint);
        let r = size(h);
        if h == self.d.timer_hw {
            let seconds = self.d.seconds();
            self.d
                .timer_buf
                .draw(dc, r, |buf| ui::timer(buf, r, seconds));
        } else if h == self.d.overlay {
            if let Some(p) = self
                .d
                .break_player
                .as_mut()
                .filter(|_| self.d.hold && !self.d.board)
            {
                p.resize();
            } else {
                let mut cache = std::mem::take(&mut self.d.layer_buf);
                cache.draw(dc, r, |buf| ui::overlay(self, buf, r));
                self.d.layer_buf = cache;
            }
        } else if h == self.stage && self.d.screen {
            self.desktop(dc, r)
        } else if h == self.stage {
            if let Some(p) = &mut self.player {
                if let Some(old) = self.d.ctrl.retiring.as_mut() {
                    old.resize();
                }
                if !p.revealed() {
                    if let Some((prev, pic)) = self.d.ctrl.prior.as_ref() {
                        ui::frame(dc, r, Some(prev), pic.as_deref(), true);
                    }
                }
                p.resize();
            } else {
                self.stage_frame(dc, r);
            }
        } else if r.right > 0 && r.bottom > 0 {
            let mut canvas = std::mem::take(&mut self.d.ctrl.graphics);
            // Present the first window without synchronously bringing up the GPU driver.
            let drawn = (canvas.initialized()
                || (self.booted.elapsed().as_millis() > 600
                    && self.idle_since.elapsed().as_millis() > 300
                    && self.d.drag.is_none()
                    && self.d.ctrl.step == 0
                    && self.d.ctrl.scroll == 0
                    && self.player.is_none()))
                && canvas.paint(self.main, r, |buf| ui::scaled(self, buf, r.right, r.bottom));
            self.d.ctrl.graphics = canvas;
            if drawn {
                self.d.main_buf = Default::default();
            } else {
                let mut cache = std::mem::take(&mut self.d.main_buf);
                cache.draw(dc, r, |buf| ui::scaled(self, buf, r.right, r.bottom));
                self.d.main_buf = cache;
            }
        }
        let _ = EndPaint(h, &paint);
    }
}
unsafe extern "system" fn wnd(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if matches!(msg, WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX) {
        let dc = HDC(wp.0 as _);
        SetTextColor(dc, COLORREF(0xfff3f0));
        SetBkColor(dc, COLORREF(0x392e2c));
        SetDCBrushColor(dc, COLORREF(0x392e2c));
        return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
    }
    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }
    let handled = APP.with(|cell| {
        let Ok(mut state) = cell.try_borrow_mut() else {
            return false;
        };
        let Some(a) = state.as_mut() else {
            return false;
        };
        let z = if h == a.main
            && matches!(
                msg,
                WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSEMOVE | WM_MOUSEWHEEL
            ) {
            a.scale()
        } else {
            100
        };
        let lp = if z != 100 && msg != WM_MOUSEWHEEL {
            let x = (lp.0 as i16 as i32) * 100 / z;
            let y = ((lp.0 >> 16) as i16 as i32) * 100 / z;
            LPARAM(((y << 16) | (x & 65535)) as isize)
        } else {
            lp
        };
        if h == a.main {
            if matches!(msg, WM_KILLFOCUS | WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
                a.d.ctrl.view.learn = None;
            }
            if matches!(msg, WM_KILLFOCUS | WM_LBUTTONDOWN | WM_RBUTTONDOWN)
                && a.d.ctrl.learning.take().is_some()
            {
                a.status = "Назначение отменено".into();
                repaint(h);
            }
            if let Some(ctx) = &mut a.d.popup {
                let x = lp.0 as i16 as i32;
                let y = (lp.0 >> 16) as i16 as i32;
                match msg {
                    WM_MOUSEMOVE => {
                        if ctx.hover(x, y) {
                            repaint(h)
                        }
                        return true;
                    }
                    WM_TIMER => {
                        if ctx.settle() {
                            repaint(h)
                        }
                    }
                    WM_MOUSEWHEEL => {
                        let mut pt = POINT { x, y };
                        let _ = ScreenToClient(h, &mut pt);
                        pt.x = pt.x * 100 / z;
                        pt.y = pt.y * 100 / z;
                        ctx.scroll(pt.x, pt.y, if (wp.0 >> 16) as i16 > 0 { -1 } else { 1 });
                        repaint(h);
                        return true;
                    }
                    WM_KEYDOWN => {
                        if !matches!(wp.0, 13 | 32 | 27) || lp.0 & (1 << 30) == 0 {
                            if let Some(n) = ctx.key(wp.0) {
                                a.popup_result(n)
                            }
                            repaint(h);
                        }
                        return true;
                    }
                    WM_LBUTTONDOWN | WM_RBUTTONDOWN => return true,
                    WM_LBUTTONUP | WM_RBUTTONUP => {
                        if let Some(n) = ctx.click(x, y) {
                            a.popup_result(n)
                        }
                        repaint(h);
                        return true;
                    }
                    WM_ACTIVATE if wp.0 & 0xffff == 0 => a.popup_result(0),
                    WM_SIZE | WM_DROPFILES | WM_CLOSE | WM_DISPLAYCHANGE => a.popup_result(0),
                    _ => {}
                }
            }
        }
        match msg {
            WM_PAINT => a.draw(h),
            WM_MOVE if h == a.stage => a.surfaces(),
            WM_EXITSIZEMOVE if h == a.main => a.save_rect(),
            WM_SIZE => {
                if h == a.main && a.d.edit.is_some() {
                    let r = size(h);
                    a.d.form.position(r.right, r.bottom, a.scale())
                }

                if h == a.main || h == a.stage {
                    a.surfaces()
                }
                repaint(h)
            }
            WM_MOUSEMOVE if h == a.main && a.d.tools => {
                if a.d
                    .flyout
                    .hover(lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32)
                {
                    repaint(h)
                }
            }
            WM_LBUTTONUP if h == a.main && a.d.tools => {
                let cmd =
                    a.d.flyout
                        .click(lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
                a.menu_pick(cmd)
            }
            WM_RBUTTONUP if h == a.main && a.d.tools => a.menu_pick(None),
            WM_MOUSEWHEEL | WM_LBUTTONDOWN if h == a.main && a.d.tools => {}
            WM_KEYDOWN if h == a.main && a.d.tools => match wp.0 {
                27 | 119 if lp.0 & (1 << 30) == 0 => a.menu_pick(None),
                70 if GetKeyState(17) < 0 => a.menu_pick(Some(15)),
                13 | 32 if lp.0 & (1 << 30) != 0 => {}
                key => {
                    if let Some(n) = a.d.flyout.key(key) {
                        a.menu_pick(Some(n))
                    } else {
                        repaint(h)
                    }
                }
            },
            WM_ACTIVATE if h == a.main && a.d.tools && wp.0 & 0xffff == 0 => a.menu_pick(None),
            WM_RBUTTONUP if h == a.main && a.d.edit.is_none() => {
                let x = lp.0 as i16 as i32;
                let y = (lp.0 >> 16) as i16 as i32;
                if let Some((_, Action::Select(i))) = a
                    .hits
                    .iter()
                    .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
                    .copied()
                {
                    if !a.items.get(i).is_some_and(|c| a.d.ctrl.chosen(c)) {
                        a.d.ctrl.selection.clear();
                    }
                    a.select(i)
                }
                a.d.ctrl.view.edge = 0;
                a.d.ctrl.view.ghost = None;
                a.d.ctrl.hover = None;
                let hit = a
                    .hits
                    .iter()
                    .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
                    .map(|(_, a)| *a);
                a.d.tools = false;
                a.context(hit);
                a.surfaces();
                repaint(h)
            }
            WM_SYSKEYDOWN if wp.0 == 121 && GetKeyState(18) >= 0 && lp.0 & (1 << 30) == 0 => {
                if a.d.edit.is_some() || a.d.tools || a.d.popup.is_some() {
                    return true;
                }
                if !a.learn_key(121) && !a.clicker(121) {
                    let n = a.d.ctrl.prefs["keys"][8].as_u64().unwrap_or(0) as usize;
                    if (1..=7).contains(&n) {
                        a.command(if n == 7 { 60 } else { n })
                    }
                }
            }
            WM_SYSKEYDOWN if lp.0 & (1 << 30) == 0 => {
                let k = match wp.0 {
                    49..=57 => wp.0 - 49,
                    48 => 9,
                    189 => 10,
                    187 => 11,
                    _ => return false,
                };
                a.command(1100 + k)
            }
            WM_CLOSE
                if a.protect_show()
                    && !a.confirm(if h == a.main {
                        "Сейчас идёт выступление. Закрыть КАДР и остановить показ?"
                    } else if h == a.stage {
                        "Закрыть экран зала и остановить показ?"
                    } else {
                        "Скрыть материалы поверх эфира?"
                    }) => {}
            WM_CLOSE if h == a.d.timer_hw => {
                a.d.timer = false;
                a.d.deadline = None;
                a.surfaces()
            }
            WM_CLOSE if h == a.d.overlay => {
                a.d.board = false;
                a.d.hold = false;
                a.d.timer = false;
                a.d.deadline = None;
                a.d.break_player = None;
                a.surfaces()
            }
            WM_GETMINMAXINFO if h == a.main => {
                (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 940, y: 700 }
            }
            WM_CLOSE if h == a.stage => a.close_stage(),
            WM_CLOSE => {
                if a.d.ctrl.check.is_some() {
                    a.status = "Дождитесь проверки вложений".into();
                    repaint(a.main)
                } else if a.d.pin.is_some() || a.d.export.is_some() {
                    a.status = "Дождитесь окончания копирования".into();
                    repaint(a.main)
                } else {
                    a.flush();
                    if a.d.dirty.is_none()
                        || a.confirm("Автосохранение не удалось. Всё равно выйти?")
                    {
                        if !a.test && a.d.dirty.is_none() && !a.items.is_empty() {
                            let _ = std::fs::remove_file(show::home().join("session.json"));
                        }
                        PostQuitMessage(0)
                    }
                }
            }
            WM_DISPLAYCHANGE if h == a.main => {
                a.d.ctrl.outputs.clear();
                a.d.ctrl.extra.clear();
                if a.visible && !a.d.ctrl.rehearsal && !a.d.ctrl.route.is_empty() {
                    let _ = ShowWindow(a.stage, SW_HIDE);
                    let _ = ShowWindow(a.d.timer_hw, SW_HIDE);
                    let _ = ShowWindow(a.d.overlay, SW_HIDE);
                }
                if a.d.screen {
                    a.black();
                }
                a.d.ctrl.display_change = Some(Instant::now());
            }
            WM_TIMER if wp.0 == 5 => a.motion_tick(),
            WM_TIMER if wp.0 == 3 => a.scroll_frame(),
            WM_TIMER if wp.0 == 4 => a.animate(),
            msg if msg == WM_APP + 31 && h == a.main => a.finish_load(),
            video::EVENT if h == a.main => a.video_events(),
            msg if msg == WM_APP + 44 && h == a.main => {
                if a.d.edit.is_none() {
                    if let Some(cmd) = a.d.phone.as_ref().and_then(|p| p.rx.try_recv().ok()) {
                        a.remote(&cmd);
                        a.sync_phone();
                        repaint(a.main);
                    }
                }
            }
            ui::THUMBS_READY if h == a.main => {
                if a.d.thumbs.poll() {
                    repaint(h);
                }
            }
            WM_TIMER if wp.0 == 2 => {
                a.video_events();
                if !a.test
                    && !a
                        .player
                        .as_ref()
                        .is_some_and(|p| !p.revealed() && p.start.elapsed().as_secs() < 3)
                {
                    let _ = KillTimer(a.main, 2);
                }
            }
            WM_TIMER => {
                if a.d.tools && a.d.flyout.settle() {
                    repaint(a.main);
                }
                a.tick()
            }
            WM_LBUTTONDOWN if h == a.main => {
                let x = lp.0 as i16 as i32;
                let y = (lp.0 >> 16) as i16 as i32;
                a.d.dragging = a.hits.iter().find_map(|(r, act)| match act {
                    Action::Slider(k)
                        if x >= r.left && x < r.right && y >= r.top && y < r.bottom =>
                    {
                        Some((*r, *k))
                    }
                    _ => None,
                });
                if let Some((r, k)) = a.d.dragging {
                    SetCapture(h);
                    a.d.last_scrub = Some(Instant::now());
                    a.slide_value(r, k, x, y);
                }
                a.d.drag = a
                    .hits
                    .iter()
                    .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
                    .map(|(_, a)| *a);
                if matches!(a.d.drag, Some(Action::Select(_) | Action::Group(_))) {
                    SetCapture(h);
                }
            }
            WM_MOUSEMOVE if h == a.main && wp.0 & 1 != 0 && a.d.dragging.is_some() => {
                let (r, k) = a.d.dragging.unwrap();
                if !matches!(k, 0 | 3)
                    || a.d.last_scrub.is_none_or(|t| t.elapsed().as_millis() >= 80)
                {
                    a.d.last_scrub = Some(Instant::now());
                    a.slide_value(r, k, lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32)
                }
            }
            WM_MOUSEMOVE
                if h == a.main
                    && wp.0 & 1 != 0
                    && matches!(a.d.drag, Some(Action::Select(_) | Action::Group(_)))
                    && !a.d.locked =>
            {
                let y = (lp.0 >> 16) as i16 as i32;
                let hover = a.hits.iter().find_map(|(r, act)| match act {
                    Action::Select(i) if y >= r.top && y < r.bottom => Some(*i),
                    _ => None,
                });
                if hover != a.d.ctrl.hover {
                    a.d.ctrl.hover = hover;
                    repaint(h);
                }
                let v = &mut a.d.ctrl.view;
                v.edge = if y < 207 {
                    -1
                } else if y > size(h).bottom * 100 / z - 150 {
                    1
                } else {
                    0
                };
                v.ghost = Some((v.ghost.map_or(y, |g| g.0), y));
                SetTimer(h, 5, 16, None);
            }
            WM_MOUSEMOVE if h == a.main => {
                a.pointer(lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32)
            }
            WM_CAPTURECHANGED if h == a.main => {
                a.d.ctrl.view.edge = 0;
                a.d.ctrl.view.ghost = None;
                a.d.ctrl.hover = None;
                a.d.dragging = None;
                a.d.drag = None;
            }
            WM_LBUTTONUP if h == a.main && a.d.edit.is_some() => {
                let x = lp.0 as i16 as i32;
                let y = (lp.0 >> 16) as i16 as i32;
                if let Some((_, Action::Cmd(n))) = a
                    .hits
                    .iter()
                    .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
                    .copied()
                {
                    if n == 7601 || n == 7602 {
                        a.finish(n == 7601)
                    }
                }
            }
            WM_LBUTTONUP if h == a.main && a.d.edit.is_none() => {
                let x = lp.0 as i16 as i32;
                let y = (lp.0 >> 16) as i16 as i32;
                a.d.ctrl.view.edge = 0;
                a.d.ctrl.view.ghost = None;
                a.d.ctrl.hover = None;
                let hit = a
                    .hits
                    .iter()
                    .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
                    .map(|(_, a)| *a);
                if let Some((r, k)) = a.d.dragging.take() {
                    let _ = ReleaseCapture();
                    a.slide_value(r, k, x, y);
                    if k >= 7 {
                        a.save_view();
                    }
                    a.d.drag = None;
                } else if matches!(a.d.drag, Some(Action::Select(_) | Action::Group(_)))
                    && !matches!(hit, Some(Action::Select(_) | Action::Group(_)))
                {
                    a.d.drag = None;
                    let _ = ReleaseCapture();
                    repaint(h);
                } else if let Some(act) = hit {
                    if matches!(a.d.drag, Some(Action::Select(_) | Action::Group(_))) {
                        let _ = ReleaseCapture();
                    }
                    repaint(h);
                    if let Action::Select(i) = act {
                        if !a.d.locked && (GetKeyState(17) < 0 || GetKeyState(16) < 0) {
                            a.multi(i, GetKeyState(16) < 0);
                            a.d.drag = None;
                            repaint(h);
                            return true;
                        }
                    }
                    a.drag_end(act)
                }
            }
            WM_MOUSEWHEEL if h == a.main && a.d.edit.is_none() && !a.d.qr => {
                let mut pt = POINT {
                    x: lp.0 as i16 as i32,
                    y: (lp.0 >> 16) as i16 as i32,
                };
                let _ = ScreenToClient(h, &mut pt);
                pt.x = pt.x * 100 / z;
                pt.y = pt.y * 100 / z;
                let delta = if (wp.0 >> 16) as i16 > 0 { -1 } else { 1 };
                if a.seek_hit(pt.x, pt.y).is_some() {
                    a.action(Action::Seek(-delta * 5));
                    return true;
                }
                if pt.x < a.d.ctrl.view.side(size(h).right * 100 / z) {
                    a.d.ctrl.step = (a.d.ctrl.step + 126 * delta).clamp(-630, 630);
                } else {
                    a.d.ctrl.scroll = (a.d.ctrl.scroll + delta * 101).clamp(-505, 505);
                }
                SetTimer(h, 3, 15, None);
            }
            WM_KEYDOWN if a.d.edit.is_some() => {}
            WM_KEYDOWN if lp.0 & (1 << 30) == 0 => {
                if a.learn_key(wp.0) {
                    return true;
                }
                if wp.0 == 122 && GetKeyState(17) < 0 {
                    a.fullscreen();
                    return true;
                }
                if GetKeyState(17) >= 0
                    && GetKeyState(18) >= 0
                    && GetKeyState(16) >= 0
                    && a.clicker(wp.0)
                {
                    return true;
                }
                if let Some(i) = control::shortcut(wp.0) {
                    let n = a.d.ctrl.prefs["keys"][i].as_u64().unwrap_or(0) as usize;
                    if (1..=7).contains(&n) {
                        a.command(if n == 7 { 60 } else { n });
                        return true;
                    }
                }
                let act = match wp.0 {
                    67 if GetKeyState(17) < 0 => Action::Cmd(740),
                    86 if GetKeyState(17) < 0 => Action::Cmd(741),
                    122 => Action::Cmd(1402),
                    119 => Action::Menu,
                    123 if GetKeyState(17) < 0 && GetKeyState(16) < 0 => Action::Cmd(157),
                    83 if GetKeyState(17) < 0 => Action::Cmd(11),
                    70 if GetKeyState(17) < 0 => Action::Cmd(15),
                    90 if GetKeyState(17) < 0 => Action::Cmd(29),
                    27 if a.d.tools => Action::Menu,
                    27 if a.d.qr => Action::Cmd(130),
                    37 | 38 => Action::Prev,
                    39 | 40 => Action::Next,
                    13 => Action::Take,
                    27 => Action::Black,
                    32 => Action::Pause,
                    79 if GetKeyState(17) < 0 => Action::Open,
                    _ => return false,
                };
                a.action(act)
            }
            WM_DROPFILES => {
                let d = HDROP(wp.0 as _);
                let mut paths = Vec::new();
                for i in 0..DragQueryFileW(d, u32::MAX, None) {
                    let mut b = vec![0; DragQueryFileW(d, i, None) as usize + 1];
                    let n = DragQueryFileW(d, i, Some(&mut b));
                    paths.push(PathBuf::from(OsString::from_wide(&b[..n as usize])));
                }
                DragFinish(d);
                a.load(paths)
            }
            _ => return false,
        }
        true
    });
    if handled {
        LRESULT(0)
    } else {
        DefWindowProcW(h, msg, wp, lp)
    }
}
fn main() {
    unsafe {
        if let Err(e) = run() {
            let _ = MessageBoxW(
                None,
                &HSTRING::from(e.to_string()),
                w!("КАДР Native"),
                MB_ICONERROR,
            );
        }
    }
}
unsafe fn run() -> windows::core::Result<()> {
    let boot = Instant::now();
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    let mut token = 0;
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    GdiplusStartup(&mut token, &input, std::ptr::null_mut());
    let instance = HINSTANCE(GetModuleHandleW(None)?.0);
    let name = w!("KadrNativePilot");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(wnd),
        hInstance: instance,
        lpszClassName: name,
        hIcon: LoadIconW(instance, PCWSTR(1 as *const u16))?,
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        style: CS_HREDRAW | CS_VREDRAW,
        ..Default::default()
    };
    RegisterClassW(&wc);
    let make = |title: PCWSTR| {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            name,
            title,
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1280,
            820,
            None,
            None,
            instance,
            None,
        )
    };
    let title = HSTRING::from(concat!("КАДР Native · ",env!("CARGO_PKG_VERSION")));
    let main = make(PCWSTR(title.as_ptr()))?;
    let stage = make(w!("КАДР · Зал"))?;
    let mut paths = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let test = paths.first().is_some_and(|s| s.as_os_str() == "--verify");
    if test {
        paths.remove(0);
    }
    let mut d = desk::Desk::default();
    d.overlay = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        name,
        w!("КАДР · Поверх"),
        WS_POPUP,
        0,
        0,
        1,
        1,
        stage,
        None,
        instance,
        None,
    )?;
    d.timer_hw = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        name,
        w!("КАДР · Таймер"),
        WS_POPUP,
        0,
        0,
        1,
        1,
        stage,
        None,
        instance,
        None,
    )?;
    d.preview_hw = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        w!("STATIC"),
        None,
        WS_CHILD | WS_CLIPCHILDREN,
        0,
        0,
        1,
        1,
        main,
        None,
        instance,
        None,
    )?;
    d.sound = make(w!("Звук"))?;
    d.monitor = stage::Mirror::new(main, stage);
    let mut app = App {
        logo: Image::from_bytes(include_bytes!("../assets/wide-on-dark-1536.png")),
        d,
        last_video: None,
        preparing: None,
        booted: Instant::now(),
        idle_since: Instant::now(),
        warm_failed: Default::default(),
        main,
        stage,
        visible: false,
        player: None,
        preview: None,
        on_air: None,
        live: None,
        items: vec![],
        selected: 0,
        top: 0,
        rows: 8,
        hits: vec![],
        status: "Добавьте файлы или перетащите их в окно".into(),
        test,
    };
    app.settings();
    let mut trial = trial::Trial::new(test);
    let trial_test = trial.hardware || trial.duration > 0;
    let phone_test = test && std::env::var_os("KADR_TEST_PHONE").is_some();
    let boot_test = test
        && std::env::var_os("KADR_TEST_VIDEO_BENCH").is_none()
        && !phone_test
        && paths.len() == 1
        && paths[0]
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("kadr"))
        && std::env::var_os("KADR_TEST_STARTUP").is_some();
    let video_test = test && std::env::var_os("KADR_TEST_VIDEO_BENCH").is_some();
    if video_test {
        app.d.stats.active = true;
        app.d.follow_audio = std::env::var_os("KADR_TEST_FOLLOW").is_some();
        app.d.no_preload = std::env::var_os("KADR_TEST_SOLO").is_some();
        if std::env::var_os("KADR_TEST_MINUTE").is_some() {
            app.d.stats.test_minute = true;
        }
        for path in &paths {
            if path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("kadr"))
            {
                let p = show::read(path).unwrap();
                app.items
                    .extend(p.list.into_iter().filter(|c| c.kind == Kind::Video));
            } else {
                let c = app.d.doc.add(path).unwrap();
                assert_eq!(c.kind, Kind::Video);
                app.items
                    .push(if std::env::var_os("KADR_TEST_RANGE").is_some() {
                        Arc::new(c.test_range())
                    } else {
                        c
                    });
            }
        }
        assert!(!app.items.is_empty());
        if std::env::var_os("KADR_TEST_MIRRORS").is_some() {
            app.open_stage();
            for (w, h) in [(1920, 1080), (1280, 720)] {
                let mut o = outputs::Output::new(ui::rect(0, 0, w, h))?;
                o.check_hidden(app.stage, app.d.timer_hw);
                app.d.ctrl.outputs.push(o);
            }
            println!("hidden DWM copies=2");
        }
    } else if test && !boot_test {
        app.load(std::mem::take(&mut paths));
    }
    if trial_test {
        trial.begin(&mut app);
        if !trial.hardware && trial.duration == 0 {
            return Ok(());
        }
    }
    if phone_test {
        let p = phone::Phone::bind("127.0.0.1".parse().unwrap()).unwrap();
        println!("{}", p.url);
        use std::io::Write;
        let _ = std::io::stdout().flush();
        app.d.phone = Some(p);
        app.sync_phone();
    }

    if !test {
        app.d.ctrl.view.load();
        app.restore_rect();
    }
    APP.with(|a| *a.borrow_mut() = Some(app));
    DragAcceptFiles(main, true);
    if !test || boot_test {
        let _ = ShowWindow(
            main,
            if boot_test {
                SW_SHOWNOACTIVATE
            } else {
                SW_SHOWNORMAL
            },
        );
        let _ = UpdateWindow(main);
        if boot_test || std::env::var_os("KADR_STARTUP_TIMING").is_some() {
            let painted = APP.with(|cell| !cell.borrow().as_ref().unwrap().hits.is_empty());
            println!(
                "first_paint_ms={} rendered={painted}",
                boot.elapsed().as_millis()
            );
        }
        APP.with(|cell| {
            let mut state = cell.borrow_mut();
            let a = state.as_mut().unwrap();
            if !test {
                a.d.ctrl.load();

                a.restore_options();
            }
            a.start_load(paths);
        });
        if !test && GetSystemMetrics(SM_CMONITORS) > 1 {
            APP.with(|cell| {
                let mut b = cell.borrow_mut();
                let a = b.as_mut().unwrap();
                a.live = Some(Arc::new(Cue::text("Добро пожаловать", "НАЧАЛО ВЕЧЕРА")));
                a.open_stage();
                repaint(a.main);
            })
        }
    }
    SetTimer(main, 1, 100, None);
    if video_test {
        SetTimer(main, 2, 15, None);
    }
    let mut msg = MSG::default();
    let start = Instant::now();
    let mut step = 0;
    while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
        if msg.message == WM_KEYDOWN
            && msg.wParam.0 == 9
            && APP.with(|cell| {
                let a = cell.borrow();
                let a = a.as_ref().unwrap();
                if a.d.edit.is_some() {
                    a.d.form.tab(GetKeyState(16) < 0);
                    true
                } else {
                    false
                }
            })
        {
            continue;
        }
        if msg.message == WM_KEYDOWN
            && matches!(msg.wParam.0, 13 | 27)
            && GetKeyState(16) >= 0
            && APP.with(|cell| {
                let mut b = cell.borrow_mut();
                let a = b.as_mut().unwrap();
                if a.d.edit.is_some() {
                    a.finish(msg.wParam.0 == 13);
                    true
                } else {
                    false
                }
            })
        {
            continue;
        }
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
        APP.with(|cell| {
            if let Some(a) = cell.borrow_mut().as_mut() {
                a.pending_popup()
            }
        });
        if phone_test && start.elapsed().as_secs() > 30 {
            break;
        }
        if trial_test && msg.message == WM_TIMER {
            if APP.with(|cell| {
                trial.tick(
                    cell.borrow_mut().as_mut().unwrap(),
                    start.elapsed().as_millis() as u64,
                )
            }) {
                break;
            }
        } else if video_test && msg.message == WM_TIMER {
            if APP.with(|cell| {
                cell.borrow_mut()
                    .as_mut()
                    .unwrap()
                    .bench_video(start.elapsed().as_millis(), &mut step)
            }) {
                break;
            }
        } else if boot_test {
            if APP.with(|a| !a.borrow().as_ref().unwrap().items.is_empty()) {
                let _ = UpdateWindow(main);
                if step == 0 {
                    println!("first_card_ms={}", boot.elapsed().as_millis());
                    step = 1;
                }
                if !APP.with(|cell| cell.borrow().as_ref().unwrap().d.thumbs.settled()) {
                    assert!(boot.elapsed().as_secs() < 8, "Thumbnail timeout");
                    continue;
                }
                let hit = APP.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .unwrap()
                        .hits
                        .iter()
                        .find_map(|(r, a)| matches!(a, Action::Select(0)).then_some(*r))
                });
                println!(
                    "scenario_painted_ms={} rendered={}",
                    boot.elapsed().as_millis(),
                    hit.is_some()
                );
                if let Some(r) = hit {
                    let pos = LPARAM((((r.top + 12) << 16) | (r.left + 12)) as isize);
                    SendMessageW(main, WM_RBUTTONUP, WPARAM(0), pos);
                    APP.with(|cell| {
                        let mut b = cell.borrow_mut();
                        let a = b.as_mut().unwrap();
                        a.pending_popup();
                        assert!(a.d.popup.as_ref().unwrap().panes[0]
                            .entries
                            .iter()
                            .any(|e| e.id == 25));
                    });
                    SendMessageW(main, WM_KEYDOWN, WPARAM(27), LPARAM(0));
                    APP.with(|cell| assert!(cell.borrow().as_ref().unwrap().d.popup.is_none()));
                    println!("WM_RBUTTONUP and Escape OK");
                }
                break;
            }
            if boot.elapsed().as_secs() > 8 {
                panic!("Demo startup timed out");
            }
        } else if test && !video_test && !phone_test && msg.message == WM_TIMER {
            verify(start.elapsed().as_millis(), &mut step)
        }
    }
    APP.with(|a| {
        if let Some(mut app) = a.borrow_mut().take() {
            app.d.ctrl.power(false);
            app.flush();
            if let Some(rx) = app.d.export.take() {
                let _ = rx.recv();
            }
            app.player = None;
            app.preparing = None;
        }
    });
    let _ = DestroyWindow(stage);
    let _ = DestroyWindow(main);
    video::shutdown();
    GdiplusShutdown(token);
    CoUninitialize();
    Ok(())
}
unsafe fn verify(ms: u128, step: &mut u32) {
    if *step == 0 && std::env::var_os("KADR_TEST_EXTENDED").is_some() {
        let (h, start) = APP.with(|cell| {
            let a = cell.borrow();
            let a = a.as_ref().unwrap();
            (a.main, a.selected)
        });
        if start == 0 {
            SendMessageW(h, WM_KEYDOWN, WPARAM(34), LPARAM(0));
            SendMessageW(h, WM_KEYDOWN, WPARAM(34), LPARAM(1 << 30));
            APP.with(|cell| assert_eq!(cell.borrow().as_ref().unwrap().selected, 1));
            SendMessageW(h, WM_KEYDOWN, WPARAM(33), LPARAM(0));
            APP.with(|cell| assert_eq!(cell.borrow().as_ref().unwrap().selected, 0));
            println!("WM_KEYDOWN PageDown / repeat / PageUp OK");
        }
    }
    APP.with(|cell| {
        let mut a = cell.borrow_mut();
        let a = a.as_mut().unwrap();
        if *step == 0 {
            *step = 1;
            println!("items={} picture={}", a.items.len(), a.preview.is_some());
            a.action(Action::Take);
            a.action(Action::Next);
            if let Some(path) = std::env::var_os("KADR_TEST_SNAPSHOT") {
                ui::snapshot(a, &path);
            }
            if std::env::var_os("KADR_TEST_EXTENDED").is_some() {
                a.verify_desk();
            }
            let i = a.items.len().saturating_sub(1);
            a.action(Action::Select(i));
            if std::env::var_os("KADR_TEST_EXTENDED").is_some() {
                a.command(734);
                assert!(!menu::marked(&a.d, 734));
                a.idle_since = Instant::now() - std::time::Duration::from_secs(1);
                a.prepare_next();
                assert!(a.preparing.is_none());
                a.command(734);
                assert!(menu::marked(&a.d, 734));
                a.prepare_next();
                assert!(a.preparing.is_some());
                a.command(734);
                assert!(a.preparing.is_none());
                a.command(734);
                println!("preload toggle OK");
            }
        }
        if *step == 1 && a.preparing.is_none() {
            *step = 2;
            println!(
                "thumb_cached={}",
                a.preview.is_some()
                    || a.items
                        .get(a.selected)
                        .is_some_and(|c| a.d.thumbs.cached(c).is_some())
            );
            if std::env::var_os("KADR_TEST_EXTENDED").is_some() {
                println!("preview={:?}", a.preview_video());
                a.d.stats.active = true;
            }
            a.action(Action::Take);
            println!("{}", a.status);
        }
        if let Some(p) = &a.player {
            println!(
                "{} {:?} pos={:.2} duration={:.2} first={:?}",
                ms,
                (
                    p.playing(),
                    p.mf.GetReadyState(),
                    p.error(),
                    p.ready_ms(),
                    p.frames(false),
                    p.bytes()
                ),
                p.position(),
                p.duration(),
                p.first
            )
        }
        let ms = a
            .player
            .as_ref()
            .map_or(ms, |p| p.start.elapsed().as_millis());
        if *step == 2
            && ms >= 540
            && std::env::var_os("KADR_TEST_EXTENDED").is_some()
            && a.d.ctrl.view.peek.is_none()
        {
            a.hits.push((ui::rect(0, 0, 200, 30), Action::Slider(0)));
            a.pointer(85, 10);
            assert!(a.d.ctrl.view.peek.is_some());
        }
        if *step == 3 && ms >= 1900 && std::env::var_os("KADR_TEST_EXTENDED").is_some() {
            assert!(a
                .d
                .ctrl
                .view
                .bmp
                .as_ref()
                .is_some_and(|b| b.2.starts_with(b"BM")));
            println!("hover frame OK");
        }
        if *step == 2 && ms >= 1200 {
            *step += 1;
            a.command(5)
        }
        if *step == 3 && ms >= 1900 && std::env::var_os("KADR_TEST_EXTENDED").is_some() {
            if let Some(mut f) = std::env::var_os("KADR_TEST_SNAPSHOT") {
                f.push(".hover.png");
                let (time, _, _, rev, stamp) = a.d.ctrl.view.peek.unwrap();
                a.d.ctrl.view.peek = Some((time, 542, 529, rev, stamp));
                ui::snapshot(a, &f);
            }
        }
        if *step == 3 && ms >= 1900 {
            *step += 1;
            a.command(5)
        }
        if *step == 4 && ms >= 2500 {
            *step += 1;
            a.action(Action::Seek(10))
        }
        if ms > 3400 && *step != 99 {
            *step = 99;
            println!("disk_samples={}", a.d.stats.samples.len());
            if std::env::var_os("KADR_TEST_EXTENDED").is_some() {
                let mut lines =
                    a.d.stats
                        .csv()
                        .lines()
                        .map(|l| l.split(';').count())
                        .collect::<Vec<_>>();
                let width = lines.remove(0);
                assert!(width == 32 && !lines.is_empty() && lines.iter().all(|n| *n == width));
                a.command(157);
                assert!(!a.d.stats.active);
                a.command(157);
                assert!(a.d.stats.active);
                println!("monitor and CSV OK");
                let last = a.items.len() - 1;
                a.select(0);
                a.take().unwrap();
                let slide = a.live.clone().unwrap();
                a.select(last);
                a.take().unwrap();
                let p = a.player.as_mut().unwrap();
                p.pause().unwrap();
                p.start -= std::time::Duration::from_secs(2);
                p.guard_start();
                assert!(!p.restarted && !p.playing());
                // DComp can recover an early error via HWND. Fail both
                // renderers to exercise the terminal rollback path.
                for _ in 0..2 {
                    let Some(v) = &a.player else { break };
                    v.simulate_open_error();
                    a.video_events();
                }
                assert!(
                    a.player.is_none() && a.live.as_ref().is_some_and(|c| Arc::ptr_eq(c, &slide))
                );
                println!("paused guard and rollback OK");
            }
            a.action(Action::Black);
            PostQuitMessage(0)
        }
    });
}

impl App {
    unsafe fn bench_video(&mut self, ms: u128, step: &mut u32) -> bool {
        if *step == 0 {
            if ms < 1200 {
                return false;
            }
            *step = 1;
            self.selected = 0;
            if std::env::var_os("KADR_TEST_EMBEDDED_THUMBS").is_some() {
                let c = &self.items[0];
                assert!(c.pending());
                let thumbs = frames::embedded(c, 4).unwrap();
                assert_eq!(thumbs.len(), 4);
                assert!(Image::load(c).is_some());
                assert!(c.pending());
                println!("archive preview OK");
            }
            self.take().unwrap();
            if std::env::var_os("KADR_TEST_STALLED_START").is_some() {
                let v = self.player.as_mut().unwrap();
                v.simulate_missing_play();
            }
        }
        let Some(p) = self.player.as_ref() else {
            println!("FAILED {}", self.status);
            return true;
        };
        let elapsed = p.start.elapsed().as_millis();
        if elapsed >= 1250 && self.preparing.is_none() && *step <= 2 {
            self.selected = if *step == 1 {
                1.min(self.items.len() - 1)
            } else {
                0
            };
            if self.d.ctrl.retiring.is_some() || self.d.no_preload || self.items.len() > 1 {
                self.prepare_next();
            } else {
                self.preparing = Some(
                    Video::open(
                        self.items[0].clone(),
                        self.stage,
                        self.main,
                        !self.d.follow_audio,
                    )
                    .unwrap(),
                );
            }
        }
        if let Some(q) = &self.preparing {
            assert!(!q.playing(), "Preload started playback");
        }
        if elapsed
            >= if self.d.stats.test_minute {
                60100
            } else if std::env::var_os("KADR_TEST_LONG").is_some() {
                10100
            } else {
                3900
            }
        {
            let p = self.player.as_ref().unwrap();
            println!(
                "restart={} copies={}",
                p.restarted,
                self.d.ctrl.outputs.len()
            );
            println!("run={} warm={} ready={:?} first={:?} render={:?} frames={:?} drop={:?} read={} position={:.3} duration={:.3} err={:X}",*step,p.warm,p.ready_ms(),p.frame_ms(),p.rendered_ms,p.frames(false),p.frames(true),p.bytes(),p.position(),p.duration(),p.error());
            if self.d.stats.test_minute
                || *step == 3
                || std::env::var_os("KADR_TEST_FIRST").is_some()
            {
                println!("{}", self.d.stats.csv());
                return true;
            }
            if let Some(q) = &self.preparing {
                println!(
                    "prepared={} error={:X} position={:.3} bytes={}",
                    q.ready(),
                    q.error(),
                    q.position(),
                    q.bytes()
                );
            }
            let engine = self.preparing.as_ref().map(Video::engine_id);
            *step += 1;
            let now = Instant::now();
            self.take().unwrap();
            let current = self.player.as_ref().unwrap();
            let reused = engine == Some(current.engine_id());
            println!(
                "switch_call_ms={} reused={} prior_held={}",
                now.elapsed().as_millis(),
                reused,
                self.d.ctrl.retiring.is_some()
            );
            if !current.revealed() && self.d.ctrl.retiring.is_some() {
                assert!(!self.d.ctrl.retiring.as_ref().unwrap().playing());
            }
        }
        false
    }
}
