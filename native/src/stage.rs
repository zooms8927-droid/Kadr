use super::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::Shell::ShellExecuteW;
// DWM mirrors are live. Reapplying identical geometry does not refresh frames.
pub struct Mirror(isize, pub HWND, std::cell::Cell<Option<(RECT, bool)>>);
impl Drop for Mirror {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.0);
        }
    }
}
impl Mirror {
    pub unsafe fn new(dst: HWND, src: HWND) -> Option<Self> {
        Some(Self(
            DwmRegisterThumbnail(dst, src).ok()?,
            src,
            Default::default(),
        ))
    }
    pub unsafe fn place(&self, r: RECT, visible: bool) {
        self.place_checked(r, visible);
    }
    pub unsafe fn place_checked(&self, mut r: RECT, visible: bool) -> bool {
        let s = size(self.1);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let k = (w as f64 / s.right.max(1) as f64).min(h as f64 / s.bottom.max(1) as f64);
        r = ui::rect(
            r.left + (w - (k * s.right as f64) as i32) / 2,
            r.top + (h - (k * s.bottom as f64) as i32) / 2,
            (k * s.right as f64) as i32,
            (k * s.bottom as f64) as i32,
        );
        if self.2.get() == Some((r, visible)) && IsWindow(self.1).as_bool() {
            return true;
        }
        let ok = DwmUpdateThumbnailProperties(
            self.0,
            &DWM_THUMBNAIL_PROPERTIES {
                dwFlags: 1 | 4 | 8 | 16,
                rcDestination: r,
                opacity: 255,
                fVisible: visible.into(),
                fSourceClientAreaOnly: true.into(),
                ..Default::default()
            },
        )
        .is_ok();
        self.2.set(ok.then_some((r, visible)));
        ok
    }
}
unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
    if IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() {
        let mut name = [0u16; 1024];
        let n = GetWindowTextW(h, &mut name);
        if n > 0 {
            (*(l.0 as *mut Vec<(HWND, String)>))
                .push((h, String::from_utf16_lossy(&name[..n as usize])))
        }
    }
    true.into()
}
pub unsafe fn pick(a: &mut App, live: bool) -> Option<()> {
    let mut v: Vec<(HWND, String)> = vec![];
    let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize));
    v.retain(|(h, _)| *h != a.main && *h != a.stage && *h != a.d.overlay && *h != a.d.timer_hw);
    let menu = CreatePopupMenu().ok()?;
    for (i, (_, name)) in v.iter().enumerate() {
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            i + 1,
            &HSTRING::from(name.replace('&', "&&")),
        );
    }
    a.d.picker = Some(popup::Picker::Window(
        v,
        live,
        a.items.get(a.selected).cloned(),
    ));
    a.d.menu_pending = Some(menu);
    Some(())
}
pub fn url_ok(url: &str) -> bool {
    ["https://", "http://"].iter().any(|s| {
        url.strip_prefix(s)
            .is_some_and(|v| !v.is_empty() && !v.starts_with('/'))
    }) && !url
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\\'))
}
pub unsafe fn site(a: &App, url: &str) {
    if !url_ok(url) {
        return;
    }
    let edge = std::env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Microsoft/Edge/Application/msedge.exe");
    if edge.is_absolute() && edge.is_file() {
        if !a.confirm(&format!("Открыть в отдельном окне Edge без звука?\n{url}\nЗатем выберите окно через «Подготовить окно».")){return}
        if std::process::Command::new(edge)
            .arg(format!(
                "--user-data-dir={}",
                show::home().join("Web").display()
            ))
            .args(["--no-first-run", "--mute-audio", "--inprivate"])
            .arg(format!("--app={url}"))
            .spawn()
            .is_ok()
        {
            return;
        }
    }
    if a.confirm(&format!("Открыть сайт в обычном браузере?\n{url}")) {
        ShellExecuteW(
            a.main,
            w!("open"),
            &HSTRING::from(url),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}
impl App {
    pub unsafe fn panel_surfaces(&mut self) {
        let z = self.scale();
        let d = &mut self.d;
        let r = size(self.main);
        let (side, w, h, top) =
            ui::layout(r.right * 100 / z, d.scroll, d.stats.active, &d.ctrl.view);
        let x = side + 17;
        let first = view::split(w, &d.ctrl.view);
        let pre = ui::rect(
            (x + first + 18) * z / 100,
            top * z / 100,
            (2 * w - first) * z / 100,
            h * z / 100,
        );
        let display = top >= 66 && !d.tools && d.popup.is_none() && !d.qr && d.edit.is_none();
        if d.preview_player.is_some() && display {
            let _ = SetWindowPos(
                d.preview_hw,
                HWND_TOP,
                pre.left,
                pre.top,
                pre.right - pre.left - 4,
                pre.bottom - pre.top - 4,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
        } else if IsWindowVisible(d.preview_hw).as_bool() {
            let _ = ShowWindow(d.preview_hw, SW_HIDE);
        }
        if let Some(p) = &mut d.preview_player {
            p.resize();
        }
        if let Some(m) = &d.monitor {
            m.place(
                ui::rect(x * z / 100, top * z / 100, first * z / 100, h * z / 100),
                self.visible
                    && !d.hold
                    && !d.board
                    && (self.player.is_some() || d.cast.is_some() || d.screen)
                    && display,
            )
        }
        if let Some(m) = &d.pre {
            m.place(
                pre,
                d.ready.as_ref().is_some_and(|(c, _)| {
                    self.items
                        .get(self.selected)
                        .is_some_and(|i| Arc::ptr_eq(i, c))
                }) && display,
            )
        }
    }
    pub unsafe fn surfaces(&mut self) {
        self.panel_surfaces();
        let d = &mut self.d;
        let r = size(self.stage);
        if let Some(m) = &d.cast {
            m.place(r, !d.hold && !d.board)
        }
        let mut origin = POINT::default();
        let _ = ClientToScreen(self.stage, &mut origin);
        let show =
            self.visible && !d.ctrl.rehearsal && !self.test && !IsIconic(self.stage).as_bool();
        if let Some(v) = &mut d.break_player {
            v.resize();
            v.visibility(d.hold && !d.board);
        }
        // Keep the countdown on its own HWND. Media Foundation owns the break video surface.
        for (hw, active, area) in [
            (d.overlay, d.board || d.hold, r),
            (
                d.timer_hw,
                d.timer,
                timer_area(r, &d.doc.header["timerLayout"]),
            ),
        ] {
            if show && active {
                let _ = SetWindowPos(
                    hw,
                    HWND_TOP,
                    origin.x + area.left,
                    origin.y + area.top,
                    area.right - area.left,
                    area.bottom - area.top,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                repaint(hw);
            } else if IsWindowVisible(hw).as_bool() {
                let _ = ShowWindow(hw, SW_HIDE);
            }
        }
        let src = if d.board || d.hold {
            d.overlay
        } else {
            d.cast.as_ref().map_or(self.stage, |m| m.1)
        };
        for o in &mut d.ctrl.outputs {
            if !o.update(
                src,
                if d.timer { d.timer_hw } else { HWND::default() },
                timer_area(size(o.window()), &d.doc.header["timerLayout"]),
                show,
            ) {
                self.status = "Ошибка дублирования · проверьте экраны".into()
            }
        }
    }
    pub unsafe fn preview_video(&mut self) -> Result<(), String> {
        if self.d.preview_player.take().is_some() {
            self.surfaces();
            return Ok(());
        }
        let c = self
            .items
            .get(self.selected)
            .filter(|c| c.kind == Kind::Video)
            .ok_or("Выберите ролик")?;
        self.preparing = None;
        let mut p = Video::open(
            c.clone(),
            self.d.preview_hw,
            self.main,
            !self.d.follow_audio,
        )
        .map_err(|e| e.to_string())?;
        p.activate(0.).map_err(|e| e.to_string())?;
        self.d.preview_player = Some(p);
        self.surfaces();
        Ok(())
    }
    pub unsafe fn desktop(&self, dc: HDC, r: RECT) {
        let source = GetDC(None);
        let src = self.d.capture_rect;
        let w = src.right - src.left;
        let h = src.bottom - src.top;
        let _ = StretchBlt(
            dc, 0, 0, r.right, r.bottom, source, src.left, src.top, w, h, SRCCOPY,
        );
        ReleaseDC(None, source);
    }
}
impl App {
    pub unsafe fn share_display(&mut self) {
        let mut list: Vec<(HMONITOR, RECT)> = vec![];
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(monitors),
            LPARAM(&mut list as *mut _ as isize),
        );
        if list.len() < 2 {
            self.status = "Для показа рабочего стола подключите второй экран".into();
            return;
        }
        if !self.visible {
            self.open_stage()
        }
        let dest = MonitorFromWindow(self.stage, MONITOR_DEFAULTTONEAREST);
        let m = CreatePopupMenu().unwrap();
        for (i, (hw, r)) in list.iter().enumerate() {
            if *hw != dest && !self.d.ctrl.extra.contains(hw) {
                let _ = AppendMenuW(
                    m,
                    MF_STRING,
                    i + 1,
                    &HSTRING::from(format!(
                        "Монитор {}  ·  {} × {}",
                        i + 1,
                        r.right - r.left,
                        r.bottom - r.top
                    )),
                );
            }
        }
        self.d.menu_pending = Some(m);
        self.d.picker = Some(popup::Picker::Display(list));
    }
}

fn timer_area(r: RECT, l: &Value) -> RECT {
    if l["full"] == true {
        return r;
    }
    let k = l["size"].as_i64().unwrap_or(6).clamp(3, 16) as i32;
    let i = l["place"].as_i64().unwrap_or(2).clamp(0, 8) as i32;
    let w = (r.right * k / 32).max(108).min(r.right);
    let h = (r.right * k / 100).max(44).min(r.bottom);
    ui::rect(
        (r.right - w) * (i % 3) / 2,
        (r.bottom - h) * (i / 3) / 2,
        w,
        h,
    )
}

#[test]
fn timer_positions() {
    let area = ui::rect(0, 0, 1920, 1080);
    for place in 0..9 {
        let r = timer_area(area, &json!({"size":8,"place":place}));
        assert_eq!(
            r,
            ui::rect(720 * (place % 3), 927 * (place / 3) / 2, 480, 153)
        );
    }
    assert_eq!(timer_area(area, &json!({"full":true})), area);
}
