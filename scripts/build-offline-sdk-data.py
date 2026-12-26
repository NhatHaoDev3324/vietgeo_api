#!/usr/bin/env python3
"""Sinh dữ liệu SDK offline từ các migration trong repo."""

from __future__ import annotations

import json
import re
import sys
import unicodedata
from pathlib import Path

INSERT = re.compile(
    r"INSERT\s+INTO\s+(?:public\.)?([a-z0-9_]+)\s*\(([^)]*)\)\s*VALUES\s*",
    re.IGNORECASE,
)


def _statement_end(text: str, start: int) -> int:
    quoted = False
    i = start
    while i < len(text):
        char = text[i]
        if char == "'":
            if quoted and i + 1 < len(text) and text[i + 1] == "'":
                i += 2
                continue
            quoted = not quoted
        elif char == ";" and not quoted:
            return i
        i += 1
    raise ValueError("unterminated INSERT VALUES statement")


def _rows(values: str) -> list[tuple[object, ...]]:
    result: list[tuple[object, ...]] = []
    i = 0
    while i < len(values):
        while i < len(values) and values[i] in " \r\n\t,":
            i += 1
        if i == len(values):
            break
        if values[i] != "(":
            raise ValueError(f"expected row tuple at offset {i}")
        i += 1
        row: list[object] = []
        while True:
            while i < len(values) and values[i] in " \r\n\t":
                i += 1
            if i < len(values) and values[i] == "'":
                i += 1
                chars: list[str] = []
                while i < len(values):
                    if values[i] == "'":
                        if i + 1 < len(values) and values[i + 1] == "'":
                            chars.append("'")
                            i += 2
                            continue
                        i += 1
                        break
                    chars.append(values[i])
                    i += 1
                else:
                    raise ValueError("unterminated SQL string")
                row.append("".join(chars))
            else:
                start = i
                while i < len(values) and values[i] not in ",) \r\n\t":
                    i += 1
                token = values[start:i]
                if not token:
                    raise ValueError(f"expected SQL value at offset {i}")
                upper = token.upper()
                row.append(None if upper == "NULL" else upper == "TRUE" if upper in {"TRUE", "FALSE"} else int(token) if re.fullmatch(r"-?\d+", token) else token)
            while i < len(values) and values[i] in " \r\n\t":
                i += 1
            if i >= len(values):
                raise ValueError("unterminated row tuple")
            if values[i] == ")":
                i += 1
                result.append(tuple(row))
                break
            if values[i] != ",":
                raise ValueError(f"expected comma or row end at offset {i}")
            i += 1
    return result


def _insert_rows(root: Path, table: str, files: tuple[str, ...]) -> list[dict[str, object]]:
    found: list[dict[str, object]] = []
    for name in files:
        text = (root / "migrations" / name).read_text(encoding="utf-8")
        for match in INSERT.finditer(text):
            if match.group(1).lower() != table:
                continue
            end = _statement_end(text, match.end())
            columns = [column.strip() for column in match.group(2).split(",")]
            for row in _rows(text[match.end() : end]):
                if len(row) != len(columns):
                    raise ValueError(f"{table}: expected {len(columns)} values, got {len(row)}")
                found.append(dict(zip(columns, row, strict=True)))
    if not found:
        raise ValueError(f"no rows found for public.{table}")
    return found


def _v2_rows(root: Path) -> list[dict[str, object]]:
    text = (root / "migrations" / "0016_seed_administrative_catalog_v2.sql").read_text(
        encoding="utf-8"
    )
    province_match = re.search(
        r"WITH provinces\s*\(([^)]*)\)\s*AS\s*\(VALUES(.*?)\),\s*inserted\s+AS",
        text,
        re.IGNORECASE | re.DOTALL,
    )
    if province_match is None:
        raise ValueError("could not find v2 province seed values")
    province_columns = [column.strip() for column in province_match.group(1).split(",")]
    provinces = [
        {"level": 1, **dict(zip(province_columns, row, strict=True)), "parent_code": None}
        for row in _rows(province_match.group(2))
    ]
    ward_match = re.search(
        r"INSERT\s+INTO\s+pg_temp\.seed_wards_v2\s+VALUES\s*",
        text,
        re.IGNORECASE,
    )
    if ward_match is None:
        raise ValueError("could not find v2 ward seed values")
    ward_end = _statement_end(text, ward_match.end())
    ward_columns = (
        "code",
        "name",
        "full_name",
        "type",
        "parent_code",
        "postal_code",
        "area_km2",
        "reported_population",
        "source_citation",
    )
    wards = [
        {"level": 2, **dict(zip(ward_columns, row, strict=True))}
        for row in _rows(text[ward_match.end() : ward_end])
    ]
    return provinces + wards


def _ascii(value: str) -> str:
    value = value.translate(str.maketrans({"Đ": "D", "đ": "d"}))
    return unicodedata.normalize(
        "NFC", re.sub(r"[\u0300-\u036f]", "", unicodedata.normalize("NFD", value))
    )


def _slug(value: str) -> str:
    value = unicodedata.normalize("NFD", value).translate(str.maketrans({"Đ": "D", "đ": "d"}))
    value = re.sub(r"[^a-z0-9\s-]", "", value.lower(), flags=re.ASCII)
    return re.sub(r"[\s-]+", "-", value, flags=re.ASCII).strip("-")


