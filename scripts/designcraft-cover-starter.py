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
GOLD = {"c": 0, "m": 20, "y": 78, "k": 2}
BRIGHT_GOLD = {"c": 0, "m": 20, "y": 76, "k": 0}
SIGNATURE_GOLD = {"c": 0, "m": 24, "y": 87, "k": 9}
# The gap above the title also lowers the title frame by the same amount, so
# the volume line keeps its position while the title balances between it and
# the author.
VOLUME_TITLE_GAP = 20.0
IVORY = {"c": 10.268, "m": 11.216, "y": 21.001, "k": 2.587}
INK = {"c": 0, "m": 32, "y": 36, "k": 86}
SHADOW = {"c": 0, "m": 40, "y": 100, "k": 53}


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


def add_paragraph_style(doc, *, name, font, style, size, tracking, leading=None,
                        stroke=0, fill="Gold", stroke_color="Ink", align="center",
                        caps=True, indent=None, space_before=None, space_after=None,
                        hyphenate=False):
    chars = {
        "fontFamily": font,
        "fontStyle": style,
        "size": size,
        "tracking": tracking,
        "fill": fill,
        "stroke": stroke_color,
        "strokeWeight": stroke,
    }
    if caps:
        chars["capitalization"] = "allCaps"
    if leading is not None:
        chars["leading"] = {"kind": "points", "value": leading}
    para = {"align": align, "hyphenate": hyphenate}
    if indent is not None:
        para["firstLineIndent"] = indent
    if space_before is not None:
        para["spaceBefore"] = space_before
    if space_after is not None:
        para["spaceAfter"] = space_after
    doc.apply([command("style.paragraph.create", name=name, para=para, chars=chars)])


def add_text(doc, *, name, rect, field, font, style, size, tracking, leading=None,
             stroke=0, fill="Gold", stroke_color="Ink", align="center", vertical="top",
             caps=True, indent=None, space_after=None, hyphenate=False):
    created = doc.apply([command("frame.create", rect=rect, content="text")])[0]
    frame, story = created["id"], created["story"]
    add_paragraph_style(
        doc, name=name, font=font, style=style, size=size, tracking=tracking,
        leading=leading, stroke=stroke, fill=fill, stroke_color=stroke_color,
        align=align, caps=caps, indent=indent, space_after=space_after,
        hyphenate=hyphenate,
    )
    doc.apply([
        command("data.placeholder.add", field=field, story=story, at=0),
        command("text.select", story=story, anchor=0, focus=0),
        command("style.paragraph.apply", name=name),
        command("object.textFrameOptions", ids=[frame], verticalJustification=vertical),
    ])
    return frame


def add_volume_title(doc, *, rect):
    volume = "<<Volume>>"
    title = "<<Title>>"
    created = doc.apply([command("frame.create", rect=rect, content="text")])[0]
    frame, story = created["id"], created["story"]
    add_paragraph_style(
        doc, name="Volume Shadow", font="Cinzel", style="Bold", size=23,
        tracking=20, leading=27, stroke=1.7, fill="[None]",
        stroke_color="Shadow", caps=False,
    )
    add_paragraph_style(
        doc, name="Volume", font="Cinzel", style="Bold", size=23, tracking=20,
        leading=0, stroke=0, fill="Signature Gold", stroke_color="Ink", caps=False,
    )
    add_paragraph_style(
        doc, name="Title", font="Cinzel", style="Regular", size=45, tracking=0,
        leading=50, stroke=2.6, fill="[None]", stroke_color="Bright Gold",
        space_before=VOLUME_TITLE_GAP,
    )
    volume_end = len(volume)
    title_at = 2 * (volume_end + 1)
    commands = [
        command("data.placeholder.add", field="Volume", story=story, at=0),
        command("text.select", story=story, anchor=volume_end, focus=volume_end),
        command("text.insert", text="\n", raw=True),
        command("data.placeholder.add", field="Volume", story=story,
                at=volume_end + 1),
        command("text.select", story=story, anchor=title_at - 1, focus=title_at - 1),
        command("text.insert", text="\n", raw=True),
        command("data.placeholder.add", field="Title", story=story, at=title_at),
    ]
    for start, end, style_name in [
        (0, volume_end, "Volume Shadow"),
        (volume_end + 1, 2 * volume_end + 1, "Volume"),
        (title_at, title_at + len(title), "Title"),
    ]:
        commands += [
            command("text.select", story=story, anchor=start, focus=end),
            command("style.paragraph.apply", name=style_name),
        ]
    commands.append(command(
        "object.textFrameOptions", ids=[frame], verticalJustification="bottom",
    ))
    doc.apply(commands)
    return frame


