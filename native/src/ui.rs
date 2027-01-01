use super::*;
use std::ptr::null_mut;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY,
};
#[derive(Default)]
pub struct Buffer {
    pub(crate) dc: HDC,
    bitmap: HBITMAP,
    original: HGDIOBJ,
    width: i32,
    height: i32,
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            if !self.dc.is_invalid() {
                SelectObject(self.dc, self.original);
                let _ = DeleteObject(self.bitmap);
                let _ = DeleteDC(self.dc);
            }
        }
    }
}
impl Buffer {
    pub(crate) unsafe fn new(target: HDC, width: i32, height: i32) -> Option<Self> {
        if width <= 0 || height <= 0 {
            return None;
        }
        let dc = CreateCompatibleDC(target);
        if dc.is_invalid() {
            return None;
        }
        let bitmap = CreateCompatibleBitmap(target, width, height);
        if bitmap.is_invalid() {
            let _ = DeleteDC(dc);
            return None;
        }
        let original = SelectObject(dc, bitmap);
        if original.is_invalid() {
            let _ = DeleteObject(bitmap);
            let _ = DeleteDC(dc);
            return None;
        }
        Some(Self {
            dc,
            bitmap,
            original,
            width,
            height,
        })
    }
    pub unsafe fn draw(&mut self, target: HDC, r: RECT, render: impl FnOnce(HDC)) {
        if self.width != r.right || self.height != r.bottom || self.dc.is_invalid() {
            let Some(buf) = Self::new(target, r.right, r.bottom) else {
                render(target);
                return;
            };
            *self = buf;
        }
        let state = SaveDC(self.dc);
        render(self.dc);
        let _ = RestoreDC(self.dc, state);
        let _ = BitBlt(target, 0, 0, r.right, r.bottom, self.dc, 0, 0, SRCCOPY);
    }
}
// The stream must remain alive until GdipDisposeImage, including delayed decoding.
pub struct Image(*mut GpImage, RefCell<Vec<Buffer>>, Option<IStream>);
impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.0);
            self.2.take();
        }
    }
}
impl Image {
    pub unsafe fn from_bytes(bytes: &[u8]) -> Option<Rc<Self>> {
        let stream = windows::Win32::UI::Shell::SHCreateMemStream(Some(bytes))?;
        let mut raw = null_mut();
        if GdipLoadImageFromStream(&stream, &mut raw) == Ok && !raw.is_null() {
            Some(Rc::new(Self(raw, RefCell::default(), Some(stream))))
        } else {
            None
        }
    }

