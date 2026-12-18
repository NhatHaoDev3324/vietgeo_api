"""Build the immutable 0014 seed from the pinned NSO workbook and release catalogs.

Usage: python scripts/build-conversion-migration.py <workbook.xlsx> <catalog-export-dir> <output.sql>
Use a JSON export of the catalogs paired with migration 0014, not a later import.
"""

import collections
import dataclasses
import hashlib
import json
import re
import sys
import unicodedata
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

WORKBOOK_SHA = "213966723785859dedd7c88965d6f12f8c3c508c91796e003804cf60a1054fc2"
WORKBOOK_URL = "https://danhmuchanhchinh.nso.gov.vn/TAPTIN/BangChuyendoi%C4%90VHCmoi_cu_final.xlsx"
SHEET = "Tổng hợp_không merge "
NS = "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
REL = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}"
EFFECTIVE_ON = "2025-07-01"
SOURCES = {
    "nso": ("Cục Thống kê — Bảng chuyển đổi ĐVHC mới-cũ từ ngày 01/07/2025", WORKBOOK_URL),
    "202": ("Nghị quyết 202/2025/QH15", "https://vanban.chinhphu.vn/?classid=1&docid=213930&orggroupid=1&pageid=27160"),
    "1654": ("Nghị quyết 1654/NQ-UBTVQH15", "https://quochoi.vn/tintuc/Pages/tin-hoat-dong-cua-quoc-hoi.aspx?ItemID=94590"),
    "1656": ("Nghị quyết 1656/NQ-UBTVQH15", "https://vanban.chinhphu.vn/?classid=0&docid=214008&pageid=27160"),
    "1657": ("Nghị quyết 1657/NQ-UBTVQH15", "https://vanban.chinhphu.vn/?classid=2&docid=213986&pageid=27160"),
    "1678": ("Nghị quyết 1678/NQ-UBTVQH15", "https://congbao.cdnchinhphu.vn/CongBaoCP/VanBan/2025/6/45134/56866-1-2025805-8061678-nq-ubtvqh15.pdf"),
    "1680": ("Nghị quyết 1680/NQ-UBTVQH15", "https://vanban.chinhphu.vn/?docid=214001&pageid=27160"),
    "1682": ("Nghị quyết 1682/NQ-UBTVQH15", "https://quochoi.vn/tintuc/Pages/tin-hoat-dong-cua-quoc-hoi.aspx?ItemID=94620"),
    "1684": ("Nghị quyết 1684/NQ-UBTVQH15", "https://vanban.chinhphu.vn/?classid=2&docid=214004&pageid=27160"),
}

# 202/2025/QH15, Điều 1, khoản 1–23 in order: v2 code, v1 codes.
PROVINCE_MERGERS = (
    ("08", "02 08"), ("15", "10 15"), ("19", "06 19"), ("25", "17 25 26"),
    ("24", "24 27"), ("33", "33 34"), ("31", "30 31"), ("37", "35 36 37"),
    ("44", "44 45"), ("48", "48 49"), ("51", "51 62"), ("52", "52 64"),
    ("56", "56 58"), ("68", "60 67 68"), ("66", "54 66"), ("79", "74 77 79"),
    ("75", "70 75"), ("80", "72 80"), ("92", "92 93 94"), ("86", "83 84 86"),
    ("82", "82 87"), ("96", "95 96"), ("91", "89 91"),
)
UNCHANGED_PROVINCES = "01 04 11 12 14 20 22 38 40 42 46".split()

# Row: verified old code, verified old province, supplementary legal evidence.
CORRECTIONS = {
    426: ("00556", "01", "1656", "Điều 1 khoản 110"),
    912: ("01651", "04", "1657", "Điều 1 khoản 38"),
    1260: ("02482", "08", "1684", "Điều 1 khoản 28"),
    5723: ("18007", "40", "1678", "Điều 1 khoản 27"),
    6211: (None, "45", "1680", "Điều 1 khoản 77"),
    8914: ("27691", "80", "1682", "Điều 1 khoản 84"),
    10030: ("30781", "91", "1654", "Điều 1 khoản 97"),
}
DISTRICT_ROWS = {3969, 6211, 6628, 6903, 8878}
# Conflicting old names are not translated until the old identity is established.
# At row 4748 the predecessor is coastal land, not a coded administrative unit.
GAPS = {4179: "12664", 4748: None}
WHOLE = {"Nhập toàn bộ", "Giữ nguyên", "Đổi tên", "Đổi loại hình"}
PARTIAL = {
    "Nhập một phần", "Nhập một phần diện tích", "Nhâp một phần diện tích",
    "Nhập một phần diện tích, toàn bộ dân số", "Nhập một phần dân số", "Nhập toàn bộ diện tích",
    "Phần còn lại sau khi tách một phần vào xã Canh Vinh", "Đổi tên từ một phần Phường 15",
    "Đổi tên, đổi loại hình từ một phần thị trấn Lai Uyên",
}


