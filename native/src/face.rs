const BLUE: u32 = 0x3456c9;
const ACTIVE: u32 = 0x983c45;
pub fn layout(w: i32, scroll: i32, lab: bool, v: &view::View) -> (i32, i32, i32, i32) {
    let side = v.side(w);
    let half = ((w - side - 66) / 2).max(100);
    (
        side,
        half,
        half * 9
            * match v.num("height", 0) {
                0 => 100,
                n => n.clamp(55, 135),
            }
            / 1600,
        107 - scroll + if lab { 86 } else { 0 },
    )
}
unsafe fn tile(dc: HDC, r: RECT, bg: u32, edge: u32) {
    rounded(dc, r, edge);
    rounded(
        dc,
        rect(
            r.left + 1,
            r.top + 1,
            r.right - r.left - 2,
            r.bottom - r.top - 2,
        ),
        bg,
    )
}
struct Panel<'a> {
    dc: HDC,
    hits: &'a mut Vec<(RECT, Action)>,
    height: i32,
}
impl Panel<'_> {
    unsafe fn btn(&mut self, r: RECT, label: &str, a: Action, bg: u32) {
        if r.bottom < 0 || r.top > self.height {
            return;
        }
        tile(
            self.dc,
            r,
            bg,
            match bg {
                BLUE => 0x587aff,
                AMBER => 0xffd184,
                _ => 0x40424f,
            },
        );
        let size = if bg == AMBER || matches!(a, Action::Prev | Action::Next) {
            21
        } else if matches!(a, Action::Cmd(11 | 702))
            || matches!(a, Action::Cmd(726)) && r.right - r.left < 225
            || r.right - r.left < 114 && label.chars().count() > 10
        {
            12
        } else {
            14
        };
        center(
            self.dc,
            r,
            label,
            size,
            if bg == AMBER { 0x221a12 } else { TEXT },
        );
        self.hits.push((r, a))
    }
    unsafe fn cmd(&mut self, x: i32, y: i32, w: i32, s: &str, n: usize) {
        self.btn(rect(x, y, w, 39), s, Action::Cmd(n), BTN)
    }
    unsafe fn check(&mut self, x: i32, y: i32, w: i32, s: &str, on: bool, n: usize) {
        fill(
            self.dc,
            rect(x + 4, y + 10, 17, 17),
            if on { BLUE } else { 0xffffff },
        );
        if on {
            center(self.dc, rect(x + 4, y + 9, 17, 18), "✓", 14, TEXT)
        }
        text(self.dc, rect(x + 32, y, w - 32, 38), s, 13, TEXT, true);
        self.hits.push((rect(x, y, w, 38), Action::Cmd(n)));
    }
    unsafe fn slider(&mut self, x: i32, y: i32, w: i32, value: f32, n: usize) {
        let at = (w as f32 * value.clamp(0., 1.)) as i32;
        let color = 0x7796ff;
        fill(self.dc, rect(x, y + 15, w, 6), 0x6a6b75);
        fill(self.dc, rect(x, y + 15, at, 6), color);
        rounded(self.dc, rect(x + at - 7, y + 11, 15, 15), color);
        self.hits.push((rect(x, y, w, 36), Action::Slider(n)))
    }
}
fn kind(c: &Cue) -> &'static str {
    if c.raw["sourceCue"]["kind"] == "site" {
        "Сайт"
    } else if c.raw["sourceCue"].is_object() {
        "Окно приложения"
    } else {
        match c.kind {
            Kind::Image => "Слайд",
            Kind::Text => "Заставка",
            Kind::Video => "Видео",
            _ => "Недоступно",
        }
    }
}
unsafe fn sidebar(app: &mut App, dc: HDC, side: i32, h: i32) {
    let locked = app.d.locked;
    let mini = app.d.ctrl.view.mini();
    let rows = app.rows_for_view();
    let mut p = Panel {
        dc,
        hits: &mut app.hits,
        height: h,
    };
    fill(dc, rect(0, 66, side, h - 66), 0x191a21);
    fill(dc, rect(side - 1, 66, 1, h - 66), 0x30323e);
    let inner = side - 34;
    text(
        dc,
        rect(13, 83, inner - 111, 39),
        "Сценарий",
        13,
        TEXT,
        true,
    );
    p.cmd(
        if mini || locked {
            side - 49
        } else {
            side - 145
        },
        83,
        32,
        "⋯",
        700,
    );
    if mini {
        p.cmd(17, 132, inner, "★   Избранное", 1401);
    } else if !locked {
        p.btn(rect(side - 106, 83, 89, 39), "＋ Файлы", Action::Open, BLUE);
        p.btn(
            rect(17, 132, inner, 39),
            "＋  Браузер или окно",
            Action::Cmd(701),
            0x253762,
        );
        p.cmd(17, h - 126, 36, "↑", 23);
        p.cmd(61, h - 126, 36, "↓", 24);
        p.cmd(105, h - 126, 79, "Удалить", 25);
        let state = if app.d.pin.is_some() || app.d.export.is_some() {
            "Копирование…"
        } else if app.d.dirty.is_some() {
            "Сохранение…"
        } else if app.items.is_empty() {
            "Добавьте материалы"
        } else {
            "Сохранено на этом ПК"
        };
        text(dc, rect(17, h - 80, inner, 28), state, 12, SOFT, false);
        let k = ((inner - 8) / 2).max(117);
        p.btn(
            rect(17, h - 48, k, 35),
            "Сохранить в файл",
            Action::Cmd(11),
            BTN,
        );
        p.btn(
            rect(25 + k, h - 48, inner - 8 - k, 35),
            "Открыть",
            Action::Cmd(702),
            BTN,
        );
    } else {
        p.btn(
            rect(17, 130, inner, 38),
            "●  Выступление",
            Action::Cmd(55),
            ACTIVE,
        )
    }
    let bottom = if locked || mini { h - 10 } else { h - 136 };
    let row_h = app.d.ctrl.view.row();
    app.rows = ((bottom - 191) / row_h).max(1) as usize;
    app.top = app.top.min(rows.len().saturating_sub(app.rows));
    let saved = SaveDC(dc);
    let _ = IntersectClipRect(dc, 0, 191, side, bottom);
    let mut y = 191 - app.d.ctrl.offset;
    let mut ordinal = rows[..app.top]
        .iter()
        .filter(|r| matches!(r, desk::Row::Card(_)))
        .count();
    app.d.thumbs.begin();
    for row in rows.iter().skip(app.top) {
        let x = 17;
        match row {
            desk::Row::Group(i) => {
                if y >= bottom {
                    break;
                }
                let b = &app.d.doc.header["extras"]["blocks"][*i];
                let col = b["color"]
                    .as_str()
                    .and_then(desk::color)
                    .unwrap_or(0x608aff);
                let r = rect(x, y, inner, 34);
                rounded(dc, r, 0x21222b);
                fill(dc, rect(x, y + 3, 4, 28), col);
                let count = app
                    .items
                    .iter()
                    .filter(|c| c.raw["block"] == b["id"])
                    .count();
                text(
                    dc,
                    rect(x + 13, y, inner - 26, 34),
                    &format!(
                        "{}  {} · {}",
                        if app.d.folded.contains(i) {
                            "▸"
                        } else {
                            "▾"
                        },
                        b["name"].as_str().unwrap_or("Группа"),
                        count
                    ),
                    13,
                    TEXT,
                    true,
                );
                p.hits.push((
                    RECT {
                        top: y.max(191),
                        bottom: r.bottom.min(bottom),
                        ..r
                    },
                    Action::Group(*i),
                ));
                y += 40
            }
            desk::Row::Card(first) => {
                if y >= bottom {
                    break;
                }
                ordinal += 1;
                let mut end = *first + 1;
                let deck = &app.items[*first].raw["deck"];
                if deck.is_string() {
                    while end < app.items.len() && app.items[end].raw["deck"] == *deck {
                        end += 1
                    }
                }
                let sel = (*first..end).contains(&app.selected);
                let i = if sel { app.selected } else { *first };
                let item = &app.items[i];
                let r = rect(x, y, inner, row_h - 5);
                tile(
                    dc,
                    r,
                    if app.d.ctrl.chosen(item) {
                        0x215353
                    } else if sel {
                        0x274599
                    } else {
                        0x21222b
                    },
                    if sel { 0x5074ec } else { 0x21222b },
                );
                let tw = ((inner - 16) * 32 / 100 * row_h / 63).min(inner - 100);
                let img = if sel && item.kind == Kind::Video {
                    if app.preview.is_none() {
                        app.preview = app.d.thumbs.get(item);
                    }
                    app.preview.clone()
                } else if sel {
                    app.preview.clone()
                } else if item.pending() {
                    None
                } else {
                    app.d.thumbs.get(item)
                };
                let thumb = rect(x + 8, y + 6, tw, row_h - 17);
                let saved = SaveDC(dc);
                let _ = IntersectClipRect(dc, thumb.left, thumb.top, thumb.right, thumb.bottom);
                if let Some(img) = img.as_ref() {
                    fill(dc, thumb, 0x0b0c10);
                    img.paint(dc, thumb)
                } else {
                    fill(dc, thumb, 0x242d54);
                    center(
                        dc,
                        thumb,
                        if item.kind == Kind::Video {
                            "▶"
                        } else {
                            kind(item)
                        },
                        11,
                        TEXT,
                    )
                }
                let _ = RestoreDC(dc, saved);

                let title = item.raw["alias"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| item.raw["title"].as_str())
                    .unwrap_or(&item.title);
                let left = x + tw + 18;
                let width = inner - tw - 25;
                let title = if item.raw["kadrFavorite"] == true {
                    format!("★ {title}")
                } else {
                    title.to_owned()
                };
                text(
                    dc,
                    rect(
                        left,
                        y + if row_h == 40 { 5 } else { (row_h - 53) / 2 },
                        width,
                        24,
                    ),
                    &title,
                    14,
                    TEXT,
                    true,
                );
                let mark = app.items[*first..end]
                    .iter()
                    .filter(|c| app.d.marks.iter().any(|m| Arc::ptr_eq(m, c)))
                    .count();
                let status = if mark == 0 {
                    ""
                } else if mark == end - first {
                    "✓ "
                } else {
                    "◐ "
                };
                let ty = if deck.is_string() {
                    format!("{} стр.", end - first)
                } else {
                    kind(item).to_owned()
                };
                if row_h > 40 {
                    text(
                        dc,
                        rect(left, y + (row_h - 53) / 2 + 22, width, 22),
                        &format!("{status}{ordinal:02}   {ty}"),
                        12,
                        if mark > 0 { 0x70e2ae } else { SOFT },
                        false,
                    );
                }
                if let Some(col) = item.raw["kadrColor"].as_str().and_then(desk::color) {
                    fill(dc, rect(x + 1, y + 5, 4, row_h - 15), col);
                }
                if app.d.ctrl.hover == Some(i) {
                    fill(dc, rect(x, y, inner, 3), 0xffbd54);
                }
                p.hits.push((
                    RECT {
                        top: y.max(191),
                        bottom: r.bottom.min(bottom),
                        ..r
                    },
                    Action::Select(i),
                ));
                y += row_h
            }
        }
    }
    if let Some((cy, _)) = app.d.ctrl.view.ghost {
        let name = match app.d.drag {
            Some(Action::Select(i)) => app.items.get(i).map_or("Материал", |v| &v.title),
            _ => "Группа",
        };
        let r = rect(24, cy - 16, inner - 12, 32);
        rounded(dc, r, BLUE);
        center(dc, r, name, 13, TEXT);
    }
    let _ = RestoreDC(dc, saved);
}
pub unsafe fn paint(app: &mut App, dc: HDC, w: i32, h: i32) {
    app.hits.clear();
    let (side, half, fh, top) = layout(w, app.d.scroll, app.d.stats.active, &app.d.ctrl.view);
    let x = side + 17;
    let first = view::split(half, &app.d.ctrl.view);
    let right = x + first + 18;
    let width = half * 2 + 18;
    let end = x + width;
    fill(dc, rect(0, 0, w, h), DARK);
    sidebar(app, dc, side, h);
    // Start work before painting the larger preview and intermission image.
    if app.d.phone.is_some() && !app.d.helper {
        for c in app
            .items
            .iter()
            .skip(app.selected + 1)
            .take(5)
            .filter(|c| c.kind == Kind::Image)
        {
            let _ = app.d.thumbs.get(c);
        }
    }
    app.d.thumbs.submit(app.main);
    let saved = SaveDC(dc);
    let _ = IntersectClipRect(dc, side, 66, w, h);
    let sel = app.items.get(app.selected).cloned();
    let d = &mut app.d;
    let mut p = Panel {
        dc,
        hits: &mut app.hits,
        height: h,
    };
    if d.stats.active {
        let y = 83 - d.scroll;
        tile(dc, rect(x, y, width, 76), 0x1b2233, 0x3e4c69);
        text(
            dc,
            rect(x + 14, y + 3, width - 242, 35),
            &format!("{}  ·  {} FPS  ·  Пропуски {}  ·  VRAM {}",
                app.player.as_ref().map_or("Видео",Video::renderer),
                d.stats.fps.map_or("—".into(),|v|format!("{v:.1}")),
                d.stats.dropped.map_or("—".into(),|v|v.to_string()),
                d.stats.memory.map_or("—".into(),|(u,b)|format!("{}/{} МБ",u>>20,b>>20))),
            14,
            TEXT,
            true,
        );
        text(
            dc,
            rect(x + 14, y + 36, width - 32, 30),
            &format!(
                "Кадр {}   ·   Отрисовка {}   ·   Диск {}   ·   GPU Decode {}",
                app.player
                    .as_ref()
                    .and_then(Video::frame_ms)
                    .map_or("—".into(), |v| format!("{v} мс")),
                app.player
                    .as_ref()
                    .and_then(|v| v.rendered_ms)
                    .map_or("—".into(), |v| format!("≤ {v} мс")),
                if d.stats.disk < 0 {
                    "—".into()
                } else {
                    format!("{}%", d.stats.disk)
                },
                if d.stats.gpu < 0 {
                    "—".into()
                } else {
                    format!("{:.1}%", d.stats.gpu as f64 / 100.)
                }
            ),
            13,
            SOFT,
            false,
        );
        p.cmd(end - 221, y + 7, 127, "Скачать CSV", 158);
        p.cmd(end - 86, y + 7, 78, "Скрыть", 157);
    }
    for (left, label, color, c, img) in [
        (
            x,
            if d.ctrl.rehearsal {
                "●   РЕПЕТИЦИЯ"
            } else {
                "●   Э Ф И Р"
            },
            RED,
            app.live.as_deref(),
            app.on_air.as_deref(),
        ),
        (
            right,
            "◉   П Р Е Д П Р О С М О Т Р",
            AMBER,
            sel.as_deref(),
            app.preview.as_deref(),
        ),
    ] {
        let half = if left == x { first } else { half * 2 - first };
        text(
            dc,
            rect(left + 2, top - 29, half, 24),
            label,
            11,
            color,
            true,
        );
        let title = if left == x && d.board {
            "Табло"
        } else if left == x && d.hold {
            "Перерыв"
        } else {
            c.map_or("—", |c| c.title.as_str())
        };
        txt(
            dc,
            rect(left + 169, top - 29, half - 172, 24),
            title,
            12,
            SOFT,
            false,
            DT_SINGLELINE | DT_RIGHT | DT_VCENTER,
        );
        let r = rect(left, top, half, fh);
        rounded(
            dc,
            rect(left - 2, top - 2, half + 4, fh + 4),
            if left == x { 0xcd4854 } else { 0xe8ab44 },
        );
        let save = SaveDC(dc);
        let region = CreateRoundRectRgn(left, top, left + half + 1, top + fh + 1, 16, 16);
        ExtSelectClipRgn(dc, region, RGN_AND);
        let _ = DeleteObject(region);
        if left == x && d.hold {
            frame(dc, r, Some(&d.doc.poster()), d.poster.as_deref(), false)
        } else if left == x && d.board {
            fill(dc, r, DARK);
            txt(
                dc,
                rect(left + 12, top + 20, half - 24, fh - 40),
                &d.points(),
                18,
                TEXT,
                true,
                DT_CENTER | DT_WORDBREAK,
            )
        } else if c.is_some_and(|c| c.raw["sourceCue"].is_object()) {
            fill(dc, r, 0x161b29);
            center(dc, r, "Источник   ·   Подготовить на ПК", 15, SOFT)
        } else {
            frame(dc, r, c, img, false)
        }
        let _ = RestoreDC(dc, save);
        if left == right && c.is_some_and(|c| c.kind == Kind::Video) {
            if let Some(v) = app
                .preparing
                .as_ref()
                .filter(|v| sel.as_ref().is_some_and(|c| Arc::ptr_eq(c, &v.cue)))
            {
                let ok = v.ready();
                let badge = rect(left + half - 124, top + 10, 114, 27);
                rounded(dc, badge, if ok { 0x184537 } else { 0x333746 });
                center(
                    dc,
                    badge,
                    if ok {
                        "●  Готово"
                    } else {
                        "Подготовка…"
                    },
                    12,
                    TEXT,
                );
            }

            p.btn(
                rect(left + 12, top + fh - 48, 147, 36),
                if d.preview_player.is_some() {
                    "■  Остановить"
                } else {
                    "▶  Просмотреть"
                },
                Action::Cmd(9),
                BTN,
            )
        }
    }
    p.hits
        .push((rect(side - 5, 66, 11, h - 66), Action::Slider(7)));
    p.hits
        .push((rect(right - 15, top, 12, fh), Action::Slider(8)));
    p.hits
        .push((rect(x, top + fh + 2, width, 9), Action::Slider(9)));
    rounded(dc, rect(right - 10, top + fh / 2 - 18, 3, 36), 0x575b69);
    rounded(dc, rect(x + width / 2 - 22, top + fh + 4, 44, 3), 0x575b69);
    rounded(dc, rect(side - 2, h / 2 - 24, 4, 48), 0x575b69);
    let mut y = top + fh + 12;
    if let Some(player) = &app.player {
        let at = player.position();
        let duration = player.duration();
        let limit = app
            .live
            .as_ref()
            .filter(|c| c.end > c.start)
            .map_or(duration, |c| c.end.min(duration));
        let remain = (limit - at).max(0.);
        if remain > 0. && remain <= 5. && player.playing() {
            rounded(dc, rect(end - 298, y, 145, 39), 0x6a2330);
        }
        if let Some(v) = app
            .preparing
            .as_ref()
            .filter(|v| sel.as_ref().is_none_or(|c| !Arc::ptr_eq(&v.cue, c)))
        {
            let badge = rect(end - 158, top + 8, 148, 27);
            rounded(dc, badge, if v.ready() { 0x124b3e } else { 0x333746 });
            center(
                dc,
                badge,
                if v.ready() {
                    "Следующий готов"
                } else {
                    "Подготовка…"
                },
                12,
                TEXT,
            );
        }
        p.btn(rect(x, y, 67, 39), "−10 с", Action::Seek(-10), BTN);
        p.slider(x + 83, y, width - 468, (at / duration.max(0.01)) as f32, 0);
        p.btn(rect(end - 369, y, 67, 39), "+10 с", Action::Seek(10), BTN);
        text(
            dc,
            rect(end - 290, y, 139, 39),
            &format!("{}   −{}", time(at), time(remain.ceil())),
            15,
            if remain <= 5. {
                0xffdf8c
            } else if remain <= 10. {
                RED
            } else {
                TEXT
            },
            true,
        );
        p.cmd(end - 151, y, 100, "С начала", 10);
        p.cmd(end - 43, y, 43, "⋯", 27);
        y += 49
    }
    if !d.ctrl.view.mini() {
        p.cmd(x, y, 188, "Браузер и захват экрана", 703);
        if d.ready.is_some() || d.screen || d.cast.is_some() {
            p.btn(
                rect(x + 198, y, 176, 39),
                "Остановить захват",
                Action::Cmd(145),
                ACTIVE,
            )
        } else if sel.as_ref().is_some_and(|c| c.raw["sourceCue"].is_object()) {
            p.cmd(x + 198, y, 130, "Подготовить", 704)
        }
        if d.preview_player.is_some() {
            p.cmd(end - 165, y, 165, "Закрыть просмотр", 9)
        }
        y += 47;
        if !d.locked {
            p.check(x, y, 189, "Слайды сразу в эфир", d.direct, 12);
            p.check(x + 192, y, 236, "Следующий в предпросмотре", d.advance, 13)
        }
        if let Some(c) = sel.as_ref().filter(|c| c.raw["deck"].is_string()) {
            let pages = app
                .items
                .iter()
                .filter(|v| v.raw["deck"] == c.raw["deck"])
                .count();
            let page = app.items[..app.selected]
                .iter()
                .filter(|v| v.raw["deck"] == c.raw["deck"])
                .count()
                + 1;
            p.cmd(end - 186, y, 39, "‹", 705);
            p.cmd(end - 141, y, 96, &format!("{page} из {pages} ▾"), 706);
            p.cmd(end - 39, y, 39, "›", 707)
        }
        y += 44;
    } else if d.screen || d.cast.is_some() || d.preview_player.is_some() {
        if d.screen || d.cast.is_some() {
            p.cmd(x, y, 176, "Остановить захват", 145);
        }
        if d.preview_player.is_some() {
            p.cmd(end - 165, y, 165, "Закрыть просмотр", 9);
        }
        y += 47;
    }
    p.btn(
        rect(x, y + 8, 91, 39),
        if d.hold {
            "Вернуть"
        } else {
            "Ⅱ   Пауза"
        },
        Action::Cmd(5),
        if d.hold { ACTIVE } else { BTN },
    );
    p.btn(
        rect(x + 99, y + 8, 84, 39),
        if app.player.as_ref().is_some_and(Video::playing) {
            "Ⅱ  Ролик"
        } else {
            "▶  Видео"
        },
        Action::Pause,
        BTN,
    );
    p.btn(rect(x + 191, y + 8, 92, 39), "В чёрный", Action::Black, BTN);
    let take = (width * 22 / 100).clamp(136, 220);
    let arrow = if width < 650 {
        37
    } else if width < 760 {
        46
    } else {
        58
    };
    let ht = if d.locked { 66 } else { 56 };
    let l = end - take - 2 * (arrow + 10);
    if sel
        .as_ref()
        .is_some_and(|c| c.raw["macro"]["enabled"] == true)
    {
        p.btn(
            rect(l - 96, y + 5, 86, 46),
            "Команда",
            Action::Cmd(32),
            0x384f98,
        )
    }
    p.btn(rect(l, y, arrow, ht), "‹", Action::Prev, 0x323747);
    p.btn(
        rect(l + arrow + 10, y, arrow, ht),
        "›",
        Action::Next,
        0x323747,
    );
    p.btn(rect(end - take, y, take, ht), "В эфир", Action::Take, AMBER);
    y += ht + 16;
    let quick = d.ctrl.view.quick();
    if quick != 0 {
        let cols = (width / 104).max(1);
        let mut j = 0;
        for (i, &(n, title)) in view::QUICK.iter().enumerate() {
            if quick & (1 << i) != 0
                && !(d.locked && n == 745)
                && !(d.ctrl.view.mini() && n == 1401)
            {
                if j == cols {
                    j = 0;
                    y += 45;
                }
                p.cmd(x + j * 104, y, 99, title, n);
                j += 1;
            }
        }
        if j > 0 {
            y += 48;
        }
    }
    let mut panel_h = 0;
    if !d.ctrl.view.mini() {
        let right = x + half + 18;
        let hdata = &d.doc.header;
        let names = d.names();
        panel_h = (552 + (half - 32) * 37 / 100 * 9 / 16 + names.len() as i32 * 48).max(
            510 + hdata["queue"].as_array().unwrap().len() as i32 * 43
                + if d.bindings { 138 } else { 0 },
        );
        for l in [x, right] {
            tile(dc, rect(l, y, half, panel_h), PANEL, 0x30323c)
        }
        let a = x + 16;
        let inner = half - 32;
        text(
            dc,
            rect(a, y + 16, inner - 120, 39),
            "Заставка паузы",
            14,
            TEXT,
            true,
        );
        if !d.locked {
            p.cmd(a + inner - 115, y + 16, 115, "Фото / видео", 708)
        }
        let pw = inner * 37 / 100;
        let ph = pw * 9 / 16;
        let poster = d.doc.poster();
        if d.poster.is_none() && poster.kind == Kind::Image {
            d.poster = Image::load(&poster)
        }
        frame(
            dc,
            rect(a, y + 67, pw, ph),
            Some(&poster),
            d.poster.as_deref(),
            false,
        );
        text(
            dc,
            rect(a + pw + 9, y + 68, inner - pw - 10, 32),
            &poster.title,
            14,
            TEXT,
            false,
        );
        if !d.locked {
            p.cmd(a + pw + 9, y + 102, 90, "Сбросить", 709)
        }
        let mut ty = y + ph + 78;
        text(
            dc,
            rect(a, ty, inner, 24),
            "Видео на паузе зациклено и без звука.",
            12,
            SOFT,
            false,
        );
        ty += 34;
        text(
            dc,
            rect(a, ty, inner, 24),
            "Заметки к выбранному материалу",
            14,
            TEXT,
            true,
        );
        ty += 30;
        let field = rect(a, ty, inner, 75);
        tile(dc, field, 0x12131a, 0x40424f);
        let note = sel.as_ref().map(|c| c.notes.as_str()).unwrap_or_default();
        txt(
            dc,
            rect(a + 12, ty + 10, inner - 24, 55),
            if note.is_empty() {
                "Заметки к слайду"
            } else {
                note
            },
            14,
            if note.is_empty() { 0x858894 } else { TEXT },
            false,
            DT_WORDBREAK,
        );
        p.hits.push((field, Action::Cmd(21)));
        ty += 87;
        let duration = hdata["timerDuration"].as_u64().unwrap_or(60);
        let remain = if d.timer { d.seconds() } else { duration };
        text(dc, rect(a, ty, 69, 39), "Таймер", 14, TEXT, true);
        text(
            dc,
            rect(a + 66, ty, 90, 39),
            &time(remain as f64),
            20,
            if d.timer && remain <= 10 { RED } else { AMBER },
            true,
        );
        p.cmd(
            a + inner - 158,
            ty,
            75,
            &format!("{} мин", duration / 60),
            710,
        );
        p.cmd(
            a + inner - 76,
            ty,
            76,
            &format!("{} сек", duration % 60),
            711,
        );
        ty += 46;
        p.btn(
            rect(a, ty, 77, 39),
            if d.timer && d.deadline.is_none() {
                "Далее"
            } else {
                "Пуск"
            },
            Action::Cmd(712),
            BLUE,
        );
        p.cmd(a + 85, ty, 77, "Пауза", 713);
        p.cmd(a + 170, ty, 136, "Стоп и скрыть", 42);
        ty += 47;
        let layout = &hdata["timerLayout"];
        p.check(a, ty, 169, "На весь экран", layout["full"] == true, 54);
        let place = layout["place"].as_u64().unwrap_or(2).min(8) as usize;
        p.cmd(a + 165, ty, inner - 165, POSITIONS[place], 714);
        ty += 43;
        let scale = layout["size"].as_u64().unwrap_or(6).clamp(3, 16);
        text(dc, rect(a, ty, 69, 36), "Размер", 14, TEXT, false);
        p.slider(a + 72, ty, inner - 136, (scale - 3) as f32 / 13., 1);
        text(
            dc,
            rect(a + inner - 53, ty, 53, 36),
            &format!("{}%", (scale * 100 + 3) / 6),
            14,
            TEXT,
            false,
        );
        ty += 45;
        text(dc, rect(a, ty, 49, 39), "Счёт", 14, TEXT, true);
        p.cmd(a + 47, ty, 36, "⋯", 715);
        p.cmd(a + 89, ty, 91, "＋ Команда", 716);
        p.cmd(
            a + 186,
            ty,
            84,
            if d.board {
                "Скрыть"
            } else {
                "Показать"
            },
            60,
        );
        if inner < 364 {
            ty += 46;
            p.cmd(a, ty, 106, "Обнулить", 717)
        } else {
            p.cmd(a + 276, ty, inner - 276, "Обнулить", 717)
        }
        ty += 47;
        for (i, name) in names.iter().enumerate() {
            p.cmd(a, ty, inner - 181, name, 800 + i);
            p.cmd(a + inner - 175, ty, 40, "−", 1000 + i * 2);
            center(
                dc,
                rect(a + inner - 132, ty, 45, 39),
                &d.scores[i].to_string(),
                16,
                TEXT,
            );
            p.cmd(a + inner - 84, ty, 39, "+", 1001 + i * 2);
            p.cmd(a + inner - 39, ty, 39, "×", 820 + i);
            ty += 47
        }
        mixer(&mut p, d, right + 16, y + 16, inner);
    }
    let _ = RestoreDC(dc, saved);
    d.max_scroll = (y + panel_h + d.scroll + 25 - h).max(0);
    if d.scroll > d.max_scroll {
        d.scroll = d.max_scroll;
        repaint(app.main)
    }
    if d.max_scroll > 0 {
        let track = h - 66;
        fill(dc, rect(w - 13, 66, 13, track), 0x242632);
        let len = (track * track / (track + d.max_scroll)).max(25);
        rounded(
            dc,
            rect(w - 11, 66 + (track - len) * d.scroll / d.max_scroll, 9, len),
            0x848692,
        );
        p.hits
            .push((rect(w - 13, 66, 13, track), Action::Slider(6)))
    }
    p.hits.retain(|(r, _)| r.bottom > 66 && r.top < h);
    for (r, _) in p.hits.iter_mut() {
        r.top = r.top.max(66)
    }
    fill(dc, rect(0, 0, w, 66), 0x1a1b22);
    fill(dc, rect(0, 65, w, 1), 0x31333c);
    if let Some(logo) = &app.logo {
        logo.render(dc, rect(15, 0, 108, 65), false);
    } else {
        text(dc, rect(20, 0, 115, 65), "КАДР", 19, TEXT, true);
    }
    p.btn(
        rect(137, 13, if d.locked { 145 } else { 68 }, 39),
        if d.locked {
            "●  Выступление"
        } else {
            "Меню"
        },
        Action::Menu,
        if d.tools {
            BLUE
        } else if d.locked {
            ACTIVE
        } else {
            BTN
        },
    );
    let clock = windows::Win32::System::SystemInformation::GetLocalTime();
    let status = if d.ctrl.rehearsal {
        "Зал отключён"
    } else if !d.reminder.is_empty() {
        &d.reminder
    } else if app.visible {
        "● Экран подключён"
    } else {
        "Экран не подключён"
    };
    txt(
        dc,
        rect(
            if d.locked { 291 } else { 213 },
            0,
            w - if d.locked { 856 } else { 778 },
            65,
        ),
        status,
        13,
        SOFT,
        false,
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
    );
    text(
        dc,
        rect(w - 555, 0, 82, 65),
        &format!(
            "{:02}:{:02}:{:02}",
            clock.wHour, clock.wMinute, clock.wSecond
        ),
        19,
        TEXT,
        true,
    );
    p.cmd(w - 469, 13, 84, "Телефон", 130);
    let display = if d.ctrl.disconnected {
        "⚠ Экран отключён".into()
    } else if d.ctrl.missing>0 {
        format!("⚠ Нет экранов · {}",d.ctrl.missing)
    } else if GetSystemMetrics(SM_CMONITORS) == 1 {
        "Подключите второй экран".into()
    } else if !d.ctrl.extra.is_empty() {
        format!("Экраны зала · {}  ▾", 1 + d.ctrl.extra.len())
    } else if d.display == 0 {
        "Монитор · авто  ▾".into()
    } else {
        format!("Монитор {}  ▾", d.display)
    };
    p.cmd(w - 375, 13, 220, &display, 718);
    p.btn(
        rect(w - 145, 13, 125, 39),
        if d.ctrl.rehearsal {
            "Репетиция"
        } else if d.ctrl.disconnected {
            "Отменить показ"
        } else if app.visible {
            "Закрыть экран"
        } else {
            "Экран зала"
        },
        if d.ctrl.rehearsal {
            Action::Cmd(744)
        } else {
            Action::Stage
        },
        BLUE,
    );
    if !d.tools && d.popup.is_none() && d.edit.is_none() && !d.qr {
        peek_frame(dc, &d.ctrl.view, w, h);
    }
    if d.notice != app.status {
        d.notice = app.status.clone();
        d.notice_at = Some(Instant::now())
    }
    if d.edit.is_none()
        && (d.ctrl.view.learn.is_some()
            || d.ctrl.learning.is_some()
            || d.notice_at.is_some_and(|t| t.elapsed().as_secs() < 3))
        && !matches!(
            app.status.as_str(),
            "Готово к показу"
                | "В эфире"
                | "Идёт видео"
                | "Добавьте файлы или перетащите их в окно"
                | "Готово"
        )
    {
        let tw = (app.status.chars().count() as i32 * 8 + 60).clamp(220, w.max(300) - 32);
        let r = rect((w - tw) / 2, h - 61, tw, 43);
        rounded(dc, r, 0xf8dfac);
        center(dc, r, &app.status, 14, 0x261f16);
    }
    let motion = if d.tools || d.popup.is_some() {
        d.ctrl
            .view
            .opening
            .map_or(0, |t| 7 - (t.elapsed().as_millis() / 14).min(7) as i32)
    } else {
        0
    };
    let state = SaveDC(dc);
    if motion > 0 {
        let _ = SetViewportOrgEx(dc, 0, -motion, None);
    }
    if d.tools {
        p.hits.clear();
        menu_panel(dc, d, menu::X, menu::Y, menu::ROOT, d.flyout.root);
        if let Some(i) = d.flyout.root {
            if !d.flyout.entries().is_empty() && menu::enabled(d, menu::ROOT[i].0) {
                menu_panel(
                    dc,
                    d,
                    menu::SUB,
                    menu::top(i),
                    d.flyout.entries(),
                    d.flyout.child,
                );
            }
        }
    }

    if d.qr {
        if let Some(phone) = &d.phone {
            let n = phone.qr.width() as i32;
            let step = ((h - 266) / (n + 8)).min(10).max(2);
            let side = (n + 8) * step;
            let left = (w - side) / 2;
            let top = (h - side) / 2;
            fill(dc, rect(0, 66, w, h - 66), DARK);
            p.hits.retain(|(r, _)| r.top < 66);
            center(
                dc,
                rect(0, top - 54, w, 42),
                "Телефон   /   Подключитесь к той же сети Wi-Fi",
                19,
                TEXT,
            );
            fill(dc, rect(left, top, side, side), 0xffffff);
            for j in 0..n {
                for i in 0..n {
                    if phone.qr[(i as usize, j as usize)] == qrcode::Color::Dark {
                        fill(
                            dc,
                            rect(left + (i + 4) * step, top + (j + 4) * step, step, step),
                            0,
                        )
                    }
                }
            }
            center(dc, rect(0, top + side + 6, w, 30), &phone.url, 15, SOFT);
            p.btn(
                rect(w / 2 - 275, top + side + 42, 300, 42),
                &format!("IPv4   {}    ▾", phone.ip),
                Action::Cmd(135),
                BLUE,
            );
            center(
                dc,
                rect(0, top + side + 87, w, 28),
                "При смене адреса отсканируйте новый QR-код",
                14,
                SOFT,
            );
            let r = rect(w / 2 + 35, top + side + 42, 240, 42);
            rounded(dc, r, BTN);
            center(dc, r, "Скрыть код   ·   Esc", 15, TEXT);
            p.hits.push((r, Action::Cmd(130)));
        }
    }
    if let Some(ctx) = &d.popup {
        p.hits.clear();
        for pane in &ctx.panes {
            let r = pane.area;
            let x = r.left;
            let width = r.right - r.left;
            let row = menu::ROW;
            rounded(
                dc,
                rect(x + 2, r.top + 5, width, r.bottom - r.top),
                0x0b0c11,
            );
            tile(dc, r, 0x20222c, 0x44495b);
            for (j, e) in pane
                .entries
                .iter()
                .enumerate()
                .skip(pane.first)
                .take(pane.count)
            {
                let y = r.top + menu::PAD + (j - pane.first) as i32 * row;
                let active = pane.hot == Some(j);
                let danger = ctx.picker.is_none() && matches!(e.id, 25 | 732 | 22000..=22999);
                if danger
                    || (ctx.picker.is_none()
                        && matches!(e.id, 20 | 64 | 66 | 69 | 131 | 157)
                        && j > pane.first)
                {
                    fill(dc, rect(x + 16, y, width - 32, 1), 0x393d4b);
                }
                if active {
                    rounded(
                        dc,
                        rect(x + 7, y + 1, width - 14, row - 2),
                        if danger {
                            0x9b3545
                        } else if e.sub.is_empty() {
                            0x364b82
                        } else {
                            BLUE
                        },
                    );
                }
                let color = if active {
                    0xffffff
                } else if danger {
                    0xff99a3
                } else {
                    TEXT
                };
                let (title, shortcut) = e.label.split_once("     ").unwrap_or((&e.label, ""));
                text(
                    dc,
                    rect(
                        x + 19,
                        y,
                        width - if shortcut.is_empty() { 56 } else { 91 },
                        row,
                    ),
                    title,
                    14,
                    color,
                    !e.sub.is_empty(),
                );
                if !e.sub.is_empty() {
                    center(dc, rect(r.right - 38, y - 1, 26, row), "›", 23, SOFT)
                } else if !shortcut.is_empty() {
                    center(
                        dc,
                        rect(r.right - 75, y, 63, row),
                        shortcut.trim(),
                        12,
                        SOFT,
                    )
                } else if e.checked {
                    center(dc, rect(r.right - 39, y, 26, row), "✓", 16, 0x88e3be)
                }
            }
            if pane.count < pane.entries.len() {
                let total = pane.entries.len() as i32;
                let track = r.bottom - r.top - 16;
                let len = (track * pane.count as i32 / total).max(16);
                let y = r.top + 8 + (track - len) * pane.first as i32 / (total - pane.count as i32);
                fill(dc, rect(r.right - 6, y, 3, len), 0x81879c)
            }
        }
    }
    let _ = RestoreDC(dc, state);
    if d.edit.is_some() {
        p.hits.clear();
        let f = &d.form;
        let r = f.bounds(w, h);
        tile(dc, r, PANEL, 0x647492);
        text(
            dc,
            rect(r.left + 24, r.top + 12, 466, 39),
            &f.title,
            18,
            TEXT,
            true,
        );
        if f.fields.len() > 1 {
            for (i, (_, label, _)) in f.fields.iter().enumerate() {
                text(
                    dc,
                    rect(r.left + 24, r.top + 59 + 58 * i as i32, 238, 38),
                    label,
                    14,
                    TEXT,
                    true,
                )
            }
        }
        if !f.error.is_empty() {
            text(
                dc,
                rect(r.left + 24, r.bottom - 96, 468, 30),
                &f.error,
                13,
                RED,
                true,
            )
        }
        p.cmd(r.right - 249, r.bottom - 60, 100, "Отмена", 7602);
        p.btn(
            rect(r.right - 140, r.bottom - 60, 116, 39),
            "Применить",
            Action::Cmd(7601),
            BLUE,
        );
        text(
            dc,
            rect(r.left + 24, r.bottom - 60, 215, 39),
            if f.title == "Заметки" {
                "Shift+Enter · новая строка"
            } else {
                "Enter · применить"
            },
            13,
            SOFT,
            false,
        )
    }
}

