#!/usr/bin/env python3
"""Generate the workspace design-library acceptance fixtures.

Test-only asset. It builds deterministic designs with the headless
`designcraft-cli` and verifies the slot facts the contract requires. It never
touches a book, the repository, or the desktop application.

Usage:
    python3 scripts/designcraft-design-library-fixture.py --out /tmp/designcraft-designs

Designs:
    BOTH_SLOTS   both image slots (FrontArtwork, WrapArtwork) plus Title
    NO_WRAP      FrontArtwork only
    NO_FRONT     WrapArtwork only
    NO_SLOTS     text only (no image slot)
    CROP_MARKERS both slots; wrap placeholder is split back/front for crop checks

Book artwork (copied by the test):
    book-front.jpg      front-only picture
    book-wrap.jpg       full-page picture, red back / green front
    book-wrap-only.jpg  same picture for a wrap-only book

Contract: docs/cover-design-library.md (image slot anchor {kind: item},
role: image; source declared then removed so the archive carries the fields).
"""

import argparse
import base64
import json
import struct
import subprocess
import sys
import zlib
from pathlib import Path

CLI = "designcraft-cli"
PAGE_W, PAGE_H = 918.0, 648.0   # starter page box: 2x432 trim + 54 spine
BLEED = 9.0
TRIM_W, TRIM_H = 432.0, 648.0
SPINE = 54.0
FRONT_X = TRIM_W + SPINE        # 486

FRONT_RGB = (255, 140, 0)       # orange design-time front sentinel
WRAP_RGB = (0, 255, 255)        # cyan design-time wrap sentinel
BOOK_FRONT_RGB = (255, 0, 255)  # magenta book front artwork
BACK_RGB = (220, 30, 30)        # red back marker
FRONT_MARK_RGB = (30, 190, 60)  # green front marker


def png_bytes(width, height, colour_at):
    """Deterministic RGB PNG; colour_at(x, y) -> (r, g, b)."""
    rows = []
    for y in range(height):
        row = bytearray([0])
        for x in range(width):
            row += bytes(colour_at(x, y))
        rows.append(bytes(row))
    raw = b"".join(rows)

    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF))

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr)
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def solid(path, width, height, rgb):
    path.write_bytes(png_bytes(width, height, lambda _x, _y: rgb))


def split(path, width, height, left_rgb, right_rgb, split_x):
    path.write_bytes(png_bytes(
        width, height, lambda x, _y: left_rgb if x < split_x else right_rgb))


def run(cmds, in_file=None, scale=None, export=None):
    args = [CLI, "run"]
    if in_file:
        args += ["--in", str(in_file)]
    for cmd in cmds:
        args += ["--cmd", cmd]
    if scale is not None:
        args += ["--scale", str(scale)]
    if export:
        args += ["--export", str(export)]
    proc = subprocess.run(args, capture_output=True, text=True, timeout=240)
    if proc.returncode != 0:
        raise RuntimeError(f"designcraft-cli failed ({proc.returncode}): "
                           f"{proc.stderr.strip()[-800:]}")
    return [json.loads(line) for line in proc.stdout.splitlines() if line.strip()]


class Doc:
    def __init__(self, path):
        self.path = path
        self.stage = 0

    def apply(self, cmds):
        self.stage += 1
        target = self.path.with_name(f"{self.path.stem}.stage{self.stage}{self.path.suffix}")
        results = run(list(cmds) + ['file.saveACopy=' + json.dumps(
            {"path": str(target), "embedLinks": True})],
            in_file=self.path if self.path.exists() else None)
        self.path = target
        return results[:-1]


def place(doc, image, *, x, y, width, name):
    return doc.apply(['file.place=' + json.dumps(
        {"path": str(image.resolve()), "name": name, "embed": True,
         "x": x, "y": y, "width": width})])[0]["id"]


def add_slot(doc, field, item):
    doc.apply(['data.placeholder.add=' + json.dumps(
        {"field": field, "role": "image", "item": item})])


def text_frame(doc, rect):
    result = doc.apply(['frame.create=' + json.dumps(
        {"rect": rect, "content": "text", "text": ""})])[0]
    return result["id"], result["story"]


def finish(doc, out, name):
    # Detach the scratch source; the archive keeps the declared fields.
    doc.apply(['data.source.remove'])
    final = out / f"{name}.designcraft"
    final.write_bytes(doc.path.read_bytes())
    for stage_file in out.glob(f"{name}.stage*.designcraft"):
        stage_file.unlink()
    return final


