use std::{env, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=assets/Kadr.ico");
    println!("cargo:rerun-if-env-changed=KADR_PAYLOAD");

    if std::env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu" {
        println!(
            "cargo:rustc-link-arg={}\\System32\\pdh.dll",
            std::env::var("SystemRoot").unwrap()
        )
    } else {
        println!("cargo:rustc-link-lib=pdh")
    }

    assert_eq!(env::var("CARGO_CFG_TARGET_ARCH").unwrap(), "x86_64");
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icon.obj");
    fs::write(&path, icon_object(include_bytes!("assets/Kadr.ico"))).unwrap();
    println!("cargo:rustc-link-arg={}", path.display());
}

fn word(buf: &mut [u8], p: usize, v: usize) {
    buf[p..p + 2].copy_from_slice(&u16::try_from(v).unwrap().to_le_bytes());
}
fn dword(buf: &mut [u8], p: usize, v: usize) {
    buf[p..p + 4].copy_from_slice(&u32::try_from(v).unwrap().to_le_bytes());
}

// One AMD64 COFF section, usable with both GNU ld and MSVC without an external RC tool.
// Resource tree: type -> numbered image/group -> neutral language -> data entry.
fn icon_object(ico: &[u8]) -> Vec<u8> {
    assert_eq!(&ico[..4], &[0, 0, 1, 0]);
    let n = u16::from_le_bytes(ico[4..6].try_into().unwrap()) as usize;
    let mut group = ico[..6].to_vec();
    let mut blobs = Vec::new();
    for (i, e) in ico[6..6 + n * 16].chunks_exact(16).enumerate() {
        group.extend(&e[..12]);
        group.extend(((i + 1) as u16).to_le_bytes());
        let size = u32::from_le_bytes(e[8..12].try_into().unwrap()) as usize;
        let pos = u32::from_le_bytes(e[12..].try_into().unwrap()) as usize;
        blobs.push(&ico[pos..pos + size]);
    }
    blobs.push(&group);
    let branch = 1usize << 31;
    let groups = 48 + 8 * n;
    let languages = groups + 24;
    let entries = languages + 24 * (n + 1);
    let mut data = vec![0; entries + 16 * (n + 1)];
    word(&mut data, 14, 2);
    for (at, kind, dir, count) in [(16, 3, 32, n), (24, 14, groups, 1)] {
        dword(&mut data, at, kind);
        dword(&mut data, at + 4, branch | dir);
        word(&mut data, dir + 14, count);
    }
    let mut rel = Vec::new();
    for (i, blob) in blobs.iter().enumerate() {
        let (p, id) = if i < n {
            (48 + 8 * i, i + 1)
        } else {
            (groups + 16, 1)
        };
        let lang = languages + i * 24;
        let entry = entries + i * 16;
        dword(&mut data, p, id);
        dword(&mut data, p + 4, branch | lang);
        word(&mut data, lang + 14, 1);
        dword(&mut data, lang + 20, entry);
        let offset = data.len();
        dword(&mut data, entry, offset);
        dword(&mut data, entry + 4, blob.len());
        data.extend_from_slice(blob);
        data.resize(data.len().next_multiple_of(4), 0);
        // IMAGE_REL_AMD64_ADDR32NB against section symbol zero.
        rel.extend((entry as u32).to_le_bytes());
        rel.extend([0, 0, 0, 0, 3, 0]);
    }
    let mut obj = vec![0; 60];
    word(&mut obj, 0, 0x8664);
    word(&mut obj, 2, 1);
    dword(&mut obj, 8, 60 + data.len() + rel.len());
    dword(&mut obj, 12, 1);
    obj[20..25].copy_from_slice(b".rsrc");
    dword(&mut obj, 36, data.len());
    dword(&mut obj, 40, 60);
    dword(&mut obj, 44, 60 + data.len());
    word(&mut obj, 52, n + 1);
    dword(&mut obj, 56, 0x40300040);
    obj.extend(data);
    obj.extend(rel);
    let mut symbol = [0; 18];
    symbol[..5].copy_from_slice(b".rsrc");
    symbol[12] = 1;
    symbol[16] = 3;
    obj.extend(symbol);
    obj.extend(4u32.to_le_bytes());
    obj
}