@dataclasses.dataclass(frozen=True)
class Unit:
    catalog: int
    level: int
    code: str
    full_name: str
    province_code: str
    district_code: str | None


@dataclasses.dataclass(frozen=True)
class Link:
    old: str
    new: str
    source: str
    reference: str
    note: str
    whole: bool
    kind: str = ""


def read_catalogs(directory):
    catalogs = []
    for catalog, levels in [(1, ("provinces", "districts", "wards")), (2, ("provinces", "wards"))]:
        units = {}
        for level, kind in enumerate(levels, 1):
            path = directory / f"v{catalog}" / f"{kind}.json"
            for row in json.loads(path.read_text(encoding="utf-8")):
                code = row["code"]
                if code in units or level != row["level"]:
                    raise ValueError(f"{path}: unexpected code or level {code}")
                parent = units[row["parent_code"]] if level != 1 else None
                province = parent.province_code if parent else code
                district = code if catalog == 1 and level == 2 else parent.code if level == 3 else None
                units[code] = Unit(catalog, level, code, row["full_name"], province, district)
        catalogs.append(units)
    return catalogs


def workbook_rows(path):
    if hashlib.sha256(path.read_bytes()).hexdigest() != WORKBOOK_SHA:
        raise ValueError("Workbook SHA-256 does not match the reviewed NSO publication")
    with zipfile.ZipFile(path) as book:
        sheet = next(node for node in ET.fromstring(book.read("xl/workbook.xml")).iter(NS + "sheet")
                     if node.attrib["name"] == SHEET)
        relation = sheet.attrib[REL + "id"]
        target = next(node.attrib["Target"] for node in ET.fromstring(book.read("xl/_rels/workbook.xml.rels"))
                      if node.attrib["Id"] == relation)
        strings = ["".join(t.text or "" for t in node.iter(NS + "t"))
                   for node in ET.fromstring(book.read("xl/sharedStrings.xml"))]
        for row in ET.fromstring(book.read("xl/" + target)).iter(NS + "row"):
            i = int(row.attrib["r"])
            if i < 3:
                continue
            cols = [""] * 8
            for cell in row.findall(NS + "c"):
                col = cell.attrib["r"].rstrip("0123456789")
                if len(col) != 1 or col not in "ABCDEFGH":
                    continue
                val = cell.findtext(NS + "v")
                if val is not None:
                    val = strings[int(val)] if cell.get("t") == "s" else val
                    cols[ord(col) - ord("A")] = " ".join(unicodedata.normalize("NFC", val).split())
            yield i, cols


def code_at_end(value):
    match = re.search(r"\(([0-9]+)\)$", value)
    if not match:
        raise ValueError(f"Missing parent code: {value!r}")
    return match[1]


