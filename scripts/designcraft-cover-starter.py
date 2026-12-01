#!/usr/bin/env python3
"""Build IrieBook's bundled DesignCraft cover starter.

The template owns composition; IrieBook owns printer geometry. This script is
tooling, not a runtime dependency: it regenerates
`iriebook/resources/cover-starter.designcraft` from the same layout every time.

Usage:
    python3 scripts/designcraft-cover-starter.py
    python3 scripts/designcraft-cover-starter.py --out /tmp/proof.designcraft \
        --art /path/to/front.png

The default artwork is the synthetic placeholder embedded in the shipped
template. `--art` embeds a real front for visual proofs; the shipped resource
keeps the placeholder.
"""

import argparse
import base64
import json
import subprocess
import sys
import tempfile
from pathlib import Path

CLI = "designcraft-cli"
TRIM_W, TRIM_H = 432.0, 648.0
BLEED = 9.0
BACK_W = 432.0
SPINE_W = 54.0
PAGE_W = 2 * TRIM_W + SPINE_W
FRONT_X = TRIM_W + SPINE_W
GOLD = {"c": 0, "m": 17, "y": 78, "k": 0}
IVORY = {"c": 10.268, "m": 11.216, "y": 21.001, "k": 2.587}
INK = {"c": 0, "m": 32, "y": 36, "k": 86}


def command(tool, **params):
    return tool + "=" + json.dumps(params)


def run(commands, *, source=None, export=None, scale=2):
    args = [CLI, "run"]
    if source:
        args += ["--in", str(source)]
    else:
        args += ["--sample"]
    for item in commands:
        args += ["--cmd", item]
    if export:
        args += ["--page", "0", "--scale", str(scale), "--export", str(export)]
    result = subprocess.run(args, capture_output=True, text=True, timeout=240)
    if result.returncode != 0:
        raise RuntimeError(f"designcraft-cli failed: {result.stderr.strip()[-700:]}")
    return [json.loads(line) for line in result.stdout.splitlines() if line.strip()]


class Document:
    def __init__(self, path):
        self.path = path
        self.stage = 0

    def apply(self, commands):
        source = self.path if self.path.exists() else None
        self.stage += 1
        target = self.path.parent / f"stage-{self.stage}.designcraft"
        results = run(
            [*commands, command("file.saveACopy", path=str(target), embedLinks=True)],
            source=source,
        )
        self.path = target
        return results[:-1]


