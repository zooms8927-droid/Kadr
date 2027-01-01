use super::*;
use desk::add;
use stage::Mirror;

pub unsafe fn displays() -> Vec<(HMONITOR, RECT)> {
    let mut list = Vec::new();
    let _ = EnumDisplayMonitors(
        None,
        None,
        Some(monitors),
        LPARAM(&mut list as *mut _ as isize),
    );
    list
}
fn targets(
    list: &[(HMONITOR, RECT)],
    current: HMONITOR,
    primary: usize,
    extras: &[HMONITOR],
) -> Vec<usize> {
    let Some(first) = primary
        .checked_sub(1)
        .filter(|&i| list.get(i).is_some_and(|v| v.0 != current))
        .or_else(|| list.iter().position(|v| v.0 != current))
    else {
        return vec![];
    };
    std::iter::once(first)
        .chain(list.iter().enumerate().filter_map(|(i, (m, _))| {
            (i != first && *m != current && extras.contains(m)).then_some(i)
        }))
        .collect()
}
pub struct Output {
    hw: HWND,
    base: Option<Mirror>,
    clock: Option<Mirror>,
}
impl Drop for Output {
    fn drop(&mut self) {
        self.clock = None;
        self.base = None;
        unsafe {
            let _ = DestroyWindow(self.hw);
        }
    }
}
impl Output {
    pub fn window(&self) -> HWND {
        self.hw
    }
    pub unsafe fn new(r: RECT) -> windows::core::Result<Self> {
        let hw = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            w!("STATIC"),
            None,
            WS_POPUP | WINDOW_STYLE(4),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            None,
            None,
            HINSTANCE(GetModuleHandleW(None)?.0),
            None,
        )?;
        Ok(Self {
            hw,
            base: None,
            clock: None,
        })
    }
    pub unsafe fn check_hidden(&mut self, source: HWND, timer: HWND) {
        self.base = Mirror::new(self.hw, source);
        self.clock = Mirror::new(self.hw, timer);
        let full = size(self.hw);
        for _ in 0..3 {
            assert!(self.base.as_ref().unwrap().place_checked(full, true));
            assert!(self
                .clock
                .as_ref()
                .unwrap()
                .place_checked(ui::rect(0, 0, 180, 60), true));
        }
        assert!(!IsWindowVisible(self.hw).as_bool());
    }
    pub unsafe fn update(&mut self, source: HWND, timer: HWND, area: RECT, visible: bool) -> bool {
        if !visible {
            if IsWindowVisible(self.hw).as_bool() {
                let _ = ShowWindow(self.hw, SW_HIDE);
            }
            return true;
        }
        if self.base.as_ref().map(|m| m.1) != Some(source) {
            self.clock = None;
            self.base = Mirror::new(self.hw, source);
        }
        let r = size(self.hw);
        let ok = self.base.as_ref().is_some_and(|m| m.place_checked(r, true));
        if timer.0.is_null() {
            self.clock = None;
        } else if self.clock.as_ref().map(|m| m.1) != Some(timer) {
            self.clock = Mirror::new(self.hw, timer);
        }
        let ok = ok
            && (timer.0.is_null()
                || self
                    .clock
                    .as_ref()
                    .is_some_and(|m| m.place_checked(area, true)));
        if !ok || !IsWindowVisible(self.hw).as_bool() {
            let _ = ShowWindow(self.hw, if ok { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        ok
    }
}
impl App {
    pub unsafe fn output_menu(&mut self, n: usize) -> Result<(), String> {
        let list = displays();
        let current = MonitorFromWindow(self.main, MONITOR_DEFAULTTONEAREST);
        let first = targets(&list, current, self.d.display, &[])
            .first()
            .copied();
        let c = &mut self.d.ctrl;
        if n == 718 {
            let m = CreatePopupMenu().map_err(|e| e.to_string())?;
            add(
                m,
                1200,
                "Один экран · автоматически",
                self.d.display == 0 && c.extra.is_empty(),
            );
            for (i, (hw, r)) in list.iter().take(32).enumerate() {
                if *hw == current {
                    continue;
                }
                let name = format!(
                    "Экран {} · {} × {}",
                    i + 1,
                    r.right - r.left,
                    r.bottom - r.top
                );
                add(m, 1201 + i, &name, Some(i) == first);
            }
            if list.len() > 2 {
                add(
                    m,
                    1240,
                    "Все экраны, кроме пульта",
                    c.extra.len() + 2 == list.len(),
                );
                for (i, (hw, _)) in list.iter().take(32).enumerate() {
                    if *hw != current && Some(i) != first {
                        add(
                            m,
                            1301 + i,
                            &format!("Дублировать на экран {}", i + 1),
                            c.extra.contains(hw),
                        );
                    }
                }
            }
            self.d.menu_pending = Some(m);
            return Ok(());
        }
        if self.d.screen {
            return Err("Сначала остановите показ рабочего стола".into());
        }
        match n {
            1200..=1232 => {
                let j = n - 1200;
                if j != 0 && !list.get(j - 1).is_some_and(|v| v.0 != current) {
                    return Err("Экран недоступен".into());
                }
                c.extra.clear();
                c.route.clear();
                c.missing = 0;
                let reconnect = c.disconnected;
                c.disconnected = false;
                self.input(155, &j.to_string())?;
                if reconnect {
                    self.open_stage()
                }

                return Ok(());
            }
            1240 => {
                c.extra = list
                    .iter()
                    .enumerate()
                    .filter_map(|(i, (hw, _))| (*hw != current && Some(i) != first).then_some(*hw))
                    .collect()
            }
            1301..=1332 => {
                let i = n - 1301;
                let Some(&(hw, _)) = list.get(i).filter(|v| v.0 != current && Some(i) != first)
                else {
                    return Err("Экран недоступен".into());
                };
                if c.extra.contains(&hw) {
                    c.extra.retain(|v| *v != hw)
                } else {
                    c.extra.push(hw)
                }
            }
            _ => return Ok(()),
        }
        c.route.clear();
        c.missing = 0;
        if self.visible || c.disconnected {
            c.disconnected = false;
            self.open_stage()
        }
        Ok(())
    }
    pub unsafe fn stage_rect(&mut self) -> Option<RECT> {
        let list = displays();
        let c = &mut self.d.ctrl;
        c.outputs.clear();
        let plan = targets(
            &list,
            MonitorFromWindow(self.main, MONITOR_DEFAULTTONEAREST),
            self.d.display,
            &c.extra,
        );
        if !c.rehearsal && !self.test {
            c.route = plan.iter().map(|&i| device(list[i].0)).collect();
        }
        c.extra = plan.iter().skip(1).map(|&i| list[i].0).collect();
        if !self.test && !c.rehearsal {
            for &i in plan.iter().skip(1) {
                match Output::new(list[i].1) {
                    Ok(o) => c.outputs.push(o),
                    Err(_) => self.status = format!("Не удалось открыть экран {}", i + 1),
                }
            }
        }
        plan.first().map(|&i| list[i].1)
    }
}
#[test]
fn routing() {
    let list: Vec<_> = (1..=4)
        .map(|i| (HMONITOR(i as *mut _), RECT::default()))
        .collect();
    let all: Vec<_> = list.iter().map(|v| v.0).collect();
    assert_eq!(targets(&list, all[0], 0, &all), [1, 2, 3]);
    assert_eq!(targets(&list, all[2], 4, &[all[1], all[2], all[1]]), [3, 1]);
    assert_eq!(targets(&list, all[1], 2, &[]), [0]);
    assert!(targets(&list[..1], all[0], 4, &all).is_empty());
}

unsafe fn device(h: HMONITOR) -> String {
    let mut m = MONITORINFOEXW::default();
    m.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if !GetMonitorInfoW(h, &mut m.monitorInfo).as_bool() {
        return String::new();
    }
    let mut d = DISPLAY_DEVICEW {
        cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    if EnumDisplayDevicesW(PCWSTR(m.szDevice.as_ptr()), 0, &mut d, 1).as_bool()
        && d.DeviceID[0] != 0
    {
        return PCWSTR(d.DeviceID.as_ptr()).to_string().unwrap_or_default();
    }
    PCWSTR(m.szDevice.as_ptr()).to_string().unwrap_or_default()
}
fn resolve(expected: &[String], available: &[String]) -> Vec<Option<usize>> {
    expected
        .iter()
        .map(|name| {
            let mut found = available
                .iter()
                .enumerate()
                .filter(|(_, id)| !name.is_empty() && *id == name);
            let (i, _) = found.next()?;
            found.next().is_none().then_some(i)
        })
        .collect()
}
impl App {
    pub unsafe fn verify_display_return(&mut self) {
        assert!(self.test);
        let owner = MonitorFromWindow(self.main, MONITOR_DEFAULTTONEAREST);
        if let Some((h, _)) = displays().into_iter().find(|(h, _)| *h != owner) {
            let id = device(h);
            assert!(!id.is_empty());
            self.d.ctrl.route = vec![id];
            self.reconnect_outputs();
            assert!(
                self.visible && !self.d.ctrl.disconnected && !IsWindowVisible(self.stage).as_bool()
            );
            assert!(self.d.deadline.is_none() && self.d.seconds() == 55);
            println!("display returned in hidden mode OK");
        }
    }
    pub unsafe fn close_stage(&mut self) {
        self.black();
        self.visible = false;
        self.d.ctrl.disconnected = false;
        self.d.ctrl.route.clear();
        self.d.ctrl.missing = 0;
        self.d.ctrl.outputs.clear();
        let _ = ShowWindow(self.stage, SW_HIDE);
        self.surfaces();
        repaint(self.main);
    }
    pub unsafe fn reconnect_outputs(&mut self) {
        if self.d.ctrl.rehearsal || !(self.visible || self.d.ctrl.disconnected) {
            return;
        }
        let list = displays();
        let owner = MonitorFromWindow(self.main, MONITOR_DEFAULTTONEAREST);
        let ids: Vec<_> = list
            .iter()
            .map(|(h, _)| {
                if *h == owner {
                    String::new()
                } else {
                    device(*h)
                }
            })
            .collect();
        let route = self.d.ctrl.route.clone();
        if route.is_empty() {
            if list.len() > 1 {
                self.open_stage();
            }
            return;
        }
        let found = resolve(&route, &ids);
        self.d.ctrl.missing = found.iter().filter(|n| n.is_none()).count();
        let Some(primary) = found[0] else {
            self.d.ctrl.disconnected = true;
            self.visible = false;
            self.d.ctrl.outputs.clear();
            if let Some(p) = &mut self.player {
                let _ = p.pause();
            }
            self.d.left = self.d.seconds();
            self.d.deadline = None;
            self.d.screen = false;
            self.d.cast = None;
            self.d.pre = None;
            self.d.ready = None;
            let _ = ShowWindow(self.stage, SW_HIDE);
            self.surfaces();
            self.status = "Экран зала отключён · видео и таймер приостановлены".into();
            return;
        };
        let lost = self.d.ctrl.disconnected;
        self.d.ctrl.disconnected = false;
        self.d.ctrl.extra = found.iter().skip(1).flatten().map(|&i| list[i].0).collect();
        let saved = self.d.display;
        self.d.display = primary + 1;
        self.open_stage();
        if saved == 0 {
            self.d.display = 0;
        }
        self.d.ctrl.route = route;
        if self.d.ctrl.missing > 0 {
            self.status = "Отключён дополнительный экран · остальные продолжают показ".into()
        } else if lost {
            self.status = "Экран восстановлен · продолжите видео и таймер вручную".into()
        } else {
            self.status = "Экраны зала подключены".into()
        }
    }
}
#[test]
fn reconnect_by_device() {
    let want = vec!["hall".into(), "extra".into()];
    assert_eq!(
        resolve(&want, &["extra".into(), "hall".into()]),
        vec![Some(1), Some(0)]
    );
    assert_eq!(
        resolve(&want, &["".into(), "other".into()]),
        vec![None, None]
    );
    assert_eq!(
        resolve(&want, &["hall".into(), "hall".into()]),
        vec![None, None]
    );
}
