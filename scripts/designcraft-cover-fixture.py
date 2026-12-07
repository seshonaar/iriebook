#!/usr/bin/env python3
"""Generate the acceptance fixtures for the DesignCraft cover contract.

Test-only asset: it builds deterministic synthetic templates with the headless
`designcraft-cli` and verifies their shape. It never touches a book, the repository, or the
desktop application. The generated templates are the acceptance input; this generator is how
they are reproduced.

Usage:
    python3 scripts/designcraft-cover-fixture.py --out /tmp/designcraft-fixtures

Templates:
    A       fixed 6x9 in trim, 1/8 in bleed, 36 pt spine, clean front and back
    B      same trim, 18 pt spine, short front title, forced overset only in the back blurb
    SAFE   same trim, 18 pt spine, spine text frame deliberately wider than the spine

Contract: docs/designcraft-covers.md and docs/designcraft-cli-contract.md.
"""

import argparse
import base64
import hashlib
import json
import struct
import subprocess
import sys
import zlib
from pathlib import Path

CLI = "designcraft-cli"
TRIM_W, TRIM_H = 432.0, 648.0   # 6 x 9 in in points
BLEED = 9.0                      # 1/8 in
LONG_TITLE = ("A Very Long Synthetic Title That Should Overflow The Spine And The Front Frame "
              "And Then Some More Text To Be Certain")
LONG_BLURB = ("A synthetic blurb long enough to overflow the back panel once merged, repeating "
              "itself so the back frame cannot contain it: " + "the harbour closes at dusk. " * 200)


def png_bytes(width, height, density=300):
    """Deterministic RGB image: vertical gradient with a lighter disc, 300 dpi."""
    rows = []
    for y in range(height):
        row = bytearray([0])
        for x in range(width):
            base = 32 + (y * 120) // height
            if (x - width // 2) ** 2 + (y - height // 2) ** 2 < (height // 4) ** 2:
                row += bytes((220, 180, 80))
            else:
                row += bytes((base, base + 20, base + 30))
        rows.append(bytes(row))
    raw = b"".join(rows)

    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF))

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    phys = struct.pack(">IIB", density, density, 1)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"pHYs", phys)
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def run(cmds, *, in_file=None, page=None, scale=None, export=None):
    args = [CLI, "run"]
    if in_file:
        args += ["--in", str(in_file)]
    for cmd in cmds:
        args += ["--cmd", cmd]
    if page is not None:
        args += ["--page", str(page)]
    if scale is not None:
        args += ["--scale", str(scale)]
    if export:
        args += ["--export", str(export)]
    proc = subprocess.run(args, capture_output=True, text=True, timeout=240)
    if proc.returncode != 0:
        raise RuntimeError(f"designcraft-cli failed ({proc.returncode}): {proc.stderr.strip()[-600:]}")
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


def text_frame(doc, rect):
    result = doc.apply(['frame.create=' + json.dumps({"rect": rect, "content": "text", "text": ""})])[0]
    return result["id"], result["story"]


