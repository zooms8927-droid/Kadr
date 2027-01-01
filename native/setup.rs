#![windows_subsystem = "windows"]
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use windows::{
    core::{Interface, HSTRING},
    Win32::{
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
const VERSION: &str = env!("CARGO_PKG_VERSION");
const FILES: &[(&str, &[u8])] = include!(env!("KADR_PAYLOAD"));
unsafe fn shortcut(folder: &Path, link: &Path) -> windows::core::Result<()> {
    let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
    shell.SetPath(&HSTRING::from(folder.join("Kadr-Native.exe").as_path()))?;
    shell.SetIconLocation(&HSTRING::from(folder.join("Kadr-Native.exe").as_path()), 0)?;
    shell.SetWorkingDirectory(&HSTRING::from(folder))?;
    let file: IPersistFile = shell.cast()?;
    file.Save(&HSTRING::from(link), true)
}
unsafe fn programs() -> io::Result<PathBuf> {
    let ptr = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None)
        .map_err(io::Error::other)?;
    let value = ptr.to_string();
    CoTaskMemFree(Some(ptr.0.cast()));
    Ok(PathBuf::from(value.map_err(io::Error::other)?))
}
unsafe fn install(root: &Path, links: &Path) -> io::Result<PathBuf> {
    let dir = root.join(format!("Kadr-Native-{VERSION}"));
    let link = links.join(format!("КАДР Native {VERSION}.lnk"));
    if dir.exists() || link.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Эта версия или её ярлык уже существуют. Установка отменена.",
        ));
    }
    fs::create_dir_all(root)?;
    fs::create_dir(&dir)?;
    for (name, data) in FILES {
        let mut f = fs::File::create_new(dir.join(name))?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    shortcut(&dir, &link).map_err(io::Error::other)?;
    Ok(dir)
}
unsafe fn branded_message(
    text: &HSTRING,
    title: &HSTRING,
    style: MESSAGEBOX_STYLE,
) -> MESSAGEBOX_RESULT {
    use windows::core::PCWSTR;
    MessageBoxIndirectW(&MSGBOXPARAMSW {
        cbSize: std::mem::size_of::<MSGBOXPARAMSW>() as u32,
        hInstance: windows::Win32::Foundation::HINSTANCE(
            windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                .unwrap()
                .0,
        ),
        lpszText: PCWSTR(text.as_ptr()),
        lpszCaption: PCWSTR(title.as_ptr()),
        dwStyle: style | MB_USERICON,
        lpszIcon: PCWSTR(1 as *const u16),
        ..Default::default()
    })
}
fn main() {
    unsafe {
        let title = HSTRING::from(format!("КАДР Native {VERSION}"));
        let verify = env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--verify"));
        let result = (|| -> io::Result<()> {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(io::Error::other)?;
            if verify {
                let root = env::current_dir()?.join(format!("Setup-test-{}", std::process::id()));
                fs::create_dir(&root)?;
                let dir = install(&root, &root)?;
                for (file, data) in FILES {
                    assert_eq!(fs::read(dir.join(file))?, *data);
                }
                assert!(install(&root, &root).is_err());
                return Ok(());
            }
            let root = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?)
                .join("Programs");
            let text=format!("Установить КАДР в {}\\Kadr-Native-{VERSION} и добавить ярлык в меню «Пуск»?\n\nДругие версии и пользовательские сценарии останутся на месте.",root.display());
            if branded_message(&HSTRING::from(text), &title, MB_YESNO) != IDYES {
                return Ok(());
            }
            let folder = install(&root, &programs()?)?;
            branded_message(
                &HSTRING::from(format!(
                    "Установлено в {}\nОткройте КАДР через меню «Пуск».",
                    folder.display()
                )),
                &title,
                MB_OK,
            );
            Ok(())
        })();
        if let Err(e) = result {
            if !verify {
                MessageBoxW(
                    None,
                    &HSTRING::from(e.to_string()),
                    &title,
                    MB_OK | MB_ICONERROR,
                );
            }
            std::process::exit(1);
        }
        CoUninitialize();
    }
}
