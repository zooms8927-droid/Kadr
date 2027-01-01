use super::*;
use std::time::Duration;

pub fn id() -> String {
    format!("{:?}", windows::core::GUID::new().unwrap()).to_lowercase()
}
#[derive(Default)]
pub struct Desk {
    pub ctrl: control::Control,
    startup: Option<mpsc::Receiver<Option<(show::Project, &'static str)>>>,
    pub popup: Option<popup::Popup>,
    pub picker: Option<popup::Picker>,
    pub timer_hw: HWND,
    pub main_buf: ui::Buffer,
    pub layer_buf: ui::Buffer,
    pub timer_buf: ui::Buffer,
    pub addresses: Vec<std::net::Ipv4Addr>,
    pub preview_source: std::sync::Weak<Cue>,
    pub last_scrub: Option<Instant>,
    pub form: forms::Form,
    pub group_target: Option<usize>,
    pub thumbs: ui::Thumbnails,
    pub scroll: i32,
    pub max_scroll: i32,
    pub tab: usize,
    pub binding: usize,
    pub bindings: bool,
    pub no_preload: bool,
    pub follow_audio: bool,
    pub tools: bool,
    pub flyout: menu::State,
    pub notice: String,
    pub notice_at: Option<Instant>,
    pub clock_tick: Option<Instant>,
    pub dragging: Option<(RECT, usize)>,
    pub doc: show::Project,
    pub undo: Vec<(show::Project, Vec<Arc<Cue>>, usize)>,
    pub dirty: Option<Instant>,
    pub audio: audio::Audio,
    pub phone: Option<phone::Phone>,
    pub qr: bool,
    pub helper: bool,
    pub notes: bool,
    pub drag: Option<Action>,
    pub menu_pending: Option<HMENU>,
    pub pin: Option<mpsc::Receiver<Result<(show::Project, PathBuf), String>>>,
    pub folded: Vec<usize>,
    pub capture_rect: RECT,
    pub break_player: Option<Video>,
    pub reminder: String,
    pub notified: Vec<String>,
    pub reminder_at: Option<Instant>,
    pub locked: bool,
    pub advance: bool,
    pub direct: bool,
    pub hold: bool,
    pub previous: Option<Arc<Cue>>,
    pub poster: Option<Rc<Image>>,
    pub board: bool,
    pub scores: [i32; 12],
    pub history: Vec<[i32; 12]>,
    pub rounds: Vec<String>,
    pub reveal: Option<usize>,
    pub logos: Vec<Option<Rc<Image>>>,
    pub timer: bool,
    pub deadline: Option<Instant>,
    pub left: u64,
    pub last: u64,
    pub overlay: HWND,
    pub preview_hw: HWND,
    pub sound: HWND,
    pub monitor: Option<stage::Mirror>,
    pub pre: Option<stage::Mirror>,
    pub cast: Option<stage::Mirror>,
    pub ready: Option<(Arc<Cue>, HWND)>,
    pub screen: bool,
    pub preview_player: Option<Video>,
    pub edit: Option<(HWND, usize)>,
    pub started: Option<Instant>,
    pub marks: Vec<Arc<Cue>>,
    pub actual: Vec<String>,
    pub stats: disk::Stats,
    pub slides: Option<mpsc::Receiver<Result<Vec<PathBuf>, String>>>,
    pub deck_name: String,
    pub export: Option<mpsc::Receiver<std::io::Result<()>>>,
    pub display: usize,
}
impl Desk {
    pub fn names(&self) -> Vec<String> {
        let h = &self.doc.header;
        let mut v: Vec<_> = ["teams", "extraTeams"]
            .iter()
            .flat_map(|k| h[*k].as_array().unwrap())
            .take(12)
            .map(|x| x.as_str().unwrap_or("").to_string())
            .collect();
        while v.len() < 2 {
            v.push(format!("Команда {}", v.len() + 1))
        }
        v
    }
    pub fn seconds(&self) -> u64 {
        self.deadline.map_or(self.left, |t| {
            t.saturating_duration_since(Instant::now())
                .as_millis()
                .div_ceil(1000) as u64
        })
    }
    pub fn points(&self) -> String {
        self.names()
            .iter()
            .zip(self.scores)
            .map(|(n, p)| format!("{n} — {p}"))
            .collect::<Vec<_>>()
            .join("\r\n")
    }
    pub fn block(&self, c: &Cue) -> String {
        self.doc.header["extras"]["blocks"]
            .as_array()
            .and_then(|v| v.iter().find(|b| b["id"] == c.raw["block"]))
            .and_then(|b| b["name"].as_str())
            .unwrap_or("")
            .to_string()
    }
    pub fn clock(&mut self, sec: u64) {
        self.left = sec.clamp(1, 35999);
        self.timer = true;
        self.deadline = Some(Instant::now() + Duration::from_secs(self.left))
    }
}
pub(crate) unsafe fn add(m: HMENU, n: usize, label: &str, on: bool) {
    let _ = AppendMenuW(
        m,
        if on { MF_CHECKED } else { MF_STRING },
        n,
        &HSTRING::from(label.replace('&', "&&")),
    );
}
pub(crate) unsafe fn sub(m: HMENU, label: &str, entries: &[(usize, &str)]) -> HMENU {
    let c = CreatePopupMenu().unwrap();
    for (n, l) in entries {
        add(c, *n, l, false)
    }
    let _ = AppendMenuW(m, MF_POPUP, c.0 as usize, &HSTRING::from(label));
    c
}
unsafe fn save_as(owner: HWND, ext: &str) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let mut of = OPENFILENAMEW {
        hwndOwner: owner,
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrFilter: if ext == "csv" {
            w!("CSV\0*.csv\0")
        } else if ext == "txt" {
            w!("Текст\0*.txt\0")
        } else {
            w!("Сценарий\0*.kadr\0")
        },
        lpstrDefExt: if ext == "csv" {
            w!("csv")
        } else if ext == "txt" {
            w!("txt")
        } else {
            w!("kadr")
        },
        Flags: OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    if !GetSaveFileNameW(&mut of).as_bool() {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(
        &buf[..buf.iter().position(|v| *v == 0)?],
    )))
}
impl App {
    pub unsafe fn confirm(&self, s: &str) -> bool {
        !self.test && ui::dialog::prompt(self.main, s, true, self.d.ctrl.view.accent())
    }
    pub(crate) fn info(&self, s: &str) {
        if !self.test {
            unsafe {
                ui::dialog::prompt(self.main, s, false, self.d.ctrl.view.accent());
            }
        }
    }
    pub unsafe fn menu(&mut self) {
        let d = &self.d;
        let h = &d.doc.header;
        let m = CreatePopupMenu().unwrap();
        d.ctrl.view.menu(m);
        sub(m,"Настройки и обновления",menu::children(165));
        add(m, 1401, "Избранное", false);
        if !d.locked {
            add(m, 745, "Недавние сценарии", false)
        }
        add(m, 1, "В эфир                         Enter", false);
        add(m, 5, "Перерыв / продолжить", d.hold);
        add(m, 12, "Слайды сразу в эфир", d.direct);
        add(m, 13, "Следующий в предпросмотре", d.advance);
        if let Some(c) = self.items.get(self.selected) {
            if c.kind == Kind::Video {
                add(
                    m,
                    9,
                    "Просмотреть без звука / закрыть",
                    d.preview_player.is_some(),
                );
                add(m, 10, "К началу фрагмента", false)
            }
            if c.raw["macro"]["enabled"] == true {
                add(m, 32, "Выполнить команду", false)
            }
            if c.raw["sourceCue"].is_object() {
                if c.raw["sourceCue"]["kind"] == "site" {
                    add(m, 142, "Открыть сайт в браузере", false)
                }
                add(m, 143, "Подготовить окно…", false);
                if c.raw["sourceCue"]["kind"] == "site" {
                    add(m, 146, "Изменить адрес", false)
                }
            }
        }
        add(m, 15, "Найти                         Ctrl+F", false);
        add(m, 16, "Отметить показ", false);
        if !d.locked {
            let e = sub(
                m,
                "Карточка",
                &[
                    (20, "Переименовать"),
                    (21, "Заметки"),
                    (22, "Дублировать"),
                    (23, "Выше"),
                    (24, "Ниже"),
                    (25, "Удалить"),
                    (26, "Заставка перерыва"),
                    (27, "Параметры видео"),
                    (28, "Действие в конце видео"),
                    (31, "Режиссёрская команда"),
                    (29, "Отмена                         Ctrl+Z"),
                ],
            );
            let g = sub(e, "Переместить в группу", &[(199, "Без группы")]);
            if let Some(b) = h["extras"]["blocks"].as_array() {
                for (i, x) in b.iter().take(200).enumerate() {
                    add(g, 200 + i, x["name"].as_str().unwrap_or("Группа"), false)
                }
            }
            sub(
                m,
                "Сценарий",
                &[
                    (11, "Экспорт в новый .kadr        Ctrl+S"),
                    (17, "Автосохранение Native"),
                    (18, "Резервная копия Native"),
                    (19, "Очистить список"),
                    (14, "Текстовый слайд"),
                    (30, "Новая группа"),
                    (33, "Изменить текущую группу"),
                    (34, "Разгруппировать"),
                    (35, "Свадьба"),
                    (36, "Корпоратив"),
                    (37, "Юбилей"),
                    (38, "Квиз"),
                    (39, "Сбросить отметки"),
                ],
            );
        }
        let t = sub(
            m,
            "Таймер",
            &[
                (40, "Старт"),
                (41, "Пауза / продолжить"),
                (42, "Стоп"),
                (43, "Длительность"),
                (44, "Размер"),
                (54, "На весь экран / поверх"),
            ],
        );
        for (i, s) in [
            "↖ Слева сверху",
            "↑ Сверху",
            "↗ Справа сверху",
            "← Слева",
            "Центр",
            "→ Справа",
            "↙ Слева снизу",
            "↓ Снизу",
            "↘ Справа снизу",
        ]
        .iter()
        .enumerate()
        {
            add(t, 45 + i, s, h["timerLayout"]["place"] == i)
        }
        let s = sub(
            m,
            "Табло и раунды",
            &[
                (60, "Показать / скрыть"),
                (61, "Команды через запятую"),
                (62, "Отменить начисление"),
                (63, "История"),
                (64, "Новый раунд"),
                (65, "Сортировка"),
                (66, "Скрыть результаты"),
                (67, "Открыть следующую"),
                (68, "Показать все"),
                (69, "Выгрузить результаты"),
            ],
        );
        for (i, name) in d.names().iter().enumerate() {
            sub(
                s,
                &format!("{}   {}", name, d.scores[i]),
                &[
                    (1001 + i * 2, "+1"),
                    (1000 + i * 2, "−1"),
                    (400 + i, "Поправка"),
                    (420 + i, "Цвет"),
                    (440 + i, "Логотип"),
                    (460 + i, "Снять логотип"),
                ],
            );
        }
        let a = sub(
            m,
            "Музыка и микрофон",
            &[
                (79, "Добавить треки"),
                (80, "Пуск / пауза"),
                (81, "Назад"),
                (82, "Далее"),
                (84, "Стоп"),
                (85, "Повтор"),
                (86, "Громкость и переходы"),
                (87, "Настройки приглушения"),
                (88, "Очистить очередь"),
            ],
        );
        add(a, 83, "Приглушить", d.audio.manual);
        add(
            a,
            89,
            "Микрофон · автоуровень музыки",
            d.audio.mic.is_some(),
        );
        for (i, b) in h["queue"].as_array().unwrap().iter().take(500).enumerate() {
            if let Some(c) = d.doc.media(b) {
                sub(
                    a,
                    &format!("{} {}", i + 1, c.title),
                    &[
                        (10000 + i, "Играть"),
                        (20000 + i, "Выше"),
                        (21000 + i, "Ниже"),
                        (22000 + i, "Удалить"),
                    ],
                );
            }
        }
        let pads = sub(m, "Свои звуки", &[(94, "Остановить звук")]);
        for (i, key) in "1234567890-=".chars().enumerate() {
            let name = d.doc.media(&h["pads"][i]).map_or("—".into(), |c| c.title);
            sub(
                pads,
                &format!("Alt+{key}   {name}"),
                &[
                    (500 + i, "Назначить"),
                    (1100 + i, "Играть"),
                    (520 + i, "Снять"),
                ],
            );
        }
        let k = sub(m, "Управление медиаклавишами", &[]);
        add(k, 90, "Разрешить системные команды", d.audio.keys);
        if d.audio.keys {
            for (i, s) in ["Назад", "Пуск / пауза", "Далее"].iter().enumerate() {
                add(k, 91 + i, s, false)
            }
        }
        sub(
            m,
            "Источники",
            &[
                (140, "Добавить сайт"),
                (141, "Добавить окно"),
                (143, "Подготовить окно"),
                (144, "Показать монитор…"),
                (145, "Отключить захват"),
            ],
        );
        let p = sub(
            m,
            "Телефон",
            &[(130, "Показать / скрыть QR"), (131, "Отключить телефоны")],
        );
        add(p, 135, "Выбрать локальный IPv4…", false);
        add(p, 132, "Помощник", d.helper);
        add(p, 133, "Разрешить заметки", d.notes);
        sub(
            m,
            "Ведущий",
            &[
                (150, "Проверить готовность"),
                (151, "Проверить файлы"),
                (152, "Начать мероприятие"),
                (153, "Отметить начало блока"),
                (154, "Тайминг"),
                (155, "Монитор зала"),
                (156, "Данные Native"),
                (159, "Закрепить копию на ПК"),
                (160, "Очистить временные медиа"),
                (157, "Монитор производительности"),
                (158, "Выгрузить CSV"),
            ],
        );
        add(m, 55, "Режим выступления", d.locked);
        self.d.menu_pending = Some(m);
    }
    pub(crate) fn checkpoint(&mut self) {
        self.d
            .undo
            .push((self.d.doc.clone(), self.items.clone(), self.selected));
        if self.d.undo.len() > 25 {
            self.d.undo.remove(0);
        }
        self.changed()
    }
    pub fn changed(&mut self) {
        self.d.ctrl.selection.clear();
        self.d.startup = None;
        if !self.test {
            self.d.dirty = Some(Instant::now())
        }
    }
    pub fn flush(&mut self) {
        if self.d.dirty.is_some() && !self.test {
            match self.d.doc.snapshot(&self.items).auto(&show::home()) {
                Ok(()) => self.d.dirty = None,
                Err(e) => {
                    self.status = e.to_string();
                    self.d.dirty = Some(Instant::now())
                }
            }
        }
    }
    unsafe fn ask(&mut self, n: usize, label: &str, val: &str) {
        self.form(n, label, val)
    }
    pub unsafe fn input(&mut self, n: usize, s: &str) -> Result<(), String> {
        let i = self.selected;
        let fields: Vec<_> = s
            .split(if s.contains('\u{1f}') { '\u{1f}' } else { ',' })
            .map(str::trim)
            .collect();
        let number = |i: usize, max: u64| {
            fields
                .get(i)
                .and_then(|v| v.parse::<u64>().ok())
                .filter(|v| *v <= max)
                .ok_or("Проверьте значения")
        };
        if matches!(n, 746..=749 | 756) {
            return self.control_input(n, s);
        }
        if matches!(n, 710 | 711 | 800..=811) {
            if n >= 800 {
                let mut names = self.d.names();
                if s.is_empty() || s.encode_utf16().count() > 20 || n - 800 >= names.len() {
                    return Err("Название команды до 20 символов".into());
                }
                self.checkpoint();
                names[n - 800] = s.into();
                self.set_names(names);
                return Ok(());
            }
            if self.d.timer {
                return Err("Сначала остановите таймер".into());
            }
            let old = self.d.doc.header["timerDuration"].as_u64().unwrap_or(60);
            let seconds = if n == 710 {
                number(0, 599)? * 60 + old % 60
            } else {
                old / 60 * 60 + number(0, 59)?
            };
            self.d.doc.header["timerDuration"] = json!(seconds);
            self.changed();
            return Ok(());
        }
        if n == 15 {
            let query = s.to_lowercase();
            let len = self.items.len();
            if let Some(j) = (1..=len).map(|k| (i + k) % len).find(|j| {
                let c = &self.items[*j];
                format!("{} {} {}", c.title, self.d.block(c), c.notes)
                    .to_lowercase()
                    .contains(&query)
            }) {
                self.select(j)
            } else {
                self.status = "Не найдено".into()
            }
            return Ok(());
        }
        if n == 134 {
            let ip = s
                .parse::<std::net::Ipv4Addr>()
                .map_err(|_| "Нужен IPv4-адрес этого ПК")?;
            if !ip.is_private() {
                return Err("Выберите адрес локальной сети".into());
            }
            if !self.d.phone.as_ref().is_some_and(|p| p.ip == ip) {
                self.d.phone = Some(phone::Phone::bind(ip.into()).map_err(|e| e.to_string())?);
                self.d.notes = false;
            }
            self.d.qr = true;
            self.d.preview_player = None;
            return Ok(());
        }
        if n == 155 {
            self.d.display = number(0, 32)? as usize;
            self.d.ctrl.route.clear();
            self.d.ctrl.missing=0;
            if !self.test {
                self.save_options()
            }
            if self.visible {
                self.open_stage()
            }
            return Ok(());
        }
        if (400..412).contains(&n) {
            self.point(n - 400, s.parse().map_err(|_| "Введите целое число")?);
            return Ok(());
        }
        self.checkpoint();
        let h = &mut self.d.doc.header;
        match n {
            14 | 140 if !s.is_empty() => {
                let mut c = Cue::text(s, "");
                if n == 140 {
                    if !stage::url_ok(s) {
                        return Err("Нужен адрес HTTP(S)".into());
                    }
                    c = Cue::text("Сайт", "");
                    c.kind = Kind::Unsupported;
                    c.raw["sourceCue"] = json!({"kind":"site","value":s})
                }
                self.items.push(Arc::new(c));
                self.select(self.items.len() - 1)
            }
            146 if stage::url_ok(s) => {
                if let Some(c) = self.items.get_mut(i) {
                    if c.raw["sourceCue"]["kind"] == "site" {
                        Arc::make_mut(c).raw["sourceCue"]["value"] = json!(s);
                        self.d.ready = None;
                        self.d.pre = None
                    }
                }
            }
            20 | 21 | 27 | 31 => {
                let c = Arc::make_mut(self.items.get_mut(i).ok_or("Выберите материал")?);
                match n {
                    20 if !s.is_empty() => {
                        c.title = s.into();
                        c.raw["alias"] = json!(s)
                    }
                    21 => {
                        c.notes = s.into();
                        c.raw["notes"] = json!(s)
                    }
                    27 if c.kind == Kind::Video => {
                        let (from, to, gain, mute) = (
                            number(0, 864000)?,
                            number(1, 864000)?,
                            number(2, 100)?,
                            number(3, 1)? == 1,
                        );
                        if to != 0 && to <= from {
                            return Err("Конец должен быть позже начала".into());
                        }
                        c.start = from as f64;
                        c.end = to as f64;
                        c.gain = if mute { 0. } else { gain as f32 / 100. };
                        c.raw["clip"] = json!({"from":from,"to":to,"gain":gain,"mute":mute,"end":c.raw["clip"]["end"].as_str().unwrap_or("freeze")})
                    }
                    31 if matches!(c.kind, Kind::Image | Kind::Text) => {
                        c.raw["macro"] = if s.is_empty() {
                            Value::Null
                        } else {
                            json!({"enabled":true,"name":fields[0],"seconds":number(1,35999)?,"duck":(["none","low","up"][number(2,2)?as usize]),"reset":number(3,1)?==1})
                        }
                    }
                    _ => return Err("Проверьте тип материала".into()),
                }
            }
            30 | 33 | 733 if !fields[0].is_empty() => {
                let blocks = &mut h["extras"]["blocks"];
                if !blocks.is_array() {
                    *blocks = json!([])
                }
                let b = blocks.as_array_mut().unwrap();
                let key = if n == 733 {
                    b.get(self.d.group_target.take().ok_or("Группа")?)
                        .ok_or("Группа")?["id"]
                        .clone()
                } else if n == 33 {
                    self.items.get(i).ok_or("Нет карточки")?.raw["block"].clone()
                } else {
                    json!(id())
                };
                let block = json!({"name":fields[0],"id":key,"plan":fields.get(1).unwrap_or(&""),"notice":fields.get(2).and_then(|x|x.parse::<u32>().ok()).unwrap_or(5).min(120),"color":fields.get(3).unwrap_or(&"#4673cc")});
                if n == 30 {
                    b.push(block)
                } else {
                    *b.iter_mut()
                        .find(|x| x["id"] == key)
                        .ok_or("Выберите группу")? = block
                }
            }
            43 => h["timerDuration"] = json!(number(0, 35999)?.max(1)),
            44 => h["timerLayout"]["size"] = json!(number(0, 16)?.max(3)),
            61 if (2..=12).contains(&fields.len())
                && fields
                    .iter()
                    .all(|s| !s.is_empty() && s.encode_utf16().count() <= 20) =>
            {
                h["teams"] = json!(&fields[..2]);
                h["extraTeams"] = json!(&fields[2..]);
                self.d.scores = [0; 12];
                self.d.history.clear();
                self.logos()
            }
            86 => {
                let (v, low, fade, cross) = (
                    number(0, 100)?,
                    number(1, 100)?,
                    number(2, 5)?,
                    number(3, 5)?,
                );
                self.d.audio.gain = v as f32 / 100.;
                self.d.audio.low = low as f32 / 100.;
                let p = &mut h["extras"]["audioPrefs"];
                if !p.is_object() {
                    *p = json!({})
                }
                p["fade"] = json!(fade);
                p["cross"] = json!(cross);
                p["gain"] = json!(v);
                p["low"] = json!(low)
            }
            87 => {
                let (v, pad, pause, t) = (
                    number(0, 1)?,
                    number(1, 1)?,
                    number(2, 100)?,
                    number(3, 1000)?,
                );
                self.d.audio.threshold = t as f32;
                let p = &mut h["extras"]["audioPrefs"];
                if !p.is_object() {
                    *p = json!({})
                }
                p["video"] = json!(v == 1);
                p["pad"] = json!(pad == 1);
                p["pause"] = json!(pause);
                p["threshold"] = json!(t)
            }
            420..=431 if color(s).is_some() => self.style(n - 420, "color", json!(s)),
            _ => return Err("Проверьте формат ввода".into()),
        }
        Ok(())
    }
    fn style(&mut self, i: usize, k: &str, v: Value) {
        let a = &mut self.d.doc.header["extras"]["scoreStyle"];
        if !a.is_array() {
            *a = json!([])
        }
        let a = a.as_array_mut().unwrap();
        a.resize_with(12, || json!({}));
        if !a[i].is_object() {
            a[i] = json!({})
        }
        a[i][k] = v
    }
    unsafe fn logos(&mut self) {
        self.d.logos = (0..12)
            .map(|i| {
                self.d
                    .doc
                    .media(&self.d.doc.header["extras"]["scoreStyle"][i]["logo"])
                    .filter(|c| c.kind == Kind::Image)
                    .and_then(|c| Image::load(&c))
            })
            .collect()
    }
    fn point(&mut self, i: usize, delta: i32) {
        if i < self.d.names().len() {
            self.d.history.push(self.d.scores);
            self.d.scores[i] = self.d.scores[i].saturating_add(delta);
            self.status = self.d.points().replace("\r\n", "    ")
        }
    }
    unsafe fn switch(&mut self, mut p: show::Project) {
        self.flush();
        self.black();
        self.preparing = None;
        self.warm_failed = Default::default();
        self.d.popup = None;
        self.d.group_target = None;
        self.d.phone = None;
        self.d.notes = false;
        self.d.qr = false;
        self.d.ready = None;
        self.d.pre = None;
        self.d.audio = audio::Audio::default();
        self.d.history.clear();
        self.d.drag = None;
        self.d.rounds.clear();
        self.d.scores = [0; 12];
        self.d.ctrl.resume = None;
        self.d.ctrl.selection.clear();
        self.d.ctrl.saved = Value::Null;
        self.d.undo.clear();
        self.d.marks.clear();
        self.d.folded.clear();
        self.d.scroll = 0;
        self.d.thumbs.clear();
        self.d.poster = None;
        self.d.slides = None;
        self.d.preview_player = None;
        self.d.previous = None;
        self.d.actual.clear();
        self.d.notified.clear();
        self.d.reminder.clear();
        self.d.started = None;
        self.d.reveal = None;
        self.items = std::mem::take(&mut p.list);
        self.d.doc = p;
        self.settings();
        self.logos();
        self.selected = 0;
        self.preview = None;
        self.select(0);
        self.changed()
    }
    pub fn settings(&mut self) {
        let p = &self.d.doc.header["extras"]["audioPrefs"];
        self.d.audio.gain = p["gain"].as_f64().unwrap_or(80.).clamp(0., 100.) as f32 / 100.;
        self.d.audio.low = p["low"].as_f64().unwrap_or(20.).clamp(0., 100.) as f32 / 100.;
        self.d.audio.threshold = p["threshold"].as_f64().unwrap_or(25.) as f32;
    }
    pub unsafe fn import(&mut self, paths: Vec<PathBuf>) {
        if self.d.edit.is_some() {
            return;
        }
        if self.d.locked || self.d.pin.is_some() || paths.is_empty() {
            return;
        }
        for file in paths {
            let ext = file
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if ext == "kadr" {
                match show::read(&file) {
                    Ok(mut p) if self.test => {
                        if self.items.is_empty() {
                            self.switch(p)
                        } else {
                            self.items.append(&mut p.list)
                        }
                    }
                    Ok(p) => {
                        if self.items.is_empty() || self.confirm("Заменить текущий сценарий?")
                        {
                            self.remember(&file);
                            self.switch(p)
                        }
                    }
                    Err(e) => self.status = e.to_string(),
                }
                continue;
            }
            if slides::supports(&ext) {
                if self.d.slides.is_some() {
                    self.status = "Дождитесь импорта презентации".into();
                    continue;
                }
                self.d.deck_name = file
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into();
                let (tx, rx) = mpsc::channel();
                self.d.slides = Some(rx);
                self.status = "Импорт презентации…".into();
                std::thread::spawn(move || {
                    let _ = tx.send(slides::render(file));
                });
                continue;
            }
            if is_audio(&file) {
                self.checkpoint();
                if let Ok(b) = self.d.doc.file(&file) {
                    self.d.doc.header["queue"].as_array_mut().unwrap().push(b);
                    self.status = "Добавлено в очередь".into()
                }
                continue;
            }
            match self.d.doc.add(&file) {
                Ok(c) => {
                    self.checkpoint();
                    self.items.push(c);
                    if !self.test || self.items.len() == 1 {
                        self.select(self.items.len() - 1)
                    }
                }
                Err(e) => self.status = e.to_string(),
            }
        }
        repaint(self.main)
    }
    pub unsafe fn tasks(&mut self) {
        if self
            .d
            .clock_tick
            .is_none_or(|t| t.elapsed().as_millis() >= 900)
        {
            self.d.clock_tick = Some(Instant::now());
            repaint(self.main)
        }
        if let Some(result) = self.d.pin.as_ref().and_then(|r| r.try_recv().ok()) {
            self.d.pin = None;
            match result {
                Ok((doc, path)) => {
                    self.switch(doc);
                    self.flush();
                    self.status = format!("Копия сохранена · {}", path.display());
                }
                Err(e) => self.status = e,
            }
            repaint(self.main);
        }
        self.d
            .stats
            .tick(self.player.as_ref(), self.preparing.is_some());
        self.controls_tick();
        self.remind();
        if self.d.dirty.is_some_and(|t| t.elapsed().as_millis() > 900) {
            self.flush()
        }
        if let Some(result) = self.d.export.as_ref().and_then(|r| r.try_recv().ok()) {
            self.d.export = None;
            self.status = result.map_or_else(|e| e.to_string(), |_| "Экспорт завершён".into());
            repaint(self.main)
        }
        if let Some(result) = self.d.slides.as_ref().and_then(|r| r.try_recv().ok()) {
            self.d.slides = None;
            match result {
                Err(e) => self.status = e,
                Ok(paths) => {
                    self.checkpoint();
                    let first = self.items.len();
                    let deck = id();
                    for (i, path) in paths.iter().enumerate() {
                        if let Ok(mut c) = self.d.doc.add(path) {
                            let x = Arc::make_mut(&mut c);
                            x.title = format!("{} · {}", self.d.deck_name, i + 1);
                            x.raw["name"] = json!(x.title);
                            x.raw["deck"] = json!(deck);
                            x.raw["title"] = json!(self.d.deck_name);
                            self.items.push(c)
                        }
                    }
                    self.select(first)
                }
            }
            repaint(self.main)
        }
        self.mix();
        if self.d.edit.is_none() {
            self.sync_phone()
        }
        if self.d.timer && self.d.last != self.d.seconds() {
            self.d.last = self.d.seconds();
            repaint(self.d.timer_hw);
            repaint(self.main)
        }
        if self.d.screen {
            repaint(self.stage)
        }
        if self
            .d
            .cast
            .as_ref()
            .is_some_and(|m| !IsWindow(m.1).as_bool())
        {
            self.black();
            self.status = "Окно закрыто".into();
            repaint(self.main)
        }
    }
    pub unsafe fn command(&mut self, n: usize) {
        if self.d.pin.is_some() {
            self.status = "Создание копии…".into();
            return;
        }
        if self.d.edit.is_some() {
            return;
        }
        if self.d.locked && matches!(n,14|17..=31|33..=38|140|141|146|199..=399) {
            self.status = "Режим выступления".into();
            return;
        }
        if self.d.locked && matches!(n, 12 | 13 | 702 | 708 | 709 | 20000..=22999) {
            return;
        }
        if (1400..=1481).contains(&n) {
            self.view_action(n);
            self.surfaces();
            repaint(self.main);
            return;
        }
        if (700..1000).contains(&n) || n >= 70000 {
            if let Err(e) = self.panel_command(n) {
                self.status = e
            }
            self.surfaces();
            repaint(self.main);
            return;
        }
        if let Err(e) = self.do_command(n) {
            self.status = e
        }
        if matches!(n, 12 | 13) && !self.test {
            self.save_options()
        }
        self.surfaces();
        repaint(self.main)
    }