    pub unsafe fn load(item: &Cue) -> Option<Rc<Self>> {
        let mut raw = null_mut();
        let memory = if item.pending() {
            frames::embedded(item, 1).ok()?.pop()
        } else {
            item.image_bytes()
        };
        if let Some(image) = memory.as_deref().and_then(|bytes| Self::from_bytes(bytes)) {
            return Some(image);
        }
        if item.pending() {
            return None;
        }
        let path = HSTRING::from(item.path().ok()?.as_os_str());
        if item.kind == Kind::Image
            && !item
                .path()
                .ok()?
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("webp"))
        {
            if GdipLoadImageFromFile(&path, &mut raw) != Ok {
                return None;
            }
        } else if matches!(item.kind, Kind::Video | Kind::Image) {
            let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&path, None).ok()?;
            let h = factory
                .GetImage(
                    if item.kind == Kind::Image {
                        SIZE { cx: 2560, cy: 2560 }
                    } else {
                        SIZE { cx: 512, cy: 288 }
                    },
                    SIIGBF_THUMBNAILONLY,
                )
                .ok()?;
            let mut bmp = null_mut();
            let status = GdipCreateBitmapFromHBITMAP(h, None, &mut bmp);
            let _ = DeleteObject(h);
            if status != Ok {
                return None;
            }
            raw = bmp.cast()
        }
        if raw.is_null() {
            None
        } else {
            Some(Rc::new(Self(raw, RefCell::default(), None)))
        }
    }
    unsafe fn paint(&self, dc: HDC, r: RECT) {
        self.render(dc, r, true)
    }
    unsafe fn render(&self, dc: HDC, r: RECT, cacheable: bool) {
        let (mut w, mut h) = (0, 0);
        GdipGetImageWidth(self.0, &mut w);
        GdipGetImageHeight(self.0, &mut h);
        if w == 0 || h == 0 {
            return;
        }
        let scale =
            ((r.right - r.left) as f64 / w as f64).min((r.bottom - r.top) as f64 / h as f64);
        let (x, y) = ((scale * w as f64) as i32, (scale * h as f64) as i32);
        let left = (r.left + r.right - x) / 2;
        let top = (r.top + r.bottom - y) / 2;
        if x <= 0 || y <= 0 || !RectVisible(dc, &rect(left, top, x, y)).as_bool() {
            return;
        }
        let draw = |dest: HDC, l: i32, t: i32| {
            let mut g = null_mut();
            if GdipCreateFromHDC(dest, &mut g) != Ok {
                return false;
            }
            let result = GdipDrawImageRectI(g, self.0, l, t, x, y);
            GdipDeleteGraphics(g);
            result == Ok
        };
        // Cache only small operator surfaces. Large projector frames and transparent
        // logos are rendered directly against their own backgrounds.
        if !cacheable || x > 1600 || y > 1000 {
            draw(dc, left, top);
            return;
        }
        let mut cache = self.1.borrow_mut();
        if let Some(i) = cache.iter().position(|b| b.width == x && b.height == y) {
            let hit = cache.remove(i);
            cache.push(hit);
        } else {
            let Some(b) = Buffer::new(dc, x, y) else {
                draw(dc, left, top);
                return;
            };
            fill(b.dc, rect(0, 0, x, y), 0x030407);
            if !draw(b.dc, 0, 0) {
                return;
            }
            if cache.len() >= 2 {
                cache.remove(0);
            }
            cache.push(b);
        }
        let _ = BitBlt(dc, left, top, x, y, cache.last().unwrap().dc, 0, 0, SRCCOPY);
    }
}
const TEXT: u32 = 0xf0f3ff;
const SOFT: u32 = 0xb1b5c5;
const PANEL: u32 = 0x1b1d25;
const BTN: u32 = 0x2c2e39;
const AMBER: u32 = 0xffc05b;
const RED: u32 = 0xff747f;
const DARK: u32 = 0x101116;
pub fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn rgb(c: u32) -> COLORREF {
    let c = if c == BLUE {
        ACCENT.with(|a| a.get())
    } else {
        c
    };
    COLORREF(c.swap_bytes() >> 8)
}
unsafe fn fill(dc: HDC, r: RECT, c: u32) {
    let b = CreateSolidBrush(rgb(c));
    FillRect(dc, &r, b);
    let _ = DeleteObject(b);
}
unsafe fn txt(
    dc: HDC,
    r: RECT,
    s: &str,
    size: i32,
    color: u32,
    bold: bool,
    flags: DRAW_TEXT_FORMAT,
) {
    let font = CreateFontW(
        -size,
        0,
        0,
        0,
        if bold { 650 } else { 400 },
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        w!("Segoe UI"),
    );
    let old = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, rgb(color));
    let mut r = r;
    let mut wide = s.encode_utf16().collect::<Vec<_>>();
    DrawTextW(dc, &mut wide, &mut r, flags | DT_NOPREFIX | DT_END_ELLIPSIS);
    SelectObject(dc, old);
    let _ = DeleteObject(font);
}
unsafe fn text(dc: HDC, r: RECT, s: &str, size: i32, color: u32, bold: bool) {
    txt(dc, r, s, size, color, bold, DT_SINGLELINE | DT_VCENTER)
}
unsafe fn center(dc: HDC, r: RECT, s: &str, size: i32, color: u32) {
    txt(
        dc,
        r,
        s,
        size,
        color,
        true,
        DT_CENTER | DT_SINGLELINE | DT_VCENTER,
    )
}
unsafe fn rounded(dc: HDC, r: RECT, c: u32) {
    let b = CreateSolidBrush(rgb(c));
    let old = SelectObject(dc, b);
    let pen = SelectObject(dc, GetStockObject(NULL_PEN));
    let _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, 16, 16);
    SelectObject(dc, pen);
    SelectObject(dc, old);
    let _ = DeleteObject(b);
}
pub unsafe fn frame(dc: HDC, r: RECT, item: Option<&Cue>, img: Option<&Image>, stage: bool) {
    fill(dc, r, 0x030407);
    let Some(cue) = item else {
        if !stage {
            center(dc, r, "Чёрный экран", 16, SOFT)
        }
        return;
    };
    if let Some(pic) = img {
        pic.paint(dc, r);
        return;
    }
    let width = r.right - r.left;
    let mid = (r.bottom + r.top) / 2;
    if cue.kind == Kind::Text {
        fill(dc, r, 0x17284b);
        let size = (width * 3 / (cue.title.chars().count().max(10) as i32 * 2))
            .clamp(16, width.max(100) / 6);
        center(
            dc,
            rect(r.left + 10, mid - size / 2, width - 20, size * 3 / 2),
            &cue.title,
            size,
            TEXT,
        );
        center(
            dc,
            rect(r.left, mid - size, width, size / 2),
            &cue.subtitle,
            (size / 4).max(10),
            AMBER,
        )
    } else if !stage {
        center(
            dc,
            r,
            match cue.kind {
                Kind::Unsupported => "Недоступно в прототипе",
                Kind::Video => "▶   Видео",
                _ => "Изображение недоступно",
            },
            16,
            SOFT,
        )
    }
}
pub fn time(s: f64) -> String {
    let s = s as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}
