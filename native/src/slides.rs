use super::*;
use std::{fs, os::windows::process::CommandExt, path::Path, process::Command};
use windows::{
    Data::Pdf::*,
    Storage::{StorageFile, Streams::*},
    Win32::System::WinRT::*,
};
pub fn supports(ext: &str) -> bool {
    "pdf ppt pptx pptm pps ppsx ppsm pot potx potm odp otp fodp sxi sti"
        .split_whitespace()
        .any(|e| e == ext)
}
fn convert(file: &Path, dir: &Path, ext: &str) -> Result<PathBuf, String> {
    use std::io::Read;
    let mut f = fs::File::open(file).map_err(|e| e.to_string())?;
    let mut head = [0; 512];
    let _ = f.read(&mut head).map_err(|e| e.to_string())?;
    if f.metadata().map_err(|e| e.to_string())?.len() > 268435456
        || !(head.starts_with(b"PK\x03\x04")
            || head.starts_with(&[208, 207, 17, 224, 161, 177, 26, 225])
            || ext == "fodp" && String::from_utf8_lossy(&head).trim_start().starts_with('<'))
    {
        return Err("Проверьте формат презентации и размер до 256 МБ".into());
    }
    let source = dir.join(format!("slides.{ext}"));
    fs::copy(file, &source).map_err(|e| e.to_string())?;
    let pdf = dir.join("slides.pdf");
    for env in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(base) = std::env::var_os(env) {
            let exe = PathBuf::from(base).join("LibreOffice/program/soffice.com");
            if exe.is_file() {
                let profile = format!(
                    "-env:UserInstallation=file:///{}",
                    dir.join("office")
                        .to_string_lossy()
                        .replace('\\', "/")
                        .replace(' ', "%20")
                );
                let _ = Command::new(exe)
                    .creation_flags(0x08000000)
                    .arg(profile)
                    .args(["--headless", "--convert-to", "pdf", "--outdir"])
                    .arg(dir)
                    .arg(&source)
                    .status();
                if pdf.exists() {
                    return Ok(pdf);
                }
            }
        }
    }
    let exe = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows")?)
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let _ = Command::new(exe)
        .creation_flags(0x08000000)
        .args([
            "-NonInteractive",
            "-NoProfile",
            "-Command",
            include_str!("presentation.ps1"),
        ])
        .env("KADR_INPUT", source)
        .env("KADR_OUTPUT", &pdf)
        .status();
    if pdf.is_file() {
        Ok(pdf)
    } else {
        Err("Нужен LibreOffice Impress или PowerPoint. Можно добавить PDF.".into())
    }
}
pub fn render(file: PathBuf) -> Result<Vec<PathBuf>, String> {
    let dir = show::home().join("Slides").join(desk::id());
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ext = file
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    if !supports(&ext) {
        return Err("Формат".into());
    }
    let pdf = if ext == "pdf" {
        std::path::absolute(file).map_err(|e| e.to_string())?
    } else {
        convert(&file, &dir, &ext)?
    };
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).map_err(|e| e.to_string())? }
    let result = pages(pdf, &dir).map_err(|e| e.to_string());
    unsafe { RoUninitialize() }
    result
}
fn pages(pdf: PathBuf, dir: &Path) -> windows::core::Result<Vec<PathBuf>> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(pdf.as_os_str()))?.get()?;
    let doc = PdfDocument::LoadFromFileAsync(&file)?.get()?;
    let mut list = vec![];
    let options = PdfPageRenderOptions::new()?;
    options.SetDestinationWidth(2560)?;
    for i in 0..doc.PageCount()? {
        let page = doc.GetPage(i)?;
        let stream = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&stream, &options)?
            .get()?;
        page.Close()?;
        let len = stream.Size()? as u32;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        reader.LoadAsync(len)?.get()?;
        let mut data = vec![0; len as usize];
        reader.ReadBytes(&mut data)?;
        let path = dir.join(format!("{:04}.png", i + 1));
        fs::write(&path, data).map_err(|_| windows::core::Error::from(E_FAIL))?;
        list.push(path);
    }
    Ok(list)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn static_pdf() {
        let dir = std::env::temp_dir().join(desk::id());
        fs::create_dir(&dir).unwrap();
        let pdf = dir.join("Пример.pdf");
        let mut s = String::from("%PDF-1.4\n");
        let mut refs = String::from("0000000000 65535 f \n");
        for (i, obj) in [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 640 360] /Resources << >> >>",
        ]
        .iter()
        .enumerate()
        {
            refs += &format!("{:010} 00000 n \n", s.len());
            s += &format!("{} 0 obj\n{obj}\nendobj\n", i + 1);
        }
        s += &format!(
            "xref\n0 4\n{refs}trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            s.len()
        );
        fs::write(&pdf, s).unwrap();
        unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() }
        let paths = pages(pdf.clone(), &dir).unwrap();
        unsafe { RoUninitialize() }
        assert_eq!(paths.len(), 1);
        let data = fs::read(&paths[0]).unwrap();
        assert!(data.starts_with(b"\x89PNG"));
        assert_eq!(u32::from_be_bytes(data[16..20].try_into().unwrap()), 2560);
        fs::remove_file(&paths[0]).unwrap();
        fs::remove_file(pdf).unwrap();
        fs::remove_dir(dir).unwrap()
    }
}
