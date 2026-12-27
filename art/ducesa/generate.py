#!/usr/bin/env python3
"""Build Ducesa's animation clips as AniCraft documents and export sprite sheets.

Ducesa is drawn with AniCraft's vector engine (draw.path, gradient fills, strokes).
Every animation frame is a keyframe in an AniCraft document under
``art/ducesa/source/``; the sprite sheets and the frontend atlas are exported with
``anicraft-cli``.

Usage (from the repository root):
    python3 art/ducesa/generate.py            # build every clip
    python3 art/ducesa/generate.py idle hop   # build selected clips only
"""

from __future__ import annotations

import json
import math
import os
import re
import shutil
import subprocess
import sys
from contextlib import contextmanager

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SOURCE_DIR = os.path.join(ROOT, "art", "ducesa", "source")
EXPORT_DIR = os.path.join(ROOT, "art", "ducesa", "export")
ASSET_DIR = os.path.join(ROOT, "iriebook-tauri-ui", "src", "cat", "assets")
ATLAS_TS = os.path.join(ROOT, "iriebook-tauri-ui", "src", "cat", "atlas.generated.ts")

W = H = 160
STAGE_FPS = 1  # overwritten per clip
EXPORT_SCALE = 1.5
EXPORT_COLUMNS = 4


def f(x):
    return round(float(x), 2)


# ---------------------------------------------------------------------------
# Small affine toolkit. Matrices are (a, b, c, d, e, f):
# x' = a*x + c*y + e, y' = b*x + d*y + f.
# ---------------------------------------------------------------------------

IDENTITY = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0)


def mat_mul(outer, inner):
    """Return outer * inner (inner is applied first)."""
    a1, b1, c1, d1, e1, f1 = outer
    a2, b2, c2, d2, e2, f2 = inner
    return (
        a1 * a2 + c1 * b2,
        b1 * a2 + d1 * b2,
        a1 * c2 + c1 * d2,
        b1 * c2 + d1 * d2,
        a1 * e2 + c1 * f2 + e1,
        b1 * e2 + d1 * f2 + f1,
    )


def translate(dx, dy):
    return (1.0, 0.0, 0.0, 1.0, float(dx), float(dy))


def scale_about(sx, sy, cx, cy):
    return (sx, 0.0, 0.0, sy, cx - sx * cx, cy - sy * cy)


def rotate_about(deg, cx, cy):
    if not deg:
        return IDENTITY
    r = math.radians(deg)
    c, s = math.cos(r), math.sin(r)
    return (c, s, -s, c, cx - c * cx + s * cy, cy - s * cx - c * cy)


def apply_mat(m, x, y):
    a, b, c, d, e, ff = m
    return (a * x + c * y + e, b * x + d * y + ff)


_PATH_RE = re.compile(r"([MLCQZmlcqz])([^MLCQZmlcqz]*)")


def transform_d(d, m):
    if m == IDENTITY:
        return d
    parts = []
    for cmd, rest in _PATH_RE.findall(d):
        if cmd.upper() == "Z":
            parts.append("Z")
            continue
        nums = [float(x) for x in re.findall(r"-?\d+(?:\.\d+)?", rest)]
        pts = [apply_mat(m, nums[i], nums[i + 1]) for i in range(0, len(nums), 2)]
        if cmd.islower():
            # Our own path strings are always absolute; guard anyway.
            raise ValueError("relative SVG paths are not supported")
        parts.append(cmd + " " + " ".join(f"{f(x)} {f(y)}" for x, y in pts))
    return " ".join(parts)


# ---------------------------------------------------------------------------
# Path constructors
# ---------------------------------------------------------------------------

def svg(pts):
    out = []
    for cmd, coords in pts:
        if cmd == "Z":
            out.append("Z")
        else:
            out.append(cmd)
            for x, y in coords:
                out.append(f"{f(x)} {f(y)}")
    return " ".join(out)


def ellipse(cx, cy, rx, ry, rot=0.0):
    k = 0.5522847498
    pts = [
        ("M", [(cx + rx, cy)]),
        ("C", [(cx + rx, cy + ry * k), (cx + rx * k, cy + ry), (cx, cy + ry)]),
        ("C", [(cx - rx * k, cy + ry), (cx - rx, cy + ry * k), (cx - rx, cy)]),
        ("C", [(cx - rx, cy - ry * k), (cx - rx * k, cy - ry), (cx, cy - ry)]),
        ("C", [(cx + rx * k, cy - ry), (cx + rx, cy - ry * k), (cx + rx, cy)]),
        ("Z", []),
    ]
    if rot:
        pts = [(_cmd, [apply_mat(rotate_about(rot, cx, cy), x, y) for x, y in coords])
               for _cmd, coords in pts]
    return svg(pts)


def leaf(x, y, w, h, rot=0.0, bend=0.0):
    """A pointed fur tuft starting at (x, y) and reaching up by h."""
    pts = [
        ("M", [(x, y)]),
        ("C", [(x - w * 0.55 + bend, y - h * 0.25), (x - w * 0.5 + bend, y - h * 0.75), (x + bend, y - h)]),
        ("C", [(x + w * 0.5 + bend, y - h * 0.75), (x + w * 0.55 + bend, y - h * 0.25), (x, y)]),
        ("Z", []),
    ]
    if rot:
        pts = [(_cmd, [apply_mat(rotate_about(rot, x, y), px, py) for px, py in coords])
               for _cmd, coords in pts]
    return svg(pts)


def heart(cx, cy, size):
    s = size
    pts = [
        ("M", [(cx, cy + s * 0.55)]),
        ("C", [(cx - s * 0.9, cy - s * 0.05), (cx - s * 0.62, cy - s * 0.72), (cx, cy - s * 0.28)]),
        ("C", [(cx + s * 0.62, cy - s * 0.72), (cx + s * 0.9, cy - s * 0.05), (cx, cy + s * 0.55)]),
        ("Z", []),
    ]
    return svg(pts)


# ---------------------------------------------------------------------------
# Palette and gradients
# ---------------------------------------------------------------------------

def radial(stops, focal=0.0):
    return {
        "type": "radial",
        "focal": focal,
        "stops": [{"offset": offset, "color": color} for offset, color in stops],
    }


def linear(stops):
    return {
        "type": "linear",
        "stops": [{"offset": offset, "color": color} for offset, color in stops],
    }


