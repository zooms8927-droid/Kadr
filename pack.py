"""Generate source and update archives, optionally full Windows x64 distribution."""
import argparse, hashlib, json, shutil, tempfile, zipfile
from pathlib import Path
base=Path(__file__).resolve().parent
version=json.loads((base/'resources/app/package.json').read_text('utf-8'))['version']
prefix='Kadr-'+version
docs=['README-RU.txt','START-RU.txt']
def archive(folder,target):
    with zipfile.ZipFile(target,'w',zipfile.ZIP_DEFLATED,compresslevel=2) as z:
        for f in sorted(folder.rglob('*')):
            if f.is_file(): z.write(f,f.relative_to(folder))
    with zipfile.ZipFile(target) as z:
        bad=z.testzip()
        if bad: raise ValueError(bad)
    print(target,flush=True)
def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--runtime',type=Path,help='Separate Kadr.exe runtime directory')
    parser.add_argument('--electron',type=Path,help='Electron 45.8.2 win32-x64 ZIP')
    parser.add_argument('--out',type=Path,default=base/'dist')
    args=parser.parse_args()
    args.out.mkdir(exist_ok=True,parents=True)
    with tempfile.TemporaryDirectory(dir=args.out) as temp:
        tmp=Path(temp)
        project=tmp/'source'/prefix
        project.mkdir(parents=True)
        shutil.copytree(base/'resources/app',project/'resources/app',ignore=shutil.ignore_patterns('node_modules','.git','*.log','*.kadr','__pycache__'))
        for f in docs+['check.cjs','pack.py','disk.rs']:shutil.copy2(base/f,project/f)
        shutil.copy2(base/'README.md',project/'README.md')
        (project/'docs').mkdir()
        shutil.copy2(base/'docs/operator.png',project/'docs/operator.png')
        src=args.out/(prefix+'-Source.zip')
        archive(project.parent,src)
        update=tmp/'update'
        shutil.copytree(project/'resources',update/'resources')
        for f in docs:shutil.copy2(project/f,update/f)
        archive(update,args.out/('Kadr-Update-'+version+'.zip'))
        if args.runtime:
            rt=args.runtime.resolve()
            if (rt/'version').read_text().strip()!='45.8.2':raise ValueError('Electron version')
            full=tmp/'standalone'/prefix
            shutil.copytree(update,full)
            for name in 'Kadr.exe LICENSE LICENSES.chromium.html chrome_100_percent.pak chrome_200_percent.pak d3dcompiler_47.dll dxcompiler.dll dxil.dll electron_wer.dll ffmpeg.dll icudtl.dat libEGL.dll libGLESv2.dll resources.pak snapshot_blob.bin v8_context_snapshot.bin version vk_swiftshader_icd.json vk_swiftshader.dll vulkan-1.dll'.split():
                if name in ('dxil.dll','libEGL.dll','libGLESv2.dll') and not (rt/name).exists():continue
                shutil.copy2(rt/name,full/name)
            slides=rt/'Начало вечера 2K.kadr'
            if slides.exists():shutil.copy2(slides,full/slides.name)
            shutil.copytree(rt/'locales',full/'locales',ignore=shutil.ignore_patterns('*.log','*.kadr'))
            (full/'Development').mkdir()
            shutil.copy2(src,full/'Development'/src.name)
            archive(full.parent,args.out/(prefix+'-Win11-x64.zip'))
        if args.electron:
            if hashlib.sha256(args.electron.read_bytes()).hexdigest()!='995589212d0daceb6e37e828dcc565765c343aba9bf2b7acbc4f912c8b1be3b3':
                raise ValueError('Expected official Electron v45.8.2 win32-x64 ZIP')
            full=tmp/'full'/prefix
            with zipfile.ZipFile(args.electron) as z:z.extractall(full)
            (full/'electron.exe').rename(full/'Kadr.exe')
            (full/'resources/default_app.asar').unlink()
            shutil.copytree(update,full,dirs_exist_ok=True)
            (full/'Development').mkdir()
            shutil.copy2(src,full/'Development'/src.name)
            archive(full.parent,args.out/(prefix+'-Win11.zip'))
if __name__=='__main__':main()

