use super::*;
use std::io::Write;
use windows::Win32::System::Power::*;
#[derive(Default)]
pub struct Control {
    pub view: view::View,
    pub retiring: Option<Video>,
    pub opening: Option<PathBuf>,
    pub prefs: Value,
    pub extra: Vec<HMONITOR>,
    pub outputs: Vec<outputs::Output>,
    pub learning: Option<usize>,
    pub selection: Vec<Arc<Cue>>,
    pub clipboard: Option<show::Project>,
    pub rehearsal: bool,
    pub resume: Option<(Arc<Cue>, f64)>,
    pub check: Option<mpsc::Receiver<String>>,
    pub update: Option<mpsc::Receiver<String>>,
    pub route: Vec<String>,
    pub missing: usize,
    pub disconnected: bool,
    pub display_change: Option<Instant>,
    powered: bool,
    last: Option<Instant>,
    pub saved: Value,
    pub offset: i32,
    pub scroll: i32,
    pub step: i32,
    pub hover: Option<usize>,
    pub fade: Option<Instant>,
    pub prior: Option<(Arc<Cue>, Option<Rc<Image>>)>,
    pub graphics: crate::graphics::Canvas,
}
fn read(name: &str) -> Value {
    std::fs::read(show::home().join(name))
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default()
}
pub(crate) fn store(name: &str, data: &Value) -> bool {
    let home = show::home();
    let _ = std::fs::create_dir_all(&home);
    show::atomic(&home.join(name), true, |file| {
        file.write_all(data.to_string().as_bytes())
    })
    .is_ok()
}
pub fn shortcut(key: usize) -> Option<usize> {
    match key {
        112..=118 => Some(key - 112),
        120..=122 => Some(key - 113),
        _ => None,
    }
}
impl Control {
    pub fn load(&mut self) {
        let p = read("controls.json");
        self.prefs = if p.is_object() { p } else { json!({}) };
    }
    pub fn fade_ms(&self) -> u64 {
        self.prefs["fade"].as_u64().unwrap_or(0).min(3000)
    }
    pub fn chosen(&self, c: &Arc<Cue>) -> bool {
        self.selection.iter().any(|a| Arc::ptr_eq(a, c))
    }
    pub fn power(&mut self, want: bool) {
        if want != self.powered {
            unsafe {
                let state = if want {
                    ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
                } else {
                    ES_CONTINUOUS
                };
                if SetThreadExecutionState(state).0 != 0 {
                    self.powered = want;
                }
            }
        }
    }
}
impl App {
    pub fn remember(&mut self, path: &std::path::Path) {
        if self.test {
            return;
        }
        if !self.d.ctrl.prefs.is_object() {
            self.d.ctrl.prefs = json!({});
        }
        let mut recent = self.d.ctrl.prefs["recent"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let p = json!(path);
        recent.retain(|v| *v != p);
        recent.insert(0, p);
        recent.truncate(8);
        self.d.ctrl.prefs["recent"] = json!(recent);
        store("controls.json", &self.d.ctrl.prefs);
    }
    pub fn runtime_save(&mut self) {
        if self.test
            || self.d.ctrl.rehearsal
            || self.d.dirty.is_some()
            || self.items.is_empty()
            || self.d.ctrl.last.is_some_and(|t| t.elapsed().as_secs() < 2)
        {
            return;
        }
        self.d.ctrl.last = Some(Instant::now());
        let Some(id) = auto_id() else { return };
        let data = self.session_data(id);
        if self.d.ctrl.saved != data {
            if store("session.json", &data) {
                self.d.ctrl.saved = data
            } else {
                self.status =
                    "Не удалось сохранить состояние эфира · проверьте место на диске".into()
            }
        }
    }
    pub fn session_data(&self, id: Value) -> Value {
        let pos = self
            .player
            .as_ref()
            .and_then(|p| {
                self.items
                    .iter()
                    .position(|c| Arc::ptr_eq(c, &p.cue))
                    .map(|i| (i, p.position() as u64))
            })
            .or_else(|| {
                self.d.ctrl.resume.as_ref().and_then(|(c, t)| {
                    self.items
                        .iter()
                        .position(|v| Arc::ptr_eq(v, c))
                        .map(|i| (i, *t as u64))
                })
            });
        let live = self
            .live
            .as_ref()
            .and_then(|v| self.items.iter().position(|c| Arc::ptr_eq(v, c)));
        let marked: std::collections::HashSet<_> = self.d.marks.iter().map(Arc::as_ptr).collect();
        let marks: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, c)| marked.contains(&Arc::as_ptr(c)).then_some(i))
            .collect();
        json!({"auto":id,"pos":pos,"selected":self.selected,"scores":self.d.scores,
            "timer":self.d.timer,"left":self.d.seconds(),"live":live,
            "board":self.d.board,"hold":self.d.hold,"reveal":self.d.reveal,
            "marks":marks,"rounds":self.d.rounds,"history":&self.d.history[self.d.history.len().saturating_sub(100)..],
            "locked":self.d.locked,"visible":self.visible || self.d.ctrl.disconnected})
    }
    pub fn crashed(&self) -> bool {
        if self.test {
            return false;
        }
        session_from(&show::home()).is_some()
    }
    pub unsafe fn recover_runtime(&mut self) {
        if self.test {
            return;
        }
        let Some(v) = session_from(&show::home()) else {
            return;
        };
        self.restore_data(&v);
        self.status = "Сеанс восстановлен · проверьте предпросмотр".into();
        if self.d.ctrl.resume.is_some() {
            self.status = "Восстановлено · «В эфир» продолжит ролик с сохранённой позиции".into()
        }
        if v["visible"]==true && self.visible && self.confirm(
            "Предыдущий сеанс завершился аварийно. Вернуть последний слайд, табло или заставку на экран зала?\nВидео, захват и отсчёт останутся остановленными. При отмене материалы останутся в пульте.") {
            self.restore_stage(&v);
        } else if v["visible"]==true {
            self.d.timer=false;
            if self.d.ctrl.resume.is_none() {
                if let Some(i)=v["live"].as_u64(){self.select(i as usize)}
            }
        }
        self.d.locked = v["locked"] == true;
    }
    pub unsafe fn restore_stage(&mut self, v: &Value) {
        if let Some(card) = v["live"]
            .as_u64()
            .and_then(|i| self.items.get(i as usize))
            .filter(|c| c.raw["sourceCue"].is_null() && matches!(c.kind, Kind::Image | Kind::Text))
        {
            let frame = Image::load(card);
            if card.kind != Kind::Image || frame.is_some() {
                self.live = Some(card.clone());
                self.on_air = frame;
            } else {
                self.status = "Не удалось загрузить последний слайд".into()
            }
        }
        self.d.board = v["board"] == true;
        self.d.hold = !self.d.board && v["hold"] == true;
        if self.d.hold {
            let poster = self.d.doc.poster();
            if poster.kind == Kind::Image {
                self.d.poster = Image::load(&poster)
            }
        }
        self.surfaces();
        repaint(self.stage);
    }
    pub unsafe fn restore_data(&mut self, v: &Value) {
        if let Ok(scores) = serde_json::from_value(v["scores"].clone()) {
            self.d.scores = scores;
        }
        self.d.history = serde_json::from_value(v["history"].clone()).unwrap_or_default();
        self.d.rounds = serde_json::from_value(v["rounds"].clone()).unwrap_or_default();
        self.d.reveal = v["reveal"].as_u64().map(|n| n.min(12) as usize);
        self.d.marks = v["marks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|n| self.items.get(n.as_u64()? as usize).cloned())
            .collect();
        self.d.ctrl.resume = None;
        self.d.left = v["left"].as_u64().unwrap_or(0).min(35999);
        self.d.timer = v["timer"] == true && self.d.left > 0;
        self.d.deadline = None;
        if let Some(i) = v["pos"][0].as_u64() {
            self.select(i as usize);
            if let Some(c) = self.items.get(i as usize).filter(|c| c.kind == Kind::Video) {
                self.d.ctrl.resume = Some((c.clone(), v["pos"][1].as_f64().unwrap_or(0.)));
                self.status =
                    "Восстановлено · «В эфир» продолжит ролик с сохранённой позиции".into();
            }
        } else {
            self.select(v["selected"].as_u64().unwrap_or(0) as usize);
        }
    }
    pub unsafe fn controls_tick(&mut self) {
        if !self.test {
            self.d.ctrl.power(self.visible || self.d.locked);
            self.runtime_save();
        }
        if self.d.ctrl.disconnected && self.d.ctrl.display_change.is_none() {
            self.d.ctrl.display_change = Some(Instant::now());
        }
        if self
            .d
            .ctrl
            .display_change
            .is_some_and(|t| t.elapsed().as_millis() > 600)
        {
            self.d.ctrl.display_change = None;
            self.reconnect_outputs();
            repaint(self.main);
        }
        if self.d.edit.is_none() && self.d.popup.is_none() && !self.d.tools {
            if let Some(result) = self
                .d
                .ctrl
                .update
                .as_ref()
                .and_then(|rx| match rx.try_recv() {
                    Ok(msg) => Some(msg),
                    Err(mpsc::TryRecvError::Empty) => None,
                    Err(_) => Some("Ошибка проверки обновлений".into()),
                })
            {
                self.d.ctrl.update = None;
                self.status = result.lines().next().unwrap_or_default().into();
                repaint(self.main);
                if !self.protect_show() {
                    self.info(&result)
                }
            }
        }
        if let Some(result) = self
            .d
            .ctrl
            .check
            .as_ref()
            .and_then(|rx| match rx.try_recv() {
                Ok(s) => Some(s),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(_) => Some("Не удалось завершить проверку".to_string()),
            })
        {
            self.d.ctrl.check = None;
            self.status = "Проверка завершена".into();
            self.info(&result);
        }
    }
    pub fn control_input(&mut self, n: usize, s: &str) -> Result<(), String> {
        let max = match n {
            746 => 3000,
            747 => 1440,
            _ => 0,
        };
        if matches!(n, 749 | 756) {
            let keys = s
                .split(|c: char| c.is_whitespace() || c as u32 == 31)
                .filter(|k| !k.is_empty())
                .map(|k| {
                    k.parse::<usize>()
                        .ok()
                        .filter(|x| *x <= 7)
                        .ok_or("Используйте числа 0–7")
                })
                .collect::<Result<Vec<_>, _>>()?;
            if keys.len() != 5 {
                return Err("Выберите пять команд".into());
            }
            let mut all: Vec<_> = (0..10)
                .map(|i| self.d.ctrl.prefs["keys"][i].as_u64().unwrap_or(0).min(7) as usize)
                .collect();
            let from = if n == 749 { 0 } else { 5 };
            all[from..from + 5].copy_from_slice(&keys);
            self.d.ctrl.prefs["keys"] = json!(all);
        } else {
            let num = s
                .parse::<u64>()
                .ok()
                .filter(|x| *x <= max)
                .ok_or_else(|| format!("Введите от 0 до {max}"))?;
            self.d.ctrl.prefs[if n == 746 { "fade" } else { "minutes" }] = json!(num);
        }
        if !self.test && !store("controls.json", &self.d.ctrl.prefs) {
            return Err("Параметры не сохранены".into());
        }
        Ok(())
    }
    pub fn remaining(&self) -> String {
        let min = self.d.ctrl.prefs["minutes"].as_u64().unwrap_or(0).min(1440);
        if min == 0 {
            return "Длительность не задана".into();
        }
        let remaining =
            min as i64 * 60 - self.d.started.map_or(0, |t| t.elapsed().as_secs() as i64);
        format!(
            "{} {}",
            if remaining < 0 {
                "Сверх плана"
            } else {
                "Осталось"
            },
            ui::time(remaining.unsigned_abs() as f64)
        )
    }
    pub fn multi(&mut self, i: usize, range: bool) {
        if i >= self.items.len() {
            return;
        }
        let (lo, hi) = if range {
            (
                self.span(i.min(self.selected)).0,
                self.span(i.max(self.selected)).1,
            )
        } else {
            self.span(i)
        };
        if range {
            self.d.ctrl.selection.clear();
        } else if self.d.ctrl.selection.is_empty()
            && self.selected < self.items.len()
            && i != self.selected
        {
            let (a, b) = self.span(self.selected);
            self.d.ctrl.selection.extend_from_slice(&self.items[a..b]);
        }
        for c in &self.items[lo..hi] {
            if self.d.ctrl.chosen(c) {
                self.d.ctrl.selection.retain(|v| !Arc::ptr_eq(c, v))
            } else {
                self.d.ctrl.selection.push(c.clone());
            }
        }
        self.status = format!("Выделено материалов · {}", self.d.ctrl.selection.len());
    }
    pub unsafe fn batch(&mut self, n: usize) -> Result<(), String> {
        if self.d.locked {
            return Err("Режим выступления".into());
        }
        let mut indices: Vec<_> = (0..self.items.len())
            .filter(|i| self.d.ctrl.chosen(&self.items[*i]))
            .collect();
        if indices.is_empty() && self.selected < self.items.len() {
            let (a, b) = self.span(self.selected);
            indices.extend(a..b);
        }
        if n == 741 {
            let clip = self
                .d
                .ctrl
                .clipboard
                .clone()
                .ok_or("Сначала скопируйте карточки")?;
            let block = self
                .items
                .get(self.selected)
                .map_or(Value::Null, |c| c.raw["block"].clone());
            let at = if self.items.is_empty() {
                0
            } else {
                self.span(self.selected).1
            };
            self.checkpoint();
            let added = self.d.doc.paste(&clip, block).map_err(|e| e.to_string())?;
            self.items.splice(at..at, added);
            self.select(at);
        } else {
            if indices.is_empty() {
                return Err("Выберите карточку".into());
            }
            match n {
                740 => {
                    let items = indices
                        .iter()
                        .map(|i| self.items[*i].clone())
                        .collect::<Vec<_>>();
                    self.d.ctrl.clipboard =
                        Some(self.d.doc.copy_cards(&items).map_err(|e| e.to_string())?);
                    self.status = format!("Скопировано · {}", items.len());
                    return Ok(());
                }
                742 => {
                    if !self.confirm(&format!("Удалить материалов — {}?", indices.len()))
                    {
                        return Ok(());
                    }
                    self.checkpoint();
                    for i in indices.into_iter().rev() {
                        self.items.remove(i);
                    }
                    self.selected = self.selected.min(self.items.len().saturating_sub(1));
                    self.preview = None;
                    self.select(self.selected);
                }
                750..=755 => {
                    self.checkpoint();
                    for i in indices {
                        Arc::make_mut(&mut self.items[i]).raw["kadrColor"] = json!(
                            ["", "#f0ae49", "#4fa7ff", "#43c692", "#ea6578", "#ad88ef"][n - 750]
                        );
                    }
                }
                _ => {}
            }
        }
        self.d.ctrl.selection.clear();
        Ok(())
    }
}
fn auto_id() -> Option<Value> {
    auto_id_in(&show::home())
}
pub fn session_from(dir: &std::path::Path) -> Option<Value> {
    let bytes = std::fs::read(dir.join("session.json")).ok()?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    (v.is_object() && v["auto"] == auto_id_in(dir)?).then_some(v)
}
pub fn auto_id_in(dir: &std::path::Path) -> Option<Value> {
    let m = std::fs::metadata(dir.join("auto.json")).ok()?;
    Some(json!([
        m.len(),
        m.modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos() as u64
    ]))
}
