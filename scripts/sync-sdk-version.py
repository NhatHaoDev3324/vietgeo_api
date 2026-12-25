#!/usr/bin/env python3
import argparse
import json
import re
import sys
import tomllib
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
VERSION = re.compile(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}")
RUST_CARGO = ROOT / "sdk/rust/Cargo.toml"
RUST_LOCK = ROOT / "sdk/rust/Cargo.lock"
JS_PACKAGE = ROOT / "sdk/js/package.json"

CARGO_PACKAGE = re.compile(r"(?ms)^\[package\][^\r\n]*\r?\n(?P<body>.*?)(?=^\[|\Z)")
CARGO_VERSION = re.compile(r'(?m)^version\s*=\s*"[^"]*"')
LOCK_PACKAGE = re.compile(
    r'(?ms)(^\[\[package\]\]\r?\nname = "vietgeo"\r?\nversion = ")[^"]*(")'
)
JS_VERSION = re.compile(r'(?m)^(?P<prefix>[ \t]*"version"\s*:\s*")[^"]*(")')


def read_text(path):
    with path.open(encoding="utf-8", newline="") as file:
        return file.read()


def write_text(path, text):
    with path.open("w", encoding="utf-8", newline="") as file:
        file.write(text)


def validate_version(version):
    if not isinstance(version, str) or not VERSION.fullmatch(version):
        raise SystemExit(f"Phiên bản phải có dạng X.Y.Z: {version}")
    return version


def root_version():
    version = tomllib.loads(read_text(ROOT / "Cargo.toml"))["package"]["version"]
    return validate_version(version)


def replace_once(pattern, text, replacement, label):
    updated, count = pattern.subn(replacement, text, count=1)
    if count != 1:
        raise SystemExit(f"Không tìm thấy {label}.")
    return updated


def rust_cargo_version():
    version = tomllib.loads(read_text(RUST_CARGO))["package"]["version"]
    return validate_version(version)


def rust_lock_version():
    packages = tomllib.loads(read_text(RUST_LOCK)).get("package", [])
    for package in packages:
        if package.get("name") == "vietgeo":
            return validate_version(package.get("version"))
    raise SystemExit("Không tìm thấy package vietgeo trong sdk/rust/Cargo.lock.")


def js_package_version():
    version = json.loads(read_text(JS_PACKAGE))["version"]
    return validate_version(version)


def update_rust_cargo(version):
    path = RUST_CARGO
    text = read_text(path)
    package = CARGO_PACKAGE.search(text)
    if not package:
        raise SystemExit("Không tìm thấy mục [package] trong sdk/rust/Cargo.toml.")
    body = replace_once(
        CARGO_VERSION,
        package.group("body"),
        lambda _: f'version = "{version}"',
        "version trong [package] của sdk/rust/Cargo.toml",
    )
    write_text(path, text[: package.start("body")] + body + text[package.end("body") :])


def update_rust_lock(version):
    path = RUST_LOCK
    text = replace_once(
        LOCK_PACKAGE,
        read_text(path),
        lambda match: f'{match.group(1)}{version}{match.group(2)}',
        "package vietgeo trong sdk/rust/Cargo.lock",
    )
    packages = tomllib.loads(text).get("package", [])
    if not any(
        package.get("name") == "vietgeo" and package.get("version") == version
        for package in packages
    ):
        raise SystemExit("Không cập nhật được version trong sdk/rust/Cargo.lock.")
    write_text(path, text)


def update_js_package(version):
    path = JS_PACKAGE
    text = replace_once(
        JS_VERSION,
        read_text(path),
        lambda match: f'{match.group("prefix")}{version}{match.group(2)}',
        "version trong sdk/js/package.json",
    )
    if json.loads(text)["version"] != version:
        raise SystemExit("Không cập nhật được version trong sdk/js/package.json.")
    write_text(path, text)


def versions():
    return {
        "sdk/rust/Cargo.toml": rust_cargo_version(),
        "sdk/rust/Cargo.lock": rust_lock_version(),
        "sdk/js/package.json": js_package_version(),
    }


def main():
    parser = argparse.ArgumentParser(description="Đồng bộ phiên bản SDK theo Cargo.toml gốc.")
    parser.add_argument("--version", help="Phiên bản đích; mặc định lấy từ Cargo.toml gốc.")
    parser.add_argument("--check", action="store_true", help="Chỉ kiểm tra, không ghi file.")
    args = parser.parse_args()
    target = validate_version(args.version) if args.version else root_version()

    current = versions()
    mismatches = {path: version for path, version in current.items() if version != target}
    if args.check:
        if mismatches:
            for path, version in mismatches.items():
                print(f"{path}: {version} (cần {target})", file=sys.stderr)
            raise SystemExit(1)
        print(f"Các SDK đã đồng bộ phiên bản {target}.")
        return

    for path in mismatches:
        if path == "sdk/rust/Cargo.toml":
            update_rust_cargo(target)
        elif path == "sdk/rust/Cargo.lock":
            update_rust_lock(target)
        else:
            update_js_package(target)

    remaining = {path: version for path, version in versions().items() if version != target}
    if remaining:
        raise SystemExit(f"Chưa đồng bộ được: {remaining}")
    print(f"Đã đồng bộ SDK về phiên bản {target}.")


if __name__ == "__main__":
    main()
