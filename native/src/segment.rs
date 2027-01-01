//! Read-only, seekable view of one embedded video. All offsets are relative to that asset.
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};
use windows::{
    core::{implement, Result, HRESULT},
    Win32::{Foundation::*, System::Com::*},
};
struct Range {
    file: Arc<Mutex<(File, Option<u64>)>>,
    base: u64,
    len: u64,
    pos: u64,
    bytes: Arc<AtomicU64>,
}
impl Range {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = (self.len.saturating_sub(self.pos)).min(buf.len() as u64) as usize;
        if n == 0 {
            return Ok(0);
        }
        let mut file = self
            .file
            .lock()
            .map_err(|_| std::io::Error::other("file"))?;
        // Clones share a file pointer. Invalidate it on any failed read/seek.
        let offset = self.base + self.pos;
        if file.1.take() != Some(offset) {
            file.0.seek(SeekFrom::Start(offset))?;
        }
        file.0.read_exact(&mut buf[..n])?;
        file.1 = Some(offset + n as u64);
        self.pos += n as u64;
        self.bytes.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
    fn seek(&mut self, amount: i64, origin: STREAM_SEEK) -> Result<u64> {
        let base = match origin {
            STREAM_SEEK_SET => 0,
            STREAM_SEEK_CUR => self.pos,
            STREAM_SEEK_END => self.len,
            _ => return Err(E_INVALIDARG.into()),
        };
        self.pos = base.checked_add_signed(amount).ok_or(E_INVALIDARG)?;
        Ok(self.pos)
    }
}
#[implement(IStream)]
struct Segment(Mutex<Range>);
pub fn open(path: &std::path::Path, base: u64, len: u64, bytes: Arc<AtomicU64>) -> Result<IStream> {
    let file = File::open(path).map_err(|_| E_FAIL)?;
    if len == 0
        || base
            .checked_add(len)
            .is_none_or(|end| end > file.metadata().map_or(0, |m| m.len()))
    {
        return Err(E_INVALIDARG.into());
    }
    Ok(Segment(Mutex::new(Range {
        file: Arc::new(Mutex::new((file, Some(0)))),
        base,
        len,
        pos: 0,
        bytes,
    }))
    .into())
}
impl ISequentialStream_Impl for Segment_Impl {
    fn Read(&self, p: *mut core::ffi::c_void, cb: u32, n: *mut u32) -> HRESULT {
        unsafe {
            if !n.is_null() {
                *n = 0;
            }
            if cb == 0 {
                return S_OK;
            }
            if p.is_null() {
                return E_POINTER;
            }
            let Ok(mut r) = self.0.lock() else {
                return E_FAIL;
            };
            let Ok(count) = r.read(std::slice::from_raw_parts_mut(p.cast(), cb as usize)) else {
                return E_FAIL;
            };
            if !n.is_null() {
                *n = count as u32;
            }
            if count == cb as usize {
                S_OK
            } else {
                S_FALSE
            }
        }
    }
    fn Write(&self, _: *const core::ffi::c_void, _: u32, _: *mut u32) -> HRESULT {
        STG_E_ACCESSDENIED
    }
}
impl IStream_Impl for Segment_Impl {
    fn Seek(&self, d: i64, o: STREAM_SEEK, out: *mut u64) -> Result<()> {
        let pos = self.0.lock().map_err(|_| E_FAIL)?.seek(d, o)?;
        if !out.is_null() {
            unsafe {
                *out = pos;
            }
        }
        Ok(())
    }
    fn Stat(&self, p: *mut STATSTG, _: &STATFLAG) -> Result<()> {
        if p.is_null() {
            return Err(E_POINTER.into());
        }
        let r = self.0.lock().map_err(|_| E_FAIL)?;
        unsafe {
            *p = STATSTG {
                r#type: STGTY_STREAM.0 as u32,
                cbSize: r.len,
                grfMode: STGM_READ,
                ..Default::default()
            };
        }
        Ok(())
    }
    fn Clone(&self) -> Result<IStream> {
        let r = self.0.lock().map_err(|_| E_FAIL)?;
        let file = r.file.clone();
        Ok(Segment(Mutex::new(Range {
            file,
            base: r.base,
            len: r.len,
            pos: r.pos,
            bytes: r.bytes.clone(),
        }))
        .into())
    }
    fn SetSize(&self, _: u64) -> Result<()> {
        Err(STG_E_ACCESSDENIED.into())
    }
    fn CopyTo(&self, _: Option<&IStream>, _: u64, _: *mut u64, _: *mut u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Commit(&self, _: &STGC) -> Result<()> {
        Ok(())
    }
    fn Revert(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_read_seek_and_clone() {
        let path = std::env::temp_dir().join(format!(
            "segment-{:?}.bin",
            windows::core::GUID::new().unwrap()
        ));
        std::fs::write(&path, b"OUTabcdEND").unwrap();
        let meter = Arc::new(AtomicU64::default());
        assert!(open(&path, u64::MAX, 2, meter.clone()).is_err());
        let s = open(&path, 3, 4, meter.clone()).unwrap();
        unsafe {
            let mut buf = [0u8; 9];
            let mut n = 0;
            assert_eq!(s.Read(buf.as_mut_ptr().cast(), 9, Some(&mut n)), S_FALSE);
            assert_eq!(n, 4);
            assert_eq!(&buf[..4], b"abcd");
            assert!(s.Seek(-5, STREAM_SEEK_END, None).is_err());
            s.Seek(-2, STREAM_SEEK_END, None).unwrap();
            let other = s.Clone().unwrap();
            s.Seek(0, STREAM_SEEK_SET, None).unwrap();
            other
                .Read(buf.as_mut_ptr().cast(), 2, Some(&mut n))
                .ok()
                .unwrap();
            assert_eq!(&buf[..2], b"cd");
            s.Read(buf.as_mut_ptr().cast(), 2, Some(&mut n))
                .ok()
                .unwrap();
            assert_eq!(&buf[..2], b"ab");
            assert_eq!(meter.load(Ordering::Relaxed), 8);
        }
        drop(s);
        std::fs::remove_file(path).unwrap();
    }
}
