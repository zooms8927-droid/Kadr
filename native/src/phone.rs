use super::*;
use std::net::{IpAddr, Ipv4Addr};
use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};
pub fn addresses() -> Vec<Ipv4Addr> {
    use windows::Win32::NetworkManagement::IpHelper::{GetIpAddrTable, MIB_IPADDRROW_XP};
    let mut bytes = 0;
    unsafe {
        GetIpAddrTable(None, &mut bytes, true);
        for _ in 0..3 {
            if !(4..=1024 * 1024).contains(&bytes) {
                break;
            }
            let mut buf = vec![0u32; (bytes as usize).div_ceil(4)];
            let result = GetIpAddrTable(Some(buf.as_mut_ptr().cast()), &mut bytes, true);
            if result == ERROR_INSUFFICIENT_BUFFER.0 {
                continue;
            }
            if result != 0 {
                break;
            }
            let count = buf[0] as usize;
            if count > (buf.len() - 1) * 4 / std::mem::size_of::<MIB_IPADDRROW_XP>() {
                break;
            }
            let rows =
                std::slice::from_raw_parts(buf.as_ptr().add(1).cast::<MIB_IPADDRROW_XP>(), count);
            let mut ips: Vec<_> = rows
                .iter()
                .map(|r| Ipv4Addr::from(r.dwAddr.to_ne_bytes()))
                .filter(Ipv4Addr::is_private)
                .collect();
            ips.sort_unstable();
            ips.dedup();
            return ips;
        }
    }
    vec![]
}
pub struct Phone {
    pub ip: IpAddr,
    pub url: String,
    catalog_id: String,
    roster: String,
    last_catalog: Value,
    team_names: Vec<String>,
    published: Option<(u64, u64)>,
    revision: u64,
    stamp: u64,
    loop_frames: Vec<String>,
    enlarged: bool,
    job: Option<mpsc::Receiver<Vec<String>>>,
    attempt: bool,
    pub cards: Vec<(Arc<Cue>, Option<String>)>,
    pub qr: qrcode::QrCode,
    pub data: Arc<Mutex<View>>,
    pub rx: mpsc::Receiver<String>,
    stop: Arc<AtomicBool>,
    wake: Arc<std::sync::atomic::AtomicUsize>,
}
impl Drop for Phone {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release)
    }
}
impl Phone {
    pub fn start() -> io::Result<Self> {
        let default = UdpSocket::bind("0.0.0.0:0")
            .and_then(|socket| {
                socket.connect("192.168.1.1:80")?;
                socket.local_addr()
            })
            .ok()
            .map(|v| v.ip());
        let mut ips = addresses();
        if let Some(IpAddr::V4(ip)) =
            default.filter(|ip| matches!(ip,IpAddr::V4(v) if v.is_private()))
        {
            ips.retain(|i| *i != ip);
            ips.insert(0, ip);
        }
        ips.into_iter()
            .find_map(|ip| Self::bind(ip.into()).ok())
            .ok_or_else(|| io::Error::other("Выберите локальный IPv4"))
    }
    pub fn bind(ip: std::net::IpAddr) -> io::Result<Self> {
        let listener = TcpListener::bind((ip, 0))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?.to_string();
        let key = format!(
            "{:?}",
            windows::core::GUID::new().map_err(io::Error::other)?
        );
        let url = format!("http://{addr}/#{key}");
        let qr = qrcode::QrCode::new(url.as_bytes()).map_err(io::Error::other)?;
        let (tx, rx) = mpsc::sync_channel(24);
        let data = Arc::new(Mutex::new(View::default()));
        let state = data.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let quit = stop.clone();
        let wake = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let notify = wake.clone();
        std::thread::spawn(move || {
            while !quit.load(Ordering::Acquire) {
                if let Ok((mut s, _)) = listener.accept() {
                    if serve(&mut s, &addr, &key, &tx, &state).is_ok() {
                        let owner = notify.load(Ordering::Relaxed);
                        if owner != 0 {
                            unsafe {
                                let _ = PostMessageW(
                                    HWND(owner as _),
                                    WM_APP + 44,
                                    WPARAM(0),
                                    LPARAM(0),
                                );
                            }
                        }
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(12))
                }
            }
        });
        Ok(Self {
            ip,
            url,
            catalog_id: desk::id(),
            roster: desk::id(),
            last_catalog: Value::Null,
            team_names: vec![],
            published: None,
            revision: 1,
            stamp: 1,
            loop_frames: vec![],
            enlarged: false,
            job: None,
            attempt: false,
            cards: vec![],
            qr,
            data,
            rx,
            stop,
            wake,
        })
    }
}
fn serve(
    s: &mut TcpStream,
    addr: &str,
    key: &str,
    tx: &mpsc::SyncSender<String>,
    data: &Mutex<View>,
) -> io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_read_timeout(Some(Duration::from_millis(600)))?;
    s.set_write_timeout(Some(Duration::from_millis(600)))?;
    let mut buf = [0; 8192];
    let mut len = 0;
    while !buf[..len].windows(4).any(|x| x == b"\r\n\r\n") {
        let n = s.read(&mut buf[len..])?;
        if n == 0 {
            return Ok(());
        }
        len += n
    }
    let Some(end) = buf[..len]
        .windows(4)
        .position(|v| v == b"\r\n\r\n")
        .map(|i| i + 4)
    else {
        return Ok(());
    };
    let headers = String::from_utf8_lossy(&buf[..end]).into_owned();
    let mut lines = headers.lines();
    let first = lines.next().unwrap_or("");
    let mut host = false;
    let mut size = None;
    let mut json_type = false;
    for line in lines {
        if let Some((name, v)) = line.split_once(':') {
            let v = v.trim();
            match name.to_ascii_lowercase().as_str() {
                "host" => host = v == addr,
                "origin" if v != format!("http://{addr}") => return Ok(()),
                "content-length" => size = v.parse::<usize>().ok(),
                "content-type" => json_type = v == "application/json",
                "transfer-encoding" => return Ok(()),
                _ => {}
            }
        }
    }
    if !host {
        return Ok(());
    }
    // Only public artwork, never scenario content or a pairing key.
    let asset: Option<(&str, &[u8])> = match first {
        "GET /kadr.svg HTTP/1.1" => Some((
            "image/svg+xml",
            include_bytes!("../assets/wide-on-dark.svg"),
        )),
        "GET /favicon.ico HTTP/1.1" => Some(("image/x-icon", include_bytes!("../assets/Kadr.ico"))),
        "GET /kadr-32.png HTTP/1.1" => Some(("image/png", include_bytes!("../assets/kadr-32.png"))),
        "GET /kadr-180.png HTTP/1.1" => {
            Some(("image/png", include_bytes!("../assets/kadr-180.png")))
        }
        "GET /kadr-192.png HTTP/1.1" => {
            Some(("image/png", include_bytes!("../assets/kadr-192.png")))
        }
        "GET /kadr-512.png HTTP/1.1" => {
            Some(("image/png", include_bytes!("../assets/kadr-512.png")))
        }
        _ => None,
    };
    if let Some((kind, bytes)) = asset {
        write!(s,"HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nX-Content-Type-Options: nosniff\r\nCache-Control: private, max-age=3600\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",bytes.len())?;
        return s.write_all(bytes);
    }
    let mut response = None;
    if first == "GET / HTTP/1.1" {
        response = Some(("text/html", include_str!("phone.html").to_string()))
    } else if json_type && first.starts_with("POST /") {
        let Some(n) = size.filter(|n| *n <= 2048 && end + *n <= buf.len()) else {
            return Ok(());
        };
        if len < end + n {
            s.read_exact(&mut buf[len..end + n])?
        }
        let body = serde_json::from_slice::<Value>(&buf[end..end + n]).unwrap_or_default();
        if body["key"] == key {
            let d = data.lock().unwrap();
            let content = match first.split_whitespace().nth(1) {
                Some("/read") => Some(d.read.clone()),
                Some("/catalog") if !d.helper => Some(d.catalog.clone()),
                Some("/preview") if !d.helper => Some(d.preview.clone()),
                Some("/cmd") => body["cmd"]
                    .as_str()
                    .filter(|v| v.len() <= 96 && permitted(v, d.helper))
                    .and_then(|v| {
                        if v == "ping" || tx.try_send(v.to_string()).is_ok() {
                            Some("{}".to_string())
                        } else {
                            None
                        }
                    }),
                _ => None,
            };
            response = content.map(|b| ("application/json", b));
        }
    }
    let status = if response.is_some() {
        "200 OK"
    } else {
        "403 Forbidden"
    };
    let (kind, body) = response.unwrap_or(("text/plain", "denied".into()));
    write!(s,"HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nCache-Control: no-store\r\nX-Frame-Options: DENY\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len())
}
#[derive(Clone, Debug)]
pub struct View {
    pub read: String,
    pub catalog: String,
    pub preview: String,
    pub helper: bool,
}
impl Default for View {
    fn default() -> Self {
        Self {
            read: "{}".into(),
            catalog: "{}".into(),
            preview: "{}".into(),
            helper: true,
        }
    }
}
fn permitted(cmd: &str, helper: bool) -> bool {
    !helper
        || matches!(
            cmd,
            "ping" | "score" | "timerStart" | "timerStop" | "timerPause"
        )
        || ["duration:", "countdown:", "point:", "layout:"]
            .iter()
            .any(|s| cmd.starts_with(s))
}
fn indexed(cmd: &str, prefix: &str, limit: usize) -> Option<usize> {
    cmd.strip_prefix(prefix)?
        .parse::<usize>()
        .ok()
        .filter(|v| *v < limit)
}
impl App {
    pub unsafe fn sync_phone(&mut self) {
        if self.d.phone.is_none() {
            return;
        }
        let timing = self.d.started.map(|t| {
            format!(
                "{} · {}",
                ui::time(t.elapsed().as_secs_f64()),
                self.remaining()
            )
        });
        let names = self.d.names();
        let seconds = self.d.seconds();
        let h = &self.d.doc.header;
        let duration = h["timerDuration"].as_u64().unwrap_or(60);
        let mut rows = vec![];
        let mut played = vec![];
        let marks: std::collections::HashSet<_> = self.d.marks.iter().map(Arc::as_ptr).collect();
        let mut active = 0;
        let mut first = 0;
        while first < self.items.len() {
            let c = &self.items[first];
            let (_, end) = self.span(first);
            if (first..end).contains(&self.selected) {
                active = rows.len()
            }
            let name = if c.raw["sourceCue"].is_object() {
                "Источник"
            } else {
                c.raw["alias"]
                    .as_str()
                    .filter(|v| !v.is_empty())
                    .or_else(|| c.raw["title"].as_str())
                    .unwrap_or(&c.title)
            };
            rows.push(json!({"first":first,"name":name,"pdf":c.raw["deck"].is_string(),"count":end-first,"block":self.d.block(c)}));
            played.push(
                self.items[first..end]
                    .iter()
                    .all(|c| marks.contains(&Arc::as_ptr(c))),
            );
            first = end
        }
        let catalog = Value::Array(rows);
        let Some(p) = &mut self.d.phone else { return };
        p.wake.store(self.main.0 as usize, Ordering::Relaxed);
        let helper = self.d.helper;
        let cmd = p.rx.try_recv().ok().filter(|cmd| permitted(cmd, helper));
        if names != p.team_names {
            p.team_names = names.clone();
            p.roster = desk::id()
        }
        let changed = p.last_catalog != catalog;
        let catalog_changed = changed || p.published.is_none();
        if changed {
            p.catalog_id = desk::id();
            p.last_catalog = catalog;
            p.revision += 1
        }
        let timer = json!({"layout":h["timerLayout"],"text":ui::time(if self.d.timer{seconds}else{duration}as f64),"duration":duration,"visible":self.d.timer,"running":self.d.deadline.is_some()&&seconds>0});
        let mut data = json!({"teams":names,"points":self.d.scores,"roster":p.roster,"timer":timer,"role":if helper{"helper"}else{"all"},"board":self.d.board});
        let mut view = View {
            helper,
            ..Default::default()
        };
        if helper {
            p.published = None;
            p.cards.clear();
            p.enlarged = false;
            p.loop_frames.clear();
            p.job = None;
            p.attempt = false;
        }
        if !helper {
            let strip = self.items.iter().skip(self.selected).take(6);
            let count = strip.clone().count();
            if p.cards.len() > count
                || p.cards
                    .iter()
                    .zip(strip.clone())
                    .any(|((a, _), b)| !Arc::ptr_eq(a, b))
            {
                p.revision += 1;
                p.enlarged = false;
                let previous = std::mem::take(&mut p.cards);
                for c in strip.clone() {
                    if let Some(row) = previous.iter().find(|r| Arc::ptr_eq(&r.0, c)) {
                        p.cards.push(row.clone());
                    } else {
                        break;
                    }
                }
                p.stamp += 1;
                p.loop_frames.clear();
                p.job = None;
                p.attempt = false;
            }
            if p.cards.len() < count
                && !self
                    .player
                    .as_ref()
                    .is_some_and(|p| p.start.elapsed().as_secs() < 4)
            {
                if let Some(c) = strip.skip(p.cards.len()).next() {
                    p.stamp += 1;
                    let card = if c.kind == Kind::Video {
                        self.d
                            .thumbs
                            .cached(c)
                            .and_then(|img| ui::cached_postcard(c, Some(img)))
                    } else {
                        if let Some(img) = self.d.thumbs.cached(c) {
                            ui::cached_postcard(c, Some(img))
                        } else {
                            ui::postcard(c)
                        }
                    };
                    p.cards.push((c.clone(), card))
                }
            }
            if !p.enlarged {
                if let Some((c, card)) = p
                    .cards
                    .first_mut()
                    .filter(|(c, _)| c.kind == Kind::Image && c.raw["sourceCue"].is_null())
                {
                    if let Some(img) = self.preview.as_deref() {
                        if let Some(full) = ui::phone_image(c, Some(img), 640, 360) {
                            *card = Some(full);
                            p.stamp += 1;
                        }
                        p.enlarged = true;
                    }
                }
            }
            if let Some(c) = self
                .items
                .get(self.selected)
                .filter(|c| c.kind == Kind::Video && c.raw["sourceCue"].is_null())
            {
                if !p.attempt
                    && !self.d.stats.defer_preload()
                    && self.idle_since.elapsed().as_millis() > 750
                    && p.job.is_none()
                    && !self.player.as_ref().is_some_and(Video::playing)
                {
                    let work = c.clone();
                    let (tx, rx) = mpsc::channel();
                    p.job = Some(rx);
                    p.attempt = true;
                    std::thread::spawn(move || {
                        let _ = tx.send(frames::frames(&work).unwrap_or_default());
                    });
                }
                if let Some(result) = p.job.as_ref().and_then(|r| r.try_recv().ok()) {
                    p.stamp += 1;
                    p.loop_frames = result;
                    p.job = None
                }
            }
            if p.published != Some((p.revision, p.stamp)) {
                let previews: Vec<_> = p.cards.iter().enumerate().map(|(i,(c,card))| {
                    let n = self.selected+i;
                    if c.raw["sourceCue"].is_object() {
                        return json!({"n":n,"art":true,"sub":"Подготовка на ПК","name":"Источник","dark":true,"frames":[]});
                    }
                    let frames = if i==0 && !p.loop_frames.is_empty() {
                        p.loop_frames.as_slice()
                    } else { card.as_slice() };
                    json!({"n":n,"name":c.title,"video":c.kind==Kind::Video,"frames":frames,
                        "art":c.kind==Kind::Text,"dark":c.raw["dark"],"sub":c.subtitle})
                }).collect();
                view.preview =
                    json!({"rev":p.revision,"stamp":p.stamp,"rows":previews}).to_string();
            }
            if catalog_changed {
                view.catalog = json!({"id":p.catalog_id,"rows":p.last_catalog}).to_string();
            }
            let sel = self.items.get(self.selected);
            let live = self.live.as_ref();
            let note = |c: Option<&Arc<Cue>>| {
                c.filter(|x| self.d.notes && x.raw["sourceCue"].is_null())
                    .map(|x| x.notes.clone())
                    .unwrap_or_default()
            };
            let video = self.player.as_ref();
            let playing = video.is_some_and(Video::playing);
            let audio = &self.d.audio;
            let tracks: Vec<_> = h["queue"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| self.d.doc.media(b).map_or(String::new(), |c| c.title))
                .collect();
            let pads: Vec<_> = h["pads"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| self.d.doc.media(b).map(|c| c.title))
                .collect();
            let name = if self.d.board {
                "Табло"
            } else if self.d.hold {
                "Перерыв"
            } else if self.d.screen {
                "Источник"
            } else {
                live.map_or("Чёрный экран", |c| {
                    if c.raw["sourceCue"].is_object() {
                        "Источник"
                    } else {
                        &c.title
                    }
                })
            };
            let prepare = sel.is_some_and(|c| {
                c.raw["sourceCue"].is_object()
                    && !self
                        .d
                        .ready
                        .as_ref()
                        .is_some_and(|(x, hw)| Arc::ptr_eq(c, x) && IsWindow(*hw).as_bool())
            });
            let command = sel
                .filter(|c| {
                    c.raw["macro"]["enabled"] == true && matches!(c.kind, Kind::Image | Kind::Text)
                })
                .and_then(|c| c.raw["macro"]["name"].as_str())
                .unwrap_or("");
            let more = json!({"catalogId":p.catalog_id,"activeGroup":active,"sel":self.selected,"played":played,"rev":p.revision,"stamp":p.stamp,"note":note(sel),"liveNote":note(live),"reminder":self.d.reminder,"timing":timing,"canSeek":video.is_some(),"command":command,"locked":self.d.locked,"rehearsal":self.d.ctrl.rehearsal,"screen":self.visible,"live":name,"prepareSource":prepare,"preVideo":sel.is_some_and(|c|c.kind==Kind::Video),"pause":self.d.hold,"duck":audio.manual,"pads":pads,"tracks":tracks,"direct":self.d.direct,"advance":self.d.advance,"playing":audio.music.as_ref().is_some_and(Player::playing),"idx":h["idx"],"ya":audio.keys.then(||json!({"name":"Медиаклавиши Windows"}))});
            data.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            let (elapsed, total) = video
                .map(|v| (v.position(), v.duration()))
                .unwrap_or_default();
            data["video"] = json!({
                "inactive":video.is_none(),
                "label":if playing{"Ⅱ Видео"}else{"▶ Видео"},
                "info":if video.is_some(){format!("{} / {}",ui::time(elapsed),ui::time(total))}else{String::new()},
                "left":if total.is_finite() && total > 0.0 && elapsed.is_finite(){
                    Some((total-elapsed).max(0.0).ceil() as u64)
                }else{None}
            });
        }
        view.read = data.to_string();
        {
            // Transfer unchanged payloads without rebuilding or copying base64 frames.
            let mut last = p.data.lock().unwrap();
            if !helper {
                if p.published == Some((p.revision, p.stamp)) {
                    std::mem::swap(&mut last.preview, &mut view.preview);
                }
                if !catalog_changed {
                    std::mem::swap(&mut last.catalog, &mut view.catalog);
                }
                p.published = Some((p.revision, p.stamp));
            }
            *last = view;
        }
        if let Some(cmd) = cmd {
            self.remote(&cmd);
            repaint(self.main)
        }
    }
    pub unsafe fn remote(&mut self, cmd: &str) {
        let Some(p) = &self.d.phone else { return };
        if !permitted(cmd, self.d.helper) {
            return;
        }
        let parts: Vec<_> = cmd.split(':').collect();
        let n = match parts.as_slice() {
            ["point", id, i, sign] if *id == p.roster && matches!(*sign, "+" | "-") => {
                let Ok(i) = i.parse::<usize>() else { return };
                if i >= self.d.names().len() {
                    return;
                }
                1000 + i * 2 + (*sign == "+") as usize
            }
            ["pick", id, i] if *id == p.catalog_id => {
                if let Ok(i) = i.parse::<usize>() {
                    self.action(Action::Select(i))
                }
                return;
            }
            ["macro", id, i]
                if *id == p.catalog_id && i.parse::<usize>().ok() == Some(self.selected) =>
            {
                32
            }
            ["layout", "full", v]
                if matches!(*v, "0" | "1")
                    && (*v == "1") != (self.d.doc.header["timerLayout"]["full"] == true) =>
            {
                54
            }
            ["layout", "place", v] => match indexed(v, "", 9) {
                Some(k) => 45 + k,
                None => return,
            },
            ["layout", "size", v] => match indexed(v, "", 17) {
                Some(k) if k >= 3 => 597 + k,
                _ => return,
            },
            ["duration" | "countdown", v] if !self.d.timer => {
                let Some(sec) = indexed(v, "", 36000).filter(|n| *n > 0) else {
                    return;
                };
                self.d.doc.header["timerDuration"] = json!(sec);
                self.changed();
                if parts[0] == "duration" {
                    repaint(self.main);
                    return;
                }
                40
            }
            ["timerStart"] if self.d.timer && self.d.deadline.is_none() && self.d.left > 0 => 41,
            ["timerStart"] => 40,
            ["timerPause"] if self.d.deadline.is_some() => 41,
            ["timerStop"] => 42,
            ["score"] => 60,
            ["prev"] => 2,
            ["next"] => 3,
            ["take"] => 1,
            ["hold"] => 4,
            ["pause"] => 5,
            ["hide"] => 6,
            ["seekBack"] => 7,
            ["seekForward"] => 8,
            ["directOn" | "directOff"]
                if !self.d.locked && cmd.ends_with("On") != self.d.direct =>
            {
                12
            }
            ["advanceOn" | "advanceOff"]
                if !self.d.locked && cmd.ends_with("On") != self.d.advance =>
            {
                13
            }
            ["music"] => 80,
            ["mPrev"] => 81,
            ["mNext"] => 82,
            ["duck"] => 83,
            ["stop"] => 94,
            ["yaPrev"] => 91,
            ["yaToggle"] => 92,
            ["yaNext"] => 93,
            _ => {
                if let Some(i) = indexed(cmd, "cue", self.items.len()) {
                    self.action(Action::Select(i));
                    return;
                }
                if let Some(i) = indexed(cmd, "pad", 12) {
                    1100 + i
                } else if let Some(i) = indexed(cmd, "song", 10000) {
                    10000 + i
                } else if self.d.locked {
                    return;
                } else if let Some(i) = indexed(cmd, "upSong", 1000) {
                    20000 + i
                } else if let Some(i) = indexed(cmd, "downSong", 1000) {
                    21000 + i
                } else {
                    return;
                }
            }
        };
        self.command(n)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits() {
        for cmd in [
            "next",
            "take",
            "macro:a:0",
            "yaNext",
            "pad1",
            "music",
            "catalog",
        ] {
            assert!(!permitted(cmd, true))
        }
        assert!(permitted("timerStart", true));
        assert!(permitted("point:test:0:+", true))
    }
    #[test]
    fn local() {
        let p = Phone::bind("127.0.0.1".parse().unwrap()).unwrap();
        let (url, key) = p.url.split_once("/#").unwrap();
        let addr = &url[7..];
        let post = |path: &str, k: &str, cmd: &str| {
            let mut s = TcpStream::connect(addr).unwrap();
            let payload = json!({"key":k,"cmd":cmd}).to_string();
            write!(s,"POST /{path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",payload.len()).unwrap();
            s.write_all(payload.as_bytes()).unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out.starts_with("HTTP/1.1 200")
        };
        assert!(!post("cmd", "bad", "timerStart"));
        assert!(!post("cmd", key, "take"));
        assert!(!post("catalog", key, ""));
        assert!(!post("preview", key, ""));
        assert!(post("cmd", key, "timerStart"));
        assert_eq!(p.rx.try_recv().unwrap(), "timerStart");
        p.data.lock().unwrap().helper = false;
        assert!(post("cmd", key, "take"));
        assert_eq!(p.rx.try_recv().unwrap(), "take")
    }
}

#[test]
fn private_interfaces_only() {
    let ips = addresses();
    assert!(ips.iter().all(Ipv4Addr::is_private));
    assert!(ips.windows(2).all(|pair| pair[0] < pair[1]));
}

impl App {
    pub unsafe fn verify_remote_actions(&mut self) {
        assert!(self.test && self.d.phone.is_some());
        let index = self.selected;
        let old_layout = self.d.doc.header["timerLayout"].clone();
        let duration = self.d.doc.header["timerDuration"].clone();
        let catalog = self.d.phone.as_ref().unwrap().catalog_id.clone();
        let roster = self.d.phone.as_ref().unwrap().roster.clone();
        let manual = self.d.audio.manual;
        self.remote("pick:stale:1");
        assert_eq!(self.selected, index);
        self.remote(&format!("pick:{catalog}:0"));
        assert_eq!(self.selected, 0);
        self.remote("next");
        assert_eq!(self.selected, 1);
        self.remote("prev");
        assert_eq!(self.selected, 0);
        self.remote("take");
        assert!(Arc::ptr_eq(self.live.as_ref().unwrap(), &self.items[0]));
        self.remote("pause");
        assert!(self.d.hold);
        self.remote("pause");
        assert!(!self.d.hold);
        self.remote("directOn");
        assert!(self.d.direct);
        self.remote("advanceOn");
        assert!(self.d.advance && !self.d.direct);
        self.remote("advanceOff");
        assert!(!self.d.advance);
        self.remote("duck");
        assert_ne!(self.d.audio.manual, manual);
        self.remote("duck");
        for i in 0..9 {
            self.remote(&format!("layout:place:{i}"));
            assert_eq!(self.d.doc.header["timerLayout"]["place"], i);
        }
        for i in 3..=16 {
            self.remote(&format!("layout:size:{i}"));
            assert_eq!(self.d.doc.header["timerLayout"]["size"], i);
        }
        self.remote("layout:full:1");
        assert_eq!(self.d.doc.header["timerLayout"]["full"], true);
        self.remote("layout:full:0");
        self.remote("countdown:90");
        assert!(self.d.deadline.is_some());
        self.remote("timerPause");
        assert!(self.d.deadline.is_none());
        self.remote("timerStart");
        assert!(self.d.deadline.is_some());
        self.remote("timerStop");
        assert!(!self.d.timer);
        self.remote("score");
        assert!(self.d.board);
        self.remote("score");
        let before = self.d.scores[0];
        self.remote("point:expired:0:+");
        assert_eq!(self.d.scores[0], before);
        for sign in ["+", "-"] {
            self.remote(&format!("point:{roster}:0:{sign}"));
        }
        assert_eq!(before, self.d.scores[0]);
        self.remote("hide");
        assert!(self.live.is_none());
        self.d.doc.header["timerLayout"] = old_layout;
        self.d.doc.header["timerDuration"] = duration;
        self.select(index);
        self.remote("take");
        assert!(self.live.is_none());
        self.d.helper = true;
        self.remote("prev");
        assert_eq!(self.selected, index);
        self.d.helper = false;
        self.d.audio.manual = manual;
        println!("remote state, source guard, timer, score, modes OK");
    }
}