pub const POSITIONS: [&str; 9] = [
    "Сверху слева",
    "Сверху по центру",
    "Сверху справа",
    "Слева по центру",
    "По центру",
    "Справа по центру",
    "Снизу слева",
    "Снизу по центру",
    "Снизу справа",
];
unsafe fn mixer(p: &mut Panel, d: &desk::Desk, x: i32, y: i32, w: i32) {
    let dc = p.dc;
    let a = &d.audio;
    let h = &d.doc.header;
    let tab = |i| if d.tab == i { BLUE } else { BTN };
    let stacked = w < 429;
    p.btn(rect(x, y, 80, 39), "Музыка", Action::Cmd(725), tab(0));
    p.btn(
        rect(x + 88, y, if stacked { w - 88 } else { 229 }, 39),
        "Управление медиаклавишами",
        Action::Cmd(726),
        tab(1),
    );
    p.btn(
        rect(
            if stacked { x } else { x + 325 },
            if stacked { y + 46 } else { y },
            103,
            39,
        ),
        "Микрофон",
        Action::Cmd(727),
        tab(2),
    );
    let mut y = y + if stacked { 99 } else { 53 };
    if d.tab == 1 {
        text(
            dc,
            rect(x, y, w, 30),
            "Управление медиаклавишами",
            14,
            TEXT,
            true,
        );
        txt(
            dc,
            rect(x, y + 39, w, 64),
            "Запустите внешний плеер, включите трек и нажмите «Включить управление». Команды получит активный плеер Windows.",
            13,
            SOFT,
            false,
            DT_WORDBREAK,
        );
        p.btn(
            rect(x, y + 109, 205, 39),
            if a.keys {
                "Отключить управление"
            } else {
                "Включить управление"
            },
            Action::Cmd(90),
            BLUE,
        );
        text(
            dc,
            rect(x, y + 163, w, 26),
            if a.keys {
                "Управление включено"
            } else {
                "Управление выключено"
            },
            14,
            TEXT,
            false,
        );
        if a.keys {
            p.cmd(x, y + 204, 95, "‹  Назад", 91);
            p.cmd(x + 103, y + 204, 86, "▶ / Ⅱ", 92);
            p.cmd(x + 197, y + 204, 95, "Далее  ›", 93)
        }
        txt(
            dc,
            rect(x, y + 265, w, 90),
            "Плейлист и громкость меняются во внешнем плеере. Приглушение по микрофону работает с локальной очередью КАДР.",
            13,
            SOFT,
            false,
            DT_WORDBREAK,
        );
        return;
    }
    if d.tab == 2 {
        p.btn(
            rect(x, y, 218, 39),
            if a.mic.is_some() {
                "Отключить аудиовход"
            } else {
                "Подключить аудиовход"
            },
            Action::Cmd(89),
            BLUE,
        );
        let db = |v: f32| 20. * (v / 1000.).max(0.000316).log10();
        for (n, label) in ["Уровень", "Порог", "При речи"].iter().enumerate() {
            let top = y + 55 + n as i32 * 47;
            text(dc, rect(x, top, 82, 39), label, 14, TEXT, false);
            let k = w - 168;
            let value = match n {
                0 => {
                    let level = db(a.peak as f32);
                    fill(dc, rect(x + 89, top + 14, k, 11), BTN);
                    fill(
                        dc,
                        rect(
                            x + 89,
                            top + 14,
                            ((level + 70.).clamp(0., 70.) * k as f32 / 70.) as i32,
                            11,
                        ),
                        0x51c4ab,
                    );
                    format!("{level:.0} дБ")
                }
                1 => {
                    p.slider(x + 89, top, k, (db(a.threshold) + 65.) / 57., 4);
                    format!("{:.0} дБ", db(a.threshold))
                }
                _ => {
                    p.slider(x + 89, top, k, a.low, 5);
                    format!("{:.0}%", a.low * 100.)
                }
            };
            text(dc, rect(x + w - 66, top, 66, 39), &value, 14, TEXT, false)
        }
        txt(
            dc,
            rect(x, y + 202, w, 94),
            "Только для фонового трека. Подайте на вход отдельный сигнал микрофонов с микшера.",
            13,
            SOFT,
            false,
            DT_WORDBREAK,
        );
        return;
    }
    let playing = a.music.as_ref().is_some_and(Player::playing);
    p.cmd(x, y, 92, "＋ Треки", 79);
    p.cmd(x + 100, y, 42, "⏮", 81);
    p.cmd(
        x + 150,
        y,
        86,
        if playing {
            "Ⅱ Пауза"
        } else {
            "▶ Пуск"
        },
        80,
    );
    p.cmd(x + 244, y, 42, "⏭", 82);
    if w < 426 {
        y += 46
    }
    p.btn(
        rect(if w < 426 { x } else { x + 294 }, y, 131, 39),
        if a.manual {
            "Вернуть звук"
        } else {
            "Приглушить"
        },
        Action::Cmd(83),
        if a.manual { ACTIVE } else { BTN },
    );
    y += 47;
    p.cmd(
        x,
        y,
        158,
        match h["repeat"].as_str() {
            Some("one") => "Повтор трека  ▾",
            Some("all") => "Повтор списка  ▾",
            _ => "По очереди   ▾",
        },
        728,
    );
    y += 49;
    let tracks = h["queue"].as_array().unwrap();
    let idx = h["idx"].as_u64().unwrap_or(0) as usize;
    for (i, b) in tracks.iter().enumerate().take(1000) {
        if y + 40 > 66 && y < p.height {
            let name = d.doc.media(b).map_or("—".into(), |c| c.title);
            p.btn(
                rect(x, y, w - 123, 37),
                &name,
                Action::Cmd(10000 + i),
                if idx == i { BLUE } else { BTN },
            );
            if !d.locked {
                for (k, s) in ["↑", "↓", "×"].iter().enumerate() {
                    p.btn(
                        rect(x + w - 117 + k as i32 * 40, y, 36, 37),
                        s,
                        Action::Cmd(20000 + k * 1000 + i),
                        BTN,
                    )
                }
            }
        }
        y += 43
    }
    let song = d
        .doc
        .media(&h["queue"][idx])
        .map_or("Очередь пуста".into(), |c| c.title);
    text(dc, rect(x, y, w, 31), &song, 12, SOFT, false);
    y += 41;
    text(dc, rect(x, y, 75, 38), "Громкость", 14, TEXT, false);
    p.slider(x + 83, y, w * 45 / 100, a.gain, 2);
    y += 53;
    let (at, len) = a
        .music
        .as_ref()
        .map_or((0., 0.), |p| (p.position(), p.duration()));
    p.slider(x + 6, y, w - 108, (at / len.max(0.01)) as f32, 3);
    text(
        dc,
        rect(x + w - 90, y, 98, 36),
        &format!("{} / {}", time(at), time(len)),
        12,
        SOFT,
        false,
    );
    y += 49;
    fill(dc, rect(x, y, w, 1), 0x393e4b);
    y += 7;
    let r = rect(x, y, w, 37);
    text(
        dc,
        r,
        if d.bindings {
            "▾  Звуки по горячим клавишам"
        } else {
            "▸  Звуки по горячим клавишам"
        },
        14,
        TEXT,
        true,
    );
    p.hits.push((r, Action::Cmd(729)));
    if d.bindings {
        y += 44;
        let i = d.binding;
        let key = "1234567890-=".chars().nth(i).unwrap_or('1');
        let name = d
            .doc
            .media(&h["pads"][i])
            .map_or("Свободно".into(), |c| c.title);
        p.cmd(x, y, w, &format!("Alt + {key}   ·   {name}   ▾"), 730);
        y += 46;
        p.cmd(x, y, 160, "Назначить файл", 500 + i);
        p.cmd(x + 168, y, 85, "Снять", 520 + i);
        y += 46;
        p.cmd(x, y, 133, "Прослушать", 1100 + i);
        p.cmd(x + 141, y, 165, "Остановить звуки", 94)
    }
}