def add_shadowed_text(doc, *, name, rect, field, font, style, size, tracking,
                      leading=None, fill="Signature Gold", shadow_weight=1.6,
                      shadow_offset=1.2, shadow_solid=False, shadow_fill="Shadow",
                      shadow_opacity=1.0, align="center", vertical="top", caps=True):
    shifted = [rect[0] + shadow_offset, rect[1] + shadow_offset,
               rect[2] + shadow_offset, rect[3] + shadow_offset]
    if shadow_solid:
        back = add_text(doc, name=f"{name} Shadow", rect=shifted, field=field, font=font,
                        style=style, size=size, tracking=tracking, leading=leading,
                        stroke=0, fill=shadow_fill, stroke_color="Shadow",
                        align=align, vertical=vertical, caps=caps)
        if shadow_opacity < 1.0:
            doc.apply([command("object.opacity", ids=[back], opacity=shadow_opacity)])
    else:
        back = add_text(doc, name=f"{name} Shadow", rect=shifted, field=field, font=font,
                        style=style, size=size, tracking=tracking, leading=leading,
                        stroke=shadow_weight, fill="[None]", stroke_color="Shadow",
                        align=align, vertical=vertical, caps=caps)
    front = add_text(doc, name=name, rect=rect, field=field, font=font, style=style,
                     size=size, tracking=tracking, leading=leading, stroke=0,
                     fill=fill, align=align, vertical=vertical, caps=caps)
    return back, front