FUR_LIGHT = radial([
    (0.0, "#fffdf9"),
    (0.45, "#fcf6ec"),
    (0.78, "#f2e5d2"),
    (1.0, "#e2cfb5"),
])
FUR_HEAD = radial([
    (0.0, "#fffefa"),
    (0.5, "#fdf8ef"),
    (0.82, "#f3e7d5"),
    (1.0, "#e4d2ba"),
])
PINK = radial([
    (0.0, "#f9c9ca"),
    (0.7, "#eeabb0"),
    (1.0, "#dc8f98"),
])
COLLAR = linear([
    (0.0, "#deA6B1"),
    (0.55, "#cd8d9c"),
    (1.0, "#b77587"),
])
GOLD = linear([
    (0.0, "#fbe7a4"),
    (0.55, "#efc86a"),
    (1.0, "#cf9c3c"),
])
SHADOW = radial([
    (0.0, "#5b463880"),
    (0.55, "#5b463845"),
    (1.0, "#5b463800"),
])
SHADE = radial([
    (0.0, "#d8c0a075"),
    (0.6, "#e2cdb150"),
    (1.0, "#e8d6bd00"),
])
GLOW = radial([
    (0.0, "#fffdf8bb"),
    (0.65, "#fffdf870"),
    (1.0, "#fffdf800"),
])
BLUSH = radial([
    (0.0, "#f4b4b7a8"),
    (0.6, "#f4b4b748"),
    (1.0, "#f4b4b700"),
])
IRIS = radial([
    (0.0, "#efc07a"),
    (0.6, "#cf9450"),
    (1.0, "#9f6937"),
])
RUFF = radial([
    (0.0, "#fffefb"),
    (0.7, "#fbf4e9"),
    (1.0, "#ecdfcb"),
])

OUTLINE = "#8d7b6b"
OUTLINE_SOFT = "#9d8b7b"
INK = "#726053"


# ---------------------------------------------------------------------------
# AniCraft script builder
# ---------------------------------------------------------------------------

class Builder:
    """Accumulates AniCraft commands and tracks drawn element ids."""

    def __init__(self):
        self.commands = []
        self.next_id = 2
        self.stack = [IDENTITY]

    @property
    def matrix(self):
        return self.stack[-1]

    @contextmanager
    def group(self, m):
        self.stack.append(mat_mul(self.stack[-1], m))
        try:
            yield
        finally:
            self.stack.pop()

    def shape(self, d, fill=None, stroke=None, width=None, gradient=None,
              cap=None, join=None):
        params = {
            "d": transform_d(d, self.matrix),
            "fill": fill,
            "stroke": stroke,
        }
        if width is not None:
            params["stroke_width"] = width
        self.commands.append({"cmd": "draw.path", "params": params})
        eid = self.next_id
        self.next_id += 1
        if gradient is not None or cap or join:
            self.commands.append({"cmd": "element.select", "params": {"ids": [eid]}})
        if gradient is not None:
            self.commands.append({"cmd": "paint.set_fill", "params": gradient})
        if cap or join:
            style = {}
            if cap:
                style["cap"] = cap
            if join:
                style["join"] = join
            self.commands.append({"cmd": "element.set_stroke", "params": style})
        return eid


DEFAULT_POSE = {
    "root_dy": 0.0,
    "root_rot": 0.0,
    "squash": 1.0,
    "head_tilt": 0.0,
    "head_dx": 0.0,
    "head_dy": 0.0,
    "eyes": "open",
    "mouth": "closed",
    "ear_l": 0.0,
    "ear_r": 0.0,
    "tail_rot": 0.0,
    "paw_l_dx": 0.0,
    "paw_l_dy": 0.0,
    "paw_l_rot": 0.0,
    "paw_r_dx": 0.0,
    "paw_r_dy": 0.0,
    "paw_r_rot": 0.0,
    "blush": 1.0,
    "swat_lines": 0.0,
}


def pose(**overrides):
    p = dict(DEFAULT_POSE)
    p.update(overrides)
    return p


