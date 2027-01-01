"""Portable native Windows distribution. Never writes to the Electron tree."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import json
import tempfile
import subprocess
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parent
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text("utf8"))["package"]["version"]


def notices(output):
    bundled = ROOT / "ThirdPartyNotices.txt"
    if bundled.exists():
        shutil.copyfile(bundled, output)
        return
    registry = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/src"
    packages = tomllib.loads((ROOT / "Cargo.lock").read_text("utf8"))["package"]
    with output.open("w", encoding="utf8") as f:
        for path in sorted((ROOT.parent / "resources/app").glob("RUST-*.txt")):
            print(path.name, path.read_text("utf8"), sep="\n", file=f)
        for p in packages:
            key = p["name"] + "-" + p["version"]
            for folder in registry.glob("*/" + key):
                for path in sorted(folder.iterdir()):
                    if path.is_file() and path.name.lower().startswith(("license", "copying", "notice")):
                        print(key, path.name, path.read_text("utf8"), sep="\n", file=f)
                if p["name"] == "dasp_sample":
                    print(key, "Apache-2.0 (see RUST-LICENSE-APACHE.txt), mitchmindtree", file=f)


def archive(dest, files):
    with zipfile.ZipFile(dest, "x", zipfile.ZIP_DEFLATED) as z:
        for file, name in files:
            z.write(file, name)
    with zipfile.ZipFile(dest) as z:
        assert z.testzip() is None
        assert set(z.namelist()) == {name for _, name in files}
        assert all(z.read(name) == path.read_bytes() for path, name in files)
    return hashlib.sha256(dest.read_bytes()).hexdigest() + "  " + dest.name


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", type=Path, default=ROOT / "dist")
    parser.add_argument("--demo", type=Path)
    parser.add_argument("--screen", type=Path)
    parser.add_argument("--phone-screen", type=Path)
    parser.add_argument("--tablet-screen", type=Path)
    parser.add_argument("--menu-screen", type=Path)
    parser.add_argument("--group-screen", type=Path)
    parser.add_argument("--card-screen", type=Path)
    parser.add_argument("--settings-screen", type=Path)
    parser.add_argument("--mini-screen", type=Path)
    args = parser.parse_args()
    subprocess.run(["cargo", "build", "--release", "--locked"], cwd=ROOT, check=True)
    folder = args.out / ("Native-" + VERSION)
    folder.mkdir(parents=True, exist_ok=False)
    shutil.copyfile(ROOT / "target/release/kadr-native.exe", folder / "Kadr-Native.exe")
    shutil.copyfile(ROOT / "README-RU.md", folder / "ЧИТАЙТЕ.txt")
    if args.demo:
        shutil.copy(args.demo, folder)
    if args.screen:
        shutil.copyfile(args.screen, folder / "Пульт.png")
    if args.tablet_screen:
        shutil.copyfile(args.tablet_screen, folder / "Планшет.png")
    if args.phone_screen:
        shutil.copyfile(args.phone_screen, folder / "Телефон.png")
    if args.menu_screen:
        shutil.copyfile(args.menu_screen, folder / "Меню.png")
    if args.group_screen:
        shutil.copyfile(args.group_screen, folder / "Группа.png")
    if args.card_screen:
        shutil.copyfile(args.card_screen, folder / "Карточка.png")
    if args.settings_screen:
        shutil.copyfile(args.settings_screen, folder / "Настройки.png")
    if args.mini_screen:
        shutil.copyfile(args.mini_screen, folder / "Минимализм.png")
    notices(folder / "ThirdPartyNotices.txt")
    sources = [(ROOT / x, x) for x in (".gitignore", "Cargo.toml", "Cargo.lock", "README-RU.md", "build.rs", "check.cjs", "check_mobile.py", "pack.py", "setup.rs")]
    sources += [(p, "src/" + p.name) for p in sorted((ROOT / "src").iterdir()) if p.suffix in (".rs", ".ps1", ".html")]
    sources += [(p, "assets/" + p.name) for p in sorted((ROOT / "assets").iterdir()) if p.suffix in (".png", ".svg", ".ico")]
    sources.append((folder / "ThirdPartyNotices.txt", "ThirdPartyNotices.txt"))
    hashes = []
    with tempfile.TemporaryDirectory() as temp:
        payload = Path(temp) / "files.rs"
        entries = [f"({json.dumps(p.name, ensure_ascii=False)}, include_bytes!(r#\"{p.resolve()}\"#) as &[u8])" for p in sorted(folder.iterdir())]
        payload.write_text("&[" + ", ".join(entries) + "]", encoding="utf8")
        subprocess.run(["cargo", "build", "--release", "--locked", "--features", "installer", "--bin", "kadr-setup"], cwd=ROOT, env=dict(os.environ,KADR_PAYLOAD=str(payload)), check=True)
        setup = args.out / f"Kadr-Native-{VERSION}-Setup.exe"
        shutil.copyfile(ROOT / "target/release/kadr-setup.exe", setup)
        hashes.append(hashlib.sha256(setup.read_bytes()).hexdigest() + "  " + setup.name)
    for label, files in [("Win64", [(f, f.name) for f in sorted(folder.iterdir())]), ("Source", sources)]:
        path = args.out / f"Kadr-Native-{VERSION}-{label}.zip"
        hashes.append(archive(path, files))
    (args.out / f"Kadr-Native-{VERSION}-SHA256.txt").write_text("\n".join(hashes) + "\n", encoding="ascii")
    print(*hashes, sep="\n")


if __name__ == "__main__":
    main()
