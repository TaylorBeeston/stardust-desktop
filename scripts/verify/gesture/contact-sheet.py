#!/usr/bin/env python3
"""Before/after contact sheet of Gesture Lab hero frames (one PNG grid).

Usage: contact-sheet.py BEFORE_EVIDENCE_DIR AFTER_EVIDENCE_DIR OUT.png [caption]
Rows are the hero views (overview, guided step, ghost alignment, fit review, validated,
activated, inspector); the left column is BEFORE, the right AFTER. A missing frame (the old
lab had no inspector) is drawn as an empty, labelled cell. Each cell is captioned with the
view, the run id and the camera position recorded in that run's run.txt.
"""
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

# rows: the union of the milestone-6 and milestone-7 hero views (a view a build lacks is an
# empty, labelled cell)
VIEWS = ["overview", "demo-ghost", "demo-open-hand", "guided-step", "teach-chips", "ghost-alignment",
         "fit-review", "validated", "save-problem", "activated", "play", "done", "inspector"]
CELL = (640, 360)
PAD = 12
HEAD = 30


def font(size):
    for p in ["/usr/share/fonts/TTF/IBMPlexSans-Medium.ttf", "/usr/share/fonts/noto/NotoSans-Regular.ttf", "/usr/share/fonts/TTF/DejaVuSans.ttf"]:
        if Path(p).exists():
            return ImageFont.truetype(p, size)
    return ImageFont.load_default()


def frame(d: Path, view: str):
    hits = sorted(d.glob(f"*-hero-{view}.png"))
    return Image.open(hits[-1]).convert("RGB") if hits else None


def cam(d: Path):
    run = (d / "run.txt").read_text() if (d / "run.txt").exists() else ""
    for line in run.splitlines():
        if line.startswith("camera="):
            return line.split("=", 1)[1]
    return "0,0,0 (eye point)"


def main():
    before, after, out = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
    caption = sys.argv[4] if len(sys.argv) > 4 else "Gesture Lab, milestone 6: before (left) and after (right)"
    rows = [v for v in VIEWS if frame(before, v) or frame(after, v)]
    W = PAD + 2 * (CELL[0] + PAD)
    H = 56 + len(rows) * (CELL[1] + HEAD + PAD) + PAD
    sheet = Image.new("RGB", (W, H), (11, 15, 26))
    g = ImageDraw.Draw(sheet)
    g.text((PAD, 14), caption, fill=(232, 226, 214), font=font(22))
    small = font(15)
    for r, v in enumerate(rows):
        y = 56 + r * (CELL[1] + HEAD + PAD)
        for c, (d, label) in enumerate([(before, "before"), (after, "after")]):
            x = PAD + c * (CELL[0] + PAD)
            g.text((x, y + 6), f"{label} · {v} · run {d.name} · camera {cam(d)}", fill=(140, 150, 170), font=small)
            im = frame(d, v)
            box = (x, y + HEAD)
            if im is None:
                g.rectangle([box, (x + CELL[0], y + HEAD + CELL[1])], outline=(60, 70, 90))
                g.text((x + 20, y + HEAD + CELL[1] // 2), f"(no {v} view in this build)", fill=(140, 150, 170), font=small)
            else:
                sheet.paste(im.resize(CELL, Image.LANCZOS), box)
    sheet.save(out)
    print(out, sheet.size)


if __name__ == "__main__":
    main()