def draw_ducesa(b: Builder, p):
    # Ground shadow stays put while she squashes and stretches above it.
    b.shape(ellipse(80, 146.5, 49, 7.5), fill="#5b463800", gradient=SHADOW)

    squash = p["squash"]
    sx = 1.0 + (1.0 - squash) * 0.55
    root = mat_mul(
        translate(0, p["root_dy"]),
        mat_mul(scale_about(sx, squash, 80, 148), rotate_about(p["root_rot"], 80, 148)),
    )

    with b.group(root):
        # ---- tail ----
        with b.group(rotate_about(p["tail_rot"], 113, 132)):
            tail = (
                "M 112 126 C 124 120 139 121 145 130 C 150 138 147 145 138 146 "
                "C 131 147 125 141 116 143 C 109 145 103 143 100 138 "
                "C 96 132 102 127 108 130 C 112 132 116 136 122 136 "
                "C 130 136 134 132 131 128 C 126 124 118 127 112 131 Z"
            )
            b.shape(tail, fill="#f8f0e4", stroke=OUTLINE, width=2.0, gradient=FUR_LIGHT)
            for d in [
                "M 129 130 Q 132 134 128 139",
                "M 120 136 Q 123 140 119 143",
                "M 110 134 Q 106 137 108 141",
            ]:
                b.shape(d, fill=None, stroke="#b8a48d", width=1.1, cap="round")

        # ---- body ----
        body = (
            "M 62 82 C 48 86 38 101 36 116 C 34 129 39 141 51 146 "
            "C 58 149 67 150 80 150 C 93 150 102 149 109 146 "
            "C 121 141 126 129 124 116 C 122 101 112 86 98 82 Z"
        )
        b.shape(body, fill="#f8f0e4", stroke=OUTLINE, width=2.1, gradient=FUR_LIGHT)
        b.shape(ellipse(101, 128, 20, 18, rot=-25), fill="#e2cdb100", gradient=SHADE)
        b.shape(ellipse(55, 122, 13, 19, rot=18), fill="#fffdf800", gradient=GLOW)
        for d in [
            "M 44 122 Q 47 128 46 135",
            "M 116 121 Q 113 128 114 135",
            "M 50 138 Q 55 142 62 144",
            "M 110 138 Q 105 142 98 144",
        ]:
            b.shape(d, fill=None, stroke="#bda992", width=1.1, cap="round")

        # ---- chest ruff ----
        for tuft in [
            leaf(80, 84, 22, 20, rot=0, bend=1),
            leaf(68, 83, 15, 16, rot=-18, bend=-1),
            leaf(92, 83, 15, 16, rot=18, bend=1),
            leaf(60, 84, 11, 13, rot=-34, bend=-1),
            leaf(100, 84, 11, 13, rot=34, bend=1),
        ]:
            b.shape(tuft, fill="#fdf8f0", stroke=OUTLINE_SOFT, width=1.3, gradient=RUFF)
        for d in [
            "M 80 88 Q 80 94 80 98",
            "M 72 86 Q 71 91 69 94",
            "M 88 86 Q 89 91 91 94",
        ]:
            b.shape(d, fill=None, stroke="#c3b09a", width=0.9, cap="round")

        # ---- collar and tag ----
        band = (
            "M 54 79 C 63 85 73 87 80 87 C 87 87 97 85 106 79 "
            "C 106 85 96 91 80 92 C 64 91 54 85 54 79 Z"
        )
        b.shape(band, fill="#cd8d9c", stroke="#9d6875", width=1.4, gradient=COLLAR)
        b.shape(heart(80, 93.2, 5.2), fill="#efc86a", stroke="#b18538", width=1.1, gradient=GOLD)
        b.shape(ellipse(78.3, 91.4, 1.1, 0.8, rot=-25), fill="#fff7d8")

        # ---- front paws ----
        for side, cx, default_rot in (("l", 64, -5), ("r", 96, 5)):
            dx = p[f"paw_{side}_dx"]
            dy = p[f"paw_{side}_dy"]
            rot = default_rot + p[f"paw_{side}_rot"]
            m = mat_mul(translate(dx, dy), rotate_about(rot, cx, 138.5))
            with b.group(m):
                b.shape(ellipse(cx, 138.5, 14.5, 10.0), fill="#f8f0e4", stroke=OUTLINE,
                        width=1.9, gradient=FUR_HEAD)
                if side == "l":
                    toes = [
                        "M 58 140 Q 57.5 144 59 146",
                        "M 66 141 Q 65.5 145 66.5 146.5",
                    ]
                else:
                    toes = [
                        "M 102 140 Q 102.5 144 101 146",
                        "M 94 141 Q 94.5 145 93.5 146.5",
                    ]
                for d in toes:
                    b.shape(d, fill=None, stroke="#b7a38c", width=1.05, cap="round")

        if p["swat_lines"]:
            for d in [
                "M 123 104 Q 129 110 130 117",
                "M 131 103 Q 137 111 138 119",
            ]:
                b.shape(d, fill=None, stroke="#b9a58f", width=1.25, cap="round")

        # ---- head group (ears, head, face) ----
        head_m = mat_mul(
            translate(p["head_dx"], p["head_dy"]),
            rotate_about(p["head_tilt"], 80, 86),
        )
        with b.group(head_m):
            # ears behind the head
            with b.group(rotate_about(p["ear_l"], 52, 40)):
                left_outer = (
                    "M 46 43 C 42 31 41 18 47 11 C 50 8 54 8 57 12 "
                    "C 62 19 67 27 70 33 Z"
                )
                left_inner = (
                    "M 50 36 C 48 27 48 19 51 15 C 53 14 55 15 57 18 "
                    "C 60 23 63 28 64 32 Z"
                )
                b.shape(left_outer, fill="#f8f0e4", stroke=OUTLINE, width=2.0, gradient=FUR_LIGHT)
                b.shape(left_inner, fill="#eeabb0", gradient=PINK)
            with b.group(rotate_about(p["ear_r"], 108, 40)):
                right_outer = (
                    "M 114 43 C 118 31 119 18 113 11 C 110 8 106 8 103 12 "
                    "C 98 19 93 27 90 33 Z"
                )
                right_inner = (
                    "M 110 36 C 112 27 112 19 109 15 C 107 14 105 15 103 18 "
                    "C 100 23 97 28 96 32 Z"
                )
                b.shape(right_outer, fill="#f8f0e4", stroke=OUTLINE, width=2.0, gradient=FUR_LIGHT)
                b.shape(right_inner, fill="#eeabb0", gradient=PINK)

            # head
            head = (
                "M 80 27 C 68 27 57 30 49 37 C 43 42 39 49 37 56 "
                "C 34 62 36 66 41 68 C 37 73 41 78 48 79 "
                "C 53 84 64 87 80 87 C 96 87 107 84 112 79 "
                "C 119 78 123 73 119 68 C 124 66 126 62 123 56 "
                "C 121 49 117 42 111 37 C 103 30 92 27 80 27 Z"
            )
            b.shape(head, fill="#f8f0e4", stroke=OUTLINE, width=2.1, gradient=FUR_HEAD)

            for tuft in [
                leaf(73, 31, 11, 10, rot=-18, bend=-1),
                leaf(80, 30, 12, 11, rot=0, bend=0),
                leaf(87, 31, 11, 10, rot=18, bend=1),
            ]:
                b.shape(tuft, fill="#fdf9f1", stroke=OUTLINE_SOFT, width=1.4)

            b.shape(ellipse(101, 68, 17, 13, rot=-18), fill="#e2cdb100", gradient=SHADE)
            b.shape(ellipse(48, 64, 12, 11, rot=22), fill="#fffdf800", gradient=GLOW)

            blush_alpha = p["blush"]
            if blush_alpha == 1.0:
                left_blush = ellipse(53, 67.5, 9, 5.0, rot=-8)
                right_blush = ellipse(107, 67.5, 9, 5.0, rot=8)
            else:
                left_blush = ellipse(53, 67.5, 9 * 1.12, 5.0 * 1.18, rot=-8)
                right_blush = ellipse(107, 67.5, 9 * 1.12, 5.0 * 1.18, rot=8)
            blush = BLUSH if blush_alpha == 1.0 else radial([
                (0.0, "#f3a8adc4"),
                (0.6, "#f3a8ad60"),
                (1.0, "#f3a8ad00"),
            ])
            b.shape(left_blush, fill="#f4b4b700", gradient=blush)
            b.shape(right_blush, fill="#f4b4b700", gradient=blush)

            eyes = p["eyes"]
            if eyes == "open":
                for cx in (62, 98):
                    b.shape(ellipse(cx, 56.5, 7.6, 8.2), fill="#b9793f", stroke="#6e5b4d",
                            width=1.35, gradient=IRIS)
                    b.shape(ellipse(cx, 57, 2.9, 5.0), fill="#3c2d25")
                    b.shape(ellipse(cx - 2.7, 53.6, 2.15, 2.35), fill="#fffdf8")
                    b.shape(ellipse(cx + 2.5, 59.5, 1.0, 1.1), fill="#fff8ea")
                    b.shape(f"M {cx - 4.8} 61.6 Q {cx} 64.0 {cx + 4.8} 61.6",
                            fill=None, stroke="#e6c49399", width=0.85, cap="round")
            else:
                for cx in (62, 98):
                    if eyes == "blink":
                        d = f"M {cx - 6.2} 56 Q {cx} 59.4 {cx + 6.2} 56"
                    elif eyes == "sleepy":
                        d = f"M {cx - 6.6} 56.2 Q {cx} 61.0 {cx + 6.6} 56.2"
                    else:  # happy, closed upward smiles
                        d = f"M {cx - 6.6} 58.2 Q {cx} 50.6 {cx + 6.6} 58.2"
                    b.shape(d, fill=None, stroke="#6b584a", width=1.9, cap="round")

            # nose
            nose = (
                "M 75.8 63.2 C 77.2 61.6 82.8 61.6 84.2 63.2 "
                "C 84.6 64.6 82.2 67.6 80 69.0 C 77.8 67.6 75.4 64.6 75.8 63.2 Z"
            )
            b.shape(nose, fill="#e89aa0", stroke="#b57d7c", width=1.05)
            b.shape(ellipse(78.5, 62.8, 1.5, 0.75, rot=-15), fill="#fbd7d8")

            if p["mouth"] == "open":
                b.shape("M 80 69.2 L 80 72.0", fill=None, stroke=INK, width=1.3, cap="round")
                b.shape(ellipse(80, 75.4, 3.8, 4.4), fill="#7d454e", stroke="#6b3f46", width=1.0)
                b.shape(ellipse(80, 77.7, 2.4, 1.7), fill="#f0a4aa")
            else:
                for d in [
                    "M 80 69.2 L 80 72.6",
                    "M 80 72.6 Q 75.6 77.0 70.8 73.6",
                    "M 80 72.6 Q 84.4 77.0 89.2 73.6",
                ]:
                    b.shape(d, fill=None, stroke=INK, width=1.4, cap="round", join="round")

            for d in [
                "M 45 63 Q 33 59 22 60",
                "M 44 67.5 Q 31 67 19 69",
                "M 45.5 72 Q 33 75 24 79",
                "M 115 63 Q 127 59 138 60",
                "M 116 67.5 Q 129 67 141 69",
                "M 114.5 72 Q 127 75 136 79",
            ]:
                b.shape(d, fill=None, stroke="#a99684cc", width=1.05, cap="round")