    unsafe fn do_command(&mut self, n: usize) -> Result<(), String> {
        if self.d.ctrl.disconnected && matches!(n,4|5|10|40|60) {
            return Err("Сначала подключите экран зала или выберите другой выход".into())
        }
        let i = self.selected;
        let item = self.items.get(i).cloned();
        let cue = || item.as_ref().ok_or("Выберите материал");
        let h = &self.d.doc.header;
        let idx = h["idx"].as_u64().unwrap_or(0).min(100000) as usize;
        let total = h["queue"].as_array().unwrap().len();
        match n {
            1..=4 | 6..=8 => self.action(
                [
                    Action::Take,
                    Action::Take,
                    Action::Prev,
                    Action::Next,
                    Action::Pause,
                    Action::Black,
                    Action::Black,
                    Action::Seek(-10),
                    Action::Seek(10),
                ][n],
            ),
            5 => {
                if !self.visible {
                    self.open_stage()
                }
                self.d.hold = !self.d.hold;
                self.d.board = false;
                if self.d.hold {
                    let poster = self.d.doc.poster();
                    if let Some(p)=&mut self.player{let _=p.pause();}
                    if poster.kind==Kind::Video{
                        self.preparing=None;
                        if let Ok(mut p)=Video::open(poster,self.d.overlay,self.main,!self.d.follow_audio){
                            let _=p.mf.SetLoop(true);
                            if p.activate(0.).is_ok(){self.d.break_player=Some(p);}
                        }
                    }else if self.d.poster.is_none(){self.d.poster=Image::load(&poster);}
                } else {
                    self.d.break_player = None;
                    if let Some(p) = &mut self.player {
                        let _ = p.resume();
                    }
                }
            }
            9 => self.preview_video()?,
            10 => {
                if let (Some(p), Some(c)) = (&mut self.player, &self.live) {
                    let _ = p.seek(c.start);
                    let _ = p.resume();
                }
            }
            11 => {
                if self.d.export.is_some() {
                    return Err("Экспорт выполняется".into());
                }
                if let Some(path) = save_as(self.main, "kadr") {
                    let p = self.d.doc.snapshot(&self.items);
                    let (tx, rx) = mpsc::channel();
                    self.d.export = Some(rx);
                    std::thread::spawn(move || {
                        let _ = tx.send(p.save(&path));
                    });
                    self.status = "Экспорт…".into()
                }
            }
            12 => {
                self.d.direct = !self.d.direct;
                if self.d.direct {
                    self.d.advance = false
                }
            }
            13 => {
                self.d.advance = !self.d.advance;
                if self.d.advance {
                    self.d.direct = false
                }
            }
            14 => self.ask(n, "Текст слайда", ""),
            15 => self.ask(n, "Название, группа или заметка", ""),
            16 => {
                let c = cue()?;
                if let Some(j) = self.d.marks.iter().position(|v| Arc::ptr_eq(v, c)) {
                    self.d.marks.remove(j);
                } else {
                    self.d.marks.push(c.clone())
                }
            }
            17 | 18 => {
                let p = show::Project::recover(&show::home().join(if n == 17 { "auto.json" } else { "backup.json" })).map_err(|e| e.to_string())?;
                if self.confirm("Восстановить сценарий Native?") {
                    self.switch(p)
                }
            }
            19 => {
                if self.confirm("Начать новый сценарий?") {
                    self.switch(show::Project::default())
                }
            }
            20 => self.ask(n, "Название", &cue()?.title),
            21 => self.ask(n, "Заметки", &cue()?.notes),
            22..=25 => {
                let c = cue()?;
                let mut start = i;
                let mut end = i + 1;
                if c.raw["deck"].is_string() {
                    while start > 0 && self.items[start - 1].raw["deck"] == c.raw["deck"] {
                        start -= 1
                    }
                    while end < self.items.len() && self.items[end].raw["deck"] == c.raw["deck"] {
                        end += 1
                    }
                }
                if n == 25 && !self.confirm("Удалить материал из сценария?") {
                    return Ok(());
                }
                self.checkpoint();
                let mut j = i;
                match n {
                    22 => {
                        let deck = id();
                        let copies = self.items[start..end]
                            .iter()
                            .map(|x| {
                                let mut v = (**x).clone();
                                if v.raw["deck"].is_string() {
                                    v.raw["deck"] = json!(deck)
                                }
                                Arc::new(v)
                            })
                            .collect::<Vec<_>>();
                        self.items.splice(end..end, copies);
                        j = end
                    }
                    23 if start > 0 => {
                        let (a, _) = self.span(start - 1);
                        self.items[a..end].rotate_right(end - start);
                        j -= start - a
                    }
                    24 if end < self.items.len() => {
                        let (_, e) = self.span(end);
                        self.items[start..e].rotate_left(end - start);
                        j += e - end
                    }
                    25 => {
                        self.items.drain(start..end);
                        j = start.min(self.items.len().saturating_sub(1))
                    }
                    _ => {}
                }
                self.preview = None;
                self.selected = j;
                self.select(j)
            }
            26 => {
                self.d.poster = None;
                let c = cue()?;
                if !matches!(c.kind, Kind::Image | Kind::Text | Kind::Video) {
                    return Err("Выберите статичный слайд".into());
                }
                self.checkpoint();
                self.d.poster=None; self.d.doc.header["breakFile"] = c.raw.clone()
            }
            27 => {
                let c = cue()?;
                self.ask(
                    n,
                    "Старт, конец, громкость %, без звука 0/1",
                    &format!(
                        "{}, {}, {}, {}",
                        c.start,
                        c.end,
                        c.raw["clip"]["gain"].as_u64().unwrap_or(100),
                        (c.raw["clip"]["mute"] == true) as u8
                    ),
                )
            }
            28 => self.list_menu(popup::ENDS),
            1120..=1125 if !self.d.locked && cue()?.kind==Kind::Video=>{
                self.checkpoint();
                let c=Arc::make_mut(&mut self.items[i]);
                if !c.raw["clip"].is_object(){c.raw["clip"]=json!({});}
                c.raw["clip"]["end"]=json!(["freeze","pause","black","slide","return","loop"][n-1120]);
            }
            29 => {
                if let Some((p, list, i)) = self.d.undo.pop() {
                    self.d.doc = p;
                    self.d.folded.clear();
                    self.d.poster = None;
                    self.items = list;
                    self.selected = i;
                    self.preview = None;
                    self.select(i);
                    self.logos();
                    self.changed()
                }
            }
            30 | 33 => self.ask(
                n,
                "Группа, ЧЧ:ММ, напомнить за мин, цвет",
                &format!("{}, , 5, #4873cc", if n == 33 { self.d.block(cue()?) } else { "Новая группа".into() }),
            ),
            31 => self.ask(n, "Название, секунды, звук 0/1↓/2↑, сброс 0/1", "Конкурс, 60, 1, 0"),
            32 => {
                let c = cue()?;
                let m = &c.raw["macro"];
                if m["enabled"] != true || !matches!(c.kind, Kind::Image | Kind::Text) {
                    return Err("У слайда нет команды".into());
                }
                if m["reset"] == true && self.d.scores != [0; 12] && !self.confirm("Обнулить счёт?") {
                    return Ok(());
                }
                self.take()?;
                if m["reset"] == true {
                    self.d.history.push(self.d.scores);
                    self.d.scores = [0; 12]
                }
                if let Some(sec) = m["seconds"].as_u64().filter(|v| *v > 0) {
                    self.d.clock(sec)
                }
                if matches!(m["duck"].as_str(), Some("low" | "up")) {
                    self.d.audio.manual = m["duck"] == "low"
                }
            }
            34 => {
                let key=&cue()?.raw["block"];
                let k=h["extras"]["blocks"].as_array().and_then(|v|v.iter().position(|b|b["id"]==*key)).ok_or("Выберите группу")?;
                self.remove_group(k)?;
            }
            35..=38 => {
                for name in [
                    "Встреча|Молодожёны|Первый танец|Торт",
                    "Открытие|Итоги|Награждение|Танцы",
                    "Встреча|Поздравления|Фотографии|Торт",
                    "Правила|Раунд 1|Раунд 2|Итоги",
                ][n - 35]
                    .split('|')
                {
                    self.input(30, name)?
                }
            }
            39 => self.d.marks.clear(),
            40 | 30001..=65999 => {
                let sec = if n == 40 {
                    h["timerDuration"].as_u64().unwrap_or(60)
                } else {
                    (n - 30000) as u64
                };
                if !self.visible {
                    self.open_stage()
                }
                self.d.clock(sec)
            }
            41 if self.d.timer => {
                self.d.left = self.d.seconds();
                if self.d.deadline.take().is_none() {
                    self.d.clock(self.d.left)
                }
            }
            42 => {
                self.d.timer = false;
                self.d.deadline = None;
                self.d.left = 0
            }
            43 => self.ask(n, "Длительность в секундах", &h["timerDuration"].to_string()),
            44 => self.ask(n, "Размер от 3 до 16", &h["timerLayout"]["size"].to_string()),
            600..=613 => {
                self.d.doc.header["timerLayout"]["size"] = json!(n - 597);
                self.changed()
            }
            45..=53 => {
                self.d.doc.header["timerLayout"]["place"] = json!(n - 45);
                self.changed()
            }
            54 => {
                self.d.doc.header["timerLayout"]["full"] = json!(h["timerLayout"]["full"] != true);
                self.changed()
            }
            55 => self.d.locked = !self.d.locked,
            60 => {
                if !self.visible {
                    self.open_stage()
                }
                self.d.board = !self.d.board
            }
            61 => {
                if self.d.scores == [0; 12] || self.confirm("Изменение состава сбросит баллы. Продолжить?") {
                    self.ask(n, "2–12 команд через запятую", &self.d.names().join(", "))
                }
            }
            62 => {
                if let Some(v) = self.d.history.pop() {
                    self.d.scores = v
                }
            }
            63 => self.info(&format!(
                "{}\n{}",
                self.d
                    .history
                    .iter()
                    .rev()
                    .take(20)
                    .map(|p| format!("{:?}", &p[..self.d.names().len()]))
                    .collect::<Vec<_>>()
                    .join("\n"),
                self.d.points()
            )),
            64 => {
                if self.confirm("Запомнить результаты и начать новый раунд?") {
                    self.d.rounds.push(self.d.points());
                    self.d.history.clear();
                    self.d.scores = [0; 12];
                    self.d.reveal = None
                }
            }
            65 => {
                self.d.doc.header["extras"]["sortScore"] = json!(h["extras"]["sortScore"] != true);
                self.changed()
            }
            66 => self.d.reveal = Some(0),
            67 => self.d.reveal = Some(self.d.reveal.unwrap_or(0) + 1),
            68 => self.d.reveal = None,
            69 => {
                if let Some(path) = save_as(self.main, "txt") {
                    use std::io::Write;
                    let mut f = std::fs::File::create_new(path).map_err(|e| e.to_string())?;
                    let mut v = self.d.rounds.clone();
                    v.push(self.d.points());
                    for (j, s) in v.iter().enumerate() {
                        writeln!(f, "Раунд {}\r\n{s}\r\n", j + 1).map_err(|e| e.to_string())?
                    }
                }
            }
            79 => {
                self.checkpoint();
                for path in files(self.main).into_iter().filter(|p| is_audio(p)) {
                    let b = self.d.doc.file(&path).map_err(|e| e.to_string())?;
                    self.d.doc.header["queue"].as_array_mut().unwrap().push(b)
                }
            }
            80 => {
                if let Some(p) = &self.d.audio.music {
                    if p.playing() {
                        let _ = p.mf.Pause();
                        self.d.audio.tail = None
                    } else {
                        let _ = p.mf.Play();
                    }
                } else {
                    self.song(idx, false)?
                }
            }
            81 | 82 if total > 0 => self.song((idx + if n == 81 { total - 1 } else { 1 }) % total, false)?,
            83 => self.d.audio.manual = !self.d.audio.manual,
            84 => {
                self.d.audio.music = None;
                self.d.audio.tail = None
            }
            85 => {
                let s = match h["repeat"].as_str() {
                    Some("off") => "one",
                    Some("one") => "all",
                    _ => "off",
                };
                self.status = format!("Повтор · {s}");
                self.d.doc.header["repeat"] = json!(s);
                self.changed()
            }
            86 => self.ask(n, "Громкость %, тихо %, плавность и переход 0–5 с", "80, 20, 1, 0"),
            87 => self.ask(n, "Видео 0/1, звук 0/1, перерыв %, порог микрофона", "1, 1, 70, 25"),
            88 => {
                if self.confirm("Очистить очередь?") {
                    self.checkpoint();
                    self.do_command(84)?;
                    self.d.doc.header["queue"] = json!([]);
                    self.d.doc.header["idx"] = json!(0)
                }
            }
            89 => if let Some((m,picker))=self.d.audio.microphone()?{
                self.d.menu_pending=Some(m);
                self.d.picker=Some(picker)
            },
            90 => {
                if self.d.audio.keys || self.confirm("Разрешить системные медиаклавиши с ПК и подключённых телефонов?")
                {
                    self.d.audio.keys = !self.d.audio.keys
                }
            }
            91..=93 => self.d.audio.key(n - 91),
            94 => self.d.audio.pad = None,
            130 if self.d.screen => return Err("Остановите показ рабочего стола перед выводом QR".into()),
            130 => {
                if self.d.phone.is_none() {
                    match phone::Phone::start(){
                        Ok(p)=>self.d.phone=Some(p),
                        Err(_)=>return self.do_command(135)
                    }
                }
                self.d.qr = !self.d.qr;
                self.d.preview_player = None;
            }
            131 => {
                self.d.phone = None;
                self.d.qr = false;
                self.d.notes = false
            }
            132 => {
                self.d.helper = !self.d.helper;
                self.d.notes = false
            }
            133 if self.d.phone.is_some() && !self.d.helper => self.d.notes = !self.d.notes,
            135 if !self.d.screen => {
                self.d.addresses=phone::addresses();
                let m=CreatePopupMenu().map_err(|e|e.to_string())?;
                for (i,ip) in self.d.addresses.iter().take(7000).enumerate(){
                    add(m,23000+i,&ip.to_string(),self.d.phone.as_ref().is_some_and(|p|p.ip==*ip));
                }
                add(m,134,"Ввести IPv4 вручную…",false);
                self.d.menu_pending=Some(m);
            }
            23000..=29999 if !self.d.screen => {
                let ip=*self.d.addresses.get(n-23000).ok_or("Обновите список IPv4")?;
                if self.input(134,&ip.to_string()).is_err(){
                    self.ask(134,"Адрес недоступен. Укажите IPv4 этого ПК",&ip.to_string());
                }
            }
            134 if !self.d.screen => self.ask(n, "IPv4 компьютера в сети Wi-Fi", "192.168."),
            140 => self.ask(n, "Адрес сайта", "https://"),
            141 => {
                self.checkpoint();
                let mut c = Cue::text("Окно приложения", "");
                c.kind = Kind::Unsupported;
                c.raw["sourceCue"] = json!({"kind":"window","value":""});
                self.items.push(Arc::new(c));
                self.select(self.items.len() - 1)
            }
            146 => self.ask(n, "Адрес HTTP(S)", cue()?.raw["sourceCue"]["value"].as_str().unwrap_or("")),
            142 => stage::site(self, cue()?.raw["sourceCue"]["value"].as_str().unwrap_or("")),
            143 => {
                if cue()?.raw["sourceCue"].is_null() {
                    return Err("Выберите сайт или окно".into());
                }
                stage::pick(self,false);
            }
            144 if self.d.qr => return Err("Сначала скройте QR".into()),
            144 => self.share_display(),
            145 => {
                self.d.pre = None;
                self.d.ready = None;
                if self.d.cast.is_some() || self.d.screen {
                    self.black()
                }
            }

            161..=164 => self.service(n)?,
            150 => self.info(&format!(
                "Материалов — {}\nМониторов — {}\nЗал открыт — {}\nТелефон включён — {}\nМикрофон — {}\n{}\nПроверьте звук и изображение в зале. Для проверки кодеков выберите «Проверить файлы».",
                self.items.len(),
                GetSystemMetrics(SM_CMONITORS),
                if self.visible {"да"} else {"нет"},
                if self.d.phone.is_some() {"да"} else {"нет"},
                if self.d.audio.mic.is_some() {"да"} else {"нет"},
                self.preflight()
            )),
            151 => {
                if self.player.is_some()||self.d.preview_player.is_some()||self.d.break_player.is_some() {
                    return Err("Сначала остановите показ видео".into());
                }
                if self.d.ctrl.check.is_some(){return Err("Проверка уже идёт".into());}
                self.preparing=None;
                let summary=self.preflight();
                let doc=self.d.doc.snapshot(&self.items);let (tx,rx)=mpsc::channel();self.d.ctrl.check=Some(rx);
                self.status="Проверяю файлы и видеокодеки…".into();
                std::thread::spawn(move||{let ok=CoInitializeEx(None,COINIT_MULTITHREADED).is_ok();
                 let _=tx.send(format!("{}\n{}", summary, doc.inspect()));if ok{CoUninitialize();}});
            }
            152 => {
                self.d.notified.clear();
                self.d.started = Some(Instant::now());
                self.d.actual.clear()
            }
            153 => {
                let mut b = self.d.block(cue()?);
                let key = &cue()?.raw["block"];
                if let Some(block) = h["extras"]["blocks"].as_array().and_then(|v| v.iter().find(|x| x["id"] == *key)) {
                    if let Some((hr, min)) = block["plan"].as_str().and_then(|s| s.split_once(':')) {
                        if let (Ok(hr), Ok(min)) = (hr.parse::<u16>(), min.parse::<u16>()) {
                            let now = windows::Win32::System::SystemInformation::GetLocalTime();
                            let delta = (now.wHour as i32 - hr as i32) * 60 + now.wMinute as i32 - min as i32;
                            b += &format!(" · {delta:+} мин");
                        }
                    }
                }

                self.d
                    .actual
                    .push(format!("{} · {}", ui::time(self.d.started.map_or(0., |t| t.elapsed().as_secs_f64())), b))
            }
            154 => self.info(&format!(
                "Прошло {}\n{}\n{}\n{}",
                ui::time(self.d.started.map_or(0., |t| t.elapsed().as_secs_f64())),
                self.remaining(),h["extras"]["blocks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|b| format!("{}  {}", b["plan"].as_str().unwrap_or(""), b["name"].as_str().unwrap_or("")))
                    .collect::<Vec<_>>()
                    .join("\n"),
                self.d.actual.join("\n")
            )),
            155 | 1200..=1332 => self.output_menu(if n==155{718}else{n})?,
            1350..=1366 => self.clicker_menu(n)?,
            156 => self.info(&format!(
                "{}\nВложений — {}\nАвтосохранение хранит пути к исходным файлам. Для переноса используйте Ctrl+S.",
                show::home().display(),
                self.d.doc.assets.len()
            )),
            157 => {
                self.d.stats.active = !self.d.stats.active;
                self.d.scroll = 0;
                self.status = if self.d.stats.active {
                    "Монитор производительности включён"
                } else { "Монитор производительности скрыт" }.into();
                self.panel_surfaces();
                repaint(self.main);
            }
            158 => {
                if let Some(path) = save_as(self.main, "csv") {
                    use std::io::Write;
                    let mut f = std::fs::File::create_new(path.with_extension("csv")).map_err(|e| e.to_string())?;
                    f.write_all(self.d.stats.csv().as_bytes()).map_err(|e| e.to_string())?
                }
            }
            159 => {
                if self.visible || self.d.slides.is_some() || self.d.audio.music.is_some() {
                    return Err("Закройте экран зала, остановите музыку и дождитесь импорта".into());
                }
                if self.confirm("Создать полную копию сценария в папке Native и открыть её? Текущие баллы, история и подключения сбросятся.")
                {
                    let dir = show::home().join("Projects");
                    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                    let path = dir.join(format!("{}.kadr", id()));
                    let doc = self.d.doc.snapshot(&self.items);
                    let (tx, rx) = mpsc::channel();
                    self.d.pin = Some(rx);
                    self.status = "Создание локальной копии…".into();
                    std::thread::spawn(move || {
                        let result = doc.save(&path).and_then(|_| show::read(&path)).map(|d| (d, path)).map_err(|e| e.to_string());
                        let _ = tx.send(result);
                    });
                }
            }
            160 => {
                if self.visible || self.d.export.is_some() || self.d.audio.music.is_some() {
                    return Err("Остановите показ, музыку и дождитесь копирования".into());
                }
                if self.confirm("Переоткрыть текущий проект и освободить временные копии? Текущие баллы, отмена и подключения сбросятся.")
                {
                    let doc = self.d.doc.snapshot(&self.items).reopen().map_err(|e| e.to_string())?;
                    self.switch(doc);
                }
            }
            199..=399 => {
                cue()?;
                let b = if n == 199 { json!("") } else { h["extras"]["blocks"][n - 200]["id"].clone() };
                let batch=self.d.ctrl.chosen(&self.items[i]);
                let (a,e)=self.span(i);
                let ids:Vec<_>=(0..self.items.len()).filter(|k| if batch{self.d.ctrl.chosen(&self.items[*k])}else{(a..e).contains(k)}).collect();
                self.checkpoint();
                for k in ids{Arc::make_mut(&mut self.items[k]).raw["block"]=b.clone();}
                self.arrange(self.items.get(i).cloned())
            }
            400..=411 => self.ask(n, "Изменение баллов", "+1"),
            420..=431 => self.ask(n, "Цвет команды", "#4673cc"),
            440..=451 | 500..=511 => {
                if let Some(file) = files(self.main).first() {
                    if n < 500
                        && (file.metadata().map_err(|e| e.to_string())?.len() > 2097152
                            || !matches!(
                                file.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str(),
                                "png" | "jpg" | "jpeg"
                            ))
                    {
                        return Err("Нужен PNG или JPEG до 2 МБ".into());
                    }
                    if n >= 500 && !is_audio(file) {
                        return Err("Выберите аудиофайл".into());
                    }
                    self.checkpoint();
                    let b = self.d.doc.file(file).map_err(|e| e.to_string())?;
                    if n < 500 {
                        self.style(n - 440, "logo", b);
                        self.logos()
                    } else {
                        self.d.doc.header["pads"][n - 500] = b
                    }
                }
            }
            460..=471 => {
                self.checkpoint();
                self.style(n - 460, "logo", Value::Null);
                self.logos()
            }
            520..=531 => {
                self.checkpoint();
                self.d.doc.header["pads"][n - 520] = Value::Null
            }
            1000..=1023 => self.point((n - 1000) / 2, if n % 2 == 0 { -1 } else { 1 }),
            1100..=1111 => self.song(n - 1100, true)?,
            2000..=9999 => self.action(Action::Select(n - 2000)),
            10000..=19999 => self.song(n - 10000, false)?,
            20000..=22999 => {
                let j = n % 1000;
                if j < total {
                    self.checkpoint();
                    let q = self.d.doc.header["queue"].as_array_mut().unwrap();
                    match n / 1000 {
                        20 if j > 0 => q.swap(j, j - 1),
                        21 if j + 1 < total => q.swap(j, j + 1),
                        22 => {
                            q.remove(j);
                        }
                        _ => {}
                    }
                    let new = match n / 1000 {
                        20 if j > 0 && idx == j => idx - 1,
                        20 if idx + 1 == j => j,
                        21 if j + 1 < total && idx == j => idx + 1,
                        21 if idx == j + 1 => j,
                        22 if idx > j => idx - 1,
                        22 if idx == j => {
                            self.d.audio.music = None;
                            idx.min(total.saturating_sub(2))
                        }
                        _ => idx,
                    };
                    self.d.doc.header["idx"] = json!(new)
                }
            }
            _ => {}
        }
        Ok(())
    }
}
pub fn color(s: &str) -> Option<u32> {
    let v = s.strip_prefix('#')?;
    if v.len() != 6 {
        return None;
    }
    u32::from_str_radix(v, 16).ok()
}
fn is_audio(p: &std::path::Path) -> bool {
    matches!(
        p.extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
            .as_str(),
        "mp3" | "wav" | "m4a" | "ogg" | "flac" | "aac"
    )
}

impl App {
    pub unsafe fn start_load(&mut self, mut paths: Vec<PathBuf>) {
        let dir = show::home();
        let explicit = paths.len() == 1
            && paths[0]
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("kadr"));
        if !paths.is_empty() && !explicit {
            self.load(paths);
            return;
        }
        if explicit {
            self.status = "Открываю сценарий…".into();
        }
        let (tx, rx) = mpsc::channel();
        self.d.ctrl.opening = paths.first().cloned();
        self.d.startup = Some(rx);
        let hwnd = self.main.0 as usize;
        repaint(self.main);
        std::thread::spawn(move || {
            let result = if let Some(file) = paths.pop() {
                show::read(&file).ok().map(|p| (p, ""))
            } else {
                [
                    ("auto.json", "автосохранение"),
                    ("backup.json", "резервную копию"),
                ]
                .into_iter()
                .find_map(|(name, label)| {
                    show::Project::recover(&dir.join(name))
                        .ok()
                        .map(|p| (p, label))
                })
            };
            if tx.send(result).is_ok() {
                let _ = PostMessageW(HWND(hwnd as _), WM_APP + 31, WPARAM(0), LPARAM(0));
            }
        });
    }
    pub(crate) unsafe fn finish_load(&mut self) {
        if self.d.edit.is_some() || self.d.popup.is_some() || self.d.tools || self.d.qr {
            return;
        }
        let Some(rx) = &self.d.startup else { return };
        let result = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            other => other.ok().flatten(),
        };
        self.d.startup = None;
        if !self.items.is_empty()
            || self.d.dirty.is_some()
            || self.d.locked
            || self.d.phone.is_some()
            || self.d.timer
            || self.d.board
            || self.d.hold
            || self.d.cast.is_some()
            || self.d.screen
            || self.d.pin.is_some()
            || self.d.slides.is_some()
        {
            return;
        }
        if let Some((p, kind)) = result {
            if kind.is_empty()
                || (kind == "автосохранение" && self.crashed())
                || self.confirm(&format!(
                    "Открыть {kind} Native?\nМатериалов — {}\nТреков — {}",
                    p.list.len(),
                    p.header["queue"].as_array().map_or(0, Vec::len)
                ))
            {
                if kind.is_empty() {
                    if let Some(file) = self.d.ctrl.opening.take() {
                        self.remember(&file);
                    }
                }
                let welcome = self.live.clone();
                self.switch(p);
                if self.visible {
                    self.live = welcome;
                    repaint(self.stage);
                }
                if !kind.is_empty() {
                    self.d.dirty = None;
                    if kind == "автосохранение" {
                        self.recover_runtime();
                    }
                }
                self.surfaces();
            }
        } else if self.status == "Открываю сценарий…" {
            self.status = "Не удалось открыть сценарий".into();
        }
        repaint(self.main);
    }
    fn save_options(&self) {
        let _ = control::store("options.json",&json!([
                self.d.direct,
                self.d.advance,
                self.d.display,
                self.d.no_preload,
                self.d.follow_audio
            ]));
    }
    pub fn restore_options(&mut self) {
        if let Ok(data) = std::fs::read(show::home().join("options.json")) {
            if let Ok(v) = serde_json::from_slice::<Value>(&data) {
                self.d.direct = v[0] == true;
                self.d.advance = !self.d.direct && v[1] == true;
                self.d.display = v[2].as_u64().unwrap_or(0) as usize;
                self.d.no_preload = v[3] == true;
                self.d.follow_audio = v[4] == true;
            }
        }
    }
    pub unsafe fn move_card(&mut self, from: usize, to: usize) {
        if from >= self.items.len() || to >= self.items.len() {
            return;
        }
        let (a, b) = self.span(from);
        if (a..b).contains(&to) {
            return;
        }
        let (c, e) = self.span(to);
        let block = self.items[to].raw["block"].clone();
        let multi = self.d.ctrl.chosen(&self.items[from]);
        if multi && self.d.ctrl.chosen(&self.items[to]) {
            return;
        }
        let idx = if from < to { e } else { c };
        let selected: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .map(|(i, card)| {
                if multi {
                    self.d.ctrl.chosen(card)
                } else {
                    (a..b).contains(&i)
                }
            })
            .collect();
        let j = selected[..idx].iter().filter(|v| !**v).count();
        self.checkpoint();
        let mut v = vec![];
        let mut flags = selected.into_iter();
        self.items.retain(|card| {
            if flags.next().unwrap_or(false) {
                v.push(card.clone());
                false
            } else {
                true
            }
        });
        for item in &mut v {
            if item.raw["block"] != block {
                Arc::make_mut(item).raw["block"] = block.clone()
            }
        }
        self.items.splice(j..j, v);
        self.select(j);
        self.surfaces();
        repaint(self.main)
    }
    pub fn span(&self, i: usize) -> (usize, usize) {
        let mut a = i;
        let mut b = i + 1;
        let key = &self.items[i].raw["deck"];
        if key.is_string() {
            while a > 0 && self.items[a - 1].raw["deck"] == *key {
                a -= 1
            }
            while b < self.items.len() && self.items[b].raw["deck"] == *key {
                b += 1
            }
        }
        (a, b)
    }
    unsafe fn remind(&mut self) {
        if self
            .d
            .reminder_at
            .is_some_and(|t| t.elapsed().as_secs() > 30)
        {
            self.d.reminder.clear();
            self.d.reminder_at = None;
            repaint(self.main)
        }
        if self.d.started.is_none() {
            return;
        }
        let t = windows::Win32::System::SystemInformation::GetLocalTime();
        let now = t.wHour as i64 * 60 + t.wMinute as i64;
        for b in self.d.doc.header["extras"]["blocks"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let Some(id) = b["id"].as_str() else { continue };
            if self.d.notified.iter().any(|s| s == id) {
                continue;
            }
            let Some((hr, min)) = b["plan"].as_str().and_then(|s| s.split_once(':')) else {
                continue;
            };
            let (Ok(h), Ok(m)) = (hr.parse::<u16>(), min.parse::<u16>()) else {
                continue;
            };
            if h > 23 || m > 59 {
                continue;
            }
            let left = h as i64 * 60 + m as i64 - now;
            if (0..=b["notice"].as_i64().unwrap_or(5)).contains(&left) {
                self.d.reminder = format!(
                    "{} · через {} мин",
                    b["name"].as_str().unwrap_or("Блок"),
                    left
                );
                self.d.notified.push(id.into());
                self.d.reminder_at = Some(Instant::now());
                repaint(self.main)
            }
        }
    }
}
impl App {
    pub unsafe fn verify_desk(&mut self) {
        let before = self.items.len();
        self.d.ctrl.prefs = json!({});
        self.verify_view();
        self.verify_reliability();
        self.d.ctrl.prefs = json!({});
        assert!(menu::marked(&self.d, 738));
        self.command(738);
        assert!(self.d.follow_audio);
        self.command(738);
        assert!(!self.d.follow_audio);
        let direct = self.d.direct;
        self.d.direct = false;
        self.select(0);
        assert!(self.clicker(34) && self.selected == 1);
        assert!(self.clicker(33) && self.selected == 0);
        self.command(1360);
        assert!(self.clicker(66) && self.selected == 0);
        assert!(!self.clicker(34) && self.clicker(66) && self.selected == 1);
        self.command(1351);
        assert!(!self.clicker(66));
        self.command(1351);
        self.command(1352);
        self.d.direct = true;
        self.select(before - 2);
        assert!(self.clicker(34) && self.selected == before - 1 && self.player.is_none());
        self.select(0);
        self.d.direct = direct;
        self.command(1200);
        assert_eq!(self.items.len(), before);
        println!("clicker, learning, video guard, monitor command OK");
        self.input(746, "200").unwrap();
        self.input(747, "40").unwrap();
        self.input(749, "1 2 3 4 5").unwrap();
        self.input(756, "6 7 0 0 0").unwrap();
        assert_eq!(self.d.ctrl.prefs["keys"][6], 7);
        assert_eq!(self.d.ctrl.fade_ms(), 200);
        assert!(self.remaining().contains("40"));
        self.command(749);
        assert_eq!(self.d.form.fields.len(), 5);
        self.finish(true);
        assert_eq!(self.d.ctrl.prefs["keys"][1], 2);
        self.command(744);
        assert!(self.d.ctrl.rehearsal);
        self.select(0);
        self.take().unwrap();
        self.select(1);
        self.take().unwrap();
        assert!(self.d.ctrl.fade.is_some());
        self.command(744);
        assert!(!self.d.ctrl.rehearsal);
        self.input(746, "0").unwrap();
        self.restore_data(
            &json!({"scores":[3,2,0,0,0,0,0,0,0,0,0,0],"timer":true,"left":35,"pos":[before-1,4]}),
        );
        assert!(
            self.d.ctrl.resume.is_some()
                && self.d.scores[0] == 3
                && self.d.seconds() == 35
                && self.player.is_none()
        );
        self.d.ctrl.resume = None;
        self.d.scores = [0; 12];
        self.black();
        self.select(0);
        self.multi(1, false);
        let originals = self.items.clone();
        self.move_card(0, 3);
        assert!(
            Arc::ptr_eq(&self.items[2], &originals[0])
                && Arc::ptr_eq(&self.items[3], &originals[1])
        );
        self.command(29);
        self.select(0);
        self.multi(1, false);
        self.batch(740).unwrap();
        self.batch(741).unwrap();
        assert_eq!(self.items.len(), before + 2);
        self.command(29);
        assert_eq!(self.items.len(), before);
        self.select(0);
        self.batch(752).unwrap();
        assert_eq!(self.items[0].raw["kadrColor"], "#4fa7ff");
        self.command(29);
        let report = self.d.doc.snapshot(&self.items).inspect();
        println!("{}", report);
        assert!(report.contains("проблем — 0"));
        println!("recovery, batch copy, fade, rehearsal OK");
        self.command(13);
        self.select(0);
        self.action(Action::Take);
        assert_eq!(self.selected, 1);
        self.command(13);
        self.command(12);
        self.action(Action::Select(2));
        assert!(Arc::ptr_eq(self.live.as_ref().unwrap(), &self.items[2]));
        self.action(Action::Select(before - 1));
        assert!(self.player.is_none());
        self.command(12);
        self.select(0);
        self.command(22);
        assert_eq!(self.items.len(), before + 1);
        self.command(29);
        assert_eq!(self.items.len(), before);
        self.input(21, "Репетиция").unwrap();
        self.input(31, "Раунд, 45, 1, 0").unwrap();
        self.command(32);
        assert!(self.d.timer && self.d.audio.manual && self.d.seconds() == 45);
        self.command(41);
        assert!(self.d.deadline.is_none());
        self.command(42);
        self.input(61, "Раз, Два, Три").unwrap();
        self.command(1001);
        self.command(1003);
        self.command(62);
        assert_eq!(&self.d.scores[..3], &[1, 0, 0]);
        self.command(60);
        assert!(self.d.board);
        self.command(60);
        self.command(5);
        assert!(self.d.hold);
        self.command(40);
        assert!(self.d.timer && self.d.hold && self.d.timer_hw != self.d.overlay);
        self.command(42);
        assert!(self.d.hold && !self.d.timer);
        self.command(5);
        let card = ui::postcard(&self.items[0]).unwrap();
        assert!(card.starts_with("data:image/jpeg;base64,/9j/"));
        self.command(141);
        let mut source = (*self.items.last().unwrap().as_ref()).clone();
        source.raw["sourceCue"]["value"] = json!("PRIVATE_WINDOW");
        source.notes = "SECRET".into();
        self.items[self.selected] = Arc::new(source);
        self.d.phone = Some(phone::Phone::bind("127.0.0.1".parse().unwrap()).unwrap());
        if let Some(mut file) = std::env::var_os("KADR_TEST_SNAPSHOT") {
            file.push(".qr-small.png");
            self.d.qr = true;
            ui::snapshot(self, &file);
            assert!(self
                .hits
                .iter()
                .any(|(_, act)| matches!(act, Action::Cmd(135))));
            self.command(135);
            let menu = self.d.menu_pending.take().unwrap();
            assert!(GetMenuItemCount(menu) > 0);
            let _ = DestroyMenu(menu);
            // A second adapter must never be treated as a timer preset.
            self.d.addresses = vec![std::net::Ipv4Addr::LOCALHOST; 2];
            self.command(23001);
            assert!(self.d.edit.is_some() && !self.d.timer);
            self.finish(false);
            self.d.qr = false;
        }
        self.d.notes = true;
        self.sync_phone();
        let data = format!("{:?}", self.d.phone.as_ref().unwrap().data.lock().unwrap());
        assert!(!data.contains("PRIVATE_WINDOW") && !data.contains("SECRET"));
        self.verify_remote_actions();
        self.d.helper = true;
        self.sync_phone();
        let data = format!("{:?}", self.d.phone.as_ref().unwrap().data.lock().unwrap());
        assert!(!data.contains("items") && !data.contains("cards"));
        {
            let view = self.d.phone.as_ref().unwrap().data.lock().unwrap();
            assert_eq!(view.preview, "{}");
            assert_eq!(view.catalog, "{}");
        }
        self.d.helper = false;
        self.sync_phone();
        self.sync_phone();
        {
            let view = self.d.phone.as_ref().unwrap().data.lock().unwrap();
            assert!(view.catalog.contains("rows") && view.preview.contains("rows"));
            assert!(!view.preview.contains("PRIVATE_WINDOW") && !view.catalog.contains("SECRET"));
        }
        self.command(131);

        assert!(self.take().is_err());
        assert!(ui::postcard(self.items.last().unwrap()).is_none());
        self.command(29);
        self.command(35);
        self.command(31);
        assert_eq!(self.d.form.fields.len(), 5);
        self.finish(true);
        assert!(self.d.edit.is_none());
        self.command(86);
        self.finish(true);
        assert!(self.d.edit.is_none());
        self.command(200);
        let original = self
            .items
            .iter()
            .map(|c| c.title.clone())
            .collect::<Vec<_>>();
        let blocks = self.d.doc.header["extras"]["blocks"].clone();
        for index in [0, 1] {
            self.context(Some(Action::Group(index)));
            let menu = self.d.menu_pending.take().unwrap();
            let mut view = popup::Popup::new(
                menu,
                None,
                POINT { x: 165, y: 210 },
                ui::rect(0, 0, 940, 660),
            )
            .unwrap();
            assert!(view.hover(201, 307));
            assert_eq!(view.click(201, 307), Some(732));
            self.d.popup = Some(view);
            if index == 0 {
                if let Some(mut f) = std::env::var_os("KADR_TEST_SNAPSHOT") {
                    f.push(".delete.png");
                    ui::snapshot(self, &f);
                }
            }
            self.popup_result(732);
            assert_eq!(
                self.items
                    .iter()
                    .map(|c| c.title.clone())
                    .collect::<Vec<_>>(),
                original
            );
            assert_eq!(
                self.d.doc.header["extras"]["blocks"]
                    .as_array()
                    .unwrap()
                    .len()
                    + 1,
                blocks.as_array().unwrap().len()
            );
            assert!(!self
                .items
                .iter()
                .any(|c| c.raw["block"] == blocks[index]["id"]));
            self.command(29);
            assert_eq!(self.d.doc.header["extras"]["blocks"], blocks);
        }
        for hit in [
            Some(Action::Select(0)),
            Some(Action::Select(before - 1)),
            Some(Action::Cmd(1001)),
            Some(Action::Cmd(10000)),
            None,
        ] {
            self.context(hit);
            let mut view = popup::Popup::new(
                self.d.menu_pending.take().unwrap(),
                None,
                POINT { x: 928, y: 645 },
                ui::rect(0, 0, 940, 660),
            )
            .unwrap();
            let r = view.panes[0].area;
            assert!(r.right <= 940 && r.bottom <= 660);
            if matches!(hit, Some(Action::Select(0))) {
                let pos = view.panes[0]
                    .entries
                    .iter()
                    .position(|e| !e.sub.is_empty())
                    .unwrap();
                view.hover(r.left + 35, r.top + 20 + 38 * pos as i32);
                assert_eq!(view.panes.len(), 2);
                let child = view.panes[1].area;
                view.hover(child.left + 22, child.top + 60);
                assert_eq!(view.click(child.left + 22, child.top + 60), Some(200));
                self.d.popup = Some(view);
                if let Some(mut f) = std::env::var_os("KADR_TEST_SNAPSHOT") {
                    f.push(".card-small.png");
                    ui::snapshot(self, &f);
                }
                self.popup_result(0);
            }
        }
        println!("context menus, group removal and undo OK");
        self.command(716);
        assert_eq!(self.d.names().len(), 4);
        self.command(29);
        assert_eq!(self.d.names().len(), 3);
        self.command(727);
        assert_eq!(self.d.tab, 2);
        self.command(725);
        self.command(709);
        self.command(29);

        if let Some(path) = std::env::var_os("KADR_TEST_SNAPSHOT") {
            let mut file = path;
            file.push(".groups.png");
            ui::snapshot(self, &file);
            for (name, tools, scroll, tab) in [
                ("menu.png", true, 0, 0),
                ("bottom.png", false, self.d.max_scroll, 1),
                ("small.png", false, 0, 0),
                ("low-small.png", false, 420, 2),
            ] {
                self.d.tools = tools;
                if tools {
                    self.d.flyout.hover(231, 195);
                    self.d.flyout.hover(500, 195 + 2 * 38);
                    assert_eq!(self.d.flyout.selected(), Some(63));
                }
                self.d.scroll = scroll;
                self.d.tab = tab;
                let mut f = file.clone();
                f.push(name);
                ui::snapshot(self, &f);
            }
            self.d.tab = 0;
            self.d.scroll = 0;
        }
        self.action(Action::Group(0));
        assert!(self.d.folded.contains(&0));
        self.action(Action::Group(0));
        if let Some(wav) = std::env::var_os("KADR_TEST_WAV") {
            let b = self.d.doc.file(&PathBuf::from(wav)).unwrap();
            self.d.doc.header["queue"] = json!([b]);
            self.d.doc.header["pads"][0] = b;
            self.song(0, false).unwrap();
            self.song(0, true).unwrap();
            self.command(84);
            self.command(94);
        }

        if let Some(path) = std::env::var_os("KADR_TEST_EXPORT") {
            let file = PathBuf::from(path);
            let p = self.d.doc.snapshot(&self.items);
            p.save(&file).unwrap();
            let restored = show::read(&file).unwrap();
            let verified = restored.inspect();
            assert!(verified.contains("проблем — 0"), "{verified}");
            assert_eq!(restored.list.len(), before);
            assert_eq!(restored.list[0].notes, "Репетиция");
            assert_eq!(restored.header["extraTeams"][0], "Три");
        }
        println!("extended OK, jpeg={} bytes", card.len());
    }
}
#[derive(Copy, Clone)]
pub enum Row {
    Group(usize),
    Card(usize),
}
impl App {
    pub fn rows_for_view(&self) -> Vec<Row> {
        let mut rows = Vec::with_capacity(self.items.len());
        let groups = self.d.doc.header["extras"]["blocks"].as_array();
        let mut by_id = std::collections::HashMap::new();
        if let Some(groups) = groups {
            for (k, b) in groups.iter().enumerate() {
                if let Some(id) = b["id"].as_str() {
                    by_id.entry(id).or_insert(k);
                }
            }
        }
        let mut occupied = vec![false; groups.map_or(0, Vec::len)];
        let mut previous = None;
        for (i, c) in self.items.iter().enumerate() {
            let g = c.raw["block"]
                .as_str()
                .and_then(|id| by_id.get(id))
                .copied();
            if let Some(k) = g {
                occupied[k] = true;
                if g != previous {
                    rows.push(Row::Group(k))
                }
                previous = g;
                if self.d.folded.contains(&k) {
                    continue;
                }
            } else {
                previous = None
            }
            if i > 0 && c.raw["deck"].is_string() && self.items[i - 1].raw["deck"] == c.raw["deck"]
            {
                continue;
            }
            rows.push(Row::Card(i))
        }
        if let Some(groups) = groups {
            for i in 0..groups.len() {
                if !occupied[i] {
                    rows.push(Row::Group(i))
                }
            }
        }
        rows
    }
    pub unsafe fn arrange(&mut self, focus: Option<Arc<Cue>>) {
        let blocks = self.d.doc.header["extras"]["blocks"].as_array();
        self.items.sort_by_key(|c| {
            blocks
                .and_then(|b| b.iter().position(|x| x["id"] == c.raw["block"]))
                .unwrap_or(usize::MAX)
        });
        if let Some(i) = self
            .items
            .iter()
            .position(|c| focus.as_ref().is_some_and(|x| Arc::ptr_eq(c, x)))
        {
            self.select(i)
        }
    }
    pub unsafe fn drag_end(&mut self, act: Action) {
        let src = self.d.drag.take();
        if self.d.pin.is_some() {
            return;
        }
        if !self.d.locked {
            match (src, act) {
                (Some(Action::Select(i)), Action::Select(j)) if i != j => {
                    self.move_card(i, j);
                    return;
                }
                (Some(Action::Select(i)), Action::Group(k)) => {
                    self.selected = i;
                    self.command(200 + k);
                    return;
                }
                (Some(Action::Group(i)), Action::Group(j)) if i != j => {
                    self.checkpoint();
                    let focus = self.items.get(self.selected).cloned();
                    if let Some(v) = self.d.doc.header["extras"]["blocks"].as_array_mut() {
                        if i < v.len() && j < v.len() {
                            let x = v.remove(i);
                            v.insert(j, x)
                        }
                    }
                    self.d.folded.clear();
                    self.arrange(focus);
                    repaint(self.main);
                    return;
                }
                _ => {}
            }
        }
        self.action(act)
    }
}
impl App {
    fn set_names(&mut self, names: Vec<String>) {
        self.d.doc.header["teams"] = json!(&names[..2]);
        self.d.doc.header["extraTeams"] = json!(&names[2..]);
        self.changed()
    }
    unsafe fn list_menu(&mut self, rows: &[(usize, &str)]) {
        let m = CreatePopupMenu().unwrap();
        for &(k, v) in rows {
            add(m, k, v, false)
        }
        self.d.menu_pending = Some(m)
    }
    fn remove_group(&mut self, k: usize) -> Result<(), String> {
        let key = self.d.doc.header["extras"]["blocks"][k]["id"]
            .as_str()
            .ok_or("Группа недоступна")?
            .to_owned();
        self.checkpoint();
        self.d.doc.header["extras"]["blocks"]
            .as_array_mut()
            .unwrap()
            .remove(k);
        for c in &mut self.items {
            if c.raw["block"] == key {
                Arc::make_mut(c).raw["block"] = json!("");
            }
        }
        self.d.folded.retain_mut(|v| {
            if *v == k {
                false
            } else {
                if *v > k {
                    *v -= 1;
                }
                true
            }
        });
        self.d.notified.retain(|v| *v != key);
        self.d.reminder.clear();
        self.status = "Группа удалена · материалы сохранены · Ctrl+Z для отмены".into();
        Ok(())
    }
    pub unsafe fn context(&mut self, hit: Option<Action>) {
        match hit {
            Some(Action::Select(i)) => {
                let Some(c) = self.items.get(i) else { return };
                let m = CreatePopupMenu().unwrap();
                add(m, 1, "В эфир", false);
                if !self.d.locked {
                    add(m, 1400, "В избранное", c.raw["kadrFavorite"] == true);
                }
                add(
                    m,
                    16,
                    "Отметить показ",
                    self.d.marks.iter().any(|a| Arc::ptr_eq(a, c)),
                );
                if c.kind == Kind::Video {
                    add(m, 9, "Предпросмотр видео", self.d.preview_player.is_some());
                    let perf = CreatePopupMenu().unwrap();
                    add(perf, 734, "Готовить следующий ролик", !self.d.no_preload);
                    add(perf, 157, "Монитор производительности", self.d.stats.active);
                    add(perf, 158, "Выгрузить CSV", false);
                    let _ = AppendMenuW(m, MF_POPUP, perf.0 as usize, w!("Производительность"));
                }
                if c.raw["sourceCue"].is_object() {
                    if c.raw["sourceCue"]["kind"] == "site" {
                        add(m, 142, "Открыть сайт", false);
                        if !self.d.locked {
                            add(m, 146, "Изменить источник", false)
                        }
                    }
                    add(m, 143, "Подготовить окно", false)
                }
                if !self.d.locked {
                    for (n, t) in [(20, "Переименовать"), (21, "Заметки"), (22, "Дублировать")]
                    {
                        add(m, n, t, false)
                    }
                    let g = sub(m, "Переместить в группу", &[(199, "Без группы")]);
                    for (k, b) in self.d.doc.header["extras"]["blocks"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .take(200)
                        .enumerate()
                    {
                        add(
                            g,
                            200 + k,
                            b["name"].as_str().unwrap_or("Группа"),
                            c.raw["block"] == b["id"],
                        )
                    }
                    sub(
                        m,
                        "Выделение и цвет",
                        &[
                            (740, "Копировать · Ctrl+C"),
                            (741, "Вставить · Ctrl+V"),
                            (742, "Удалить выделение"),
                            (750, "Без метки"),
                            (751, "Янтарный"),
                            (752, "Голубой"),
                            (753, "Зелёный"),
                            (754, "Красный"),
                            (755, "Фиолетовый"),
                        ],
                    );
                    if c.kind == Kind::Video {
                        add(m, 27, "Параметры видео", false);
                        add(m, 28, "Действие после ролика", false)
                    }
                    if matches!(c.kind, Kind::Image | Kind::Text) {
                        add(m, 31, "Режиссёрская команда", false)
                    }
                    if c.kind != Kind::Unsupported {
                        add(m, 26, "Заставка паузы", false)
                    }
                    add(m, 25, "Удалить", false)
                }
                self.d.ctrl.view.menu(m);
                self.d.menu_pending = Some(m)
            }
            Some(Action::Group(k)) if !self.d.locked => {
                self.d.group_target = Some(k);
                self.list_menu(&[
                    (731, "Изменить группу"),
                    (30, "Новая группа"),
                    (732, "Удалить группу"),
                ])
            }
            Some(Action::Cmd(n)) if matches!(n,800..=811|820..=831|1000..=1023) => {
                let i = if n >= 1000 {
                    (n - 1000) / 2
                } else if n >= 820 {
                    n - 820
                } else {
                    n - 800
                };
                self.list_menu(&[
                    (1001 + i * 2, "+1"),
                    (1000 + i * 2, "−1"),
                    (400 + i, "Поправка"),
                    (420 + i, "Цвет команды"),
                    (440 + i, "Логотип"),
                    (460 + i, "Снять логотип"),
                    (715, "Табло и раунды"),
                ])
            }
            Some(Action::Cmd(n)) if (10000..11000).contains(&n) => {
                let i = n - 10000;
                self.list_menu(&[
                    (n, "Играть"),
                    (20000 + i, "Выше"),
                    (21000 + i, "Ниже"),
                    (22000 + i, "Удалить"),
                ])
            }
            _ => self.menu(),
        }
    }
    pub unsafe fn slide_value(&mut self, r: RECT, k: usize, x: i32, y: i32) {
        let v = ((x - r.left) as f32 / (r.right - r.left).max(1) as f32).clamp(0., 1.);
        match k {
            7..=9 => self.resize_view(k, x, y),
            0 => {
                if let (Some(p), Some(c)) = (&mut self.player, &self.live) {
                    let end = if c.end > c.start {
                        c.end.min(p.duration())
                    } else {
                        p.duration()
                    };
                    let _ = p.seek((v as f64 * p.duration()).min(end - 0.1).max(c.start));
                }
            }
            1 => {
                let size = 3 + (v * 13.).round() as u64;
                if self.d.doc.header["timerLayout"]["size"] == size {
                    return;
                }
                self.d.doc.header["timerLayout"]["size"] = json!(size);
                self.changed();
                self.surfaces()
            }
            2 => self.d.audio.gain = v,
            3 => {
                if let Some(p) = &mut self.d.audio.music {
                    let _ = p.seek(v as f64 * p.duration());
                }
            }
            4 => self.d.audio.threshold = 1000. * 10.0_f32.powf((-65. + 57. * v) / 20.),
            5 => self.d.audio.low = v,
            6 => {
                self.d.scroll = (((y - r.top) as f32 / (r.bottom - r.top).max(1) as f32)
                    .clamp(0., 1.)
                    * self.d.max_scroll as f32) as i32;
                self.panel_surfaces()
            }
            _ => {}
        }
        repaint(self.main);
    }
    unsafe fn panel_command(&mut self, n: usize) -> Result<(), String> {
        let i = self.selected;
        let h = &self.d.doc.header;
        if self.d.locked && matches!(n, 701 | 731 | 732 | 722 | 735..=737) {
            return Ok(());
        }
        match n {
            740..=742 | 750..=755 => self.batch(n)?,
            744 => {
                if self.visible || self.d.ctrl.disconnected {
                    self.action(Action::Stage);
                    if self.visible || self.d.ctrl.disconnected {return Ok(())}
                }
                self.d.ctrl.disconnected = false;
                self.d.ctrl.rehearsal = !self.d.ctrl.rehearsal;
                self.status = if self.d.ctrl.rehearsal {
                    "Репетиция · экран зала отключён"
                } else {
                    "Репетиция завершена · зал закрыт"
                }
                .into();
            }
            745 if !self.d.locked => {
                let m = CreatePopupMenu().map_err(|e| e.to_string())?;
                let mut count = 0;
                for (i, path) in self.d.ctrl.prefs["recent"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(8)
                    .enumerate()
                {
                    if let Some(p) = path.as_str() {
                        add(
                            m,
                            770 + i,
                            &format!(
                                "{} · {}",
                                i + 1,
                                PathBuf::from(p)
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                            ),
                            false,
                        );
                        count += 1;
                    }
                }
                if count == 0 {
                    let _ = DestroyMenu(m);
                    return Err("История пока пуста".into());
                }
                self.d.menu_pending = Some(m);
            }
            770..=777 if !self.d.locked => {
                if let Some(path) = self.d.ctrl.prefs["recent"][n - 770].as_str() {
                    self.import(vec![PathBuf::from(path)]);
                }
            }
            746 => self.ask(
                n,
                "Переход слайдов · 0–3000 мс",
                &self.d.ctrl.fade_ms().to_string(),
            ),
            747 => self.ask(
                n,
                "Длительность мероприятия · минут",
                &self.d.ctrl.prefs["minutes"]
                    .as_u64()
                    .unwrap_or(0)
                    .to_string(),
            ),
            748 => self.list_menu(&[(749, "F1 – F5"), (756, "F6, F7, F9 – F11")]),
            749 | 756 => self.ask(n, "Горячие клавиши", ""),
            700 => {
                if self.d.locked {
                    self.list_menu(&[
                        (1401, "Избранное"),
                        (15, "Поиск по сценарию"),
                        (39, "Сбросить отметки показа"),
                        (55, "Вернуться к подготовке"),
                    ])
                } else {
                    self.list_menu(&[
                        (30, "Новая группа"),
                        (14, "Текстовый слайд"),
                        (741, "Вставить · Ctrl+V"),
                        (1401, "Избранное"),
                        (745, "Недавние сценарии"),
                        (15, "Поиск по сценарию · Ctrl+F"),
                        (29, "Отменить · Ctrl+Z"),
                        (39, "Сбросить отметки показа"),
                        (17, "Автосохранение"),
                        (18, "Резервная копия"),
                        (19, "Новый проект"),
                        (724, "Все действия"),
                    ])
                }
            }
            701 => self.list_menu(&[(140, "Браузер · сайт по адресу"), (141, "Окно приложения")]),
            702 => {
                if let Some(path) = files(self.main).into_iter().find(|p| {
                    p.extension()
                        .is_some_and(|v| v.eq_ignore_ascii_case("kadr"))
                }) {
                    self.import(vec![path])
                }
            }
            703 => self.list_menu(&[
                (140, "Добавить сайт"),
                (141, "Добавить окно"),
                (142, "Открыть сайт"),
                (143, "Подготовить окно карточки"),
                (733, "Показать окно без сохранения"),
                (144, "Весь экран"),
                (145, "Остановить захват"),
            ]),
            704 => {
                if self
                    .items
                    .get(i)
                    .is_some_and(|c| c.raw["sourceCue"]["kind"] == "site")
                {
                    self.list_menu(&[(142, "Открыть сайт"), (143, "Подготовить окно")])
                } else {
                    self.command(143)
                }
            }
            705..=707 if i < self.items.len() => {
                let (a, b) = self.span(i);
                match n {
                    705 if i > a => self.choose(i - 1),
                    707 if i + 1 < b => self.choose(i + 1),
                    706 => {
                        let m = CreatePopupMenu().unwrap();
                        for j in a..b {
                            add(
                                m,
                                70000 + j,
                                &format!("Слайд {} из {}", j - a + 1, b - a),
                                i == j,
                            )
                        }
                        self.d.menu_pending = Some(m)
                    }
                    _ => {}
                }
            }
            708 => {
                if let Some(path) = files(self.main).first() {
                    self.checkpoint();
                    let cue = self.d.doc.add(path).map_err(|e| e.to_string())?;
                    self.d.doc.header["breakFile"] = cue.raw.clone();
                    self.d.poster = None
                }
            }
            709 => {
                self.checkpoint();
                self.d.doc.header["breakFile"] =
                    json!({"name":"Перерыв","sub":"СКОРО ПРОДОЛЖИМ","dark":true});
                self.d.poster = None
            }
            710 | 711 if !self.d.timer => {
                let secs = h["timerDuration"].as_u64().unwrap_or(60);
                self.ask(
                    n,
                    if n == 710 {
                        "Минуты · 0–599"
                    } else {
                        "Секунды · 0–59"
                    },
                    &if n == 710 { secs / 60 } else { secs % 60 }.to_string(),
                )
            }
            712 => {
                if self.d.deadline.is_none() && self.d.timer && self.d.left > 0 {
                    self.command(41)
                } else if self.d.seconds() == 0 && h["timerDuration"] != 0 {
                    self.command(40)
                }
            }
            713 if self.d.deadline.is_some() => self.command(41),
            714 => {
                let m = CreatePopupMenu().unwrap();
                for (j, t) in ui::POSITIONS.iter().enumerate() {
                    add(m, 45 + j, t, h["timerLayout"]["place"] == j)
                }
                self.d.menu_pending = Some(m)
            }
            715 | 719..=723 => {
                let m = CreatePopupMenu().map_err(|e| e.to_string())?;
                for &(id, label) in menu::children(n) {
                    add(m, id, label, menu::marked(&self.d, id))
                }
                self.d.menu_pending = Some(m)
            }
            716 => {
                let mut names = self.d.names();
                if names.len() >= 12 {
                    return Err("До 12 команд".into());
                }
                self.checkpoint();
                self.d.scores[names.len()] = 0;
                names.push(format!("Команда {}", names.len() + 1));
                self.set_names(names);
                self.d.history.clear();
                self.d.scroll += 47
            }
            717 => {
                if self.confirm("Обнулить все результаты?") {
                    self.d.history.push(self.d.scores);
                    self.d.scores = [0; 12]
                }
            }
            718 => self.output_menu(n)?,
            724 => self.menu(),
            725..=727 => self.d.tab = n - 725,
            728 => self.list_menu(&[
                (735, "По очереди"),
                (736, "Повтор трека"),
                (737, "Повтор списка"),
            ]),
            729 => self.d.bindings = !self.d.bindings,
            730 => {
                let m = CreatePopupMenu().unwrap();
                for (j, k) in "1234567890-=".chars().enumerate() {
                    add(m, 780 + j, &format!("Alt + {k}"), j == self.d.binding)
                }
                self.d.menu_pending = Some(m)
            }
            731 | 732 => {
                let k = self.d.group_target.take().ok_or("Выберите группу")?;
                let b = &h["extras"]["blocks"][k];
                if n == 731 {
                    self.d.group_target = Some(k);
                    self.ask(
                        733,
                        "Группа, ЧЧ:ММ, напомнить за мин, цвет",
                        &format!(
                            "{}, {}, {}, {}",
                            b["name"].as_str().unwrap_or(""),
                            b["plan"].as_str().unwrap_or(""),
                            b["notice"].as_u64().unwrap_or(5),
                            b["color"].as_str().unwrap_or("#4673cc")
                        ),
                    )
                } else {
                    self.remove_group(k)?;
                }
            }
            733 => {
                stage::pick(self, true);
            }
            738 => {
                self.d.follow_audio = !self.d.follow_audio;
                self.preparing = None;
                self.warm_failed = Default::default();
                self.status = if self.d.follow_audio {
                    "Следующее видео · системный выбор звука"
                } else {
                    "Следующее видео · фиксированный аудиовыход"
                }
                .into();
                if !self.test {
                    self.save_options()
                }
            }
            734 => {
                self.d.no_preload = !self.d.no_preload;
                if self.d.no_preload {
                    self.preparing = None;
                }
                if !self.test {
                    self.save_options();
                }
            }
            735..=737 => {
                self.d.doc.header["repeat"] = json!((["off", "one", "all"][n - 735]));
                self.changed()
            }
            780..=791 => self.d.binding = n - 780,
            800..=811 => {
                if let Some(name) = self.d.names().get(n - 800) {
                    self.ask(n, "Название команды", name)
                }
            }
            820..=831 => {
                let j = n - 820;
                let mut names = self.d.names();
                if names.len() <= 2 || j >= names.len() {
                    return Err("Нужно минимум две команды".into());
                }
                if self.confirm("Удалить команду и её очки?") {
                    self.checkpoint();
                    names.remove(j);
                    self.d.scores[j..].rotate_left(1);
                    self.d.scores[11] = 0;
                    self.d.history.clear();
                    if let Some(styles) = self.d.doc.header["extras"]["scoreStyle"].as_array_mut() {
                        if j < styles.len() {
                            styles.remove(j);
                        }
                    }
                    self.set_names(names);
                    self.logos()
                }
            }
            70000.. => self.choose(n - 70000),
            _ => {}
        }
        Ok(())
    }
}
