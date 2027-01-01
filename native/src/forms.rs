use super::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
#[derive(Default)]
pub struct Form {
    pub title: String,
    pub error: String,
    pub fields: Vec<(HWND, String, bool)>,
}
impl Form {
    pub fn bounds(&self, w: i32, h: i32) -> RECT {
        let height = 141
            + 58 * self.fields.len() as i32
            + if self.title == "Заметки" {
                80
            } else {
                0
            };
        ui::rect((w - 516) / 2, (h - height) / 2, 516, height)
    }
    pub unsafe fn position(&self, w: i32, h: i32, z: i32) {
        let r = self.bounds(w * 100 / z, h * 100 / z);
        for (i, (hw, _, combo)) in self.fields.iter().enumerate() {
            let wide = self.fields.len() == 1;
            let _ = SetWindowPos(
                *hw,
                HWND_TOP,
                (r.left + if wide { 24 } else { 271 }) * z / 100,
                (r.top + 62 + 58 * i as i32) * z / 100,
                (if wide { 468 } else { 220 }) * z / 100,
                (if *combo {
                    245
                } else if self.title == "Заметки" {
                    115
                } else {
                    32
                }) * z
                    / 100,
                SWP_NOACTIVATE,
            );
        }
    }
    pub unsafe fn tab(&self, back: bool) {
        let len = self.fields.len();
        if len == 0 {
            return;
        }
        let pos = self
            .fields
            .iter()
            .position(|(hw, _, _)| *hw == GetFocus())
            .unwrap_or(0);
        let next = (pos + if back { len - 1 } else { 1 }) % len;
        let _ = SetFocus(self.fields[next].0);
    }
    pub unsafe fn values(&self) -> Vec<String> {
        self.fields
            .iter()
            .map(|(hw, _, combo)| {
                if *combo {
                    SendMessageW(*hw, CB_GETCURSEL, WPARAM(0), LPARAM(0))
                        .0
                        .to_string()
                } else {
                    let mut buf = vec![0; 32768];
                    let n = GetWindowTextW(*hw, &mut buf);
                    String::from_utf16_lossy(&buf[..n as usize])
                        .trim()
                        .to_string()
                }
            })
            .collect()
    }
    pub unsafe fn clear(&mut self) {
        for (hw, _, _) in self.fields.drain(..) {
            let _ = DestroyWindow(hw);
        }
        self.error.clear()
    }
}
impl App {
    pub unsafe fn form(&mut self, n: usize, label: &str, val: &str) {
        if self.d.edit.is_some() {
            return;
        }
        let flags: &[&str] = &["Нет", "Да"];
        let h = &self.d.doc.header;
        let pref = &h["extras"]["audioPrefs"];
        let selected = self.items.get(self.selected);
        let mut rows: Vec<(&str, String, &[&str])> = vec![];
        let title = match n {
            749 | 756 => {
                let labels = ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F9", "F10", "F11"];
                let choices: &[&str] = &[
                    "Свободно",
                    "В эфир",
                    "Назад",
                    "Вперёд",
                    "Стоп-кадр",
                    "Перерыв",
                    "Чёрный экран",
                    "Табло",
                ];
                let start = if n == 749 { 0 } else { 5 };
                for i in start..start + 5 {
                    rows.push((
                        labels[i],
                        self.d.ctrl.prefs["keys"][i]
                            .as_u64()
                            .unwrap_or(0)
                            .min(7)
                            .to_string(),
                        choices,
                    ));
                }
                "Горячие клавиши"
            }
            27 => {
                let Some(c) = selected.filter(|c| c.kind == Kind::Video) else {
                    self.status = "Выберите видео".into();
                    return;
                };
                let clip = &c.raw["clip"];
                let end = ["freeze", "pause", "black", "slide", "return", "loop"]
                    .iter()
                    .position(|k| clip["end"] == *k)
                    .unwrap_or(0);
                rows.extend([
                    ("Начало, с", c.start.to_string(), &[] as &[&str]),
                    ("Конец, с · 0 до конца", c.end.to_string(), &[]),
                    (
                        "Громкость, %",
                        clip["gain"].as_u64().unwrap_or(100).to_string(),
                        &[],
                    ),
                    (
                        "Без звука",
                        ((clip["mute"] == true) as u8).to_string(),
                        flags,
                    ),
                    (
                        "После ролика",
                        end.to_string(),
                        &[
                            "Последний кадр",
                            "Перерыв",
                            "Чёрный экран",
                            "Следующий слайд",
                            "Предыдущий слайд",
                            "Повторять",
                        ],
                    ),
                ]);
                "Параметры видео"
            }
            31 => {
                let Some(c) = selected.filter(|c| matches!(c.kind, Kind::Image | Kind::Text))
                else {
                    self.status = "Выберите статичный слайд".into();
                    return;
                };
                let m = &c.raw["macro"];
                rows.push((
                    "Название",
                    m["name"].as_str().unwrap_or("Конкурс").into(),
                    &[],
                ));
                rows.push((
                    "Таймер, с · 0 без изменений",
                    m["seconds"].as_u64().unwrap_or(60).to_string(),
                    &[],
                ));
                rows.push((
                    "Музыка",
                    if m["duck"] == "up" {
                        "2"
                    } else if m["duck"] == "low" {
                        "1"
                    } else {
                        "0"
                    }
                    .into(),
                    &["Не менять", "Приглушить", "Вернуть"],
                ));
                rows.push((
                    "Сбросить счёт",
                    ((m["reset"] == true) as u8).to_string(),
                    flags,
                ));
                rows.push(("Включить команду", "1".into(), flags));
                "Режиссёрская команда"
            }
            86 => {
                for (k, v) in [
                    ("Громкость, %", (self.d.audio.gain * 100.).round() as u64),
                    (
                        "Приглушённая музыка, %",
                        (self.d.audio.low * 100.).round() as u64,
                    ),
                    ("Плавность, с", pref["fade"].as_u64().unwrap_or(1)),
                    (
                        "Переход между треками, с",
                        pref["cross"].as_u64().unwrap_or(0),
                    ),
                ] {
                    rows.push((k, v.to_string(), &[]))
                }
                "Музыка и видео"
            }
            87 => {
                for (k, v) in [
                    ("Приглушать при видео", "video"),
                    ("Приглушать при звуках", "pad"),
                ] {
                    rows.push((k, ((pref[v] == true) as u8).to_string(), flags))
                }
                rows.push((
                    "На перерыве, %",
                    pref["pause"].as_u64().unwrap_or(100).to_string(),
                    &[],
                ));
                rows.push((
                    "Порог микрофона, ‰",
                    (self.d.audio.threshold.round() as u64).to_string(),
                    &[],
                ));
                "Настройки приглушения"
            }
            30 | 33 | 733 => {
                let blocks = &h["extras"]["blocks"];
                let g = if n == 733 {
                    blocks.get(self.d.group_target.unwrap_or(usize::MAX))
                } else if n == 33 {
                    blocks.as_array().and_then(|b| {
                        b.iter()
                            .find(|x| selected.is_some_and(|c| x["id"] == c.raw["block"]))
                    })
                } else {
                    None
                };
                let b = g.unwrap_or(&Value::Null);
                rows.push((
                    "Название",
                    b["name"].as_str().unwrap_or("Новая группа").into(),
                    &[],
                ));
                rows.push((
                    "Плановое время · ЧЧ:ММ",
                    b["plan"].as_str().unwrap_or("").into(),
                    &[],
                ));
                rows.push((
                    "Напомнить за минут",
                    b["notice"].as_u64().unwrap_or(5).to_string(),
                    &[],
                ));
                rows.push((
                    "Цвет · #RRGGBB",
                    b["color"].as_str().unwrap_or("#6288f5").into(),
                    &[],
                ));
                if n == 30 {
                    "Новая группа"
                } else {
                    "Изменить группу"
                }
            }
            _ => {
                rows.push((label, val.to_owned(), &[]));
                label
            }
        };
        let f = &mut self.d.form;
        f.title = title.into();
        for (i, (caption, value, options)) in rows.into_iter().enumerate() {
            let combo = !options.is_empty();
            let style = if combo {
                WINDOW_STYLE(3) | WS_VSCROLL
            } else if n == 21 {
                WINDOW_STYLE(0x1044) | WS_VSCROLL
            } else {
                WINDOW_STYLE(0x80)
            };
            let Ok(hw) = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                if combo { w!("COMBOBOX") } else { w!("EDIT") },
                &HSTRING::from(&value),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                0,
                0,
                1,
                1,
                self.main,
                HMENU((700 + i) as _),
                None,
                None,
            ) else {
                f.clear();
                self.status = "Ошибка создания формы".into();
                return;
            };
            SendMessageW(
                hw,
                WM_SETFONT,
                WPARAM(GetStockObject(DEFAULT_GUI_FONT).0 as usize),
                LPARAM(1),
            );
            if combo {
                for s in options {
                    let text = HSTRING::from(*s);
                    SendMessageW(hw, CB_ADDSTRING, WPARAM(0), LPARAM(text.as_ptr() as isize));
                }
                SendMessageW(
                    hw,
                    CB_SETCURSEL,
                    WPARAM(value.parse().unwrap_or(0)),
                    LPARAM(0),
                );
            }
            f.fields.push((hw, caption.into(), combo));
        }
        let r = size(self.main);
        f.position(r.right, r.bottom, self.d.ctrl.view.zoom(r));
        let e = f.fields[0].0;
        self.d.edit = Some((e, n));
        let _ = SetFocus(e);
        SendMessageW(e, 0xb1, WPARAM(0), LPARAM(-1));
        self.surfaces();
        repaint(self.main)
    }
    pub unsafe fn finish(&mut self, ok: bool) {
        let Some((_, n)) = self.d.edit else { return };
        if ok {
            let mut values = self.d.form.values();
            if matches!(n, 30 | 33 | 733) {
                let plan = &values[1];
                if !valid_plan(plan) {
                    self.d.form.error = "Время вводится в формате ЧЧ:ММ".into();
                    repaint(self.main);
                    return;
                }
                if desk::color(&values[3]).is_none()
                    || !values[2].parse::<u32>().is_ok_and(|v| v <= 120)
                {
                    self.d.form.error = "Проверьте цвет и интервал от 0 до 120 минут".into();
                    repaint(self.main);
                    return;
                }
            }
            let ending = if n == 27 { values.pop() } else { None };
            if n == 31 && values.pop().as_deref() == Some("0") {
                values.clear()
            }
            let s = values.join("\u{1f}");
            if let Err(e) = self.input(n, &s) {
                self.d.form.error = e;
                repaint(self.main);
                return;
            }
            if let Some(k) = ending {
                let idx = k.parse::<usize>().unwrap_or_default().min(5);
                if let Some(c) = self.items.get_mut(self.selected) {
                    Arc::make_mut(c).raw["clip"]["end"] =
                        json!((["freeze", "pause", "black", "slide", "return", "loop"][idx]))
                }
            }
        }
        self.d.form.clear();
        self.d.edit = None;
        let _ = SetFocus(self.main);
        self.status = "Готово".into();
        self.surfaces();
        repaint(self.main)
    }
}

fn valid_plan(plan: &str) -> bool {
    plan.is_empty()
        || plan.split_once(':').is_some_and(|(a, b)| {
            a.len() == 2
                && b.len() == 2
                && a.bytes().chain(b.bytes()).all(|v| v.is_ascii_digit())
                && a.parse::<u8>().is_ok_and(|v| v < 24)
                && b.parse::<u8>().is_ok_and(|v| v < 60)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_plan_time() {
        for t in ["", "00:00", "09:05", "23:59"] {
            assert!(valid_plan(t));
        }
        for t in ["24:00", "00:60", "9:00", "+1:00", "00:00:00", "аб:вг"] {
            assert!(!valid_plan(t));
        }
    }
}