# ---------------------------------------------------------------------------
# Side-view Ducesa: real legs, a proper cat silhouette for movement clips
# ---------------------------------------------------------------------------

FUR_FAR = radial([
    (0.0, "#f3e7d5"),
    (0.6, "#eadbc5"),
    (1.0, "#dbc7aa"),
])

SIDE_POSE = {
    "body_dx": 0.0,
    "body_dy": 0.0,
    "body_tilt": 0.0,
    "body_sx": 1.0,
    "body_sy": 1.0,
    "head_dx": 0.0,
    "head_dy": 0.0,
    "head_tilt": 0.0,
    "ear_near": 0.0,
    "ear_far": 0.0,
    "tail_rot": 0.0,
    "eyes": "open",
    "mouth": "closed",
    "blush": 1.0,
    "fn": (0.0, 0.0),
    "ff": (0.0, 0.0),
    "bn": (0.0, 0.0),
    "fb": (0.0, 0.0),
    "swat_lines": 0.0,
}


def side_pose(**overrides):
    p = dict(SIDE_POSE)
    p.update(overrides)
    return p


SIDE_LEGS = {
    # key: (joint in body-local stage space, rest foot centre)
    "fb": ((64, 113), (67, 143.5)),
    "ff": ((105, 115), (109, 143.5)),
    "bn": ((56, 115), (59, 145)),
    "fn": ((99, 117), (101, 145)),
}


def side_body_matrix(p):
    return mat_mul(
        translate(p["body_dx"], p["body_dy"]),
        mat_mul(
            rotate_about(p["body_tilt"], 76, 110),
            scale_about(p["body_sx"], p["body_sy"], 76, 126),
        ),
    )


def draw_side_leg(b, body_m, key, offsets, far):
    joint_local, foot_rest = SIDE_LEGS[key]
    joint = apply_mat(body_m, joint_local[0], joint_local[1])
    fx = foot_rest[0] + offsets[0]
    fy = foot_rest[1] + offsets[1]
    d = f"M {f(joint[0])} {f(joint[1])} L {f(fx)} {f(fy)}"
    outline = OUTLINE_SOFT if far else OUTLINE
    b.shape(d, fill=None, stroke=outline, width=12.8 if far else 13.6, cap="round")
    b.shape(d, fill=None, stroke="#efe1cf" if far else "#f8f0e4",
            width=9.6 if far else 10.4, cap="round")
    if not far:
        b.shape(f"M {f(joint[0] - 2.4)} {f(joint[1] + 5)} L {f(fx - 2.4)} {f(fy - 4)}",
                fill=None, stroke="#fffdf8aa", width=1.9, cap="round")
    b.shape(ellipse(fx, fy + 0.6, 8.4 if far else 9.0, 5.5 if far else 6.0),
            fill="#f6eddd", stroke=outline, width=1.9,
            gradient=FUR_FAR if far else FUR_LIGHT)
    b.shape(
        f"M {f(fx - 1.2)} {f(fy)} Q {f(fx - 0.6)} {f(fy + 2.1)} {f(fx + 0.8)} {f(fy + 2.3)}",
        fill=None, stroke="#b7a38c", width=0.9, cap="round",
    )