def build(out: Path, art: Path):
    with tempfile.TemporaryDirectory(prefix="cover-starter-") as directory:
        work = Path(directory)
        doc = Document(work / "starter.designcraft")

        doc.apply([
            command("file.new", units="points", width=PAGE_W, height=TRIM_H,
                    pages=1, facingPages=False, bleed=BLEED,
                    title="IrieBook Cover Starter"),
            command("guide.add", orientation="vertical", position=BACK_W),
            command("guide.add", orientation="vertical", position=FRONT_X),
            command("swatch.create", name="Gold", color=GOLD),
            command("swatch.create", name="Bright Gold", color=BRIGHT_GOLD),
            command("swatch.create", name="Signature Gold", color=SIGNATURE_GOLD),
            command("swatch.create", name="Ivory", color=IVORY),
            command("swatch.create", name="Ink", color=INK),
            command("swatch.create", name="Shadow", color=SHADOW),
            command("data.source.select", name="IrieBook sample fields.csv",
                    base64=base64.b64encode(
                        b"Title,Series,Volume,SideVolume,Author,Blurb,"
                        b"FrontArtwork,WrapArtwork,ISBNBarcode\n"
                        b"Example,Example,Cartea I,IV,Example,Example,,,\n"
                    ).decode()),
        ])

        background = doc.apply([command(
            "frame.create",
            rect=[-BLEED, -BLEED, PAGE_W + BLEED, TRIM_H + BLEED],
            content="unassigned",
        )])[0]["id"]
        doc.apply([
            command("object.fill", ids=[background], swatch="Ink"),
            command("object.stroke", ids=[background], swatch="[None]"),
            command("object.rename", id=background, name="background"),
        ])

        wrap_art = doc.apply([command(
            "frame.create",
            rect=[-BLEED, -BLEED, PAGE_W + BLEED, TRIM_H + BLEED],
            content="graphic",
        )])[0]["id"]
        doc.apply([
            command("object.stroke", ids=[wrap_art], swatch="[None]"),
            command("object.rename", id=wrap_art, name="Wrap artwork"),
        ])

        back_panel = doc.apply([command(
            "frame.create", rect=[0, 0, BACK_W, TRIM_H], content="unassigned"
        )])[0]["id"]
        doc.apply([
            command("object.stroke", ids=[back_panel], swatch="[None]"),
            command("object.rename", id=back_panel, name="Back panel"),
        ])
        blurb_rect = [45, 40, 387, 600]
        blurb_support = doc.apply([command(
            "frame.create",
            rect=[blurb_rect[0] - 44, blurb_rect[1] - 44,
                  blurb_rect[2] + 44, blurb_rect[3] + 44],
            content="unassigned",
        )])[0]["id"]
        doc.apply([
            command("object.fill", ids=[blurb_support], swatch="[Black]"),
            command("object.stroke", ids=[blurb_support], swatch="[None]"),
            command("object.opacity", ids=[blurb_support], opacity=0.4),
            command("object.effects", ids=[blurb_support], effects={"feather": 44.0}),
            command("object.rename", id=blurb_support, name="Back Blurb Support"),
        ])
        blurb = add_text(
            doc, name="Back Blurb", rect=blurb_rect, field="Blurb",
            font="Noto Serif", style="Regular", size=13, tracking=0,
            leading=16, stroke=0, fill="Bright Gold", align="leftJustified", vertical="top",
            caps=False, space_after=8, hyphenate=False,
        )
        doc.apply([command("object.rename", id=blurb, name="Back Blurb")])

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
            command("object.stroke", ids=[picture], swatch="[None]"),
            command("object.rename", id=picture, name="Replace this picture"),
            command("data.placeholder.add", field="FrontArtwork", role="image",
                    item=picture),
            command("data.placeholder.add", field="WrapArtwork", role="image",
                    item=wrap_art),
            place,
            command("object.fittingOptions", ids=[picture], autoFit=True,
                    fitting="fillProportionally", align=4),
            command("object.fit", ids=[picture], mode="fillProportionally", ref=4),
        ])

        series = add_text(doc, name="Series",
                          rect=[FRONT_X + 20, 29, FRONT_X + 412, 78],
                          field="Series", font="Cinzel", style="Regular",
                          size=17.5, tracking=20, leading=23, stroke=0.9,
                          fill="[None]", stroke_color="Bright Gold", caps=False)
        volume_title = add_volume_title(
            doc, rect=[FRONT_X + 20, 411, FRONT_X + 412, 561 + VOLUME_TITLE_GAP])
        author_shadow, author = add_shadowed_text(
            doc, name="Author", rect=[FRONT_X + 20, 591, FRONT_X + 412, 632],
            field="Author", font="Playfair Display SC", style="Regular",
            size=27, tracking=0, leading=29, shadow_solid=True,
            shadow_fill="Signature Gold", shadow_opacity=0.5,
            shadow_offset=0.96, caps=False)

        # Reading order along the spine, left to right: author, volume, title.
        # Each value keeps the front cover's face and treatment.
        spine_author_shadow, spine_author = add_shadowed_text(
            doc, name="Spine Author", rect=[359, 530, 559, 558],
            field="Author", font="Playfair Display SC", style="Regular",
            size=14, tracking=0, leading=16, shadow_solid=True,
            shadow_fill="Signature Gold", shadow_opacity=0.5,
            shadow_offset=0.96, vertical="center", caps=False)
        spine_volume_shadow = add_text(
            doc, name="Spine Volume Shadow", rect=[414, 380, 504, 410],
            field="SideVolume", font="Cinzel", style="Bold",
            size=27, tracking=20, leading=30, stroke=1.7,
            fill="[None]", stroke_color="Shadow", vertical="center", caps=False)
        spine_volume = add_text(
            doc, name="Spine Volume", rect=[414, 380, 504, 410],
            field="SideVolume", font="Cinzel", style="Bold",
            size=27, tracking=20, leading=30, fill="Signature Gold",
            vertical="center", caps=False)
        spine_title = add_text(
            doc, name="Spine Title", rect=[289, 161, 629, 191],
            field="Title", font="Cinzel", style="Regular",
            size=24, tracking=0, leading=29, stroke=2.6,
            fill="[None]", stroke_color="Bright Gold", vertical="center")
        doc.apply([
            command("transform.set", ids=[spine_author_shadow], rotation=90, ref=4),
            command("transform.set", ids=[spine_author], rotation=90, ref=4),
            command("transform.set", ids=[spine_volume_shadow], rotation=90, ref=4),
            command("transform.set", ids=[spine_volume], rotation=90, ref=4),
            command("transform.set", ids=[spine_title], rotation=90, ref=4),
        ])

        for role, ids in [
            ("back", [back_panel, blurb_support, blurb]),
            ("front", [picture, series, volume_title, author_shadow, author]),
            ("spine", [spine_title, spine_volume_shadow, spine_volume,
                       spine_author_shadow, spine_author]),
        ]:
            group = doc.apply([command("object.group", ids=ids)])[0]["id"]
            doc.apply([command("object.rename", id=group, name=role)])

        # The ISBN barcode owns the back bottom-left corner and sits above the
        # blurb. Keep it outside the back group and create it after every group
        # so the panel fit cannot scale it and it stays top-most. Its frame is
        # 115 x 60 pt, the exact size of the 60%-height 920 x 480 px tile at
        # 576 dpi. Omitting the merge field leaves the frame blank.
        barcode_rect = [42.5197, 573.8268, 157.5197, 633.8268]
        barcode = doc.apply([command(
            "frame.create", rect=barcode_rect, content="graphic"
        )])[0]["id"]
        doc.apply([
            command("object.stroke", ids=[barcode], swatch="[None]"),
            command("object.rename", id=barcode, name="ISBN Barcode"),
            command("data.placeholder.add", field="ISBNBarcode", role="image",
                    item=barcode),
            command("object.fittingOptions", ids=[barcode], autoFit=True,
                    fitting="fillProportionally", align=4),
        ])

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
        with tempfile.TemporaryDirectory(prefix="cover-art-") as directory:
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
