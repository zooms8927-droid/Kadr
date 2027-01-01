use serde_json::Value;
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc as Rc, OnceLock as OnceCell},
};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Kind {
    Video,
    Image,
    Text,
    Unsupported,
}
fn classify(ext: &str) -> Kind {
    match ext.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" | "mov" | "wmv" | "avi" | "webm" => Kind::Video,
        "webp" | "png" | "jpeg" | "jpg" | "bmp" | "gif" => Kind::Image,
        _ => Kind::Unsupported,
    }
}
fn ext(path: &Path) -> String {
    path.extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}
#[derive(Clone)]
pub struct Cue {
    pub raw: Value,
    pub title: String,
    pub notes: String,
    pub kind: Kind,
    pub subtitle: String,
    pub gain: f32,
    pub start: f64,
    pub end: f64,
    file: Option<Rc<Asset>>,
}
pub struct Asset {
    meta: Value,
    path: PathBuf,
    embedded: Option<(u64, u64, String)>,
    cache: OnceCell<PathBuf>,
}
impl Drop for Asset {
    fn drop(&mut self) {
        if let Some(p) = self.cache.get() {
            let _ = fs::remove_file(p);
        }
    }
}
impl Cue {
    pub fn text(title: &str, subtitle: &str) -> Self {
        Self {
            raw: serde_json::json!({"name":title,"sub":subtitle}),
            title: title.into(),
            notes: String::new(),
            kind: Kind::Text,
            subtitle: subtitle.into(),
            gain: 1.,
            start: 0.,
            end: 0.,
            file: None,
        }
    }
    // Treat an external video as a bounded stream for validation and benchmarks.
    pub fn test_range(&self) -> Self {
        let mut cue = self.clone();
        let f = self.file.as_ref().unwrap();
        cue.file = Some(Rc::new(Asset {
            path: f.path.clone(),
            meta: f.meta.clone(),
            embedded: Some((0, f.meta[0].as_u64().unwrap(), f.suffix())),
            cache: OnceCell::new(),
        }));
        cue
    }
    pub fn video_range(&self) -> Option<(&Path, u64, u64, &str)> {
        if self.kind != Kind::Video {
            return None;
        }
        let file = self.file.as_ref()?;
        let (offset, len, ext) = file.embedded.as_ref()?;
        Some((&file.path, *offset, *len, ext))
    }
    pub fn pending(&self) -> bool {
        self.kind == Kind::Video
            && self
                .file
                .as_ref()
                .is_some_and(|a| a.embedded.is_some() && a.cache.get().is_none())
    }
    // Bound the extra compressed data held by GDI+ to small embedded stills.
    // Videos and shell thumbnails must continue to use file-backed sources.
    pub fn image_bytes(&self) -> Option<Vec<u8>> {
        let asset = self.file.as_ref()?;
        let (offset, len, suffix) = asset.embedded.as_ref()?;
        if self.kind != Kind::Image
            || *len == 0
            || *len > 8 * 1024 * 1024
            || !matches!(suffix.as_str(), "jpg" | "jpeg" | "png")
            || asset.cache.get().is_some()
        {
            return None;
        }
        let mut file = File::open(&asset.path).ok()?;
        file.seek(SeekFrom::Start(*offset)).ok()?;
        let mut buf = vec![0; *len as usize];
        file.read_exact(&mut buf).ok()?;
        Some(buf)
    }
    pub fn path(&self) -> io::Result<&Path> {
        let a = self.file.as_ref().ok_or_else(invalid)?;
        let Some((pos, len, suffix)) = &a.embedded else {
            return Ok(&a.path);
        };
        if let Some(p) = a.cache.get() {
            return Ok(p);
        }
        // Only an allowlisted extension is taken from the archive, never its path.
        let id = windows::core::GUID::new().map_err(io::Error::other)?;
        if !suffix.chars().all(|c| c.is_ascii_alphanumeric()) || suffix.len() > 10 {
            return Err(invalid());
        }
        let dest = std::env::temp_dir().join(format!("KadrNative-{id:?}.{suffix}"));
        let mut src = File::open(&a.path)?;
        src.seek(SeekFrom::Start(*pos))?;
        let mut out = File::create_new(&dest)?;
        let result = (|| -> io::Result<u64> {
            if *len < 8 * 1024 * 1024 || self.kind != Kind::Video {
                return io::copy(&mut src.take(*len), &mut out);
            }
            let mut buf = vec![0; 1024 * 1024];
            let mut left = *len;
            while left > 0 {
                let n = left.min(buf.len() as u64) as usize;
                src.read_exact(&mut buf[..n])?;
                out.write_all(&buf[..n])?;
                left -= n as u64;
                crate::disk::pace()
            }
            Ok(*len)
        })();
        drop(out);
        if !matches!(result,Ok(n) if n==*len) {
            let _ = fs::remove_file(dest);
            return Err(invalid());
        }
        Ok(a.cache.get_or_init(|| dest))
    }
}
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Повреждённый или неподдерживаемый сценарий",
    )
}
pub fn read(path: &Path) -> io::Result<Project> {
    let mut f = File::open(path)?;
    let size = f.metadata()?.len();
    let mut n = [0; 4];
    f.read_exact(&mut n)?;
    let n = u32::from_le_bytes(n) as usize;
    if n > 32 * 1024 * 1024 || n as u64 + 4 > size {
        return Err(invalid());
    }
    let mut bytes = vec![0; n];
    f.read_exact(&mut bytes)?;
    decode(path, &bytes, size)
}
fn decode(path: &Path, bytes: &[u8], size: u64) -> io::Result<Project> {
    let obj: Value = serde_json::from_slice(bytes)?;
    if obj["version"] != 1 {
        return Err(invalid());
    }
    let mut pos = bytes.len() as u64 + 4;
    let mut assets = Vec::new();
    for entry in obj["index"].as_array().ok_or_else(invalid)? {
        let len = entry[0].as_u64().ok_or_else(invalid)?;
        let suffix = match entry[1].as_str().unwrap_or("") {
            "image/jpeg" => "jpg".into(),
            "image/png" => "png".into(),
            "video/mp4" => "mp4".into(),
            "video/webm" => "webm".into(),
            _ => ext(Path::new(entry[2].as_str().unwrap_or(""))),
        };
        assets.push(Rc::new(Asset {
            meta: entry.clone(),
            path: std::path::absolute(path)?,
            embedded: Some((pos, len, suffix)),
            cache: OnceCell::new(),
        }));
        pos = pos
            .checked_add(len)
            .filter(|n| *n <= size)
            .ok_or_else(invalid)?;
    }
    if pos != size {
        return Err(invalid());
    }
    let header: Value = serde_json::from_str(obj["header"].as_str().ok_or_else(invalid)?)?;
    Project::build(header, assets)
}
impl Project {
    fn build(mut header: Value, assets: Vec<Rc<Asset>>) -> io::Result<Self> {
        if !header.is_object() {
            return Err(invalid());
        }
        for (k, v) in defaults().as_object().unwrap() {
            if header[k].is_null() {
                header[k] = v.clone()
            }
        }
        for key in ["items", "queue", "pads", "teams", "extraTeams"] {
            if !header[key].is_array() {
                return Err(invalid());
            }
        }
        if !header["extras"].is_object()
            || !header["timerLayout"].is_object()
            || !header["breakFile"].is_object()
            || header["pads"].as_array().unwrap().len() != 12
        {
            return Err(invalid());
        }
        if !header["teams"]
            .as_array()
            .unwrap()
            .iter()
            .chain(header["extraTeams"].as_array().unwrap())
            .all(|v| v.as_str().is_some_and(|s| s.encode_utf16().count() <= 20))
            || !(2..=12).contains(
                &(header["teams"].as_array().unwrap().len()
                    + header["extraTeams"].as_array().unwrap().len()),
            )
        {
            return Err(invalid());
        }
        let mut list = Vec::new();
        for x in header["items"].as_array().ok_or_else(invalid)? {
            let name = x["alias"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| x["name"].as_str())
                .ok_or_else(invalid)?;
            let mut cue = Cue::text(name, x["sub"].as_str().unwrap_or(""));
            cue.raw = x.clone();
            cue.notes = x["notes"].as_str().unwrap_or("").into();
            if !x["sourceCue"].is_null() {
                cue.kind = Kind::Unsupported
            } else if !x["file"].is_null() {
                let i = x["file"]["blob"].as_u64().ok_or_else(invalid)?;
                let a = assets.get(i as usize).ok_or_else(invalid)?;
                cue.kind = classify(&a.suffix());
                if cue.kind != Kind::Unsupported {
                    cue.file = Some(a.clone())
                }
            }
            let c = &x["clip"];
            cue.gain = if c["mute"] == true {
                0.
            } else {
                (c["gain"].as_f64().unwrap_or(100.) / 100.).clamp(0., 1.) as f32
            };
            cue.start = c["from"].as_f64().unwrap_or_default().clamp(0., 864000.);
            cue.end = c["to"].as_f64().unwrap_or_default().clamp(0., 864000.);
            list.push(Rc::new(cue));
        }
        let mut previous: Option<(String, usize, String)> = None;
        for c in &mut list {
            if c.raw["deck"].is_string() || c.kind != Kind::Image {
                previous = None;
                continue;
            }
            let Some((name, n)) = c.raw["name"]
                .as_str()
                .and_then(|v| v.rsplit_once(" · "))
                .filter(|(name, _)| name.to_lowercase().ends_with(".pdf"))
            else {
                previous = None;
                continue;
            };
            let Ok(page) = n.parse::<usize>() else {
                previous = None;
                continue;
            };
            let id = previous
                .as_ref()
                .filter(|(v, k, _)| v == name && k.checked_add(1) == Some(page))
                .map(|(_, _, id)| id.clone())
                .unwrap_or_else(crate::desk::id);
            let name = name.to_owned();
            previous = Some((name.clone(), page, id.clone()));
            let x = Rc::make_mut(c);
            x.raw["deck"] = json!(id);
            x.raw["title"] = json!(name);
        }
        Ok(Self {
            header,
            assets,
            list,
        })
    }
}
#[cfg(test)]
fn parse(path: &Path, b: &[u8], n: u64) -> io::Result<Vec<Rc<Cue>>> {
    Ok(decode(path, b, n)?.list)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive() {
        let data=serde_json::json!({"version":1,"index":[[5,"video/mp4","../../evil.exe"]],"header":serde_json::json!({"items":[{"name":"clip","file":{"blob":0},"clip":{"mute":true}},{"name":"site","sourceCue":{"kind":"site"}}]}).to_string()}).to_string();
        let n = data.len() as u64 + 9;
        let read = |size| parse(Path::new("x"), data.as_bytes(), size);
        assert!(read(n - 1).is_err());
        assert!(read(n + 1).is_err());
        let entries = read(n).unwrap();
        assert_eq!(entries[0].kind, Kind::Video);
        assert_eq!(entries[0].gain, 0.);
        assert_eq!(entries[1].kind, Kind::Unsupported);
    }
    #[test]
    fn reject_invalid() {
        for v in [
            r#"{"version":2}"#,
            r#"{"version":1,"index":[[18446744073709551615]]}"#,
        ] {
            assert!(parse(Path::new("x"), v.as_bytes(), u64::MAX).is_err())
        }
    }
}