def draw_side_head(b, p, head_m):
    with b.group(head_m):
        # far ear peeks from behind the near ear
        with b.group(rotate_about(p["ear_far"], 110, 72)):
            far_outer = (
                "M 101 76 C 100 64 103 53 110 50 C 115 48 119 51 120 58 L 123 75 Z"
            )
            b.shape(far_outer, fill="#efe2cf", stroke=OUTLINE_SOFT, width=1.8, gradient=FUR_FAR)
        with b.group(rotate_about(p["ear_near"], 128, 72)):
            near_outer = (
                "M 114 75 C 115 61 121 49 129 46 C 134 44 139 47 140 53 "
                "C 142 61 141 70 138 80 Z"
            )
            near_inner = (
                "M 120 73 C 121 63 125 55 130 53 C 133 51 136 53 137 57 "
                "C 138 63 137 70 135 78 Z"
            )
            b.shape(near_outer, fill="#f8f0e4", stroke=OUTLINE, width=2.0, gradient=FUR_LIGHT)
            b.shape(near_inner, fill="#eeabb0", gradient=PINK)

        head = (
            "M 98 102 C 92 92 94 78 102 69 C 110 61 121 58 130 59 "
            "C 139 60 145 67 146 76 C 148 82 147 88 144 93 "
            "C 151 93 153 96 150 99 C 146 103 141 108 135 112 "
            "C 127 117 117 118 109 115 C 103 113 99 108 98 102 Z"
        )
        b.shape(head, fill="#f8f0e4", stroke=OUTLINE, width=2.1, gradient=FUR_HEAD)

        for tuft in [leaf(121, 63, 9, 9, rot=-12, bend=-1), leaf(129, 61, 9, 8, rot=12, bend=1)]:
            b.shape(tuft, fill="#fdf9f1", stroke=OUTLINE_SOFT, width=1.3)
        for tuft in [leaf(101, 96, 12, 10, rot=-78, bend=-1), leaf(103, 106, 11, 9, rot=-102, bend=-1)]:
            b.shape(tuft, fill="#fdf9f1", stroke=OUTLINE_SOFT, width=1.3)

        b.shape(ellipse(112, 106, 14, 9, rot=18), fill="#e2cdb100", gradient=SHADE)
        b.shape(ellipse(108, 78, 12, 10, rot=-15), fill="#fffdf800", gradient=GLOW)

        if p["blush"] == 1.0:
            b.shape(ellipse(125, 97, 8.5, 4.6, rot=8), fill="#f4b4b700", gradient=BLUSH)
        else:
            b.shape(
                ellipse(125, 97, 10.0, 5.4, rot=8), fill="#f4b4b700",
                gradient=radial([(0, "#f3a8adc4"), (0.6, "#f3a8ad60"), (1, "#f3a8ad00")]),
            )

        eyes = p["eyes"]
        if eyes == "open":
            cx, cy = 131, 85
            b.shape(ellipse(cx, cy, 6.4, 7.2), fill="#b9793f", stroke="#6e5b4d",
                    width=1.3, gradient=IRIS)
            b.shape(ellipse(cx + 0.4, cy + 0.4, 2.5, 4.4), fill="#3c2d25")
            b.shape(ellipse(cx - 2.1, cy - 2.6, 1.8, 2.0), fill="#fffdf8")
            b.shape(ellipse(cx + 2.2, cy + 2.8, 0.9, 1.0), fill="#fff8ea")
            b.shape(f"M {cx - 4.0} {cy + 4.4} Q {cx} {cy + 6.6} {cx + 4.0} {cy + 4.4}",
                    fill=None, stroke="#e6c49399", width=0.8, cap="round")
        else:
            if eyes == "blink":
                d = "M 124.5 85.5 Q 131 89 137.5 85.5"
            elif eyes == "sleepy":
                d = "M 124.5 85 Q 131 90.2 137.5 85"
            else:
                d = "M 124.5 87.5 Q 131 80 137.5 87.5"
            b.shape(d, fill=None, stroke="#6b584a", width=1.9, cap="round")

        nose = (
            "M 145.2 88 C 147.8 86.6 151.4 87.8 152.2 90.6 "
            "C 152.6 93.2 150.6 95.4 147.8 95.2 C 145.6 95.0 144.2 90.0 145.2 88 Z"
        )
        b.shape(nose, fill="#e89aa0", stroke="#b57d7c", width=1.05)
        b.shape(ellipse(150.0, 89.2, 1.2, 0.7, rot=20), fill="#fbd7d8")

        if p["mouth"] == "open":
            b.shape("M 148.6 95.2 L 148.2 97.6", fill=None, stroke=INK, width=1.25, cap="round")
            b.shape(ellipse(146.6, 100.2, 3.2, 3.6), fill="#7d454e", stroke="#6b3f46", width=1.0)
            b.shape(ellipse(146.2, 102.2, 2.0, 1.4), fill="#f0a4aa")
        else:
            for d in [
                "M 148.4 95.2 L 148.0 97.4",
                "M 148.0 97.4 Q 144.6 101.2 140.8 99.0",
                "M 148.0 97.4 Q 149.8 100.6 152.0 99.4",
            ]:
                b.shape(d, fill=None, stroke=INK, width=1.3, cap="round", join="round")

        for d in [
            "M 147 91.5 Q 152 90 157 90.5",
            "M 147.5 95.5 Q 153 95.8 158 97.2",
            "M 146 99 Q 151 101.5 155 104",
        ]:
            b.shape(d, fill=None, stroke="#a99684cc", width=1.0, cap="round")