unsafe fn menu_panel(
    dc: HDC,
    d: &desk::Desk,
    x: i32,
    y: i32,
    rows: &[(usize, &str)],
    hot: Option<usize>,
) {
    use menu::{PAD, ROW, WIDTH};
    let height = 2 * PAD + rows.len() as i32 * ROW;
    rounded(dc, rect(x + 2, y + 5, WIDTH, height), 0x0b0c11);
    tile(dc, rect(x, y, WIDTH, height), 0x20222c, 0x44495b);
    for (i, &(n, label)) in rows.iter().enumerate() {
        let t = y + PAD + i as i32 * ROW;
        let enabled = menu::enabled(d, n);
        let active = hot == Some(i) && enabled;
        let color = if !enabled {
            0x868a9a
        } else if active {
            0xffffff
        } else {
            TEXT
        };
        let aux = if active { 0xdbe7ff } else { SOFT };
        if matches!(n, 719 | 15 | 64 | 66 | 69 | 131 | 157) {
            fill(dc, rect(x + 17, t, WIDTH - 34, 1), 0x363a49);
        }
        if active {
            rounded(
                dc,
                rect(x + PAD, t + 1, WIDTH - 2 * PAD, ROW - 2),
                if x == menu::X { BLUE } else { 0x364b82 },
            );
        }
        let label = if n == 55 && d.locked {
            "Вернуться к подготовке"
        } else {
            label
        };
        text(
            dc,
            rect(x + 19, t, WIDTH - 56, ROW),
            label,
            14,
            color,
            x == menu::X,
        );
        if !menu::children(n).is_empty() {
            center(
                dc,
                rect(x + WIDTH - 38, t - 1, 26, ROW),
                "›",
                23,
                if enabled { aux } else { color },
            );
        } else if n == 15 {
            center(dc, rect(x + WIDTH - 71, t, 58, ROW), "Ctrl+F", 12, aux);
        } else if menu::marked(d, n) {
            center(dc, rect(x + WIDTH - 39, t, 26, ROW), "✓", 16, 0x88e3be);
        }
    }
}