def placeholder_art(path):
    from PIL import Image, ImageDraw, ImageFilter

    width, height = 864, 1296
    art = Image.new("RGB", (width, height))
    top = (58, 37, 25)
    bottom = (17, 11, 8)
    draw = ImageDraw.Draw(art)
    for y in range(height):
        t = y / (height - 1)
        draw.line(
            [(0, y), (width, y)],
            fill=tuple(round(top[i] * (1 - t) + bottom[i] * t) for i in range(3)),
        )

    glow = Image.new("L", (width, height), 0)
    radius = 260
    cx, cy = width // 2, int(height * 0.79)
    ImageDraw.Draw(glow).ellipse(
        (cx - radius, cy - radius, cx + radius, cy + radius), fill=255
    )
    glow = glow.filter(ImageFilter.GaussianBlur(130))
    teal = Image.new("RGB", (width, height), (35, 190, 205))
    art = Image.composite(teal, art, glow.point(lambda value: int(value * 0.16)))

    vignette = Image.new("L", (width, height), 0)
    ImageDraw.Draw(vignette).ellipse(
        (-width // 3, -height // 4, width + width // 3, height + height // 4), fill=255
    )
    vignette = vignette.filter(ImageFilter.GaussianBlur(220))
    dark = Image.new("RGB", (width, height), (8, 5, 4))
    art = Image.composite(art, dark, vignette)
    art.save(path, optimize=True)


def add_text(doc, *, name, rect, field, font, style, size, tracking, leading=None,
             stroke=0, fill="Gold", align="center", vertical="top", caps=True,
             indent=None, space_after=None, hyphenate=False):
    created = doc.apply([command("frame.create", rect=rect, content="text")])[0]
    frame, story = created["id"], created["story"]
    chars = {
        "fontFamily": font,
        "fontStyle": style,
        "size": size,
        "tracking": tracking,
        "fill": fill,
        "stroke": "Ink",
        "strokeWeight": stroke,
    }
    if caps:
        chars["capitalization"] = "allCaps"
    if leading is not None:
        chars["leading"] = {"kind": "points", "value": leading}
    para = {"align": align, "hyphenate": hyphenate}
    if indent is not None:
        para["firstLineIndent"] = indent
    if space_after is not None:
        para["spaceAfter"] = space_after
    doc.apply([
        command("data.placeholder.add", field=field, story=story, at=0),
        command("style.paragraph.create", name=name, para=para, chars=chars),
        command("text.select", story=story, anchor=0, focus=0),
        command("style.paragraph.apply", name=name),
        command("object.textFrameOptions", ids=[frame], verticalJustification=vertical),
    ])
    return frame


def build(out: Path, art: Path):
    with tempfile.TemporaryDirectory(dir="/tmp/opencode", prefix="cover-starter-") as directory:
        work = Path(directory)
        doc = Document(work / "starter.designcraft")

        doc.apply([
            command("file.new", units="points", width=PAGE_W, height=TRIM_H,
                    pages=1, facingPages=False, bleed=BLEED,
                    title="IrieBook Cover Starter"),
            command("guide.add", orientation="vertical", position=BACK_W),
            command("guide.add", orientation="vertical", position=FRONT_X),
            command("swatch.create", name="Gold", color=GOLD),
            command("swatch.create", name="Ivory", color=IVORY),
            command("swatch.create", name="Ink", color=INK),
            command("data.source.select", name="IrieBook sample fields.csv",
                    base64=base64.b64encode(
                        b"Title,Series,Volume,Author,Blurb\nExample,Example,1,Example,Example\n"
                    ).decode()),
        ])

        background = doc.apply([command(
            "frame.create",
            rect=[-BLEED, -BLEED, PAGE_W + BLEED, TRIM_H + BLEED],
            content="unassigned",
        )])[0]["id"]
        doc.apply([
            command("object.fill", ids=[background], swatch="Ink"),
            command("object.rename", id=background, name="background"),
        ])

        back_panel = doc.apply([command(
            "frame.create", rect=[0, 0, BACK_W, TRIM_H], content="unassigned"
        )])[0]["id"]
        doc.apply([command("object.rename", id=back_panel, name="Back panel")])
        blurb = add_text(
            doc, name="Back Blurb", rect=[45, 40, 387, 600], field="Blurb",
            font="Noto Serif", style="Regular", size=13, tracking=0,
            leading=16, stroke=0, fill="Ivory", align="left", vertical="top",
            caps=False, space_after=4, hyphenate=False,
        )

        picture = doc.apply([command(
            "frame.create",
            rect=[FRONT_X - BLEED, -BLEED, PAGE_W + BLEED, TRIM_H + BLEED],
            content="graphic",
        )])[0]["id"]
        art_bytes = art.read_bytes()
        if len(art_bytes) * 4 // 3 < 120_000:
            place = command("file.place", base64=base64.b64encode(art_bytes).decode(),
                            name=art.name, frame=picture, embed=True)
        else:
            place = command("file.place", path=str(art.resolve()),
                            name=art.name, frame=picture, embed=True)
        doc.apply([
            command("object.rename", id=picture, name="Replace this picture"),
            place,
            command("object.fittingOptions", ids=[picture], autoFit=True,
                    fitting="fillProportionally", align=4),
            command("object.fit", ids=[picture], mode="fillProportionally", ref=4),
        ])

        series = add_text(doc, name="Series",
                          rect=[FRONT_X + 20, 14, FRONT_X + 412, 60],
                          field="Series", font="Noto Serif Display", style="Regular",
                          size=15, tracking=150, leading=20, stroke=0.3)
        volume = add_text(doc, name="Volume",
                          rect=[FRONT_X + 20, 455, FRONT_X + 412, 483],
                          field="Volume", font="Noto Serif Display", style="Regular",
                          size=15, tracking=170, leading=19, stroke=0.3)
        rules = []
        for side, rect in [
            ("Volume rule left", [FRONT_X + 150, 489, FRONT_X + 198, 491]),
            ("Volume rule right", [FRONT_X + 234, 489, FRONT_X + 282, 491]),
        ]:
            rule = doc.apply([command("frame.create", rect=rect, content="unassigned")])[0]["id"]
            doc.apply([
                command("object.fill", ids=[rule], swatch="Gold"),
                command("object.rename", id=rule, name=side),
            ])
            rules.append(rule)
        title = add_text(doc, name="Title",
                         rect=[FRONT_X + 20, 472, FRONT_X + 412, 570],
                         field="Title", font="Noto Serif Display", style="SemiBold",
                         size=40, tracking=28, leading=42, vertical="bottom", stroke=0.6)
        author = add_text(doc, name="Author",
                          rect=[FRONT_X + 20, 595, FRONT_X + 412, 637],
                          field="Author", font="Noto Serif Display", style="Regular",
                          size=23, tracking=100, leading=29, stroke=0.3)

        spine_title = add_text(doc, name="Spine Title", rect=[257, 253, 661, 287],
                               field="Title", font="Noto Serif Display", style="SemiBold",
                               size=24, tracking=80, leading=29)
        spine_author = add_text(doc, name="Spine Author", rect=[359, 530, 559, 556],
                                field="Author", font="Noto Serif Display", style="Regular",
                                size=13, tracking=80, leading=16)
        doc.apply([
            command("transform.set", ids=[spine_title], rotation=90, ref=4),
            command("transform.set", ids=[spine_author], rotation=90, ref=4),
        ])

        for role, ids in [
            ("back", [back_panel, blurb]),
            ("front", [picture, series, volume, *rules, title, author]),
            ("spine", [spine_title, spine_author]),
        ]:
            group = doc.apply([command("object.group", ids=ids)])[0]["id"]
            doc.apply([command("object.rename", id=group, name=role)])

        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(doc.path.read_bytes())


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", default="iriebook/resources/cover-starter.designcraft")
    parser.add_argument("--art", help="embed this image instead of the synthetic placeholder")
    args = parser.parse_args()

    out = Path(args.out)
    if args.art:
        build(out, Path(args.art))
    else:
        with tempfile.TemporaryDirectory(dir="/tmp/opencode", prefix="cover-art-") as directory:
            art = Path(directory) / "placeholder.png"
            placeholder_art(art)
            build(out, art)
    print(out)


if __name__ == "__main__":
    try:
        main()
    except Exception as error:  # noqa: BLE001 - tooling script
        import traceback
        traceback.print_exc()
        print(f"starter generation failed: {error}", file=sys.stderr)
        raise SystemExit(1)