def draw_ducesa_side(b: Builder, p):
    b.shape(ellipse(80, 146.5, 51, 7.2), fill="#5b463800", gradient=SHADOW)
    body_m = side_body_matrix(p)

    # tail behind the body
    with b.group(body_m):
        with b.group(rotate_about(p["tail_rot"], 40, 110)):
            tail_d = "M 42 113 C 38 101 35 89 30 78 C 27 70 23 65 18 61"
            b.shape(tail_d, fill=None, stroke=OUTLINE, width=16.2, cap="round")
            b.shape(tail_d, fill=None, stroke="#f8f0e4", width=12.4, cap="round")
            b.shape(leaf(18, 63, 12, 11, rot=-50, bend=-1), fill="#f8f0e4", stroke=OUTLINE, width=1.8)
            b.shape("M 37 106 C 33 95 30 84 25 74", fill=None, stroke="#fffdf899", width=2.2, cap="round")

    # four real legs: far pair first, then near pair; the body covers their tops
    draw_side_leg(b, body_m, "fb", p["fb"], far=True)
    draw_side_leg(b, body_m, "ff", p["ff"], far=True)
    draw_side_leg(b, body_m, "bn", p["bn"], far=False)
    draw_side_leg(b, body_m, "fn", p["fn"], far=False)

    with b.group(body_m):
        body = (
            "M 34 107 C 34 93 48 81 72 79 C 97 77 120 85 128 101 "
            "C 134 113 126 125 110 129 C 96 133 66 133 51 129 "
            "C 38 125 33 117 34 107 Z"
        )
        b.shape(body, fill="#f8f0e4", stroke=OUTLINE, width=2.1, gradient=FUR_LIGHT)
        b.shape(ellipse(98, 121, 21, 13, rot=12), fill="#e2cdb100", gradient=SHADE)
        b.shape(ellipse(66, 94, 18, 12, rot=-16), fill="#fffdf800", gradient=GLOW)
        for d in [
            "M 46 100 Q 48 110 53 118",
            "M 70 86 Q 82 89 92 96",
            "M 112 108 Q 108 119 101 124",
            "M 58 123 Q 69 129 82 129",
        ]:
            b.shape(d, fill=None, stroke="#bda992", width=1.05, cap="round")

        # chest ruff under the chin
        for tuft in [
            leaf(114, 108, 13, 18, rot=8, bend=1),
            leaf(123, 110, 12, 16, rot=24, bend=1),
            leaf(105, 108, 11, 16, rot=-8, bend=1),
        ]:
            b.shape(tuft, fill="#fdf8f0", stroke=OUTLINE_SOFT, width=1.25, gradient=RUFF)

        # collar band around the neck
        band = (
            "M 94 100 C 99 106 107 110 116 111 L 114 118 "
            "C 104 117 96 113 90 107 Z"
        )
        b.shape(band, fill="#cd8d9c", stroke="#9d6875", width=1.35, gradient=COLLAR)

    # head above the collar
    head_m = mat_mul(
        body_m,
        mat_mul(translate(p["head_dx"], p["head_dy"]), rotate_about(p["head_tilt"], 108, 100)),
    )
    draw_side_head(b, p, head_m)

    # gold heart tag hangs below the chin
    with b.group(body_m):
        b.shape(heart(108, 120.2, 4.8), fill="#efc86a", stroke="#b18538", width=1.05, gradient=GOLD)
        b.shape(ellipse(106.5, 118.6, 1.0, 0.75, rot=-25), fill="#fff7d8")

        if p["swat_lines"]:
            for d in [
                "M 125 112 Q 131 118 133 126",
                "M 132 112 Q 138 119 140 128",
            ]:
                b.shape(d, fill=None, stroke="#b9a58f", width=1.25, cap="round")


# ---------------------------------------------------------------------------
# Sleeping Ducesa: a fluffy loaf with tucked paws and tail wrapped in front
# ---------------------------------------------------------------------------

SLEEP_POSE = {
    "breath": 0.0,
    "ear_near": 0.0,
    "tail_rot": 0.0,
}


def sleep_pose(**overrides):
    p = dict(SLEEP_POSE)
    p.update(overrides)
    return p


def draw_ducesa_sleep(b: Builder, p):
    b.shape(ellipse(81, 146.5, 53, 7.2), fill="#5b463800", gradient=SHADOW)
    breathe = p["breath"]
    body_m = mat_mul(
        translate(0, 0.7 * breathe),
        scale_about(1.0, 1.0 + 0.012 * breathe, 80, 147),
    )

    with b.group(body_m):
        loaf = (
            "M 29 131 C 27 113 44 99 78 97 C 110 95 134 106 137 124 "
            "C 140 138 123 148 96 149 L 58 149 C 41 147 31 141 29 131 Z"
        )
        b.shape(loaf, fill="#f8f0e4", stroke=OUTLINE, width=2.1, gradient=FUR_LIGHT)
        b.shape(ellipse(101, 137, 28, 12, rot=6), fill="#e2cdb100", gradient=SHADE)
        b.shape(ellipse(70, 109, 23, 12, rot=-8), fill="#fffdf800", gradient=GLOW)
        for d in [
            "M 40 128 Q 45 136 54 141",
            "M 66 109 Q 82 110 96 116",
            "M 118 125 Q 115 134 107 139",
        ]:
            b.shape(d, fill=None, stroke="#bda992", width=1.05, cap="round")

    with b.group(body_m):
        with b.group(rotate_about(p["tail_rot"], 34, 134)):
            tail_d = (
                "M 36 130 C 24 136 26 147 45 148 C 67 150 92 147 110 146 "
                "C 121 145 126 139 119 135 C 112 132 105 139 95 142"
            )
            b.shape(tail_d, fill=None, stroke=OUTLINE, width=15.8, cap="round")
            b.shape(tail_d, fill=None, stroke="#f8f0e4", width=12.0, cap="round")
            b.shape(leaf(117, 137, 12, 11, rot=74, bend=1), fill="#f8f0e4", stroke=OUTLINE, width=1.8)
            b.shape("M 38 140 Q 52 146 72 146", fill=None, stroke="#fffdf899", width=2.0, cap="round")

        # tucked paws beneath the chin
        b.shape(ellipse(116, 144.4, 9.0, 5.2), fill="#f6eddd", stroke=OUTLINE, width=1.8, gradient=FUR_LIGHT)
        b.shape(ellipse(129, 143.4, 8.0, 4.8), fill="#f6eddd", stroke=OUTLINE, width=1.8, gradient=FUR_LIGHT)
        b.shape("M 114 144.6 Q 114.6 146.6 116 147", fill=None, stroke="#b7a38c", width=0.9, cap="round")
        b.shape("M 127 143.8 Q 127.4 145.6 128.8 146", fill=None, stroke="#b7a38c", width=0.9, cap="round")

    head_m = mat_mul(
        body_m,
        mat_mul(translate(-10, 22), rotate_about(8, 108, 108)),
    )
    # collar peeks out under the cheek, with the gold heart tag
    with b.group(head_m):
        band = (
            "M 96 108 C 101 114 109 118 117 118 L 115 125 "
            "C 106 124 98 120 92 114 Z"
        )
        b.shape(band, fill="#cd8d9c", stroke="#9d6875", width=1.35, gradient=COLLAR)
    draw_side_head(
        b,
        side_pose(eyes="sleepy", mouth="closed", blush=1.0, ear_near=p["ear_near"]),
        head_m,
    )
    with b.group(head_m):
        b.shape(heart(109, 127.2, 4.8), fill="#efc86a", stroke="#b18538", width=1.05, gradient=GOLD)
        b.shape(ellipse(107.5, 125.6, 1.0, 0.75, rot=-25), fill="#fff7d8")

# ---------------------------------------------------------------------------
# Animation clips
# ---------------------------------------------------------------------------

def clip_idle():
    frames = []
    for i in range(12):
        ph = i / 12 * math.tau
        breath = math.sin(ph)
        eyes = "blink" if i == 8 else "open"
        ear_l = -3.0 if i == 3 else 0.0
        frames.append(pose(
            root_dy=-0.55 * breath,
            head_dy=0.35 * breath,
            head_tilt=1.1 * math.sin(ph + 0.8),
            tail_rot=3.5 * math.sin(ph + 1.2),
            eyes=eyes,
            ear_l=ear_l,
            blush=1.0,
        ))
    return {"fps": 6, "loop": True, "frames": frames, "draw": draw_ducesa}


