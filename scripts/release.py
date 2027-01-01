"""Prepare a 0.x release candidate. Publishing is confined to the protected job."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import tarfile
import zipfile

VERSION = r"0\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
# Only the project's version fields change. Fixtures and past reports keep their versions.
FIELDS = {
    "Cargo.toml": 'version = "{}"',
    "Cargo.lock": 'name = "airforcode"\nversion = "{}"',
    "pyproject.toml": 'version = "{}"',
    "readiness/__init__.py": '__version__ = "{}"',
    "README.md": "AIR for Code **{}**",
    "docs/scoring.md": "AIR for Code {} generates",
    "scripts/detect_air.sh": "version='{}'",
    "scripts/detect_air.ps1": "$Version = '{}'",
}
TARGETS = {
    "aarch64-apple-darwin": "macos-arm64",
    "x86_64-apple-darwin": "macos-x86_64",
    "x86_64-unknown-linux-gnu": "linux-x86_64",
    "x86_64-pc-windows-msvc": "windows-x86_64",
}


def parts(version):
    match = re.fullmatch(VERSION, version)
    if not match:
        raise ValueError("Use a 0.x.y version without leading zeros")
    return tuple(map(int, match.groups()))


def current_version(root):
    manifest = (root / "Cargo.toml").read_text(encoding="utf-8")
    return re.search(r'^version = "([^"]+)"$', manifest, re.MULTILINE)[1]


def select_version(current, tags, requested):
    source = parts(current)
    latest = max((parts(t[1:]) for t in tags if re.fullmatch("v" + VERSION, t)), default=(-1, 0))
    minor, patch = max(source, latest)
    if requested == "auto":
        return current if source > latest else f"0.{minor}.{patch + 1}"
    if requested == "minor":
        return f"0.{minor + 1}.0"
    version = requested.removeprefix("v")
    if parts(version) < source or parts(version) <= latest:
        raise ValueError("The version must be at least the source version and newer than all release tags")
    return version


def stamp(root, version):
    current = current_version(root)
    if parts(version) < parts(current):
        raise ValueError("Cannot downgrade the source version")
    changes = {}
    for name, template in FIELDS.items():
        path = root / name
        raw = path.read_bytes()
        if b"\r\n" in raw:
            template = template.replace("\n", "\r\n")
        before = template.format(current).encode()
        if raw.count(before) != 1:
            raise ValueError(f"Expected one {current} version field in {name}")
        changes[path] = raw.replace(before, template.format(version).encode())
    if version == current:
        return
    for path, content in changes.items():
        path.write_bytes(content)


def package(binary, version):
    parts(version)
    host = subprocess.check_output(["rustc", "-vV"], text=True)
    target = TARGETS[re.search(r"^host: (.+)$", host, re.MULTILINE)[1]]
    actual = subprocess.check_output([str(binary), "--version"], text=True).strip()
    if actual != f"airforcode {version}":
        raise ValueError(f"Unexpected CLI version: {actual}")
    name = f"airforcode-v{version}-{target}"
    output = Path("target/packages")
    output.mkdir(parents=True, exist_ok=True)
    files = [binary, Path("LICENSE")]
    windows = target.startswith("windows")
    path_out = output / (name + (".zip" if windows else ".tar.gz"))
    if windows:
        with zipfile.ZipFile(path_out, "x", zipfile.ZIP_DEFLATED) as archive:
            for path in files:
                archive.write(path, path.name)
    else:
        with tarfile.open(path_out, "x:gz") as archive:
            for path in files:
                archive.add(path, arcname=path.name)
    return path_out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    plan = commands.add_parser("plan").add_mutually_exclusive_group(required=True)
    plan.add_argument("requested", nargs="?")
    plan.add_argument("--from-event", action="store_true")
    commands.add_parser("stamp").add_argument("version")
    build = commands.add_parser("package")
    build.add_argument("version")
    build.add_argument("binary", type=Path)
    args = parser.parse_args()
    if args.command == "plan":
        tags = subprocess.check_output(["git", "tag", "--list", "v0.*"], text=True)
        requested = args.requested
        if args.from_event:
            event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_bytes())
            requested = event["inputs"]["version"]
        print(select_version(current_version(Path.cwd()), tags.splitlines(), requested))
    elif args.command == "stamp":
        stamp(Path.cwd(), args.version)
    else:
        print(package(args.binary, args.version).as_posix())


if __name__ == "__main__":
    main()
