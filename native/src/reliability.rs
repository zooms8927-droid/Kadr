use super::*;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const API: &str = "https://api.github.com/repos/zooms8927-droid/Kadr/releases/latest";
const VIEW: &[&str] = &[
    "zoom", "row", "accent", "height", "split", "quick", "side", "mini", "noPeek",
];
const KEYS: &[&str] = &["keys", "clicker", "noClicker", "fade", "minutes"];

fn version(s: &str) -> Option<[u32; 3]> {
    let mut nums = s.strip_prefix('v').unwrap_or(s).split('.');
    let mut v = [0; 3];
    for n in &mut v {
        let t = nums.next()?;
        if !t.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *n = t.parse().ok()?;
    }
    nums.next().is_none().then_some(v)
}
fn release(data: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(data).ok()?;
    if v["draft"] != false || v["prerelease"] != false {
        return None;
    }
    let tag = v["tag_name"].as_str()?;
    let newer = version(tag)? > version(VERSION)?;
    Some(if newer {
        format!("Доступна версия {tag}. Установлена {VERSION}.\nОткройте «Релизы на GitHub» для загрузки.")
    } else {
        format!("Установлена версия {VERSION}.\nПоследний стабильный релиз на GitHub — {tag}.\nБолее новой стабильной версии нет.")
    })
}
fn updates() -> String {
    let path =
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join("System32/curl.exe");
    if path.is_absolute() {
        let result = std::process::Command::new(path)
            .args([
                "-q",
                "--silent",
                "--fail",
                "--proto",
                "=https",
                "--connect-timeout",
                "5",
                "--max-time",
                "12",
                "--max-filesize",
                "524288",
                "-A",
                "Kadr-Native",
                API,
            ])
            .creation_flags(0x08000000)
            .output();
        if let Ok(out) = result {
            if out.status.success() {
                if let Some(msg) = release(&out.stdout) {
                    return msg;
                }
            }
        }
    }
    "Не удалось проверить обновления. Проверьте сеть или откройте «Релизы на GitHub».".into()
}
fn filtered(data: &Value, names: &[&str]) -> Value {
    let mut out = json!({});
    for &k in names {
        if let Some(v) = data.get(k).filter(|v| !v.is_null()) {
            out[k] = v.clone()
        }
    }
    out
}
fn validate(data: &Value) -> Result<(), String> {
    let invalid = "Некорректный файл настроек КАДР";
    if data["format"] != "KadrNativeSettings"
        || data["version"] != 1
        || !data["view"].is_object()
        || !data["controls"].is_object()
        || !data["options"]
            .as_array()
            .is_some_and(|a| a.len() == 4 && a.iter().all(Value::is_boolean))
        || (data["options"][0] == true && data["options"][1] == true)
    {
        return Err(invalid.into());
    }
    for (group, names) in [("view", VIEW), ("controls", KEYS)] {
        for (k, v) in data[group].as_object().unwrap() {
            let valid = names.contains(&k.as_str())
                && match k.as_str() {
                    "mini" | "noPeek" | "noClicker" => v.is_boolean(),
                    "keys" | "clicker" => {
                        let (len, max) = if k == "keys" { (10, 7) } else { (7, 255) };
                        v.as_array().is_some_and(|a|a.len()==len && a.iter().all(|i|i.as_u64().is_some_and(|i| i<=max && (k=="keys" || matches!(i,0|13|32..=40|45..=57|65..=90|96..=118|120..=135|186..=192|219..=222)))))
                    }
                    _ => v.as_u64().is_some_and(|n| match k.as_str() {
                        "zoom" => (75..=150).contains(&n),
                        "row" => n <= 3,
                        "accent" => n <= 4,
                        "height" => n == 0 || (55..=135).contains(&n),
                        "split" => (30..=70).contains(&n),
                        "quick" => n <= 255,
                        "side" => (225..=600).contains(&n),
                        "fade" => n <= 3000,
                        "minutes" => n <= 1440,
                        _ => false,
                    }),
                };
            if !valid {
                return Err(format!("{invalid} · {k}"));
            }
        }
    }
    Ok(())
}
fn merge(old: &Value, new: &Value, names: &[&str]) -> Value {
    let mut v = old.as_object().cloned().unwrap_or_default();
    for &k in names {
        v.remove(k);
    }
    v.extend(new.as_object().unwrap().clone());
    Value::Object(v)
}
unsafe fn choose(owner: HWND, save: bool) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let mut of = OPENFILENAMEW {
        hwndOwner: owner,
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrFilter: w!("Настройки КАДР\0*.json\0"),
        lpstrDefExt: w!("json"),
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save {
                Default::default()
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    let ok = if save {
        GetSaveFileNameW(&mut of)
    } else {
        GetOpenFileNameW(&mut of)
    };
    if !ok.as_bool() {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(
        &buf[..buf.iter().position(|v| *v == 0)?],
    )))
}
fn write_settings(root: &std::path::Path, records: [(&str, &Value); 3]) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let mut old = Vec::new();
    for (file, _) in records {
        let path = root.join(file);
        let before = match std::fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        old.push((path, before));
    }
    for (i, (_, data)) in records.iter().enumerate() {
        if let Err(e) = show::atomic(&old[i].0, true, |f| {
            f.write_all(data.to_string().as_bytes())
        }) {
            let mut failed = false;
            for (p, bytes) in &old[..i] {
                let undo = if let Some(b) = bytes {
                    show::atomic(p, true, |f| f.write_all(b))
                } else {
                    std::fs::remove_file(p)
                };
                failed |= undo.is_err();
            }
            return Err(if failed {
                "Ошибка отката настроек. Проверьте профиль.".into()
            } else {
                format!("Параметры не применены · {e}")
            });
        }
    }
    Ok(())
}
impl App {
    pub unsafe fn preflight(&self) -> String {
        let mut warnings = Vec::new();
        if self.items.is_empty() {
            warnings.push("Сценарий пуст".into())
        }
        if GetSystemMetrics(SM_CMONITORS) < 2 {
            warnings.push("Нет отдельного экрана зала".into())
        }
        if self.d.ctrl.missing > 0 && !self.d.ctrl.disconnected {
            warnings.push("Подключены не все экраны зала".into())
        }
        if self.d.ctrl.disconnected {
            warnings.push("Потеряно подключение к экрану".into())
        }
        if self.d.ctrl.rehearsal {
            warnings.push("Включена репетиция без показа в зале".into())
        }
        if self.d.dirty.is_some() {
            warnings.push("Есть несохранённые изменения".into())
        }
        if self.d.pin.is_some() || self.d.export.is_some() || self.d.slides.is_some() {
            warnings.push("Не завершён импорт или копирование".into())
        }
        for (i, c) in self.items.iter().enumerate() {
            let src = &c.raw["sourceCue"];
            let issue = if !src.is_null() {
                let value = src["value"].as_str().unwrap_or_default();
                match src["kind"].as_str() {
                    Some("site") if !stage::url_ok(value) => Some("некорректный адрес HTTP(S)"),
                    Some("site" | "window")
                        if !self.d.ready.as_ref().is_some_and(|(v, h)| {
                            Arc::ptr_eq(v, c) && IsWindow(*h).as_bool() && !IsIconic(*h).as_bool()
                        }) =>
                    {
                        Some("подготовьте источник на ПК и разверните окно")
                    }
                    Some("site" | "window") => None,
                    _ => Some("неизвестный тип источника"),
                }
            } else if c.kind == Kind::Unsupported {
                Some("формат не поддерживается")
            } else if c.kind == Kind::Video && c.end != 0. && c.end <= c.start {
                Some("конец видео не позже начала")
            } else {
                None
            };
            if let Some(reason) = issue {
                warnings.push(format!("Карточка {} — {reason}", i + 1))
            }
        }
        let count = warnings.len();
        warnings.truncate(80);
        if count > 80 {
            warnings.push(format!("Ещё {} предупреждений", count - 80));
        }
        format!("Предупреждений — {count}\n{}", warnings.join("\n"))
    }
    pub unsafe fn verify_reliability(&mut self) {
        assert!(self.test);
        let old = self.portable();
        let root = std::env::temp_dir().join(desk::id());
        let mut v = old.clone();
        v["view"]["accent"] = json!(2);
        v["controls"]["fade"] = json!(230);
        v["options"] = json!([false, true, true, false]);
        self.apply_settings(&v, &root).unwrap();
        assert_eq!(self.portable(), v);
        let persisted = std::fs::read(root.join("controls.json")).unwrap();
        v["controls"]["clicker"] = json!([1000]);
        assert!(self.apply_settings(&v, &root).is_err());
        assert_eq!(
            std::fs::read(root.join("controls.json")).unwrap(),
            persisted
        );
        self.apply_settings(&old, &root).unwrap();
        for n in ["controls.json", "options.json", "view.json"] {
            std::fs::remove_file(root.join(n)).unwrap()
        }
        std::fs::remove_dir(root).unwrap();
        self.select(0);
        self.take().unwrap();
        self.select(1);
        self.d.timer = true;
        self.d.left = 55;
        self.d.board = true;
        self.d.scores[0] = 7;
        self.d.reveal = Some(1);
        self.d.history.push([2; 12]);
        self.d.rounds.push("Раунд".into());
        self.d.marks.push(self.items[1].clone());
        assert!(self.protect_show());
        let dir = std::env::temp_dir().join(desk::id());
        self.d.doc.snapshot(&self.items).auto(&dir).unwrap();
        let data = self.session_data(control::auto_id_in(&dir).unwrap());
        show::atomic(&dir.join("session.json"), false, |f| {
            f.write_all(data.to_string().as_bytes())
        })
        .unwrap();
        let state = control::session_from(&dir).unwrap();
        let recovered = show::Project::recover(&dir.join("auto.json")).unwrap();
        assert_eq!(recovered.list.len(), self.items.len());
        std::fs::write(dir.join("auto.json"), b"[]").unwrap();
        assert!(control::session_from(&dir).is_none());
        for name in ["auto.json", "session.json"] {
            std::fs::remove_file(dir.join(name)).unwrap()
        }
        std::fs::remove_dir(dir).unwrap();
        self.black();
        self.restore_data(&state);
        self.restore_stage(&state);
        assert!(
            self.d.board
                && self.d.reveal == Some(1)
                && self.d.scores[0] == 7
                && self.d.timer
                && self.d.seconds() == 55
                && self.d.deadline.is_none()
        );
        assert!(self.selected == 1 && Arc::ptr_eq(self.live.as_ref().unwrap(), &self.items[0]));
        assert!(
            self.d.history.last() == Some(&[2; 12])
                && self.d.rounds.last().unwrap() == "Раунд"
                && !self.d.marks.is_empty()
        );
        self.d.ctrl.route = vec!["synthetic-missing-monitor".into()];
        self.reconnect_outputs();
        assert!(!self.visible && self.d.ctrl.disconnected && self.protect_show());
        assert!(self.take().is_err());
        self.verify_display_return();
        self.close_stage();
        self.d.scores = [0; 12];
        self.d.rounds.clear();
        self.d.history.clear();
        self.d.marks.clear();
        self.d.reveal = None;
        self.select(0);
        let mut src = Cue::text("Test", "");
        src.raw["sourceCue"] = json!({"kind":"site","value":"invalid"});
        self.items.push(Arc::new(src));
        assert!(self.preflight().contains("некорректный адрес"));
        self.items.pop();
        let mut bad = self.d.doc.snapshot(&self.items);
        let last = self.items.len() - 1;
        bad.header["items"][last]["clip"] = json!({"from":86000});
        assert!(bad.inspect().contains("границы фрагмента"));
        println!("settings import/export, recovery, offline output, preflight OK");
    }
    pub fn protect_show(&self) -> bool {
        self.d.locked
            || self.d.ctrl.disconnected
            || (!self.d.ctrl.rehearsal
                && (self.player.is_some()
                    || self.d.timer
                    || self.d.board
                    || self.d.hold
                    || self.d.cast.is_some()
                    || self.d.screen
                    || self.visible
                        && self
                            .live
                            .as_ref()
                            .is_some_and(|c| self.items.iter().any(|v| Arc::ptr_eq(c, v)))))
    }
    fn portable(&self) -> Value {
        json!({"format":"KadrNativeSettings","version":1,"view":filtered(&self.d.ctrl.view.data,VIEW),
        "controls":filtered(&self.d.ctrl.prefs,KEYS),"options":[self.d.direct,self.d.advance,self.d.no_preload,self.d.follow_audio]})
    }
    pub unsafe fn service(&mut self, n: usize) -> Result<(), String> {
        match n {
            161 => {
                if self.d.ctrl.update.is_some() {
                    return Err("Проверка уже запущена".into());
                }
                let (tx, rx) = mpsc::channel();
                self.d.ctrl.update = Some(rx);
                self.status = "Проверяю стабильный релиз GitHub…".into();
                std::thread::spawn(move || {
                    let _ = tx.send(updates());
                });
            }
            162 => {
                let Some(path) = choose(self.main, true) else {
                    return Ok(());
                };
                let data = self.portable();
                validate(&data)?;
                show::atomic(&path.with_extension("json"), false, |f| {
                    f.write_all(data.to_string().as_bytes())
                })
                .map_err(|e| format!("Выберите новое имя файла · {e}"))?;
                self.status = "Настройки экспортированы".into();
            }
            163 => {
                if self.protect_show() {
                    return Err("Перед импортом завершите эфир и снимите блокировку".into());
                }
                let Some(path) = choose(self.main, false) else {
                    return Ok(());
                };
                let mut bytes = Vec::new();
                std::fs::File::open(path)
                    .and_then(|f| f.take(65537).read_to_end(&mut bytes))
                    .map_err(|e| e.to_string())?;
                if bytes.len() > 65536 {
                    return Err("Файл настроек слишком большой".into());
                }
                let data: Value = serde_json::from_slice(&bytes).map_err(|_| "Неверный JSON")?;
                validate(&data)?;
                if !self.confirm("Заменить настройки интерфейса, режимов показа, горячих клавиш и кликера?\nСценарий и расположение экранов сохранятся."){return Ok(())}
                self.apply_settings(&data, &show::home())?;
                self.status = "Настройки импортированы".into();
            }
            164 => {
                let code = windows::Win32::UI::Shell::ShellExecuteW(
                    self.main,
                    w!("open"),
                    w!("https://github.com/zooms8927-droid/Kadr/releases"),
                    None,
                    None,
                    SW_SHOWNORMAL,
                );
                if code.0 as usize <= 32 {
                    return Err("Браузер недоступен".into());
                }
            }
            _ => {}
        }
        Ok(())
    }
    pub fn apply_settings(&mut self, data: &Value, root: &std::path::Path) -> Result<(), String> {
        validate(data)?;
        let view = merge(&self.d.ctrl.view.data, &data["view"], VIEW);
        let controls = merge(&self.d.ctrl.prefs, &data["controls"], KEYS);
        let v = &data["options"];
        let options = json!([v[0], v[1], self.d.display, v[2], v[3]]);
        write_settings(
            root,
            [
                ("view.json", &view),
                ("controls.json", &controls),
                ("options.json", &options),
            ],
        )?;
        self.d.ctrl.view.data = view;
        self.d.ctrl.prefs = controls;
        self.d.direct = v[0] == true;
        self.d.advance = v[1] == true;
        self.d.no_preload = v[2] == true;
        self.d.follow_audio = v[3] == true;
        self.preparing = None;
        self.d.scroll = 0;
        self.d.ctrl.view.peek = None;
        self.d.ctrl.view.bmp = None;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_only() {
        assert!(version("v0.6.10") > version("0.6.9"));
        assert!(version("0.7.0-rc.1").is_none());
        let [major, minor, patch] = version(VERSION).unwrap();
        let reply = |tag: &str| {
            let data = json!({"tag_name": tag, "draft": false, "prerelease": false});
            release(data.to_string().as_bytes()).unwrap()
        };
        assert!(reply(&format!("v{major}.{minor}.{}", patch + 1)).contains("Доступна"));
        assert!(reply(&format!("v{VERSION}")).contains("Более новой стабильной версии нет"));
        assert!(release(br#"{"tag_name":"v0.8.0","draft":true,"prerelease":false}"#).is_none());
    }
    #[test]
    fn settings_boundaries() {
        let mut v = json!({"format":"KadrNativeSettings","version":1,"controls":{"fade":300},"view":{"zoom":110},"options":[true,false,false,false]});
        assert!(validate(&v).is_ok());
        let local = json!({"recent":["private"],"fade":120,"keys":[]});
        let m = merge(&local, &v["controls"], KEYS);
        assert!(m["recent"] == local["recent"] && m["keys"].is_null());
        assert!(filtered(&m, KEYS)["recent"].is_null());
        v["view"]["window"] = json!([1, 2, 3, 4]);
        assert!(validate(&v).is_err());
        v["view"] = json!({"zoom":250});
        assert!(validate(&v).is_err());
        v["view"] = json!({});
        v["options"][1] = json!(true);
        assert!(validate(&v).is_err());
    }
}