def clip_sleep():
    frames = []
    for i in range(12):
        ph = i / 12 * math.tau
        breath = math.sin(ph)
        ear_near = 5.0 if i == 5 else 0.0
        frames.append(sleep_pose(
            breath=breath,
            ear_near=ear_near,
            tail_rot=1.8 * math.sin(ph + 0.5),
        ))
    return {"fps": 4, "loop": True, "frames": frames, "draw": draw_ducesa_sleep}

def clip_walk():
    frames = []
    for i in range(10):
        ph = i / 10 * math.tau
        swing = 26.0 * math.sin(ph)
        lift_forward = max(0.0, math.cos(ph)) * 4.2
        lift_back = max(0.0, -math.cos(ph)) * 4.2

        def leg_offset(angle, lift, length=18.0):
            a = math.radians(angle)
            return (math.sin(a) * length, -lift + (math.cos(a) - 1.0) * length)

        frames.append(side_pose(
            body_dy=-0.9 * abs(math.sin(ph)),
            body_tilt=1.3 * math.sin(ph),
            head_tilt=-1.8 * math.sin(ph),
            head_dy=0.5 * math.sin(ph + 0.4),
            tail_rot=8.0 * math.sin(ph + 0.9),
            eyes="open",
            fn=leg_offset(swing, lift_forward),
            fb=leg_offset(swing * 0.9, lift_forward * 0.85),
            ff=leg_offset(-swing, lift_back),
            bn=leg_offset(-swing * 0.9, lift_back * 0.85),
        ))
    return {"fps": 10, "loop": True, "frames": frames, "draw": draw_ducesa_side}

def clip_hop():
    frames = [
        side_pose(body_dy=1.6, body_sy=0.97, tail_rot=-6.0, head_dy=1.2,
                  fn=(2.0, 0.0), ff=(2.0, 0.0), bn=(-2.0, 0.0), fb=(-2.0, 0.0)),
        side_pose(body_dy=3.4, body_sy=0.92, tail_rot=-10.0, head_dy=2.2,
                  fn=(3.0, 0.0), ff=(3.0, 0.0), bn=(-3.0, 0.0), fb=(-3.0, 0.0)),
        side_pose(body_dy=-2.0, body_sy=1.02, body_sx=1.02, body_tilt=-4.0,
                  tail_rot=14.0, head_dy=-1.0, head_tilt=-4.0, eyes="open",
                  fn=(13.0, -8.0), ff=(16.0, -7.0), bn=(-10.0, -5.0), fb=(-8.0, -4.0)),
        side_pose(body_dy=-3.6, body_sy=1.03, body_sx=1.01, body_tilt=-6.0,
                  tail_rot=22.0, head_dy=-1.4, head_tilt=-5.0, eyes="happy",
                  fn=(16.0, -12.0), ff=(20.0, -11.0), bn=(-13.0, -8.0), fb=(-11.0, -7.0)),
        side_pose(body_dy=-2.2, body_sy=1.01, body_tilt=-3.0,
                  tail_rot=16.0, head_dy=-0.8, head_tilt=-2.0, eyes="open",
                  fn=(10.0, -8.0), ff=(13.0, -7.0), bn=(-8.0, -5.0), fb=(-6.0, -4.0)),
        side_pose(body_dy=0.0, body_sy=0.99, body_tilt=1.0,
                  tail_rot=8.0, head_dy=0.4,
                  fn=(6.0, -2.0), ff=(8.0, -2.0), bn=(-4.0, 0.0), fb=(-3.0, 0.0)),
        side_pose(body_dy=3.2, body_sy=0.91, tail_rot=-2.0, head_dy=2.0,
                  fn=(3.0, 0.0), ff=(3.0, 0.0), bn=(-3.0, 0.0), fb=(-3.0, 0.0)),
        side_pose(body_dy=1.0, body_sy=0.97, tail_rot=2.0, head_dy=0.5),
    ]
    return {"fps": 12, "loop": False, "frames": frames, "draw": draw_ducesa_side}

def clip_meow():
    frames = [
        pose(),
        pose(mouth="open", head_dy=-1.0, tail_rot=4.0, ear_l=-3, ear_r=3),
        pose(mouth="open", head_dy=-1.6, tail_rot=6.0, ear_l=-4, ear_r=4, blush=1.15),
        pose(mouth="open", head_dy=-1.2, head_tilt=2.0, tail_rot=3.0, ear_l=-4, ear_r=4),
        pose(mouth="open", head_dy=-0.6, tail_rot=2.0, ear_l=-2, ear_r=2),
        pose(mouth="closed", blush=1.0),
    ]
    return {"fps": 10, "loop": False, "frames": frames, "draw": draw_ducesa}


def clip_stretch():
    envelope = [0.0, 0.35, 0.7, 0.9, 1.0, 1.0, 0.85, 0.55, 0.25, 0.0]
    frames = []
    for i, e in enumerate(envelope):
        eyes = "happy" if 0.25 < e and i not in (0, 9) else "open"
        frames.append(side_pose(
            body_dy=1.2 * e,
            body_tilt=9.0 * e,
            body_sy=1.0 - 0.03 * e,
            head_dy=5.0 * e,
            head_dx=1.5 * e,
            head_tilt=-9.0 * e,
            tail_rot=26.0 * e,
            eyes=eyes,
            blush=1.0 + 0.15 * e,
            fn=(18.0 * e, 0.0),
            ff=(16.0 * e, 0.0),
            bn=(-2.0 * e, 0.0),
            fb=(-2.0 * e, 0.0),
        ))
    return {"fps": 8, "loop": False, "frames": frames, "draw": draw_ducesa_side}

def clip_purr():
    frames = []
    for i in range(8):
        ph = i / 8 * math.tau
        frames.append(pose(
            root_dy=-0.4 + 0.4 * math.sin(ph),
            head_tilt=3.0 + 2.5 * math.sin(ph),
            head_dy=-0.8 + 0.5 * math.sin(ph * 2),
            eyes="happy",
            tail_rot=8.0 * math.sin(ph + 0.6),
            ear_l=-2.0,
            ear_r=2.0,
            blush=1.35,
        ))
    return {"fps": 6, "loop": True, "frames": frames, "draw": draw_ducesa}


