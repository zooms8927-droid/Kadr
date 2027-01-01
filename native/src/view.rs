use super::*;
use desk::{add, sub};
pub const QUICK: [(usize, &str); 8] = [
    (1401, "Избранное"),
    (745, "Недавние"),
    (60, "Табло"),
    (40, "Таймер"),
    (130, "Телефон"),
    (15, "Поиск"),
    (84, "Стоп музыка"),
    (744, "Репетиция"),
];
const COLORS: [u32; 5] = [0x3456c9, 0x08776a, 0x7244bd, 0x9b4721, 0x3e536b];
const ROW: [i32; 4] = [63, 40, 53, 85];
#[derive(Default)]
pub struct View {
    pub data: Value,
    pub full: Option<(isize, WINDOWPLACEMENT)>,
    pub canvas: ui::Buffer,
    pub learn: Option<usize>,
    pub edge: i32,
    pub ghost: Option<(i32, i32)>,
    pub opening: Option<Instant>,
    pub peek: Option<(u64, i32, i32, u64, Instant)>,
    pub job: Option<mpsc::Receiver<(u64, u64, Vec<u8>)>>,
    pub bmp: Option<(u64, u64, Vec<u8>)>,
    pub revision: u64,
}
impl View {
    pub fn load(&mut self) {
        self.data = std::fs::read(show::home().join("view.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .filter(Value::is_object)
            .unwrap_or(json!({}));
    }
    pub fn num(&self, k: &str, default: i32) -> i32 {
        self.data[k]
            .as_i64()
            .and_then(|v| v.try_into().ok())
            .unwrap_or(default)
    }
    pub fn mini(&self) -> bool {
        self.data["mini"] == true
    }
    pub fn quick(&self) -> usize {
        self.num("quick", 0).clamp(0, 255) as usize
    }
    pub fn row(&self) -> i32 {
        ROW[self.num("row", 0).clamp(0, 3) as usize]
    }
    pub fn accent(&self) -> u32 {
        COLORS[self.num("accent", 0).clamp(0, 4) as usize]
    }
    pub fn zoom(&self, r: RECT) -> i32 {
        self.num("zoom", 100)
            .clamp(75, 150)
            .min((r.right * 100 / 940).max(75))
            .min((r.bottom * 100 / 630).max(75))
    }
    pub fn side(&self, w: i32) -> i32 {
        self.num("side", (w * 21 / 100).clamp(225, 338))
            .clamp(225, (w - 685).clamp(225, 600))
    }
    pub fn menu(&self, m: HMENU) {
        unsafe {
            let g = sub(m, "Настроить интерфейс", &[]);
            add(g, 1402, "Полный экран · F11", self.full.is_some());
            add(g, 1403, "Минимализм", self.mini());
            let z = sub(g, "Масштаб пульта", &[]);
            for (j, k) in [75, 85, 100, 110, 125, 150].into_iter().enumerate() {
                add(z, 1410 + j, &format!("{k} %"), self.num("zoom", 100) == k)
            }
            for (title, key, base, opts) in [
                (
                    "Карточки",
                    "row",
                    1420,
                    &[
                        "Обычные",
                        "Компактный список",
                        "Малые миниатюры",
                        "Крупные миниатюры",
                    ][..],
                ),
                (
                    "Акцент",
                    "accent",
                    1430,
                    &["Синий", "Бирюзовый", "Фиолетовый", "Медный", "Графитовый"][..],
                ),
                (
                    "Высота окон",
                    "height",
                    1440,
                    &["Авто", "Меньше", "Больше"][..],
                ),
                (
                    "Баланс окон",
                    "split",
                    1450,
                    &["Поровну", "Больше эфир", "Больше просмотр"][..],
                ),
            ] {
                let p = sub(g, title, &[]);
                for (i, k) in opts.iter().enumerate() {
                    let on = match key {
                        "height" => self.num(key, 0) == [0, 75, 120][i],
                        "split" => self.num(key, 50) == [50, 60, 40][i],
                        _ => self.num(key, 0) == i as i32,
                    };
                    add(p, base + i, k, on)
                }
            }
            let p = sub(g, "Быстрые действия", &[]);
            for (i, (_, s)) in QUICK.iter().enumerate() {
                add(p, 1460 + i, s, self.quick() & (1 << i) != 0)
            }
            let p = sub(g, "Назначить клавишу", &[]);
            for (i, s) in [
                "В эфир",
                "Назад",
                "Вперёд",
                "Пауза видео",
                "Перерыв",
                "Чёрный экран",
                "Табло",
                "Освободить клавишу",
            ]
            .iter()
            .enumerate()
            {
                add(p, 1470 + i, s, false)
            }
            add(g, 1480, "Кадр при наведении", self.data["noPeek"] != true);
            add(g, 1481, "Сбросить интерфейс", false);
        }
    }
}
impl App {
    pub unsafe fn scale(&self) -> i32 {
        self.d.ctrl.view.zoom(size(self.main))
    }
    pub fn save_view(&mut self) {
        if !self.test && !control::store("view.json", &self.d.ctrl.view.data) {
            self.status = "Не удалось сохранить вид пульта".into()
        }
    }
    pub unsafe fn fullscreen(&mut self) {
        let h = self.main;
        if let Some((style, p)) = self.d.ctrl.view.full.take() {
            SetWindowLongPtrW(h, GWL_STYLE, style);
            let _ = SetWindowPos(
                h,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE,
            );
            let _ = SetWindowPlacement(h, &p);
        } else {
            let mut p = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(h, &mut p).is_err()
                || !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info)
                    .as_bool()
            {
                return;
            }
            let r = info.rcMonitor;
            let style = GetWindowLongPtrW(h, GWL_STYLE);
            self.d.ctrl.view.full = Some((style, p));
            SetWindowLongPtrW(
                h,
                GWL_STYLE,
                (style & !(WS_OVERLAPPEDWINDOW.0 as isize)) | WS_POPUP.0 as isize,
            );
            let _ = SetWindowPos(
                h,
                HWND_TOP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_FRAMECHANGED
                    | if self.test {
                        SWP_NOACTIVATE
                    } else {
                        SWP_SHOWWINDOW
                    },
            );
        }
        self.surfaces();
        repaint(h);
    }
    pub unsafe fn view_action(&mut self, n: usize) {
        let v = &mut self.d.ctrl.view;
        if !v.data.is_object() {
            v.data = json!({})
        }
        match n {
            1400 if !self.d.locked && self.selected < self.items.len() => {
                self.checkpoint();
                let raw = &mut Arc::make_mut(&mut self.items[self.selected]).raw;
                raw["kadrFavorite"] = json!(raw["kadrFavorite"] != true);
                return;
            }
            1401 => {
                let mut list = vec![];
                for (i, c) in self
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.raw["kadrFavorite"] == true)
                {
                    list.push((i, c.clone()))
                }
                if list.is_empty() {
                    self.status = "ПКМ по карточке → В избранное".into();
                    return;
                }
                let Ok(m) = CreatePopupMenu() else { return };
                for (j, (i, c)) in list.iter().enumerate() {
                    add(
                        m,
                        j + 1,
                        &format!(
                            "{} · {}",
                            i + 1,
                            c.raw["alias"].as_str().unwrap_or(&c.title)
                        ),
                        *i == self.selected,
                    )
                }
                self.d.picker = Some(popup::Picker::Stars(list));
                self.d.menu_pending = Some(m);
                return;
            }
            1402 => return self.fullscreen(),
            1403 => v.data["mini"] = json!(!v.mini()),
            1410..=1415 => v.data["zoom"] = json!([75, 85, 100, 110, 125, 150][n - 1410]),
            1420..=1423 => v.data["row"] = json!(n - 1420),
            1430..=1434 => v.data["accent"] = json!(n - 1430),
            1440..=1442 => v.data["height"] = json!([0, 75, 120][n - 1440]),
            1450..=1452 => v.data["split"] = json!([50, 60, 40][n - 1450]),
            1460..=1467 => v.data["quick"] = json!(v.quick() ^ (1 << (n - 1460))),
            1470..=1477 => {
                v.learn = Some((n - 1469) % 8);
                self.status = "Нажмите F1–F7, F9 или F10 · Esc отмена".into();
                return;
            }
            1480 => {
                v.data["noPeek"] = json!(v.data["noPeek"] != true);
                v.peek = None;
                v.bmp = None
            }
            1481 => {
                v.data = json!({});
                if v.full.is_some() {
                    self.fullscreen()
                }
                self.status = "Стандартный вид восстановлен".into()
            }
            _ => return,
        }
        self.d.scroll = 0;
        self.d.ctrl.offset = 0;
        self.d.ctrl.step = 0;
        self.d.ctrl.scroll = 0;
        self.save_view();
        let z = self.scale();
        if z < self.d.ctrl.view.num("zoom", 100) {
            self.status = format!("Масштаб ограничен размером окна · {z}%")
        }
    }
    pub unsafe fn learn_key(&mut self, key: usize) -> bool {
        let Some(n) = self.d.ctrl.view.learn.take() else {
            return false;
        };
        if let Some(i) = control::shortcut(key).filter(|i| *i < 9) {
            let p = &mut self.d.ctrl.prefs;
            let mut keys: Vec<_> = (0..10)
                .map(|k| p["keys"][k].as_u64().unwrap_or(0))
                .collect();
            keys[i] = n as u64;
            p["keys"] = json!(keys);
            if n != 0 {
                if let Some(a) = p["clicker"].as_array_mut() {
                    for v in a {
                        if *v == key {
                            *v = json!(0)
                        }
                    }
                }
            }
            self.status = if !self.test && !control::store("controls.json", p) {
                "Ошибка сохранения".into()
            } else {
                format!(
                    "F{} · {}",
                    key - 111,
                    if n == 0 {
                        "свободна"
                    } else {
                        "назначена"
                    }
                )
            }
        } else {
            self.status = "Назначение отменено".into()
        }
        repaint(self.main);
        true
    }
    pub unsafe fn resize_view(&mut self, k: usize, x: i32, y: i32) {
        let w = size(self.main).right * 100 / self.scale();
        let (side, half, _, top) =
            ui::layout(w, self.d.scroll, self.d.stats.active, &self.d.ctrl.view);
        let v = &mut self.d.ctrl.view;
        match k {
            7 => v.data["side"] = json!(x.clamp(225, (w - 685).clamp(225, 600))),
            8 => v.data["split"] = json!(((x - side - 26) * 50 / half).clamp(30, 70)),
            9 => v.data["height"] = json!(((y - top) * 1600 / (half * 9)).clamp(55, 135)),
            _ => return,
        }
        self.surfaces();
        repaint(self.main)
    }
}
#[test]
fn bounds() {
    let mut v = View::default();
    v.data = json!({"zoom":150,"side":970,"row":3});
    assert_eq!(v.side(940), 255);
    assert_eq!(v.zoom(ui::rect(0, 0, 1920, 1080)), 150);
    assert_eq!(v.zoom(ui::rect(0, 0, 940, 660)), 100);
    assert_eq!(v.row(), 85)
}
pub fn split(half: i32, v: &View) -> i32 {
    let min = 205.min(half);
    (half * v.num("split", 50).clamp(30, 70) / 50).clamp(min, half * 2 - min)
}
impl App {
    pub unsafe fn menu_motion(&mut self) {
        self.d.ctrl.view.peek = None;
        self.d.ctrl.view.opening = Some(Instant::now());
        SetTimer(self.main, 5, 16, None);
    }
    pub fn seek_hit(&self, x: i32, y: i32) -> Option<RECT> {
        self.hits.iter().find_map(|&(r, a)| {
            (matches!(a, Action::Slider(0))
                && x >= r.left
                && x < r.right
                && y >= r.top
                && y < r.bottom)
                .then_some(r)
        })
    }
    pub unsafe fn pointer(&mut self, x: i32, y: i32) {
        let v = &self.d.ctrl.view;
        if self.d.edit.is_some() || self.d.qr || self.d.tools {
            return;
        }
        for &(r, a) in &self.hits {
            if x >= r.left
                && x < r.right
                && y >= r.top
                && y < r.bottom
                && matches!(a, Action::Slider(7..=9))
            {
                if let Ok(c) = LoadCursorW(
                    None,
                    if matches!(a, Action::Slider(9)) {
                        IDC_SIZENS
                    } else {
                        IDC_SIZEWE
                    },
                ) {
                    SetCursor(c);
                }
            }
        }
        if let Some((r, p)) = self
            .seek_hit(x, y)
            .zip(self.player.as_ref())
            .filter(|(_, p)| p.duration() > 0. && v.data["noPeek"] != true)
        {
            let limit = if p.cue.end > p.cue.start {
                p.duration().min(p.cue.end)
            } else {
                p.duration()
            };
            let sec = ((x - r.left) as f64 / (r.right - r.left).max(1) as f64 * p.duration())
                .min(limit - 0.1)
                .max(p.cue.start);

            let v = &mut self.d.ctrl.view;
            let t = (sec * 1000.) as u64;
            let since = v
                .peek
                .filter(|q| q.0 == t)
                .map_or_else(Instant::now, |q| q.4);
            v.peek = Some((t, x, r.bottom, v.revision, since));
            SetTimer(self.main, 5, 32, None);
            repaint(self.main)
        } else if self.d.ctrl.view.peek.take().is_some() {
            repaint(self.main)
        }
    }
    pub unsafe fn motion_tick(&mut self) {
        let h = self.main;
        let z = self.scale();
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = ScreenToClient(h, &mut pt);
        let over = self.test || self.seek_hit(pt.x * 100 / z, pt.y * 100 / z).is_some();
        let v = &mut self.d.ctrl.view;
        let mut redraw = v.opening.is_some() || v.ghost.is_some();
        let mut scrolling = false;
        if v.opening.is_some_and(|t| t.elapsed().as_millis() > 105) {
            v.opening = None
        }
        if let Some((cur, to)) = &mut v.ghost {
            let delta = *to - *cur;
            *cur += delta.signum() * ((delta.abs() + 2) / 3);
            if v.edge != 0 {
                self.d.ctrl.step = v.edge * 48;
                scrolling = true;
            }
        }
        if !over || self.player.is_none() || self.d.edit.is_some() {
            redraw |= v.peek.take().is_some();
        }
        if let Some(res) = v.job.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(x) => Some(x),
            Err(mpsc::TryRecvError::Disconnected) => Some((0, 0, vec![])),
            _ => None,
        }) {
            v.job = None;
            if res.0 == v.revision {
                redraw = true;
                v.bmp = Some(res)
            }
        }
        if let Some((time, _, _, rev, since)) = v.peek {
            if since.elapsed().as_millis() >= 250
                && v.job.is_none()
                && v.bmp.as_ref().is_none_or(|b| (b.0, b.1) != (rev, time))
                && !self.d.stats.defer_preload()
            {
                if let Some(p) = &self.player {
                    let cue = p.cue.clone();
                    let (tx, rx) = mpsc::channel();
                    v.job = Some(rx);
                    std::thread::spawn(move || {
                        let data = unsafe {
                            if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
                                let source = if cue.video_range().is_some() {
                                    (*cue).clone()
                                } else {
                                    cue.test_range()
                                };
                                let mut c = source;
                                c.start = time as f64 / 1000.;
                                let result = frames::embedded(&c, 1)
                                    .ok()
                                    .and_then(|mut a| a.pop())
                                    .unwrap_or_default();
                                CoUninitialize();
                                result
                            } else {
                                vec![]
                            }
                        };
                        let _ = tx.send((rev, time, data));
                    });
                }
            }
        }
        if v.opening.is_none() && v.ghost.is_none() && v.peek.is_none() && v.job.is_none() {
            let _ = KillTimer(h, 5);
        }
        if scrolling {
            self.scroll_frame();
            self.d.ctrl.step = 0
        } else if redraw {
            repaint(h)
        }
    }
}
impl App {
    pub unsafe fn save_rect(&mut self) {
        if self.test
            || self.d.ctrl.view.full.is_some()
            || IsIconic(self.main).as_bool()
            || IsZoomed(self.main).as_bool()
        {
            return;
        }
        let mut r = RECT::default();
        if GetWindowRect(self.main, &mut r).is_ok() {
            self.d.ctrl.view.data["window"] = json!([r.left, r.top, r.right, r.bottom]);
            self.save_view()
        }
    }
    pub unsafe fn restore_rect(&self) {
        let Some(a) = self.d.ctrl.view.data["window"].as_array() else {
            return;
        };
        let vals: Vec<i32> = a
            .iter()
            .filter_map(|v| {
                v.as_i64()
                    .and_then(|n| i32::try_from(n).ok())
                    .filter(|v| (-100000..100000).contains(v))
            })
            .collect();
        let &[x, y, r, b] = vals.as_slice() else {
            return;
        };
        if r - x < 940 || b - y < 700 {
            return;
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(
            MonitorFromPoint(
                POINT {
                    x: (x + r) / 2,
                    y: (y + b) / 2,
                },
                MONITOR_DEFAULTTONULL,
            ),
            &mut info,
        )
        .as_bool()
        {
            let m = info.rcWork;
            let w = (r - x).min(m.right - m.left);
            let ht = (b - y).min(m.bottom - m.top);
            let _ = SetWindowPos(
                self.main,
                HWND_TOP,
                x.clamp(m.left, m.right - w),
                y.clamp(m.top, m.bottom - ht),
                w,
                ht,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }
}
impl App {
    pub unsafe fn verify_view(&mut self) {
        let start = self.selected;
        let snap = |a: &mut App, s: &str| {
            if let Some(mut f) = std::env::var_os("KADR_TEST_SNAPSHOT") {
                f.push(s);
                a.status = "Готово".into();
                ui::snapshot(a, &f)
            }
        };
        self.command(1400);
        assert!(self.items[start].raw["kadrFavorite"] == true);
        let doc = self.d.doc.snapshot(&self.items);
        assert!(doc.header["items"][start]["kadrFavorite"] == true);
        self.command(1401);
        self.pending_popup();
        self.popup_result(1);
        assert_eq!(self.selected, start);
        self.command(29);
        assert!(self.items[start].raw["kadrFavorite"] != true);
        self.command(1470);
        assert!(self.learn_key(112));
        assert_eq!(self.d.ctrl.prefs["keys"][0], 1);
        self.command(1477);
        assert!(self.learn_key(112));
        assert_eq!(self.d.ctrl.prefs["keys"][0], 0);
        for n in [1403, 1421, 1431, 1451, 1460, 1461, 1462, 1463, 1464, 1465] {
            self.command(n)
        }
        assert!(self.d.ctrl.view.mini());
        assert_eq!(self.d.ctrl.view.row(), 40);
        snap(self, ".mini-small.png");
        assert!(self
            .hits
            .iter()
            .any(|(_, a)| matches!(a, Action::Cmd(1401))));
        assert!(!self.hits.iter().any(|(_, a)| matches!(a, Action::Cmd(703))));
        self.slide_value(RECT::default(), 8, 520, 120);
        self.slide_value(RECT::default(), 9, 520, 280);
        assert!(
            self.d.ctrl.view.data["split"].is_number()
                && self.d.ctrl.view.data["height"].is_number()
        );
        self.command(1440);
        self.command(1451);
        self.command(1414);
        self.command(1423);
        self.slide_value(RECT::default(), 7, 313, 100);
        assert_eq!(self.d.ctrl.view.side(1300), 313);
        snap(self, ".zoom.png");
        self.command(1481);
        let original = self.items.clone();
        let top = self.top;
        self.items = (0..60)
            .map(|k| Arc::new(Cue::text(&format!("Пункт {k}"), "")))
            .collect();
        self.top = 0;
        self.d.ctrl.view.ghost = Some((220, 650));
        self.d.ctrl.view.edge = 1;
        for _ in 0..12 {
            self.motion_tick()
        }
        assert!(self.top > 0);
        self.items = original;
        self.top = top;
        self.d.ctrl.view.edge = 0;
        self.d.ctrl.view.ghost = None;
        self.d.ctrl.offset = 0;
        println!("drag auto-scroll OK");
        self.menu();
        self.d.popup = popup::Popup::new(
            self.d.menu_pending.take().unwrap(),
            None,
            POINT { x: 22, y: 62 },
            ui::rect(0, 0, 1366, 900),
        );
        let pop = self.d.popup.as_mut().unwrap();
        pop.hover(42, 86);
        assert_eq!(pop.panes.len(), 2);
        let r = pop.panes[1].area;
        pop.hover(r.left + 25, r.top + 104);
        assert_eq!(pop.panes.len(), 3);
        snap(self, ".settings.png");
        self.popup_result(0);
        self.command(1402);
        assert!(self.d.ctrl.view.full.is_some());
        self.command(1402);
        assert!(self.d.ctrl.view.full.is_none());
        assert!(!self.d.ctrl.view.mini());
        assert_eq!(self.d.ctrl.view.row(), 63);
        println!("layout, resize, quick actions, favorites, F11, assignments, reset OK");
    }
}