def build(out: Path, *, name, spine, front_title, blurb, spine_frame=None, seed_fields=True,
          name_spine_frames=False, spine_inset=10.0):
    width = 2 * TRIM_W + spine
    back_edge = TRIM_W
    spine_right = back_edge + spine
    doc = Doc(out / f"{name}.designcraft")

    csv_text = "Title,Series,Volume,Author,Blurb,FrontArtwork,WrapArtwork\n"
    csv_text += f"{front_title},Synthetic Series,1,Synthetic Author,{blurb},,\n"
    doc.apply([
        'file.new=' + json.dumps({"units": "points", "width": width, "height": TRIM_H,
                                  "pages": 1, "facingPages": False, "bleed": BLEED,
                                  "title": name}),
        'guide.add=' + json.dumps({"orientation": "vertical", "position": back_edge}),
        'guide.add=' + json.dumps({"orientation": "vertical", "position": spine_right}),
    ])
    if seed_fields:
        doc.apply(['data.source.select=' + json.dumps({
            "name": "Synthetic field seed.csv",
            "base64": base64.b64encode(csv_text.encode()).decode()})])

    background = doc.apply(['frame.create=' + json.dumps(
        {"rect": [-BLEED, -BLEED, width + BLEED, TRIM_H + BLEED], "content": "unassigned"})])[0]["id"]
    doc.apply([
        'object.fill=' + json.dumps({"ids": [background], "swatch": "[Paper]"}),
        'object.rename=' + json.dumps({"id": background, "name": "background"}),
    ])
    back = doc.apply(['frame.create=' + json.dumps(
        {"rect": [0, 0, back_edge, TRIM_H], "content": "unassigned"})])[0]["id"]
    doc.apply(['object.rename=' + json.dumps({"id": back, "name": "back"})])

    # Image slots are fields, not raw placements: the contract requires one
    # FrontArtwork bind inside the front panel and one WrapArtwork bind covering
    # the page box. Both frames carry a picture so the fixture renders alone.
    wrap_art = doc.apply(['frame.create=' + json.dumps(
        {"rect": [-BLEED, -BLEED, width + BLEED, TRIM_H + BLEED], "content": "graphic"})])[0]["id"]
    picture = doc.apply(['frame.create=' + json.dumps(
        {"rect": [spine_right, 0, width, TRIM_H], "content": "graphic"})])[0]["id"]
    doc.apply([
        'object.stroke=' + json.dumps({"ids": [wrap_art], "swatch": "[None]"}),
        'object.rename=' + json.dumps({"id": wrap_art, "name": "Wrap artwork"}),
        'object.stroke=' + json.dumps({"ids": [picture], "swatch": "[None]"}),
        'object.rename=' + json.dumps({"id": picture, "name": "Front artwork"}),
        'data.placeholder.add=' + json.dumps(
            {"field": "FrontArtwork", "role": "image", "item": picture}),
        'data.placeholder.add=' + json.dumps(
            {"field": "WrapArtwork", "role": "image", "item": wrap_art}),
        'file.place=' + json.dumps(
            {"base64": base64.b64encode((out / "art.png").read_bytes()).decode(),
             "name": "art.png", "frame": picture, "embed": True}),
    ])

    front_title_frame = text_frame(doc, [spine_right + 20, 40, spine_right + TRIM_W - 20, 130])
    front_author_frame = text_frame(doc, [spine_right + 20, 140, spine_right + TRIM_W - 20, 185])
    spine_title_frame = text_frame(doc, spine_frame or [back_edge + spine_inset, 60, spine_right - spine_inset, 300])
    spine_author_frame = text_frame(doc, spine_frame or [back_edge + spine_inset, 320, spine_right - spine_inset, 600])
    if name_spine_frames:
        doc.apply([
            'object.rename=' + json.dumps({"id": spine_title_frame[0], "name": "spine-title"}),
            'object.rename=' + json.dumps({"id": spine_author_frame[0], "name": "spine-author"}),
        ])
    back_frame = text_frame(doc, [20, 60, back_edge - 20, 420])

    if seed_fields:
        placeholders = [("Title", front_title_frame[1]), ("Author", front_author_frame[1]),
                        ("Title", spine_title_frame[1]), ("Author", spine_author_frame[1]),
                        ("Series", back_frame[1]), ("Volume", back_frame[1]), ("Blurb", back_frame[1])]
        doc.apply(['data.placeholder.add=' + json.dumps({"field": f, "story": s, "at": 0})
                   for f, s in placeholders])
        doc.apply([
            'style.paragraph.create=' + json.dumps({"name": "Front Title", "chars": {"size": 28}}),
            'text.select=' + json.dumps({"story": front_title_frame[1], "anchor": 0, "focus": 0}),
            'style.paragraph.apply=' + json.dumps({"name": "Front Title"}),
        ])

    front_group = doc.apply(['object.group=' + json.dumps(
        {"ids": [picture, front_title_frame[0], front_author_frame[0]]})])[0]["id"]
    doc.apply(['object.rename=' + json.dumps({"id": front_group, "name": "front"})])
    spine_group = doc.apply(['object.group=' + json.dumps(
        {"ids": [spine_title_frame[0], spine_author_frame[0]]})])[0]["id"]
    doc.apply(['object.rename=' + json.dumps({"id": spine_group, "name": "spine"})])

    final = out / f"{name}.designcraft"
    final.write_bytes(doc.path.read_bytes())
    for stage_file in out.glob(f"{name}.stage*.designcraft"):
        stage_file.unlink()
    return {"name": name, "spine": spine, "path": final,
            "front_title_story": front_title_frame[1], "spine_title_story": spine_title_frame[1],
            "back_story": back_frame[1], "spine_title_id": spine_title_frame[0],
            "spine_author_id": spine_author_frame[0]}


def collect_names(items, names):
    for item in items:
        if item.get("name"):
            names.append(item["name"])
        collect_names(item.get("children") or [], names)


