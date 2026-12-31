"""Regenerate the license inventory from the full lockfile (all platforms)."""
import json
import subprocess
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def render():
    raw = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1"], cwd=ROOT
    )
    crates = sorted(
        (p for p in json.loads(raw)["packages"] if p["source"]),
        key=lambda p: (p["name"], p["version"]),
    )
    # These registry archives declare Apache-2.0 (or a choice including it)
    # without bundling a license file. Use the complete standard text.
    apache = next(Path(p["manifest_path"]).parent / "LICENSE-APACHE"
                  for p in crates if p["name"] == "aead")
    texts = defaultdict(list)
    lines = [
        "SSH Glass Monitor | Third-party notices",
        "",
        "Includes build tools, optional dependencies and other target platforms.",
        "The SPDX expressions below are the upstream declarations. Identical",
        "license texts are printed once, with the packages they cover.",
        "",
    ]
    for p in crates:
        label = f"{p['name']} {p['version']}"
        root = Path(p["manifest_path"]).parent
        files = [f for f in root.iterdir() if f.is_file() and
                 f.name.lower().startswith(("license", "notice", "copyright", "copying", "unlicense"))]
        if p["name"] == "ring":
            files += list((root / "third_party").rglob("LICENSE*"))
            files += list((root / "src").rglob("LICENSE*"))
        if not files:
            if p["name"] not in {"russh", "russh-util", "russh-cryptovec", "pageant",
                                  "delegate", "r-efi"} or "Apache-2.0" not in p["license"]:
                raise RuntimeError(f"Review license for {label}")
            files = [apache]
        lines.append(f"- {label} | {p['license']}")
        for file in sorted(files):
            name = file.relative_to(root).as_posix() if file.is_relative_to(root) else "Apache-2.0"
            text = "\n".join(line.rstrip() for line in file.read_text(encoding="utf-8").splitlines()).strip()
            if not text:
                raise RuntimeError(f"Empty notice for {label}")
            texts[text].append(f"{label} ({name})")
    for text, names in texts.items():
        lines.extend(["", "=" * 72, *names, "", text])
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    (ROOT / "THIRD_PARTY_NOTICES.txt").write_text(render(), encoding="utf-8", newline="\n")