def build_data(root: Path) -> dict[str, object]:
    v1_files = ("0015_seed_administrative_catalog_v1.sql",)
    v1_rows = _insert_rows(root, "administrative_units_v1", v1_files)
    v2_rows = _v2_rows(root)
    if not v1_rows or not v2_rows:
        raise ValueError("both catalogs must contain data")

    raw_types = _insert_rows(root, "administrative_types", ("0002_create_administrative_units.sql",))
    raw_types.extend(_insert_rows(root, "unit_types", ("0008_share_unit_types.sql",)))
    labels = {str(row["key"]): str(row["source_label"]) for row in raw_types}
    localization = (root / "migrations" / "0012_localize_administrative_units.sql").read_text(encoding="utf-8")
    label_values = localization.split("FROM (VALUES", 1)[1].split(") AS labels", 1)[0]
    english = {key: (label, suffix) for key, label, suffix in _rows(label_values)}
    units: dict[str, list[dict[str, object]]] = {"v1": [], "v2": []}
    for catalog, rows in (("v1", v1_rows), ("v2", v2_rows)):
        for row in rows:
            key = str(row["type"])
            if key not in labels or key not in english:
                raise ValueError(f"missing localization for unit type {key}")
            name = str(row["name"])
            name_en = _ascii(name[4:] if key == "central_city" and name.startswith("TP. ") else name)
            label_en, suffix_en = english[key]
            full_name_en = (
                f"{suffix_en or label_en} {name_en}"
                if re.fullmatch(r"[0-9]+", name_en)
                else f"{name_en} {suffix_en or label_en}"
            )
            units[catalog].append(
                {
                    "level": int(row["level"]),
                    "code": str(row["code"]),
                    "name": name,
                    "full_name": str(row["full_name"]),
                    "type": labels[key],
                    "parent_code": row["parent_code"],
                    "name_en": name_en,
                    "full_name_en": full_name_en,
                    "type_en": label_en,
                    "slug": _slug(name),
                    "slug_en": _slug(name_en),
                }
            )

    for catalog, rows in units.items():
        rows.sort(key=lambda row: row["code"])
        by_code = {unit["code"]: unit for unit in rows}
        if len(by_code) != len(rows):
            raise ValueError(f"{catalog}: mã bị trùng")
        for row in rows:
            width = 5 if row["level"] == (3 if catalog == "v1" else 2) else row["level"] + 1
            parent = by_code.get(row["parent_code"])
            valid_parent = row["parent_code"] is None if row["level"] == 1 else (
                parent is not None and parent["level"] == row["level"] - 1
            )
            if not re.fullmatch(rf"[0-9]{{{width}}}", row["code"]) or not valid_parent:
                raise ValueError(f"{catalog}: mã hoặc cấp cha không hợp lệ: {row}")

    return {**units, "conversions": _conversions(root, units)}


def _conversions(root, units):
    files = ("0014_seed_administrative_conversions.sql",)
    catalogs = [{unit["code"]: unit for unit in units[key]} for key in ("v1", "v2")]
    anchored = [{}, {}]
    result = [{}, {}]
    for row in _insert_rows(root, "administrative_conversion_units", files):
        version, code = row["catalog"] - 1, row["code"]
        catalog = catalogs[version]
        unit = catalog.get(code)
        matches = False
        if unit is not None:
            district = (
                (unit if unit["level"] == 2 else catalog[unit["parent_code"]])
                if version == 0 and unit["level"] > 1 else None
            )
            province = (
                code if unit["level"] == 1 else
                district["parent_code"] if district else unit["parent_code"]
            )
            matches = (unit["level"], unit["full_name"], province, district and district["code"]) == (
                row["level"], row["full_name"], row["province_code"], row["district_code"]
            )
        anchored[version][code] = matches
        if unit is not None:
            result[version][code] = {
                "status": "no_mapping" if matches and not row["has_gap"] else "incomplete",
                "targets": [],
            }

    seen = set()
    for edge in _insert_rows(root, "administrative_conversion_edges", files):
        pair = (edge["old_code"], edge["new_code"])
        if pair in seen or any(code not in anchored[i] for i, code in enumerate(pair)):
            raise ValueError(f"Quan hệ chuyển đổi trùng hoặc thiếu định danh: {pair}")
        seen.add(pair)
        for version, source in enumerate(pair):
            target = pair[1 - version]
            if not anchored[version][source]:
                continue
            mapping = result[version].get(source)
            if mapping is None:
                continue
            if anchored[1 - version][target]:
                mapping["targets"].append(target)
                if mapping["status"] == "no_mapping":
                    mapping["status"] = "mapped"
            else:
                mapping["status"] = "incomplete"

    for mappings in result:
        for mapping in mappings.values():
            mapping["targets"].sort()
    return result


def main() -> None:
    root = Path(__file__).resolve().parents[1]
    data = build_data(root)
    rust = root / "sdk" / "rust" / "src" / "data"
    rust.mkdir(parents=True, exist_ok=True)
    js = ["// Dữ liệu sinh bởi scripts/build-offline-sdk-data.py. Không sửa tay.\n"]
    for key, rows in data.items():
        payload = json.dumps(rows, ensure_ascii=False, separators=(",", ":"), sort_keys=True)
        (rust / f"{key}.json").write_bytes((payload + "\n").encode("utf-8"))
        # Chuỗi JSON giữ ESM tương thích Node 18 mà không cần cú pháp import JSON.
        js.append(f"// prettier-ignore\nexport const {key}Json: string = {json.dumps(payload, ensure_ascii=False)};\n")
    (root / "sdk" / "js" / "src" / "data.ts").write_bytes("\n".join(js).encode("utf-8"))
    print(f"Đã sinh {len(data['v1'])} đơn vị v1 và {len(data['v2'])} đơn vị v2 cho hai SDK.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as exc:
        print(f"Không thể sinh dữ liệu SDK offline: {exc}", file=sys.stderr)
        raise SystemExit(1) from exc
