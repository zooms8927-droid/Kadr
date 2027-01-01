use super::*;
use menu::{PAD, ROW};
pub const ENDS: &[(usize, &str)] = &[
    (1120, "Последний кадр"),
    (1121, "Перерыв"),
    (1122, "Чёрный экран"),
    (1123, "Следующий слайд"),
    (1124, "Предыдущий слайд"),
    (1125, "Повтор"),
];
pub enum Picker {
    Stars(Vec<(usize, Arc<Cue>)>),
    Mic(Vec<cpal::Device>),
    Window(Vec<(HWND, String)>, bool, Option<Arc<Cue>>),
    Display(Vec<(HMONITOR, RECT)>),
}
pub struct Entry {
    pub id: usize,
    pub label: String,
    pub checked: bool,
    pub sub: Rc<Vec<Entry>>,
}
impl Entry {
    fn branch(id: usize, label: String, checked: bool, sub: Vec<Self>) -> Self {
        Self {
            id,
            label,
            checked,
            sub: Rc::new(sub),
        }
    }
    unsafe fn read(m: HMENU, plain: bool) -> Vec<Self> {
        (0..GetMenuItemCount(m))
            .map(|i| {
                let mut buf = [0u16; 1024];
                let n = GetMenuStringW(m, i as u32, Some(&mut buf), MF_BYPOSITION).max(0) as usize;
                let name = String::from_utf16_lossy(&buf[..n]).replace("&&", "&");
                let id = GetMenuItemID(m, i) as usize;
                let sub = GetSubMenu(m, i);
                let children = if !sub.is_invalid() {
                    Self::read(sub, plain)
                } else if !plain && matches!(id, 715 | 28) {
                    (if id == 28 { ENDS } else { menu::children(715) })
                        .iter()
                        .map(|&(i, s)| Self::branch(i, s.into(), false, vec![]))
                        .collect()
                } else {
                    vec![]
                };
                let checked = GetMenuState(m, i as u32, MF_BYPOSITION) & MF_CHECKED.0 != 0;
                Self::branch(id, name, checked, children)
            })
            .collect()
    }
}
pub struct Pane {
    pub area: RECT,
    pub entries: Rc<Vec<Entry>>,
    pub first: usize,
    pub hot: Option<usize>,
    pub count: usize,
}
pub struct Popup {
    pub panes: Vec<Pane>,
    pub picker: Option<Picker>,
    target: Option<Arc<Cue>>,
    w: i32,
    h: i32,
    delay: Option<(usize, usize, Instant)>,
    last: (i32, i32),
}
impl Popup {
    pub unsafe fn new(m: HMENU, picker: Option<Picker>, at: POINT, r: RECT) -> Option<Self> {
        let rows = Entry::read(m, picker.is_some());
        let _ = DestroyMenu(m);
        if rows.is_empty() {
            return None;
        }
        let mut s = Self {
            panes: vec![],
            picker,
            target: None,
            w: r.right,
            h: r.bottom,
            delay: None,
            last: (at.x, at.y),
        };
        s.push(Rc::new(rows), at.x, at.y);
        Some(s)
    }
    fn push(&mut self, rows: Rc<Vec<Entry>>, x: i32, y: i32) {
        let count = rows
            .len()
            .min(((self.h - 2 * PAD - 18) / ROW).max(1) as usize);
        let height = count as i32 * ROW + 2 * PAD;
        let width = (if self.picker.is_some() { 425 } else { 284 }).min((self.w - 16).max(1));
        let x = x.clamp(6, (self.w - width - 7).max(6));
        let y = y.clamp(6, (self.h - height - 9).max(6));
        self.panes.push(Pane {
            area: ui::rect(x, y, width, height),
            entries: rows,
            first: 0,
            hot: None,
            count,
        });
    }
    fn focus(&mut self, p: usize, i: usize) {
        self.delay = None;
        self.panes.truncate(p + 1);
        let pane = &mut self.panes[p];
        pane.hot = Some(i);
        pane.first = pane.first.min(i).max((i + 1).saturating_sub(pane.count));
        let sub = pane.entries[i].sub.clone();
        if !sub.is_empty() {
            let r = pane.area;
            let y = r.top + (i - pane.first) as i32 * ROW;
            let width = r.right - r.left;
            let x = if r.right + width + 12 <= self.w {
                r.right + 5
            } else {
                r.left - width - 5
            };
            self.push(sub, x, y);
        }
    }
    fn hit(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        self.panes.iter().enumerate().rev().find_map(|(p, pane)| {
            let r = pane.area;
            if x < r.left || x >= r.right || y < r.top + PAD || y >= r.bottom - PAD {
                return None;
            }
            Some((p, pane.first + ((y - r.top - PAD) / ROW) as usize))
        })
    }
    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        let dx = x - self.last.0;
        self.last = (x, y);
        let old = self.delay.take();
        if let Some((p, i)) = self.hit(x, y) {
            if self.panes[p].hot == Some(i)
                && (self.panes[p].entries[i].sub.is_empty() || self.panes.len() > p + 1)
            {
                return false;
            }
            if let Some(child) = self.panes.get(p + 1) {
                if (child.area.left - self.panes[p].area.left).signum() == dx.signum() && dx != 0 {
                    self.delay = Some(old.filter(|(k, j, _)| (*k, *j) == (p, i)).unwrap_or((
                        p,
                        i,
                        Instant::now(),
                    )));
                    return false;
                }
            }
            self.focus(p, i);
            return true;
        }
        false
    }
    pub fn settle(&mut self) -> bool {
        if let Some((p, i, t)) = self.delay {
            if t.elapsed().as_millis() >= 115 {
                self.focus(p, i);
                return true;
            }
        }
        false
    }
    pub fn scroll(&mut self, x: i32, y: i32, delta: i32) {
        self.delay = None;
        if let Some((p, _)) = self.hit(x, y) {
            self.panes.truncate(p + 1);
            let pane = &mut self.panes[p];
            pane.first = (pane.first as i32 + delta * 3)
                .clamp(0, (pane.entries.len() - pane.count) as i32)
                as usize;
            pane.hot = None;
        }
    }
    fn activate(&mut self, p: usize, i: usize) -> Option<usize> {
        self.focus(p, i);
        let row = &self.panes[p].entries[i];
        if row.sub.is_empty() {
            Some(row.id)
        } else {
            None
        }
    }
    pub fn click(&mut self, x: i32, y: i32) -> Option<usize> {
        let Some((p, i)) = self.hit(x, y) else {
            return Some(0);
        };
        self.activate(p, i)
    }
    pub fn key(&mut self, k: usize) -> Option<usize> {
        self.delay = None;
        let p = self
            .panes
            .iter()
            .rposition(|v| v.hot.is_some())
            .unwrap_or(0);
        let cur = &self.panes[p];
        let len = cur.entries.len();
        match k {
            27 => return Some(0),
            37 if p > 0 => self.panes.truncate(p),
            37 => self.panes.truncate(1),
            38 => self.focus(p, (cur.hot.unwrap_or(0) + len - 1) % len),
            40 => self.focus(p, cur.hot.map_or(0, |i| (i + 1) % len)),
            36 => self.focus(p, 0),
            35 => self.focus(p, len - 1),
            13 | 32 | 39 => {
                if let Some(i) = cur.hot {
                    if !cur.entries[i].sub.is_empty() {
                        self.focus(p, i);
                        self.focus(p + 1, 0)
                    } else if k != 39 {
                        return self.activate(p, i);
                    }
                }
            }
            _ => {}
        }
        None
    }
}
impl App {
    pub unsafe fn pending_popup(&mut self) {
        if let Some(m) = self.d.menu_pending.take() {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = ScreenToClient(self.main, &mut pt);
            let z = self.scale();
            pt.x = pt.x * 100 / z;
            pt.y = pt.y * 100 / z;
            let r = size(self.main);
            self.d.popup = Popup::new(
                m,
                self.d.picker.take(),
                pt,
                ui::rect(0, 0, r.right * 100 / z, r.bottom * 100 / z),
            );
            self.menu_motion();
            if let Some(p) = &mut self.d.popup {
                p.target = self.items.get(self.selected).cloned();
            }
            self.panel_surfaces();
            repaint(self.main);
        }
    }
    pub unsafe fn popup_result(&mut self, n: usize) {
        let Some(ctx) = self.d.popup.take() else {
            return;
        };
        self.d.drag = None;
        if n > 0 {
            match ctx.picker {
                None if ctx.target.as_ref().is_some_and(|old| {
                    !self
                        .items
                        .get(self.selected)
                        .is_some_and(|c| Arc::ptr_eq(old, c))
                }) =>
                {
                    self.status = "Выбор изменился. Откройте меню ещё раз".into();
                }
                None => self.command(n),
                Some(Picker::Stars(v)) => {
                    if let Some((i, _)) = v
                        .get(n - 1)
                        .filter(|(i, c)| self.items.get(*i).is_some_and(|x| Arc::ptr_eq(x, c)))
                    {
                        self.select(*i);
                        self.status = "Избранное · предпросмотр".into();
                    }
                }
                Some(Picker::Mic(devices)) => {
                    if let Err(e) = self.d.audio.start_mic(devices, n) {
                        self.status = e
                    }
                }
                Some(Picker::Window(v, live, source)) => {
                    if let Some((hw, title)) =
                        v.get(n - 1).filter(|(hw, _)| IsWindow(*hw).as_bool())
                    {
                        if live {
                            if self.confirm("Показать выбранное окно в зале?")
                            {
                                if !self.visible {
                                    self.open_stage()
                                }
                                if let Some(m) = stage::Mirror::new(self.stage, *hw) {
                                    self.black();
                                    self.d.cast = Some(m);
                                    self.live = Some(Arc::new(Cue::text("Источник", "")));
                                    repaint(self.stage)
                                } else {
                                    self.status = "Окно недоступно".into();
                                }
                            }
                        } else if source
                            .zip(self.items.get(self.selected))
                            .is_some_and(|(a, b)| Arc::ptr_eq(&a, b))
                        {
                            if let Some(m) = stage::Mirror::new(self.main, *hw) {
                                if self.items[self.selected].raw["sourceCue"]["kind"] == "window" {
                                    self.checkpoint();
                                    Arc::make_mut(&mut self.items[self.selected]).raw["sourceCue"]
                                        ["value"] = json!(title)
                                }
                                self.d.pre = Some(m);
                                self.d.ready = Some((self.items[self.selected].clone(), *hw));
                                self.status = "Окно подготовлено".into();
                            }
                        }
                    }
                }
                Some(Picker::Display(list)) => {
                    if let Some((_, r)) = list.get(n - 1).filter(|(hw, _)| {
                        !self.d.ctrl.extra.contains(hw)
                            && *hw != MonitorFromWindow(self.stage, MONITOR_DEFAULTTONEAREST)
                    }) {
                        if !self.d.qr && self.confirm("Показать весь выбранный монитор? В зал попадут окна и уведомления."){
                        self.black();self.d.capture_rect=*r;self.d.screen=true;
                    }
                    }
                }
            }
        }
        self.surfaces();
        repaint(self.main);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_menu_scroll_and_keyboard() {
        let mut ctx = Popup {
            panes: vec![],
            w: 940,
            h: 660,
            picker: None,
            target: None,
            delay: None,
            last: (0, 0),
        };
        let rows = (1..=500)
            .map(|id| Entry::branch(id, id.to_string(), false, vec![]))
            .collect();
        ctx.push(Rc::new(rows), 939, 659);
        let r = ctx.panes[0].area;
        assert!(r.bottom <= 660 && r.right <= 940);
        ctx.scroll(r.left + 25, r.top + 20, 1);
        assert_eq!(ctx.click(r.left + 25, r.top + 20), Some(4));
        ctx.key(35);
        assert_eq!(ctx.key(13), Some(500));
        assert_eq!(ctx.key(27), Some(0));
    }
}