def start(doc, out, name, columns):
    csv_text = ",".join(columns) + "\n" + ",".join(["Sample"] + ["x"] * (len(columns) - 1)) + "\n"
    doc.apply([
        'file.new=' + json.dumps({"units": "points", "width": PAGE_W, "height": PAGE_H,
                                  "pages": 1, "facingPages": False, "bleed": BLEED,
                                  "title": name}),
        'data.source.select=' + json.dumps({
            "name": "Synthetic field seed.csv",
            "base64": base64.b64encode(csv_text.encode()).decode()}),
    ])


def build(out, name, *, front, wrap, title=True,
          front_art="front-sentinel.png", wrap_art="wrap-sentinel.png"):
    doc = Doc(out / f"{name}.designcraft")
    columns = ["Title"]
    if front:
        columns.append("FrontArtwork")
    if wrap:
        columns.append("WrapArtwork")
    start(doc, out, name, columns)

    if wrap:
        item = place(doc, out / wrap_art, x=-BLEED, y=-BLEED,
                     width=PAGE_W + 2 * BLEED, name="WrapArtwork")
        add_slot(doc, "WrapArtwork", item)
    if front:
        item = place(doc, out / front_art, x=FRONT_X, y=0, width=TRIM_W,
                     name="FrontArtwork")
        add_slot(doc, "FrontArtwork", item)

    if title:
        _, story = text_frame(doc, [FRONT_X + 20, 40, PAGE_W - 20, 130])
        doc.apply(['data.placeholder.add=' + json.dumps(
            {"field": "Title", "story": story, "at": 0})])
    return finish(doc, out, name)


def build_slots(out, name, slots, *, text_role=frozenset()):
    """Author explicit slot placements; `slots` is [(field, image, x, y, width)]."""
    doc = Doc(out / f"{name}.designcraft")
    start(doc, out, name, sorted({field for field, *_ in slots}))
    for field, image, x, y, width in slots:
        item = place(doc, out / image, x=x, y=y, width=width, name=field)
        if field in text_role:
            # Anchor the field to a text story with role text; it must not count
            # as an image slot.
            _, story = text_frame(doc, [x, y, x + width, y + 40])
            doc.apply(['data.placeholder.add=' + json.dumps(
                {"field": field, "role": "text", "story": story, "at": 0})])
        else:
            add_slot(doc, field, item)
    return finish(doc, out, name)


def inspect_slots(path):
    with __import__("zipfile").ZipFile(path) as archive:
        document = json.loads(archive.read("document.json"))
    placeholders = document.get("dataMerge", {}).get("placeholders", [])
    return [{"field": p.get("field"), "role": p.get("role"), "kind": (p.get("anchor") or {}).get("kind")}
            for p in placeholders]