def crosswalk(path, old, new):
    edges, gaps = [], set()
    province_targets = {code: code for code in UNCHANGED_PROVINCES}
    for target, predecessors in PROVINCE_MERGERS:
        province_targets.update((code, target) for code in predecessors.split())
    if (
        set(province_targets) != {unit.code for unit in old.values() if unit.level == 1}
        or set(province_targets.values()) != {unit.code for unit in new.values() if unit.level == 1}
    ):
        raise ValueError("Resolution 202/2025/QH15 does not cover the province catalogs")
    for i, (province, _, current, _, previous, note, district, old_province) in workbook_rows(path):
        if not current:
            if previous or note:
                raise ValueError(f"Row {i} has no current code")
            continue
        current = current.zfill(5)
        old_province = code_at_end(old_province)
        district = code_at_end(district)
        previous = previous.zfill(5) if previous else None
        source = "nso"
        reference = f"Tổng hợp_không merge!A{i}:H{i}"
        if i in CORRECTIONS:
            previous, old_province, source, clause = CORRECTIONS[i]
            reference = f"{clause}; đối chiếu bảng Cục Thống kê dòng {i}"
        target = new[current]
        if target.level != 2 or target.province_code != code_at_end(province):
            raise ValueError(f"Row {i}: hierarchy mismatch in v2")
        if province_targets[old_province] != target.province_code:
            raise ValueError(f"Row {i}: province transition disagrees with Resolution 202/2025/QH15")
        if i in GAPS:
            gaps.add((2, current))
            if GAPS[i] is not None:
                gaps.add((1, GAPS[i]))
            continue
        source_level = 2 if i in DISTRICT_ROWS else 3
        previous = district if source_level == 2 else previous
        unit = old[previous]
        if (unit.level, unit.province_code, unit.district_code) != (source_level, old_province, district):
            raise ValueError(f"Row {i}: hierarchy mismatch in v1")
        if source_level == 2 or note == "Sắp xếp toàn bộ xã Thổ Châu thành đặc khu Thổ Châu":
            kind, whole = "reclassified", True
        else:
            if note not in WHOLE | PARTIAL:
                raise ValueError(f"Row {i}: unknown scope {note!r}")
            kind = {"Giữ nguyên": "unchanged", "Đổi tên": "renamed", "Đổi loại hình": "reclassified"}.get(note, "")
            whole = note in WHOLE
        if i == 5723:
            note += " xã Hưng Yên Nam (phần còn lại của xã Hưng Yên, đổi tên theo Nghị định 07/NĐ-CP năm 2009)"
        edges.append(Link(previous, current, source, reference, note, whole, kind))

    for clause, (target, predecessors) in enumerate(PROVINCE_MERGERS, 1):
        edges.extend(Link(code, target, "202", f"Điều 1 khoản {clause}",
                          "Sắp xếp toàn bộ diện tích tự nhiên và quy mô dân số", True, "merged")
                     for code in predecessors.split())
    edges.extend(Link(code, code, "202", "Điều 1 khoản 24", "Không thực hiện sắp xếp cấp tỉnh", True, "unchanged")
                 for code in UNCHANGED_PROVINCES)
    if len(edges) != len({(edge.old, edge.new) for edge in edges}):
        raise ValueError("Duplicate crosswalk pair")
    return edges, gaps


def sql(value):
    if value is None:
        return "NULL"
    if isinstance(value, bool):
        return "TRUE" if value else "FALSE"
    if isinstance(value, int):
        return str(value)
    return "'" + value.replace("'", "''") + "'"


def insert(table, columns, rows):
    yield f"INSERT INTO public.administrative_conversion_{table} ({columns}) VALUES\n"
    yield ",\n".join("    (" + ", ".join(map(sql, row)) + ")" for row in rows) + ";\n\n"


def generate(path, catalogs):
    old, new = read_catalogs(catalogs)
    edges, gaps = crosswalk(path, old, new)
    forward = collections.Counter(link.old for link in edges)
    reverse = collections.Counter(link.new for link in edges)
    anchors = {(1, code) for code in forward} | {(2, code) for code in reverse} | gaps
    yield ("-- Generated by scripts/build-conversion-migration.py from the NSO workbook\n"
           f"-- SHA-256: {WORKBOOK_SHA}, and the cited resolutions.\n"
           "SET LOCAL lock_timeout = '5s';\n\n")
    yield from insert("sources", "id, title, url", ((key, *value) for key, value in SOURCES.items()))
    yield from insert("units", "catalog, level, code, full_name, province_code, district_code, has_gap", (
        (*dataclasses.astuple((old if catalog == 1 else new)[code]), (catalog, code) in gaps)
        for catalog, code in sorted(anchors)
    ))

    def edge_rows():
        for link in sorted(edges, key=lambda item: (item.old, item.new)):
            if link.kind:
                kind = link.kind
            elif forward[link.old] > 1:
                kind = "split"
            elif reverse[link.new] > 1:
                kind = "merged"
            else:
                kind = "adjusted"
            yield (link.old, link.new, kind, "whole" if link.whole else "partial",
                   link.source, link.reference, link.note, EFFECTIVE_ON)

    yield from insert("edges", "old_code, new_code, relationship, scope, source_id, reference, note, effective_on", edge_rows())


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    workbook, catalogs, output = map(Path, sys.argv[1:])
    output.write_text("".join(generate(workbook, catalogs)).rstrip() + "\n", encoding="utf-8", newline="\n")