include!("face.rs");
#[path = "dialog.rs"]
pub mod dialog;
pub unsafe fn snapshot(app: &mut App, path: &OsString) {
    if std::path::Path::new(path).exists() {
        return;
    }
    let dc = GetDC(None);
    let tmp = CreateCompatibleDC(dc);
    let (w, h) = if path.to_string_lossy().contains("small.png") {
        (940, 660)
    } else {
        (1366, 900)
    };
    let bmp = CreateCompatibleBitmap(dc, w, h);
    let old = SelectObject(tmp, bmp);
    scaled(app, tmp, w, h);
    if app.test
        && std::env::var_os("KADR_TEST_SCROLL").is_some()
        && !app.d.qr
        && path == &std::env::var_os("KADR_TEST_SNAPSHOT").unwrap()
    {
        let wait = Instant::now();
        while !app.d.thumbs.wanted.is_empty() && wait.elapsed().as_secs() < 5 {
            app.d.thumbs.poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let loaded = app
            .d
            .thumbs
            .list
            .iter()
            .filter(|(_, pic)| pic.is_some())
            .count();
        let scroll = app.d.scroll;
        let mut buf = Buffer::default();
        let mut times = vec![];
        for i in 0..60 {
            app.d.scroll = (i * 17) % (app.d.max_scroll + 1);
            let start = Instant::now();
            buf.draw(tmp, rect(0, 0, w, h), |dc| paint(app, dc, w, h));
            let _ = GdiFlush();
            times.push(start.elapsed().as_micros());
        }
        times.sort();
        println!(
            "thumbs={loaded} scroll_us median={} p95={}",
            times[30], times[56]
        );
        app.d.scroll = scroll;
        paint(app, tmp, w, h);
    }
    SelectObject(tmp, old);
    let mut g = null_mut();
    if GdipCreateBitmapFromHBITMAP(bmp, None, &mut g) == Ok {
        GdipSaveImageToFile(
            g.cast(),
            &HSTRING::from(path.as_os_str()),
            &windows::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e),
            std::ptr::null(),
        );
        GdipDisposeImage(g.cast());
    }
    let _ = DeleteObject(bmp);
    let _ = DeleteDC(tmp);
    ReleaseDC(None, dc);
}
pub unsafe fn overlay(app: &App, dc: HDC, r: RECT) {
    let d = &app.d;
    let (w, h) = (r.right, r.bottom);
    let header = &d.doc.header;
    fill(dc, r, DARK);
    if d.board {
        let names = d.names();
        let mut order: Vec<_> = (0..names.len()).collect();
        if header["extras"]["sortScore"] == true {
            order.sort_by_key(|i| std::cmp::Reverse(d.scores[*i]))
        }
        let cols = if names.len() > 6 { 3 } else { 2 };
        let rows = names.len().div_ceil(cols) as i32;
        let cw = w / cols as i32;
        let ch = (h - h / 9) / rows;
        center(
            dc,
            rect(0, 0, w, h / 9),
            "Т А Б Л О",
            (h / 22).max(16),
            TEXT,
        );
        for (pos, i) in order.iter().copied().enumerate() {
            let x = (pos % cols) as i32 * cw;
            let y = (pos / cols) as i32 * ch + h / 9;
            let style = &header["extras"]["scoreStyle"][i];
            let c = style["color"]
                .as_str()
                .and_then(desk::color)
                .unwrap_or(0x4673cc);
            rounded(dc, rect(x + 10, y + 8, cw - 20, ch - 16), PANEL);
            if d.reveal.is_some_and(|k| pos + k < names.len()) {
                center(dc, rect(x, y, cw, ch), "•••", 36, SOFT);
                continue;
            }
            fill(dc, rect(x + 20, y + ch - 18, cw - 40, 6), c);
            center(
                dc,
                rect(x + 14, y + ch / 10, cw - 28, ch / 4),
                &names[i],
                (cw / 12).min(ch / 6),
                TEXT,
            );
            if let Some(Some(img)) = d.logos.get(i) {
                img.render(dc, rect(x + 18, y + ch / 2, cw / 6, ch / 4), false)
            }
            center(
                dc,
                rect(x, y + ch / 3, cw, ch * 3 / 5),
                &d.scores[i].to_string(),
                (cw / 4).min(ch / 2),
                AMBER,
            );
        }
    } else if d.hold {
        frame(dc, r, Some(&d.doc.poster()), d.poster.as_deref(), true)
    }
}
pub unsafe fn timer(dc: HDC, r: RECT, seconds: u64) {
    fill(dc, r, DARK);
    center(
        dc,
        r,
        &time(seconds as f64),
        (r.right / 4).min(r.bottom * 4 / 5),
        if seconds <= 10 { RED } else { TEXT },
    )
}
pub unsafe fn postcard(c: &Cue) -> Option<String> {
    if c.raw["sourceCue"].is_object() || c.pending() || c.kind == Kind::Unsupported {
        return None;
    }
    let img = Image::load(c);
    cached_postcard(c, img.as_deref())
}
pub unsafe fn cached_postcard(c: &Cue, img: Option<&Image>) -> Option<String> {
    phone_image(c, img, 192, 108)
}
pub unsafe fn phone_image(c: &Cue, img: Option<&Image>, w: i32, h: i32) -> Option<String> {
    if c.raw["sourceCue"].is_object() {
        return None;
    }
    let dc = GetDC(None);
    let tmp = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, w, h);
    let old = SelectObject(tmp, bmp);
    frame(tmp, rect(0, 0, w, h), Some(c), img, false);
    SelectObject(tmp, old);
    let mut g = null_mut();
    let result = GdipCreateBitmapFromHBITMAP(bmp, None, &mut g);
    let _ = DeleteObject(bmp);
    let _ = DeleteDC(tmp);
    ReleaseDC(None, dc);
    if result != Ok {
        return None;
    }
    let pic = Image(g.cast(), RefCell::default(), None);
    let stream = StructuredStorage::CreateStreamOnHGlobal(None, true).ok()?;
    if GdipSaveImageToStream(
        pic.0,
        &stream,
        &windows::core::GUID::from_u128(0x557cf401_1a04_11d3_9a73_0000f81ef32e),
        std::ptr::null(),
    ) != Ok
    {
        return None;
    }
    stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
    let mut bytes = vec![0u8; (w * h * 4) as usize];
    let mut len = 0;
    stream
        .Read(
            bytes.as_mut_ptr().cast(),
            bytes.len() as u32,
            Some(&mut len),
        )
        .ok()
        .ok()?;
    bytes.truncate(len as usize);
    Some(data_uri("jpeg", &bytes))
}
pub fn data_uri(kind: &str, bytes: &[u8]) -> String {
    let mut url = format!("data:image/{kind};base64,");
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for chunk in bytes.chunks(3) {
        let value = (chunk[0] as usize) << 16
            | (chunk.get(1).copied().unwrap_or(0) as usize) << 8
            | chunk.get(2).copied().unwrap_or(0) as usize;
        for j in 0..4 {
            url.push(if j > chunk.len() {
                '='
            } else {
                alphabet[(value >> (18 - 6 * j)) & 63] as char
            })
        }
    }
    url
}