def jpeg(source, target, quality=94):
    proc = subprocess.run(
        ["magick", str(source), "-quality", str(quality), str(target)],
        capture_output=True, text=True, timeout=120)
    if proc.returncode != 0:
        raise RuntimeError(f"magick failed: {proc.stderr.strip()[-400:]}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", default="/tmp/opencode/dc-designs")
    args = parser.parse_args()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)

    solid(out / "front-sentinel.png", 432, 648, FRONT_RGB)
    solid(out / "wrap-sentinel.png", 936, 666, WRAP_RGB)
    split(out / "wrap-markers.png", 936, 666, BACK_RGB, FRONT_MARK_RGB, 468)
    solid(out / "front-markers.png", 432, 648, BOOK_FRONT_RGB)
    solid(out / "book-front.png", 432, 648, BOOK_FRONT_RGB)

    designs = {
        "BOTH_SLOTS": build(out, "BOTH_SLOTS", front=True, wrap=True),
        "NO_WRAP": build(out, "NO_WRAP", front=True, wrap=False),
        "NO_FRONT": build(out, "NO_FRONT", front=False, wrap=True),
        "NO_SLOTS": build(out, "NO_SLOTS", front=False, wrap=False),
        # Valid two-slot design whose wrap sentinel is split back/front, so a
        # wrap-only book's EPUB crop is unambiguous.
        "CROP_MARKERS": build(out, "CROP_MARKERS", front=True, wrap=True,
                              wrap_art="wrap-markers.png"),
    }

    # Misplaced and duplicate slots: each isolates one placement failure while
    # the other slot stays valid.
    invalid = {
        "FRONT_IN_BACK": build_slots(out, "FRONT_IN_BACK", [
            ("FrontArtwork", "front-sentinel.png", 40, 20, 392),
            ("WrapArtwork", "wrap-sentinel.png", -BLEED, -BLEED, PAGE_W + 2 * BLEED),
        ]),
        "WRAP_FRONT_ONLY": build_slots(out, "WRAP_FRONT_ONLY", [
            ("FrontArtwork", "front-sentinel.png", FRONT_X, 0, TRIM_W),
            ("WrapArtwork", "wrap-sentinel.png", FRONT_X, 0, TRIM_W),
        ]),
        "FRONT_FULL_PAGE": build_slots(out, "FRONT_FULL_PAGE", [
            ("FrontArtwork", "front-sentinel.png", -BLEED, -BLEED, PAGE_W + 2 * BLEED),
            ("WrapArtwork", "wrap-sentinel.png", -BLEED, -BLEED, PAGE_W + 2 * BLEED),
        ]),
        "FRONT_TEXT_ROLE": build_slots(out, "FRONT_TEXT_ROLE", [
            ("FrontArtwork", "front-sentinel.png", FRONT_X, 0, TRIM_W),
            ("WrapArtwork", "wrap-sentinel.png", -BLEED, -BLEED, PAGE_W + 2 * BLEED),
        ], text_role={"FrontArtwork"}),
        "FRONT_TWICE": build_slots(out, "FRONT_TWICE", [
            ("FrontArtwork", "front-sentinel.png", FRONT_X, 0, 180),
            ("FrontArtwork", "front-markers.png", FRONT_X + 200, 0, 232),
            ("WrapArtwork", "wrap-sentinel.png", -BLEED, -BLEED, PAGE_W + 2 * BLEED),
        ]),
        "WRAP_TWICE": build_slots(out, "WRAP_TWICE", [
            ("FrontArtwork", "front-sentinel.png", FRONT_X, 0, TRIM_W),
            ("WrapArtwork", "wrap-sentinel.png", -BLEED, -BLEED, PAGE_W + 2 * BLEED),
            ("WrapArtwork", "wrap-markers.png", -BLEED, -BLEED, PAGE_W + 2 * BLEED),
        ]),
    }

    expected = {"BOTH_SLOTS": ["FrontArtwork", "WrapArtwork"],
                "NO_WRAP": ["FrontArtwork"],
                "NO_FRONT": ["WrapArtwork"],
                "NO_SLOTS": [],
                "CROP_MARKERS": ["FrontArtwork", "WrapArtwork"]}
    for name, path in designs.items():
        slots = [slot for slot in inspect_slots(path)
                 if slot["role"] == "image" and slot["kind"] == "item"]
        fields = sorted(slot["field"] for slot in slots)
        if fields != sorted(expected[name]):
            raise SystemExit(f"{name}: expected {expected[name]}, found {fields}")
    for name, path in invalid.items():
        slots = [slot for slot in inspect_slots(path)
                 if slot["role"] == "image" and slot["kind"] == "item"]
        if not slots:
            raise SystemExit(f"{name}: expected image slots, found none")

    jpeg(out / "book-front.png", out / "book-front.jpg")
    jpeg(out / "wrap-markers.png", out / "book-wrap.jpg")
    jpeg(out / "wrap-markers.png", out / "book-wrap-only.jpg")

    manifest = {
        "page": {"width": PAGE_W, "height": PAGE_H, "bleed": BLEED,
                 "trim": [TRIM_W, TRIM_H], "spine": SPINE, "front_x": FRONT_X},
        "designs": {name: str(path) for name, path in designs.items()},
        "slots": expected,
        "invalid_designs": {name: str(path) for name, path in invalid.items()},
        "invalid_cases": {
            "FRONT_IN_BACK": "FrontArtwork outside the front panel",
            "WRAP_FRONT_ONLY": "WrapArtwork not over the page box",
            "FRONT_FULL_PAGE": "FrontArtwork not inside the front panel",
            "FRONT_TWICE": "FrontArtwork bound twice",
            "WRAP_TWICE": "WrapArtwork bound twice",
            "FRONT_TEXT_ROLE": "FrontArtwork declared with the text role",
        },
        "artwork": {
            "front": str(out / "book-front.jpg"),
            "wrap": str(out / "book-wrap.jpg"),
            "wrap_only": str(out / "book-wrap-only.jpg"),
        },
        "colours": {"front_sentinel": FRONT_RGB, "wrap_sentinel": WRAP_RGB,
                    "book_front": BOOK_FRONT_RGB, "back_marker": BACK_RGB,
                    "front_marker": FRONT_MARK_RGB},
        "crop_preview_px": [864, 1296],
    }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(f"wrote {len(designs)} designs and artwork to {out}")


if __name__ == "__main__":
    try:
        main()
    except Exception as error:  # noqa: BLE001 - CLI fixture generator
        print(f"error: {error}", file=sys.stderr)
        raise
