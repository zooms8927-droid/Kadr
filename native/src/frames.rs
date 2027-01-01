use super::*;
use windows::{
    Foundation::TimeSpan,
    Media::Editing::*,
    Storage::{StorageFile, Streams::DataReader},
    Win32::System::WinRT::*,
};
pub fn frames(cue: &Cue) -> windows::core::Result<Vec<String>> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? }
    let result = if cue.video_range().is_some() {
        unsafe { embedded(cue, 4).map(|v| v.iter().map(|b| ui::data_uri("bmp", b)).collect()) }
    } else {
        read(cue)
    };
    unsafe { RoUninitialize() }
    result
}
fn read(cue: &Cue) -> windows::core::Result<Vec<String>> {
    let path = cue.path().map_err(|_| windows::core::Error::from(E_FAIL))?;
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.get()?;
    let clip = MediaClip::CreateFromFileAsync(&file)?.get()?;
    let movie = MediaComposition::new()?;
    movie.Clips()?.Append(&clip)?;
    let duration = movie.Duration()?.Duration;
    let begin = (cue.start * 1e7) as i64;
    let end = if cue.end > cue.start {
        duration.min((cue.end * 1e7) as i64)
    } else {
        duration
    };
    let mut result = vec![];
    for i in 0..4 {
        if crate::disk::PLAY.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        let time = TimeSpan {
            Duration: begin + (end - begin) / 8 * (i * 2 + 1),
        };
        let image = movie
            .GetThumbnailAsync(time, 240, 135, VideoFramePrecision::NearestFrame)?
            .get()?;
        let n = image.Size()?;
        if n > 300000 {
            break;
        }
        let reader = DataReader::CreateDataReader(&image.GetInputStreamAt(0)?)?;
        reader.LoadAsync(n as u32)?.get()?;
        let mut bytes = vec![0; n as usize];
        reader.ReadBytes(&mut bytes)?;
        let kind = if bytes.starts_with(&[255, 216]) {
            "jpeg"
        } else if bytes.starts_with(b"\x89PNG") {
            "png"
        } else if bytes.starts_with(b"BM") {
            "bmp"
        } else {
            break;
        };
        result.push(ui::data_uri(kind, &bytes));
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_clip() {
        if let Some(path) = std::env::var_os("KADR_TEST_VIDEO") {
            let mut doc = show::Project::default();
            let cue = doc.add(&PathBuf::from(path)).unwrap();
            let v = frames(&cue).unwrap();
            assert_eq!(v.len(), 4);
            assert_ne!(v[0], v[3])
        }
    }
}

// Obtain small preview frames without expanding a .kadr video into TEMP.
pub unsafe fn embedded(c: &Cue, count: usize) -> windows::core::Result<Vec<Vec<u8>>> {
    probe_frames(c, count, &mut 0.)
}
pub unsafe fn probe_frames(
    c: &Cue,
    count: usize,
    length: &mut f64,
) -> windows::core::Result<Vec<Vec<u8>>> {
    use windows::core::{GUID, PROPVARIANT};
    use windows::Win32::Media::MediaFoundation::*;
    video::init()?;
    let (path, offset, len, ext) = c.video_range().ok_or(E_INVALIDARG)?;
    let source = segment::open(path, offset, len, Arc::default())?;
    let bytes = MFCreateMFByteStreamOnStream(&source)?;
    if let Ok(attrs) = windows::core::Interface::cast::<IMFAttributes>(&bytes) {
        let mime = match ext {
            "mp4" | "mov" | "m4v" => "video/mp4",
            "webm" => "video/webm",
            "wmv" => "video/x-ms-wmv",
            _ => "video/avi",
        };
        let _ = attrs.SetString(&MF_BYTESTREAM_CONTENT_TYPE, &HSTRING::from(mime));
        let _ = attrs.SetString(
            &MF_BYTESTREAM_ORIGIN_NAME,
            &HSTRING::from(format!("kadr-stream.{ext}")),
        );
    }
    let mut a = None;
    MFCreateAttributes(&mut a, 1)?;
    let a = a.unwrap();
    a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
    let reader = MFCreateSourceReaderFromByteStream(&bytes, &a)?;
    let i = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
    reader.SetStreamSelection(i, true)?;
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
    reader.SetCurrentMediaType(i, None, &t)?;
    let t = reader.GetCurrentMediaType(i)?;
    let dims = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
    let (w, h) = ((dims >> 32) as usize, dims as u32 as usize);
    if w == 0 || h == 0 || w > 16384 || h > 16384 {
        return Err(E_INVALIDARG.into());
    }
    let stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).unwrap_or(w as u32 * 4) as i32;
    let pitch = stride.unsigned_abs() as usize;
    if pitch < w * 4 {
        return Err(E_INVALIDARG.into());
    }
    let duration = reader
        .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
        .ok()
        .and_then(|d| u64::try_from(&d).ok())
        .unwrap_or_default() as f64
        / 1e7;
    *length = duration;
    let end = if c.end > c.start {
        c.end.min(duration)
    } else {
        duration
    };
    let mut result = vec![];
    for index in 0..count {
        if index > 0 && disk::PLAY.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        let seconds = c.start + (end - c.start).max(0.) * index as f64 / count as f64;
        if seconds > 0. {
            reader
                .SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from((seconds * 1e7) as i64))?;
        }
        for _ in 0..8 {
            let mut sample = None;
            let (mut actual, mut flags, mut time) = (0, 0, 0);
            reader.ReadSample(
                i,
                0,
                Some(&mut actual),
                Some(&mut flags),
                Some(&mut time),
                Some(&mut sample),
            )?;
            let Some(frame) = sample else { continue };
            let buffer = frame.ConvertToContiguousBuffer()?;
            let mut ptr = std::ptr::null_mut();
            let mut length = 0;
            buffer.Lock(&mut ptr, None, Some(&mut length))?;
            if !ptr.is_null() && length as usize >= pitch * h {
                let pixels = std::slice::from_raw_parts(ptr, length as usize);
                let scale = 240. / w.max(h) as f64;
                let (tw, th) = (
                    ((w as f64 * scale) as usize).max(1),
                    ((h as f64 * scale) as usize).max(1),
                );
                let size = 54 + tw * th * 4;
                let mut bmp = vec![0u8; size];
                bmp[..2].copy_from_slice(b"BM");
                for (idx, v) in [
                    (2, size),
                    (10, 54),
                    (14, 40),
                    (18, tw),
                    (22, th),
                    (26, 1 + 32 * 65536),
                ] {
                    bmp[idx..idx + 4].copy_from_slice(&(v as u32).to_le_bytes());
                }
                for y in 0..th {
                    let sy = if stride < 0 {
                        y * h / th
                    } else {
                        h - 1 - y * h / th
                    };
                    for x in 0..tw {
                        let src = sy * pitch + x * w / tw * 4;
                        let dst = 54 + (y * tw + x) * 4;
                        bmp[dst..dst + 3].copy_from_slice(&pixels[src..src + 3]);
                    }
                }
                result.push(bmp)
            }
            buffer.Unlock()?;
            break;
        }
    }
    Ok(result)
}

pub unsafe fn probe_audio(
    path: &std::path::Path,
    base: u64,
    len: u64,
    suffix: &str,
) -> windows::core::Result<()> {
    use windows::core::Interface;
    use windows::Win32::Media::MediaFoundation::*;
    video::init()?;
    let data = segment::open(path, base, len, Arc::default())?;
    let bs = MFCreateMFByteStreamOnStream(&data)?;
    if let Ok(attrs) = bs.cast::<IMFAttributes>() {
        attrs.SetString(
            &MF_BYTESTREAM_ORIGIN_NAME,
            &HSTRING::from(format!("audio.{suffix}")),
        )?;
    }
    let reader = MFCreateSourceReaderFromByteStream(&bs, None)?;
    let track = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
    reader.SetStreamSelection(track, true)?;
    let media = MFCreateMediaType()?;
    media.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
    media.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
    reader.SetCurrentMediaType(track, None, &media)?;
    for _ in 0..12 {
        let mut sample = None;
        let mut flags = 0;
        reader.ReadSample(track, 0, None, Some(&mut flags), None, Some(&mut sample))?;
        if let Some(s) = sample {
            if s.GetTotalLength()? > 0 {
                return Ok(());
            }
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            break;
        }
    }
    Err(E_FAIL.into())
}