// Only a newly created thumbnail crosses threads, with exclusive ownership.
// No HDC, file-backed Image or Rc leaves its creating thread.
struct Small(*mut GpImage);
unsafe impl Send for Small {}
impl Drop for Small {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.0);
        }
    }
}
impl Small {
    unsafe fn make(c: &Cue) -> Option<Self> {
        let source = Image::load(c)?;
        let (mut w, mut h) = (0, 0);
        GdipGetImageWidth(source.0, &mut w);
        GdipGetImageHeight(source.0, &mut h);
        if w == 0 || h == 0 {
            return None;
        }
        let scale = (192. / w.max(h) as f64).min(1.);
        let mut out = null_mut();
        if GdipGetImageThumbnail(
            source.0,
            ((w as f64 * scale) as u32).max(1),
            ((h as f64 * scale) as u32).max(1),
            &mut out,
            0,
            null_mut(),
        ) == Ok
            && !out.is_null()
        {
            Some(Self(out))
        } else {
            None
        }
    }
    fn image(self) -> Rc<Image> {
        let img = Image(self.0, RefCell::default(), None);
        std::mem::forget(self);
        Rc::new(img)
    }
}
type ThumbResult = (Arc<Cue>, Option<Small>);
pub const THUMBS_READY: u32 = WM_APP + 32;
struct ThumbnailWorker {
    requests: Option<mpsc::Sender<Vec<Arc<Cue>>>>,
    results: mpsc::Receiver<ThumbResult>,
    handle: Option<std::thread::JoinHandle<()>>,
}
impl ThumbnailWorker {
    fn start(window: HWND) -> Option<Self> {
        let (tx, rx) = mpsc::channel::<Vec<Arc<Cue>>>();
        let (out, results) = mpsc::channel();
        let hwnd = window.0 as usize;
        let handle = std::thread::Builder::new()
            .name("thumbnails".into())
            .spawn(move || unsafe {
                let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
                let mut work = Vec::new().into_iter();
                loop {
                    // Never finish a backlog of pages the operator already scrolled past.
                    match rx.try_recv() {
                        Result::Ok(batch) => {
                            work = batch.into_iter();
                            continue;
                        }
                        Err(mpsc::TryRecvError::Disconnected) => break,
                        Err(mpsc::TryRecvError::Empty) => {}
                    }
                    let Some(c) = work.next() else {
                        let Result::Ok(batch) = rx.recv() else { break };
                        work = batch.into_iter();
                        continue;
                    };
                    let image = Small::make(&c);
                    if out.send((c, image)).is_err() {
                        break;
                    }
                    // Transfer ownership via the channel only. The message carries no pointers.
                    let _ = PostMessageW(HWND(hwnd as _), THUMBS_READY, WPARAM(0), LPARAM(0));
                }
                if com {
                    CoUninitialize();
                }
            })
            .ok()?;
        Some(Self {
            requests: Some(tx),
            results,
            handle: Some(handle),
        })
    }
}
impl Drop for ThumbnailWorker {
    fn drop(&mut self) {
        self.requests.take();
        if let Some(worker) = self.handle.take() {
            let _ = worker.join();
        }
    }
}
#[derive(Default)]
pub struct Thumbnails {
    list: Vec<(Arc<Cue>, Option<Rc<Image>>)>,
    wanted: Vec<Arc<Cue>>,
    sent: Vec<Arc<Cue>>,
    worker: Option<ThumbnailWorker>,
}
impl Thumbnails {
    pub fn clear(&mut self) {
        self.list.clear();
        self.wanted.clear();
        self.sent.clear();
        if let Some(tx) = self.worker.as_ref().and_then(|w| w.requests.as_ref()) {
            let _ = tx.send(vec![]);
        }
    }
    pub fn begin(&mut self) {
        self.wanted.clear();
    }
    pub fn cached(&self, c: &Arc<Cue>) -> Option<&Image> {
        self.list
            .iter()
            .find(|(k, _)| Arc::ptr_eq(k, c))?
            .1
            .as_deref()
    }
    fn get(&mut self, c: &Arc<Cue>) -> Option<Rc<Image>> {
        if let Some(i) = self.list.iter().position(|(k, _)| Arc::ptr_eq(k, c)) {
            let hit = self.list.remove(i);
            let image = hit.1.clone();
            self.list.push(hit);
            return image;
        }
        if matches!(c.kind, Kind::Image | Kind::Video) {
            if !self.wanted.iter().any(|a| Arc::ptr_eq(a, c)) {
                self.wanted.push(c.clone());
            }
        }
        None
    }
    pub fn settled(&self) -> bool {
        self.wanted.is_empty()
    }
    pub fn submit(&mut self, window: HWND) {
        // Shell video thumbnails may seek far into multi-GB MP4s. Keep cached
        // thumbnails but defer new video decodes while the stage is playing.
        if disk::PLAY.load(std::sync::atomic::Ordering::Relaxed) {
            self.wanted.retain(|c| c.kind != Kind::Video);
        }
        if self.sent.len() == self.wanted.len()
            && self
                .sent
                .iter()
                .zip(&self.wanted)
                .all(|(a, b)| Arc::ptr_eq(a, b))
        {
            return;
        }
        if self.worker.is_none() {
            self.worker = ThumbnailWorker::start(window);
        }
        if let Some(tx) = self.worker.as_ref().and_then(|w| w.requests.as_ref()) {
            if tx.send(self.wanted.clone()).is_ok() {
                self.sent.clone_from(&self.wanted);
            }
        }
    }
    pub fn poll(&mut self) -> bool {
        let Some(worker) = &self.worker else {
            return false;
        };
        let mut changed = false;
        for (c, img) in worker.results.try_iter() {
            self.sent.retain(|v| !Arc::ptr_eq(v, &c));
            if !self.wanted.iter().any(|v| Arc::ptr_eq(v, &c)) {
                continue;
            }
            self.wanted.retain(|v| !Arc::ptr_eq(v, &c));
            if self.list.len() >= 64 {
                self.list.remove(0);
            }
            self.list.push((c, img.map(Small::image)));
            changed = true;
        }
        changed
    }
}