#[cfg(test)]
mod roundtrip {
    use super::*;
    #[test]
    fn read_image_range_without_temp_file() {
        let path = std::env::temp_dir().join(format!(
            "KadrRange-{:?}.kadr",
            windows::core::GUID::new().unwrap()
        ));
        let header = serde_json::json!({"items":[{"name":"slide","file":{"blob":1}}]});
        let index=serde_json::json!({"version":1,"index":[[2,"image/png","a.png"],[4,"image/jpeg","b.jpg"],[2,"image/png","c.png"]],"header":header.to_string()}).to_string();
        fs::write(
            &path,
            [
                &(index.len() as u32).to_le_bytes()[..],
                index.as_bytes(),
                b"01234567",
            ]
            .concat(),
        )
        .unwrap();
        let mut cue = Rc::into_inner(read(&path).unwrap().list.pop().unwrap()).unwrap();
        assert_eq!(cue.image_bytes().unwrap(), b"2345");
        assert!(cue.file.as_ref().unwrap().cache.get().is_none());
        let asset = Rc::get_mut(cue.file.as_mut().unwrap()).unwrap();
        asset.embedded.as_mut().unwrap().1 = 8 * 1024 * 1024 + 1;
        assert!(cue.image_bytes().is_none());
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn temporary_copy_is_shared_and_removed() {
        let path = std::env::temp_dir().join(format!(
            "KadrTest-{:?}.kadr",
            windows::core::GUID::new().unwrap()
        ));
        let data=serde_json::json!({"version":1,"index":[[5,"video/mp4","../../evil.exe"]],"header":serde_json::json!({"items":[{"name":"clip","file":{"blob":0},"notes":"note"},{"name":"copy","file":{"blob":0}}]}).to_string()}).to_string();
        let original = [
            &(data.len() as u32).to_le_bytes()[..],
            data.as_bytes(),
            b"12345",
        ]
        .concat();
        fs::write(&path, &original).unwrap();
        let items = read(&path).unwrap().list;
        assert!(items[0].pending());
        assert!(items[0].image_bytes().is_none());
        assert_eq!(items[0].notes, "note");
        let temp = items[0].path().unwrap().to_owned();
        assert_eq!(ext(&temp), "mp4");
        assert_eq!(items[1].path().unwrap(), temp);
        assert_eq!(fs::read(&temp).unwrap(), b"12345");
        drop(items);
        assert!(!temp.exists());
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::remove_file(path).unwrap();
    }
}
use serde_json::json;
use std::io::Write;
fn defaults() -> Value {
    json!({"items":[],"teams":["Команда 1","Команда 2"],"extraTeams":[],"pads":vec![Value::Null;12],"queue":[],"idx":0,"repeat":"off","timerDuration":60,"timerLayout":{"place":2,"size":6,"full":false},"extras":{"blocks":[]},"breakFile":{"name":"Перерыв","sub":"Скоро продолжим"}})
}
#[derive(Clone)]
pub struct Project {
    pub header: Value,
    pub assets: Vec<Rc<Asset>>,
    pub list: Vec<Rc<Cue>>,
}
impl Default for Project {
    fn default() -> Self {
        Self {
            header: defaults(),
            assets: vec![],
            list: vec![],
        }
    }
}
impl Asset {
    fn suffix(&self) -> String {
        self.embedded
            .as_ref()
            .map(|x| x.2.clone())
            .unwrap_or_else(|| ext(&self.path))
    }
    fn external(path: &Path) -> io::Result<Self> {
        let mime = match ext(path).as_str() {
            "jpg" | "jpeg" => "image/jpeg",
            "png" => "image/png",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            "webp" => "image/webp",
            "mp4" | "m4v" => "video/mp4",
            "webm" => "video/webm",
            "mov" => "video/quicktime",
            "mp3" => "audio/mpeg",
            "wav" => "audio/wav",
            "ogg" => "audio/ogg",
            "flac" => "audio/flac",
            "m4a" => "audio/mp4",
            _ => "application/octet-stream",
        };
        let meta = json!([
            path.metadata()?.len(),
            mime,
            path.file_name().unwrap_or_default().to_string_lossy()
        ]);
        Ok(Self {
            meta,
            path: std::path::absolute(path)?,
            embedded: None,
            cache: OnceCell::new(),
        })
    }
}
pub fn home() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("KadrNative-050")
}
pub(crate) fn atomic(
    path: &Path,
    replace: bool,
    f: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let temp = path.with_extension(format!(
        "{:?}.part",
        windows::core::GUID::new().map_err(io::Error::other)?
    ));
    let mut file = File::create_new(&temp)?;
    let result = f(&mut file).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| {
        if replace {
            fs::rename(&temp, path)
        } else {
            use windows::core::HSTRING;
            #[link(name = "kernel32")]
            extern "system" {
                fn MoveFileW(from: *const u16, to: *const u16) -> i32;
            }
            if unsafe {
                MoveFileW(
                    HSTRING::from(temp.as_os_str()).as_ptr(),
                    HSTRING::from(path.as_os_str()).as_ptr(),
                )
            } == 0
            {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        }
    });
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
impl Project {
    pub fn file(&mut self, path: &Path) -> io::Result<Value> {
        let asset = Asset::external(path)?;
        let i = self.assets.len();
        self.assets.push(Rc::new(asset));
        Ok(json!({"blob":i}))
    }
    pub fn add(&mut self, path: &Path) -> io::Result<Rc<Cue>> {
        let kind = classify(&ext(path));
        if kind == Kind::Unsupported {
            return Err(invalid());
        }
        let b = self.file(path)?;
        let mut c = Cue::text(&path.file_name().unwrap_or_default().to_string_lossy(), "");
        c.raw["file"] = b;
        c.raw["video"] = json!(kind == Kind::Video);
        c.kind = kind;
        c.file = self.assets.last().cloned();
        Ok(Rc::new(c))
    }
    pub fn media(&self, b: &Value) -> Option<Cue> {
        let f = self.assets.get(b["blob"].as_u64()? as usize)?;
        let mut c = Cue::text(f.meta[2].as_str()?, "");
        c.kind = classify(&f.suffix());
        c.file = Some(f.clone());
        Some(c)
    }
    pub fn poster(&self) -> Rc<Cue> {
        let b = &self.header["breakFile"];
        Rc::new(
            self.media(&b["file"])
                .filter(|c| matches!(c.kind, Kind::Image | Kind::Video))
                .unwrap_or_else(|| {
                    Cue::text(
                        b["name"].as_str().unwrap_or("Перерыв"),
                        b["sub"].as_str().unwrap_or(""),
                    )
                }),
        )
    }
    pub fn snapshot(&self, items: &[Rc<Cue>]) -> Self {
        let mut p = self.clone();
        p.list.clear();
        p.header["items"] = Value::Array(items.iter().map(|x| x.raw.clone()).collect());
        p
    }
    fn compact(&self) -> io::Result<(Value, Vec<Rc<Asset>>)> {
        let mut h = self.header.clone();
        let mut used = vec![];
        fn walk(v: &mut Value, all: &[Rc<Asset>], used: &mut Vec<Rc<Asset>>) -> io::Result<()> {
            if let Some(i) = v["blob"].as_u64() {
                let a = all.get(i as usize).ok_or_else(invalid)?;
                let n = used
                    .iter()
                    .position(|x| Rc::ptr_eq(a, x))
                    .unwrap_or_else(|| {
                        used.push(a.clone());
                        used.len() - 1
                    });
                *v = json!({"blob":n})
            } else if let Some(o) = v.as_object_mut() {
                for x in o.values_mut() {
                    walk(x, all, used)?
                }
            } else if let Some(arr) = v.as_array_mut() {
                for x in arr {
                    walk(x, all, used)?
                }
            }
            Ok(())
        }
        walk(&mut h, &self.assets, &mut used)?;
        Ok((h, used))
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let (h, assets) = self.compact()?;
        let index: Vec<_> = assets.iter().map(|a| &a.meta).collect();
        let bytes = serde_json::to_vec(&json!({"version":1,"index":index,"header":h.to_string()}))?;
        if bytes.len() > 32 * 1024 * 1024 || path.exists() {
            return Err(io::Error::other("Выберите новое имя файла"));
        }
        atomic(path, false, |out| {
            out.write_all(&(bytes.len() as u32).to_le_bytes())?;
            out.write_all(&bytes)?;
            for a in assets {
                let mut src = File::open(&a.path)?;
                let len = a.meta[0].as_u64().ok_or_else(invalid)?;
                if let Some((pos, _, _)) = a.embedded {
                    src.seek(SeekFrom::Start(pos))?;
                } else if src.metadata()?.len() != len {
                    return Err(invalid());
                }
                if len >= 8 * 1024 * 1024 {
                    let mut left = len;
                    let mut buf = vec![0; 1024 * 1024];
                    while left > 0 {
                        let n = left.min(buf.len() as u64) as usize;
                        src.read_exact(&mut buf[..n])?;
                        out.write_all(&buf[..n])?;
                        left -= n as u64;
                        crate::disk::pace()
                    }
                } else if io::copy(&mut src.take(len), out)? != len {
                    return Err(invalid());
                }
            }
            Ok(())
        })
    }
    pub fn auto(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let path = dir.join("auto.json");
        let (h, a) = self.compact()?;
        let refs: Vec<_> = a
            .iter()
            .map(|x| json!([x.path, x.meta, x.embedded.as_ref().map(|e| e.0)]))
            .collect();
        let data = serde_json::to_vec(&json!([h, refs]))?;
        if let Ok(old) = fs::read(&path) {
            if old == data {
                return Ok(());
            }
            if Self::recover(&path).is_ok() {
                atomic(&dir.join("backup.json"), true, |f| f.write_all(&old))?
            }
        }
        atomic(&path, true, |f| f.write_all(&data))
    }
    pub fn recover(path: &Path) -> io::Result<Self> {
        let v: Value = serde_json::from_slice(&fs::read(path)?)?;
        let mut assets = vec![];
        let mut lengths = std::collections::HashMap::new();
        for x in v[1].as_array().ok_or_else(invalid)? {
            let path = PathBuf::from(x[0].as_str().ok_or_else(invalid)?);
            let meta = x[1].clone();
            let n = meta[0].as_u64().ok_or_else(invalid)?;
            let pos = x[2].as_u64();
            if pos.unwrap_or(0).checked_add(n).is_none_or(|n| {
                n > *lengths
                    .entry(path.clone())
                    .or_insert_with(|| fs::metadata(&path).map(|m| m.len()).unwrap_or(0))
            }) {
                return Err(invalid());
            }
            let suffix = match meta[1].as_str() {
                Some("image/png") => "png".into(),
                Some("image/jpeg") => "jpg".into(),
                Some("video/mp4") => "mp4".into(),
                _ => ext(Path::new(meta[2].as_str().unwrap_or(""))),
            };
            assets.push(Rc::new(Asset {
                path,
                meta,
                embedded: pos.map(|p| (p, n, suffix)),
                cache: OnceCell::new(),
            }))
        }
        Self::build(v[0].clone(), assets)
    }
}
impl Project {
    pub fn reopen(&self) -> io::Result<Project> {
        let (h, v) = self.compact()?;
        let assets = v
            .iter()
            .map(|a| {
                Rc::new(Asset {
                    path: a.path.clone(),
                    meta: a.meta.clone(),
                    embedded: a.embedded.clone(),
                    cache: OnceCell::new(),
                })
            })
            .collect();
        Self::build(h, assets)
    }
}
#[cfg(test)]
mod compatibility {
    use super::*;
    #[test]
    fn portable_and_backup() {
        let dir = std::env::temp_dir().join(crate::desk::id());
        fs::create_dir(&dir).unwrap();
        let path = dir.join("Пример.mp4");
        fs::write(&path, b"movie").unwrap();
        let mut p = Project::default();
        let cue = p.add(&path).unwrap();
        p.header["extras"]["future"] = json!({"flag":true});
        p.header["queue"] = json!([{"blob":0}]);
        p.header["pads"][1] = json!({"blob":0});
        let old = p.snapshot(&[cue.clone()]);
        old.auto(&dir).unwrap();
        let now = p.snapshot(&[cue.clone(), cue]);
        now.auto(&dir).unwrap();
        assert_eq!(
            Project::recover(&dir.join("backup.json"))
                .unwrap()
                .list
                .len(),
            1
        );
        let current = Project::recover(&dir.join("auto.json")).unwrap();
        assert_eq!(current.list.len(), 2);
        let file = dir.join("new.kadr");
        current.save(&file).unwrap();
        assert!(current.save(&file).is_err());
        fs::remove_file(path).unwrap();
        let restored = read(&file).unwrap();
        assert_eq!(restored.assets.len(), 1);
        assert_eq!(restored.list.len(), 2);
        assert_eq!(restored.header["extras"]["future"]["flag"], true);
        assert_eq!(restored.header["pads"][1]["blob"], 0);
        assert_eq!(
            fs::read(restored.list[0].path().unwrap()).unwrap(),
            b"movie"
        );
        drop(restored);
        for f in ["auto.json", "backup.json", "new.kadr"] {
            fs::remove_file(dir.join(f)).unwrap()
        }
        fs::remove_dir(dir).unwrap();
    }
}

impl Project {
    pub fn copy_cards(&self, cards: &[Rc<Cue>]) -> io::Result<Self> {
        let mut temp = Self::default();
        temp.assets = self.assets.clone();
        let (h, a) = temp.snapshot(cards).compact()?;
        Self::build(h, a)
    }
    pub fn paste(&mut self, source: &Self, block: Value) -> io::Result<Vec<Rc<Cue>>> {
        fn patch(v: &mut Value, map: &[usize]) -> io::Result<()> {
            if let Some(i) = v["blob"].as_u64() {
                v["blob"] = json!(map.get(i as usize).ok_or_else(invalid)?);
            } else if let Some(o) = v.as_object_mut() {
                for x in o.values_mut() {
                    patch(x, map)?
                }
            } else if let Some(a) = v.as_array_mut() {
                for x in a {
                    patch(x, map)?
                }
            }
            Ok(())
        }
        let mut assets = self.assets.clone();
        let map = source
            .assets
            .iter()
            .map(|a| {
                assets
                    .iter()
                    .position(|v| Rc::ptr_eq(v, a))
                    .unwrap_or_else(|| {
                        assets.push(a.clone());
                        assets.len() - 1
                    })
            })
            .collect::<Vec<_>>();
        let mut h = defaults();
        let mut cards = source.header["items"].clone();
        patch(&mut cards, &map)?;
        let mut decks = std::collections::HashMap::new();
        for c in cards.as_array_mut().ok_or_else(invalid)? {
            c["block"] = block.clone();
            if let Some(d) = c["deck"].as_str() {
                c["deck"] = json!(decks.entry(d.to_owned()).or_insert_with(crate::desk::id));
            }
            if c.get("id").is_some() {
                c["id"] = json!(crate::desk::id());
            }
        }
        h["items"] = cards;
        let p = Self::build(h, assets)?;
        self.assets = p.assets;
        Ok(p.list)
    }
    pub unsafe fn inspect(&self) -> String {
        let Ok((header, assets)) = self.compact() else {
            return "Неверные ссылки на вложения".into();
        };
        let mut errors = vec![];
        let mut durations = vec![0.; assets.len()];
        for (index, a) in assets.iter().enumerate() {
            let size = a.meta[0].as_u64().unwrap_or(0);
            let start = a.embedded.as_ref().map_or(0, |x| x.0);
            let valid = File::open(&a.path)
                .and_then(|mut f| {
                    if size == 0
                        || (a.embedded.is_none() && f.metadata()?.len() != size)
                        || start
                            .checked_add(size)
                            .is_none_or(|v| v > f.metadata().map_or(0, |m| m.len()))
                    {
                        return Err(invalid());
                    }
                    for offset in [0, size / 2, size - 1] {
                        f.seek(SeekFrom::Start(start + offset))?;
                        f.read_exact(&mut [0u8; 1])?;
                    }
                    Ok(())
                })
                .is_ok();
            let mut c = Cue::text("", "");
            c.file = Some(a.clone());
            c.kind = classify(&a.suffix());
            let reason = if !valid {
                "нет доступа или изменился размер файла"
            } else if c.kind == Kind::Image && crate::ui::Image::load(&c).is_none() {
                "ошибка изображения"
            } else if c.kind == Kind::Video
                && !crate::frames::probe_frames(
                    &if c.video_range().is_some() {
                        c
                    } else {
                        c.test_range()
                    },
                    1,
                    &mut durations[index],
                )
                .is_ok_and(|v| !v.is_empty())
            {
                "видео или кодек недоступны"
            } else if matches!(
                a.suffix().to_lowercase().as_str(),
                "mp3" | "aac" | "flac" | "m4a" | "ogg" | "wav" | "wma"
            ) && crate::frames::probe_audio(&a.path, start, size, &a.suffix()).is_err()
            {
                "аудио или кодек недоступны"
            } else {
                continue;
            };
            errors.push(format!(
                "{} — {}",
                a.meta[2].as_str().unwrap_or("Файл"),
                reason
            ));
        }
        if let Some(items) = header["items"].as_array() {
            for (i, c) in items.iter().enumerate() {
                let Some(duration) = c["file"]["blob"]
                    .as_u64()
                    .and_then(|j| durations.get(j as usize))
                else {
                    continue;
                };
                let start = c["clip"]["from"].as_f64().unwrap_or_default();
                let end = c["clip"]["to"].as_f64().unwrap_or_default();
                if *duration > 0. && (start >= *duration || end > *duration + 0.1) {
                    errors.push(format!(
                        "Карточка {} — границы фрагмента выходят за длительность видео ({:.1} с)",
                        i + 1,
                        duration
                    ));
                }
            }
        }
        format!("Вложений — {} · проблем — {}\n{}\nПроверены размер, чтение фрагментов, изображения, начало видео и аудио.",assets.len(),errors.len(),errors.join("\n"))
    }
}
#[cfg(test)]
#[test]
fn transfer_cards() {
    let mut p = Project::default();
    let mut a = Cue::text("Карточка", "");
    a.raw["deck"] = json!("first");
    let clip = p.copy_cards(&[Rc::new(a)]).unwrap();
    let next = p.paste(&clip, json!("group")).unwrap();
    assert_eq!(next[0].raw["block"], "group");
    assert_ne!(next[0].raw["deck"], "first");
}

#[cfg(test)]
#[test]
fn copied_media_is_portable_and_remapped() {
    let dir = std::env::temp_dir().join(crate::desk::id());
    fs::create_dir(&dir).unwrap();
    let a = dir.join("a.mp4");
    let b = dir.join("b.mp4");
    fs::write(&a, b"first").unwrap();
    fs::write(&b, b"second").unwrap();
    let mut src = Project::default();
    let cue = src.add(&a).unwrap();
    let cards = src.copy_cards(&[cue.clone(), cue]).unwrap();
    let mut dst = Project::default();
    let other = dst.add(&b).unwrap();
    let mut list = vec![other];
    list.extend(dst.paste(&cards, Value::Null).unwrap());
    let path = dir.join("result.kadr");
    dst.snapshot(&list).save(&path).unwrap();
    fs::remove_file(a).unwrap();
    fs::remove_file(b).unwrap();
    let restored = read(&path).unwrap();
    assert_eq!(restored.assets.len(), 2);
    for (c, bytes) in restored.list.iter().zip(["second", "first", "first"]) {
        let (path, offset, len, _) = c.video_range().unwrap();
        let mut file = File::open(path).unwrap();
        file.seek(SeekFrom::Start(offset)).unwrap();
        let mut data = vec![0; len as usize];
        file.read_exact(&mut data).unwrap();
        assert_eq!(data, bytes.as_bytes());
    }
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}
