"""Run in overlay/ after a Windows x64 release build (Python 3.11+)."""
import hashlib
import json
import re
import sys
import tomllib
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile


def contents(source):
    yield from map(Path, ("plugin.json", "README.md", "README.zh-TW.md", "THIRD_PARTY_NOTICES.txt"))
    # Include only images and test notes linked by the packaged documentation.
    docs = [Path("README.md"), Path("README.zh-TW.md")]
    links = set()
    for doc in docs:
        links.update(re.findall(r"\((evidence/[\w./-]+)\)", doc.read_text(encoding="utf-8")))
    if "evidence/layout-260/README.md" in links:
        links.update(f.as_posix() for f in Path("evidence/layout-260").glob("*.webp"))
    for name in sorted(links):
        if Path(name).suffix not in {".png", ".webp", ".md"}:
            raise ValueError(f"Unexpected media: {name}")
        yield Path(name)
    if source:
        yield from map(Path, ("Cargo.toml", "Cargo.lock", "package.py", "src/sample.sh",
                              "tools/Measure-SshGlass.ps1", "tools/benchmark_windows.py",
                              "tools/notices.py", "tools/verify_layout.py", "tools/catalog.py",
                              "tools/resilience.py", "tools/legacy_protocol.py", "tools/check_packages.py"))
        for folder in ("src", "examples"):
            yield from sorted(Path(folder).glob("*.rs"))


def package(exe):
    binary = exe.read_bytes()
    pe = int.from_bytes(binary[60:64], "little")
    if binary[:2] != b"MZ" or binary[pe:pe + 6] != b"PE\0\0\x64\x86":
        raise ValueError("Expected a Windows x64 executable")
    manifest = json.loads(Path("plugin.json").read_bytes())
    version = manifest["version"]
    root = Path(".") if Path("LICENSE").exists() else Path("..")
    out = root / "dist"
    out.mkdir(exist_ok=True)
    notices = Path("THIRD_PARTY_NOTICES.txt").read_text(encoding="utf-8")
    for dep in tomllib.loads(Path("Cargo.lock").read_text())["package"]:
        if "source" in dep and f"- {dep['name']} {dep['version']} | " not in notices:
            raise ValueError(f"Regenerate notices for {dep['name']} with python tools/notices.py")
    for kind in ("Windows-x64", "source"):
        path = out / f"SSH-Glass-{version}-{kind}.zip"
        source = kind == "source"
        with ZipFile(path, "w", ZIP_DEFLATED) as z:
            z.write(root / "LICENSE", "LICENSE")
            for f in contents(source):
                if f.is_absolute() or ".." in f.parts or f.is_symlink() or not f.is_file():
                    raise ValueError(f"Invalid input: {f}")
                z.writestr(f.as_posix(), f.read_bytes().replace(b"\r\n", b"\n")
                           if f.suffix == ".sh" else f.read_bytes())
            if not source:
                z.writestr("bin/oxide-hud.exe", binary)
        with ZipFile(path) as z:
            if z.testzip() or len(set(n.casefold() for n in z.namelist())) != len(z.filelist):
                raise ValueError(f"Invalid ZIP: {path}")
            if not source and z.read(manifest["runtime"]["entry"]) != binary:
                raise ValueError("Plugin entry mismatch")
        if path.stat().st_size > 50 * 1024 * 1024:
            raise ValueError(f"Package exceeds 50 MiB: {path}")
        checksum(path)
    # In a repository checkout stage the offline tool separately. A rebuild
    # from the Rust source archive only contains the plugin sources.
    if root != Path("."):
        tool = out / f"SSH-Glass-{version}-Migrate.html"
        tool.write_bytes((root / "migration/SSH-Glass-Migrate.html").read_bytes())
        checksum(tool)


def checksum(path):
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    path.with_name(path.name + ".sha256").write_text(f"{digest}  {path.name}\n", newline="\n")
    print(path, digest)


if __name__ == "__main__":
    package(Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/oxide-hud.exe"))