#[cfg(test)]
mod thumbnail_tests {
    use super::*;
    #[test]
    fn obsolete_pages_are_not_repainted() {
        let (tx, requests) = mpsc::channel();
        let (out, results) = mpsc::channel();
        let worker = ThumbnailWorker {
            requests: Some(tx),
            results,
            handle: None,
        };
        let mut thumbs = Thumbnails {
            worker: Some(worker),
            ..Default::default()
        };
        let a = Arc::new(Cue::text("A", ""));
        let b = Arc::new(Cue::text("B", ""));
        thumbs.wanted.push(a.clone());
        thumbs.submit(HWND::default());
        thumbs.submit(HWND::default());
        assert_eq!(requests.try_iter().count(), 1);
        thumbs.begin();
        thumbs.wanted.push(b.clone());
        thumbs.submit(HWND::default());
        assert!(Arc::ptr_eq(&requests.try_recv().unwrap()[0], &b));
        out.send((a, None)).unwrap();
        assert!(!thumbs.poll());
        assert!(!thumbs.settled());
        out.send((b.clone(), None)).unwrap();
        assert!(thumbs.poll());
        assert!(thumbs.settled());
        assert_eq!(thumbs.list.len(), 1);
        thumbs.clear();
        out.send((b, None)).unwrap();
        assert!(!thumbs.poll());
        assert!(thumbs.list.is_empty());
    }
}
thread_local! {static ACCENT:std::cell::Cell<u32>=const{std::cell::Cell::new(BLUE)};}
pub unsafe fn scaled(a: &mut App, dc: HDC, w: i32, h: i32) {
    let z = if a.test {
        a.d.ctrl.view.zoom(rect(0, 0, w, h))
    } else {
        a.scale()
    };
    let old = ACCENT.with(|c| c.replace(a.d.ctrl.view.accent()));
    if z == 100 {
        paint(a, dc, w, h)
    } else {
        let (x, y) = (w * 100 / z, h * 100 / z);
        let mut b = std::mem::take(&mut a.d.ctrl.view.canvas);
        if (b.width, b.height) != (x, y) {
            b = Buffer::new(dc, x, y).unwrap_or_default()
        }
        if !b.dc.is_invalid() {
            let save = SaveDC(b.dc);
            paint(a, b.dc, x, y);
            let _ = RestoreDC(b.dc, save);
            let state = SaveDC(dc);
            SetStretchBltMode(dc, HALFTONE);
            let _ = SetBrushOrgEx(dc, 0, 0, None);
            let _ = StretchBlt(dc, 0, 0, w, h, b.dc, 0, 0, x, y, SRCCOPY);
            let _ = RestoreDC(dc, state);
        } else {
            paint(a, dc, w, h)
        }
        a.d.ctrl.view.canvas = b;
    }
    ACCENT.with(|c| c.set(old));
}
unsafe fn peek_frame(dc: HDC, v: &view::View, w: i32, h: i32) {
    let Some((ms, x, y, id, _)) = v.peek else {
        return;
    };
    let image = v
        .bmp
        .as_ref()
        .filter(|b| b.0 == id && b.1 == ms && b.2.len() > 54);
    let x = (x - 99).clamp(0, (w - 198).max(0));
    let height = if image.is_some() { 145 } else { 32 };
    let y = (y + 3).min(h - height);
    rounded(dc, rect(x, y, 198, height), 0x293044);
    if let Some((_, _, bmp)) = image {
        let width = i32::from_le_bytes(bmp[18..22].try_into().unwrap());
        let ht = i32::from_le_bytes(bmp[22..26].try_into().unwrap());
        let mut info = BITMAPINFO::default();
        let hdr = &mut info.bmiHeader;
        hdr.biSize = 40;
        hdr.biWidth = width;
        hdr.biHeight = ht;
        hdr.biPlanes = 1;
        hdr.biBitCount = 32;
        let k = (188. / width as f64).min(106. / ht as f64);
        let (a, b) = ((k * width as f64) as i32, (k * ht as f64) as i32);
        StretchDIBits(
            dc,
            x + (198 - a) / 2,
            y + 5 + (106 - b) / 2,
            a,
            b,
            0,
            0,
            width,
            ht,
            Some(bmp[54..].as_ptr().cast()),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
    center(
        dc,
        rect(x, y + height - 32, 198, 32),
        &time(ms as f64 / 1000.),
        14,
        AMBER,
    );
}
