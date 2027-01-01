use super::*;
const ACTIONS: [&str; 7] = [
    "Вперёд",
    "Назад",
    "В эфир",
    "Пауза видео",
    "Перерыв",
    "Чёрный экран",
    "Табло",
];
const DEFAULT: [usize; 7] = [34, 33, 0, 0, 0, 0, 0];
fn keys(p: &Value) -> [usize; 7] {
    std::array::from_fn(|i| p["clicker"][i].as_u64().map_or(DEFAULT[i], |v| v as usize))
}
fn name(k: usize) -> String {
    match k {
        0 => "—".into(),
        33 => "Page Up".into(),
        34 => "Page Down".into(),
        13 => "Enter".into(),
        32 => "Пробел".into(),
        37..=40 => ["←", "↑", "→", "↓"][k - 37].into(),
        112..=123 => format!("F{}", k - 111),
        48..=57 | 65..=90 => (k as u8 as char).to_string(),
        190 => "Точка".into(),
        _ => format!("VK {k}"),
    }
}
fn assign(mut v: [usize; 7], i: usize, k: usize) -> [usize; 7] {
    for j in &mut v {
        if *j == k {
            *j = 0
        }
    }
    v[i] = k;
    v
}
impl App {
    pub unsafe fn clicker_menu(&mut self, n: usize) -> Result<(), String> {
        match n {
            1350 => {
                let m = CreatePopupMenu().map_err(|e| e.to_string())?;
                let p = &self.d.ctrl.prefs;
                desk::add(m, 1351, "Управление кликером", p["noClicker"] != true);
                for (i, k) in keys(p).into_iter().enumerate() {
                    desk::add(
                        m,
                        1360 + i,
                        &format!("{}  ·  {}", ACTIONS[i], name(k)),
                        false,
                    );
                }
                desk::add(m, 1352, "Сбросить назначения", false);
                self.d.menu_pending = Some(m);
                return Ok(());
            }
            1351 => self.d.ctrl.prefs["noClicker"] = json!(self.d.ctrl.prefs["noClicker"] != true),
            1352 => self.d.ctrl.prefs["clicker"] = json!(DEFAULT),
            1360..=1366 => {
                self.d.ctrl.learning = Some(n - 1360);
                self.status = format!(
                    "{} · нажмите кнопку кликера · Esc отмена · Backspace очистить",
                    ACTIONS[n - 1360]
                );
                return Ok(());
            }
            _ => return Ok(()),
        }
        self.save_clicker();
        Ok(())
    }
    fn save_clicker(&mut self) {
        self.status = if !self.test && !control::store("controls.json", &self.d.ctrl.prefs) {
            "Ошибка сохранения кнопок"
        } else if self.d.ctrl.prefs["noClicker"] == true {
            "Кликер выключен"
        } else {
            "Кнопки кликера настроены"
        }
        .into()
    }
    pub unsafe fn clicker(&mut self, k: usize) -> bool {
        if self.d.qr
            || self.d.tools
            || self.d.edit.is_some()
            || self.d.popup.is_some()
            || self.d.pin.is_some()
        {
            return false;
        }
        let p = &mut self.d.ctrl.prefs;
        if let Some(i) = self.d.ctrl.learning.take() {
            match k {
                27 => self.status = "Назначение отменено".into(),
                8
                | 13
                | 32..=40
                | 45..=57
                | 65..=90
                | 96..=118
                | 120..=135
                | 186..=192
                | 219..=222 => {
                    p["clicker"] = json!(assign(keys(p), i, if k == 8 { 0 } else { k }));
                    p["noClicker"] = json!(false);
                    self.save_clicker();
                }
                _ => self.status = "Недоступная клавиша · выберите другую кнопку в меню".into(),
            }
            repaint(self.main);
            return true;
        }
        if k != 0 && p["noClicker"] != true {
            if let Some(i) = keys(p).iter().position(|v| *v == k) {
                self.command([3, 2, 1, 4, 5, 6, 60][i]);
                return true;
            }
        }
        false
    }
}
#[test]
fn assignments() {
    assert_eq!(keys(&json!({})), DEFAULT);
    assert_eq!(assign(DEFAULT, 2, 34), [0, 33, 34, 0, 0, 0, 0]);
    assert_eq!(
        keys(&json!({"clicker":assign(DEFAULT,1,0)})),
        [34, 0, 0, 0, 0, 0, 0]
    )
}