def check(path, *, front_story, spines):
    inspected, guides, fields, links = run(
        ["document.inspect", "guide.list", "data.fields", "links.list"], in_file=path)
    names = []
    for spread in inspected.get("spreads", []):
        collect_names(spread.get("items", []), names)
    assert inspected["settings"]["facingPages"] is False, inspected["settings"]
    assert abs(inspected["settings"]["pageWidth"] - (2 * TRIM_W + spines)) < 0.01
    assert abs(inspected["settings"]["pageHeight"] - TRIM_H) < 0.01
    for role in ("background", "back", "front", "spine"):
        assert role in names, f"{path.name}: missing role {role} in {names}"
    assert len(guides) == 2 and [g["orientation"] for g in guides] == ["vertical", "vertical"]
    uses = {field["name"]: field["uses"] for field in fields}
    assert uses == {"Title": 2, "Series": 1, "Volume": 1, "Author": 2, "Blurb": 1,
                    "FrontArtwork": 1, "WrapArtwork": 1}, uses
    assert all(link["status"] == "embedded" and not link["refused"] for link in links), links
    story = run([f'story.get={{"story":{front_story}}}'], in_file=path)[0]
    assert story["text"] == "<<Title>>" and story["overset"] is None, story
    return {"names": names, "guides": [g["position"] for g in guides], "fields": uses,
            "links": [(link["name"], link["status"]) for link in links]}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    (out / "art.png").write_bytes(png_bytes(1800, 2700))

    specs = [
        dict(name="A", spine=36.0, front_title="Synthetic Title", blurb="A synthetic blurb."),
        dict(name="B", spine=36.0, front_title="Synthetic Title", blurb=LONG_BLURB),
        dict(name="SAFE", spine=18.0, front_title="Synthetic Title", blurb="A synthetic blurb.",
             spine_frame=[432 - 20, 60, 432 + 18 + 20, 300], name_spine_frames=True),
        # Native acceptance pass case: 54 pt spine with frames comfortably inside a 5 mm
        # fold-safety rule (desktop default in the readiness handoff).
        dict(name="E2E", spine=54.0, front_title="Synthetic Title", blurb="A synthetic blurb.",
             spine_inset=20.0),
        # Unnamed-descendant case: a named spine group with a wide, unnamed child.
        dict(name="HIDDEN", spine=54.0, front_title="Synthetic Title", blurb="A synthetic blurb.",
             spine_frame=[432 - 20, 60, 432 + 54 + 20, 300], spine_inset=20.0),
        # Print-only overset: same spine-safe geometry, long blurb in the back panel only.
        dict(name="OVERSET", spine=54.0, front_title="Synthetic Title", blurb=LONG_BLURB,
             spine_inset=20.0),
    ]
    manifest = {}
    for spec in specs:
        built = build(out, **spec)
        facts = check(built["path"], front_story=built["front_title_story"], spines=spec["spine"])
        manifest[spec["name"]] = {
            **facts,
            "spine": spec["spine"],
            "front_title_story": built["front_title_story"],
            "back_story": built["back_story"],
            "sha256": hashlib.sha256(built["path"].read_bytes()).hexdigest(),
            "size": built["path"].stat().st_size,
        }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=1))

    # B must overset only away from the front.
    staged = out / "B.staged.designcraft"
    run(["data.source.remove", 'file.saveACopy=' + json.dumps(
        {"path": str(staged), "embedLinks": True})], in_file=out / "B.designcraft")
    merged = run(['data.merge=' + json.dumps({"rows": [{
                       "Title": "Synthetic Title", "Series": "", "Volume": "",
                       "Author": "Synthetic Author", "Blurb": LONG_BLURB}]}),
                  "preflight.run"], in_file=staged)
    merge_result, preflight = merged[-2], merged[-1]
    assert merge_result["oversetStories"] >= 1, merge_result
    assert preflight["errors"] >= 1 and any(i["kind"] == "overset" for i in preflight["issues"]), preflight
    manifest["B"]["merged_overset_stories"] = merge_result["oversetStories"]
    manifest["B"]["merged_preflight_errors"] = preflight["errors"]
    (out / "manifest.json").write_text(json.dumps(manifest, indent=1))
    print(json.dumps(manifest, indent=1))


if __name__ == "__main__":
    try:
        main()
    except Exception as error:  # noqa: BLE001 - acceptance script
        import traceback
        traceback.print_exc()
        print(f"fixture generation failed: {error}", file=sys.stderr)
        raise SystemExit(1)
