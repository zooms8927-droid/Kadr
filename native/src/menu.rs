use super::*;
type Entry = (usize, &'static str);
pub const ROOT: &[Entry] = &[
    (55, "Режим выступления"),
    (150, "Проверить готовность"),
    (719, "Тайминг мероприятия"),
    (715, "Табло и раунды"),
    (720, "Музыка и видео"),
    (721, "Телефон и заметки"),
    (722, "Шаблоны мероприятий"),
    (723, "Управление кэшем"),
    (1370, "Экраны и кликер"),
    (15, "Поиск по сценарию"),
    (165, "Настройки и обновления"),
];

pub fn children(n: usize) -> &'static [Entry] {
    match n {
        165 => &[
            (162, "Экспорт настроек…"),
            (163, "Импорт настроек…"),
            (161, "Проверить обновления"),
            (164, "Релизы на GitHub"),
        ],
        715 => &[
            (60, "Показать / скрыть табло"),
            (62, "Отменить начисление"),
            (63, "История раунда"),
            (64, "Новый раунд"),
            (65, "Сортировка"),
            (66, "Скрыть результаты"),
            (67, "Открыть следующую"),
            (68, "Показать все"),
            (69, "Выгрузить результаты"),
        ],
        719 => &[
            (152, "Начать мероприятие"),
            (153, "Отметить начало блока"),
            (154, "Тайминг мероприятия"),
            (747, "Длительность мероприятия"),
            (744, "Репетиция без зала"),
            (748, "Горячие клавиши"),
        ],
        1370 => &[(718, "Экраны зала"), (1350, "Кликер")],
        720 => &[
            (86, "Громкость и переходы"),
            (87, "Настройки приглушения"),
            (88, "Очистить очередь"),
            (84, "Остановить музыку"),
            (734, "Готовить следующий ролик"),
            (738, "Закрепить звук ролика"),
            (746, "Переход слайдов"),
        ],
        721 => &[
            (130, "QR-код"),
            (135, "Выбрать локальный IPv4"),
            (132, "Помощник"),
            (133, "Передавать заметки"),
            (131, "Отключить телефоны"),
        ],
        722 => &[
            (35, "Свадьба"),
            (36, "Корпоратив"),
            (37, "Юбилей"),
            (38, "Квиз"),
        ],
        723 => &[
            (156, "Данные Native"),
            (159, "Закрепить копию на ПК"),
            (160, "Очистить временные медиа"),
            (151, "Проверить файлы"),
            (157, "Монитор производительности"),
            (158, "Выгрузить CSV"),
        ],
        _ => &[],
    }
}
pub fn marked(d: &desk::Desk, n: usize) -> bool {
    match n {
        744 => d.ctrl.rehearsal,
        734 => !d.no_preload,
        738 => !d.follow_audio,
        55 => d.locked,
        60 => d.board,
        65 => d.doc.header["extras"]["sortScore"] == true,
        130 => d.qr,
        132 => d.helper,
        133 => d.notes,
        157 => d.stats.active,
        _ => false,
    }
}
pub fn enabled(d: &desk::Desk, n: usize) -> bool {
    match n {
        163 | 722 | 35..=38 => !d.locked,
        130 | 135 => !d.screen,
        133 => d.phone.is_some() && !d.helper,
        131 => d.phone.is_some(),
        62 => !d.history.is_empty(),
        _ => true,
    }
}
pub const ROW: i32 = 38;
pub const X: i32 = 137;
pub const Y: i32 = 57;
pub const WIDTH: i32 = 264;
pub const SUB: i32 = X + WIDTH + 5;
pub const PAD: i32 = 7;
pub const fn top(i: usize) -> i32 {
    Y + i as i32 * ROW
}
#[derive(Default)]
pub struct State {
    pub root: Option<usize>,
    pub child: Option<usize>,
    last_x: i32,
    pending: Option<(usize, Instant)>,
}
fn index(x: i32, y: i32, l: i32, t: i32, len: usize) -> Option<usize> {
    let dy = y - t - PAD;
    (x >= l && x < l + WIDTH && dy >= 0 && dy < ROW * len as i32).then_some((dy / ROW) as usize)
}
impl State {
    pub fn entries(&self) -> &'static [Entry] {
        self.root.map_or(&[], |i| children(ROOT[i].0))
    }
    pub fn selected(&self) -> Option<usize> {
        if let Some(i) = self.child {
            Some(self.entries()[i].0)
        } else {
            self.root.map(|i| ROOT[i].0)
        }
    }
    fn focus(&mut self, i: usize) {
        self.root = Some(i);
        self.child = None;
        self.pending = None;
    }
    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        let old = self.selected();
        let dx = x - self.last_x;
        self.last_x = x;
        let pending = self.pending.take();
        if let Some(i) = index(x, y, X, Y, ROOT.len()) {
            // Allow diagonal movement towards lower submenu rows.
            if Some(i) != self.root && !self.entries().is_empty() && dx > 0 {
                self.pending = Some(
                    pending
                        .filter(|(j, _)| *j == i)
                        .unwrap_or((i, Instant::now())),
                );
            } else {
                self.focus(i)
            }
        } else if let Some(i) = self.root {
            self.child = index(x, y, SUB, top(i), self.entries().len());
        }
        old != self.selected()
    }
    pub fn settle(&mut self) -> bool {
        if let Some((i, t)) = self.pending {
            if t.elapsed().as_millis() >= 115 {
                self.focus(i);
                return true;
            }
        }
        false
    }
    pub fn click(&mut self, x: i32, y: i32) -> Option<usize> {
        self.pending = None;
        if let Some(i) = index(x, y, X, Y, ROOT.len()) {
            self.focus(i);
            return self.selected();
        }
        let i = self.root?;
        let j = index(x, y, SUB, top(i), self.entries().len())?;
        Some(self.entries()[j].0)
    }
    pub fn key(&mut self, key: usize) -> Option<usize> {
        self.pending = None;
        match key {
            38 | 40 => {
                let step = |i: Option<usize>, len: usize| {
                    if key == 38 {
                        (i.unwrap_or(0) + len - 1) % len
                    } else {
                        i.map_or(0, |v| (v + 1) % len)
                    }
                };
                if self.child.is_some() {
                    self.child = Some(step(self.child, self.entries().len()))
                } else {
                    self.focus(step(self.root, ROOT.len()))
                }
            }
            37 => self.child = None,
            39 | 13 | 32 if self.child.is_none() && !self.entries().is_empty() => {
                self.child = Some(0)
            }
            13 | 32 => return self.selected(),
            _ => {}
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hover_across_gap() {
        let mut m = State::default();
        for (i, &(n, _)) in ROOT.iter().enumerate() {
            let y = top(i) + 20;
            m.hover(240, y);
            assert_eq!(m.selected(), Some(n));
            let rows = children(n);
            if rows.is_empty() {
                continue;
            }
            m.hover(SUB - 2, y);
            for (j, &(cmd, _)) in rows.iter().enumerate() {
                let v = y + ROW * j as i32;
                assert!(v < 620);
                m.hover(SUB + 40, v);
                assert_eq!(m.click(SUB + 40, v), Some(cmd));
                assert_eq!(m.selected(), Some(cmd));
            }
        }
        assert_eq!(m.click(20, 300), None);
    }
    #[test]
    fn diagonal_and_keys() {
        let mut m = State::default();
        m.hover(230, top(3) + 18);
        m.hover(380, top(4) + 18);
        m.hover(SUB + 50, top(5) + 18);
        assert_eq!(m.selected(), Some(63));
        m.key(37);
        m.key(40);
        m.key(39);
        assert_eq!(m.key(13), Some(86));
    }
}