def clip_swat():
    frames = [
        side_pose(),
        side_pose(fn=(6.0, -12.0), body_tilt=-1.5, head_tilt=-1.5, tail_rot=5.0),
        side_pose(fn=(14.0, -22.0), body_dy=-0.5, body_tilt=-2.0,
                  head_tilt=-2.5, tail_rot=8.0, swat_lines=1.0),
        side_pose(fn=(22.0, -12.0), body_tilt=2.0, head_tilt=2.0,
                  tail_rot=5.0, swat_lines=1.0),
        side_pose(fn=(18.0, -4.0), body_tilt=1.0, head_tilt=1.0, tail_rot=2.0),
        side_pose(fn=(10.0, -10.0), body_tilt=-0.5, tail_rot=0.0),
        side_pose(fn=(4.0, -4.0), body_tilt=0.0),
        side_pose(),
    ]
    return {"fps": 10, "loop": False, "frames": frames, "draw": draw_ducesa_side}

CLIPS = {
    "idle": clip_idle,
    "sleep": clip_sleep,
    "walk": clip_walk,
    "hop": clip_hop,
    "meow": clip_meow,
    "stretch": clip_stretch,
    "purr": clip_purr,
    "swat": clip_swat,
}


def build_script(frames, draw_fn):
    """Build one AniCraft script that redraws the cat on each movie frame."""
    b = Builder()
    for index, p in enumerate(frames):
        if index > 0:
            b.commands.append({"cmd": "timeline.goto", "params": {"frame": index}})
            b.commands.append({"cmd": "timeline.insert_blank_keyframe", "params": {"frame": index}})
        draw_fn(b, p)
    return b.commands


def run(cmd, **kwargs):
    result = subprocess.run(cmd, capture_output=True, text=True, **kwargs)
    if result.returncode != 0:
        print("command failed:", " ".join(cmd), file=sys.stderr)
        print(result.stdout[-3000:], file=sys.stderr)
        print(result.stderr[-3000:], file=sys.stderr)
        raise SystemExit(result.returncode)
    return result.stdout


def build_clip(name):
    spec = CLIPS[name]()
    frames = spec["frames"]
    fps = spec["fps"]
    loop = spec["loop"]
    draw_fn = spec.get("draw", draw_ducesa)

    os.makedirs(SOURCE_DIR, exist_ok=True)
    os.makedirs(EXPORT_DIR, exist_ok=True)
    os.makedirs(ASSET_DIR, exist_ok=True)

    doc_path = os.path.join(SOURCE_DIR, f"ducesa-{name}.anicraft")
    script_path = os.path.join(EXPORT_DIR, f"ducesa-{name}.script.json")
    sheet_path = os.path.join(ASSET_DIR, f"ducesa-{name}.png")
    sidecar_src = os.path.join(ASSET_DIR, f"ducesa-{name}.json")
    sidecar_dst = os.path.join(EXPORT_DIR, f"ducesa-{name}.json")

    for path in (doc_path, sheet_path, sidecar_src, sidecar_dst):
        if os.path.exists(path):
            os.remove(path)

    run(["anicraft-cli", "new", "--out", doc_path,
         "--width", str(W), "--height", str(H), "--fps", str(fps)])
    commands = build_script(frames, draw_fn)
    with open(script_path, "w") as fh:
        json.dump(commands, fh)
    run(["anicraft-cli", "run", doc_path, script_path, "--save", doc_path, "--in-place"])

    run(["anicraft-cli", "exec", doc_path, "file.export_sprite_sheet",
         json.dumps({
             "path": sheet_path,
             "from": 0,
             "to": len(frames) - 1,
             "scale": EXPORT_SCALE,
             "columns": EXPORT_COLUMNS,
             "padding": 0,
             "background": False,
             "confirm": True,
         }),
         "--save", doc_path, "--in-place"])

    if os.path.exists(sidecar_src):
        shutil.move(sidecar_src, sidecar_dst)

    rows = math.ceil(len(frames) / EXPORT_COLUMNS)
    return {
        "name": name,
        "frames": len(frames),
        "columns": EXPORT_COLUMNS,
        "rows": rows,
        "fps": fps,
        "loop": loop,
    }


def write_atlas(metas):
    lines = [
        "// Generated by art/ducesa/generate.py with AniCraft 0.3.0. Do not edit by hand.",
        'import type { CatClip } from "./behavior";',
    ]
    for meta in metas:
        ident = "".join(part.capitalize() for part in meta["name"].split("-")) + "Sheet"
        ident = ident[0].lower() + ident[1:]
        lines.append(f'import {ident} from "./assets/ducesa-{meta["name"]}.png";')
    lines += [
        "",
        "export interface CatClipAsset {",
        "  sheet: string;",
        "  frames: number;",
        "  columns: number;",
        "  rows: number;",
        "  fps: number;",
        "  loop: boolean;",
        "}",
        "",
        "export const CAT_CLIPS: Record<CatClip, CatClipAsset> = {",
    ]
    for meta in metas:
        ident = "".join(part.capitalize() for part in meta["name"].split("-")) + "Sheet"
        ident = ident[0].lower() + ident[1:]
        lines.append(
            f'  {meta["name"]}: {{ sheet: {ident}, frames: {meta["frames"]}, '
            f'columns: {meta["columns"]}, rows: {meta["rows"]}, fps: {meta["fps"]}, '
            f'loop: {"true" if meta["loop"] else "false"} }},'
        )
    lines += ["};", ""]
    with open(ATLAS_TS, "w") as fh:
        fh.write("\n".join(lines))


def clip_meta(name):
    spec = CLIPS[name]()
    frame_count = len(spec["frames"])
    return {
        "name": name,
        "frames": frame_count,
        "columns": EXPORT_COLUMNS,
        "rows": math.ceil(frame_count / EXPORT_COLUMNS),
        "fps": spec["fps"],
        "loop": spec["loop"],
    }


def main(argv):
    targets = argv or list(CLIPS)
    for name in targets:
        if name not in CLIPS:
            print(f"unknown clip: {name}", file=sys.stderr)
            return 2
    metas = [build_clip(name) for name in targets]
    write_atlas([clip_meta(name) for name in CLIPS])
    for meta in metas:
        print(f"built {meta['name']}: {meta['frames']} frames @ {meta['fps']}fps "
              f"({'loop' if meta['loop'] else 'once'}) -> {meta['columns']}x{meta['rows']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
