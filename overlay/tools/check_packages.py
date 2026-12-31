"""Cross-check Windows and source packages against the checked-out commit."""
import hashlib
import json
import re
import stat
import sys
import tomllib
from pathlib import Path
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
WIN_RESERVED = re.compile(r"(CON|PRN|AUX|NUL|COM\d|LPT\d)(\..*)?", re.I)
SECRET = re.compile(rb"-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY-----|gh[pousr]_[a-zA-Z0-9]{36,}|github_pat_[a-zA-Z0-9_]{55,}|AKIA[A-Z0-9]{16}")


def safe(member):
    parts = member.filename.split("/")
    return (not stat.S_ISLNK(member.external_attr >> 16) and not member.flag_bits & 1
            and all(part and part == part.rstrip(". ") and not WIN_RESERVED.fullmatch(part)
                    and not re.search(r'[\\:<>|*?"\x00-\x1f]', part)
                    and not part.startswith(".") for part in parts))


def check(out):
    manifest = json.loads((ROOT / "plugin.json").read_bytes())
    version = manifest["version"]
    entry = manifest["runtime"]["entry"]
    assert version == tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
    expected = {"plugin.json", "LICENSE", "THIRD_PARTY_NOTICES.txt", "README.md", "README.zh-TW.md"}
    tool = out / f"SSH-Glass-{version}-Migrate.html"
    original = ROOT.parent / "migration/SSH-Glass-Migrate.html"
    assert tool.read_bytes() == original.read_bytes()
    digest = hashlib.sha256(tool.read_bytes()).hexdigest()
    assert tool.with_suffix(".html.sha256").read_text().split() == [digest, tool.name]
    for base in [ROOT, ROOT.parent]:
        for doc in ("README.md", "README.zh-TW.md"):
            text = (base / doc).read_text(encoding="utf-8")
            assert digest in text and f"/releases/download/v{version}/{tool.name}" in text
            assert "/blob/main/migration/" not in text
    common = set()
    for kind in ("Windows-x64", "source"):
        path = out / f"SSH-Glass-{version}-{kind}.zip"
        assert path.stat().st_size < 50 * 1024 * 1024
        with ZipFile(path) as archive:
            names = set(archive.namelist())
            assert not archive.testzip() and expected <= names
            assert len(set(n.casefold() for n in names)) == len(archive.filelist)
            if kind == "Windows-x64":
                assert entry == "bin/oxide-hud.exe" and entry in names
                common = names - {entry}
                assert all(n in expected or (n.startswith("evidence/") and
                           n.endswith((".webp", ".png", ".md"))) for n in common)
            else:
                assert common <= names and entry not in names
                assert b"\r" not in archive.read("src/sample.sh")
            for member in archive.infolist():
                name = member.filename
                assert safe(member), name
                data = archive.read(member)
                if name == entry:
                    pos = int.from_bytes(data[60:64], "little")
                    assert data[:2] == b"MZ" and data[pos:pos+6] == b"PE\0\0\x64\x86"
                    continue
                assert not SECRET.search(data), name
                ref = ROOT.parent / "LICENSE" if name == "LICENSE" else ROOT / name
                assert ref.is_file() and not ref.is_symlink()
                assert data.replace(b"\r\n", b"\n") == ref.read_bytes().replace(b"\r\n", b"\n"), name
                if name in {"README.md", "README.zh-TW.md", "evidence/layout-260/README.md"}:
                    for dest in re.findall(r"\]\(([^)]+)\)", data.decode()):
                        if not dest.startswith(("https://", "#")):
                            assert (Path(name).parent / dest).as_posix() in names, (name, dest)
            print(f"{path.name}: {len(names)} files checked")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Assertions required")
    check(Path(sys.argv[1]))
