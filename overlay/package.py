"""Run in overlay/ after a Windows release build."""
import hashlib,json,sys
from pathlib import Path
from zipfile import ZipFile,ZIP_DEFLATED
exe=Path(sys.argv[1] if len(sys.argv)>1 else 'target/release/oxide-hud.exe')
assert exe.read_bytes()[:2]==b'MZ'
assert json.loads(Path('hud.json').read_text())['hosts']=={}
version=json.loads(Path('plugin.json').read_text())['version']
license_file=Path('LICENSE') if Path('LICENSE').exists() else Path('../LICENSE')
out=Path('dist') if Path('LICENSE').exists() else Path('../dist')
out.mkdir(exist_ok=True)
for kind in ['Windows-x64','source']:
    path=out/f'SSH-Glass-{version}-{kind}.zip'
    with ZipFile(path,'w',ZIP_DEFLATED) as z:
        for f in ['plugin.json','hud.json','Configure.ps1','README.md','README.zh-TW.md']:
            z.write(f)
        z.write(license_file,'LICENSE')
        for f in sorted(Path('evidence').glob('*.png')):
            z.write(f)
        if kind=='source':
            for f in ['Cargo.toml','Cargo.lock','package.py',*Path('src').glob('*'),*Path('examples').glob('*.rs')]:
                z.write(f)
        else:
            z.write(exe,'bin/oxide-hud.exe')
    with ZipFile(path) as z:
        assert not z.testzip()
        if kind!='source':
            assert z.read(json.loads(z.read('plugin.json'))['runtime']['entry'])==exe.read_bytes()
    digest=hashlib.sha256(path.read_bytes()).hexdigest()
    path.with_suffix('.zip.sha256').write_text(f'{digest}  {path.name}\n')
    print(path, digest)
