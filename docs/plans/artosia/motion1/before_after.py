"""The same presses in the build before MOTION1 and in this one, side by side, played four times slower.

    python before_after.py <folder of the programs before> <folder of the programs now> <out.mp4>

The programs before are built from 212fb8e with the `steps` scene of `crates/artosia-output/src/demo.rs` added. Needs Pillow and ffmpeg.
"""
import json
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

FONTS = Path(__file__).resolve().parents[4] / "crates" / "artosia-slides" / "assets" / "warta" / "fonts"
BIG, SMALL = (ImageFont.truetype(str(FONTS / f"ArchivoSemiCondensed-{weight}.ttf"), size) for weight, size in ((800, 30), (500, 22)))
GREY, SUFFIX = (170, 170, 175), ".exe" if os.name == "nt" else ""


def press(key):
    return [{"t": 0.5, "type": "move", "key": key}, {"t": 0.8, "type": "tap", "key": key}]


def steps(count):
    return [{"t": round(0.4 + 0.8 * at, 2), "type": "key", "name": " "} for at in range(count + 1)]


# What is shown, the program, its scene, the presses, when the pictures begin (a tap acts when it is let go, 83 ms on), and how many.
PARTS = [
    ("Another page", "artosia", "start", press("tab-calendar"), 0.8834, 56),
    ("A dialog", "artosia", "tab-notices", press("notice-add"), 0.8834, 56),
    ("The room: one verse to the next", "artosia-output", "steps", steps(0), 0.4, 40),
    ("The room: one announcement to the next", "artosia-output", "steps", steps(4), 3.6, 40),
]


def frames(folder, part, work):
    _, program, scene, events, start, count = part
    work.mkdir(parents=True)
    script = work / "script.json"
    script.write_text(json.dumps({"events": events}), encoding="utf-8")
    window = ["--window", "audience"] if program == "artosia-output" else []
    subprocess.run([str(Path(folder) / (program + SUFFIX)), *window, "--scene", scene, "--script", str(script), "--frames", str(count), "--start", str(start), "--out", str(work), "--size", "1366x768", "--scale", "1"], capture_output=True, check=True)
    return [Image.open(file).convert("RGB").resize((940, 528), Image.LANCZOS) for file in sorted(work.glob("frame_*.png"))][:count]


def main():
    old, new, out = sys.argv[1:4]
    with tempfile.TemporaryDirectory(prefix="artosia-before-after-") as folder, ThreadPoolExecutor(4) as pool:
        work, pictures = Path(folder), Path(folder) / "pictures"
        pictures.mkdir()
        runs = [(pool.submit(frames, old, part, work / f"old{at}"), pool.submit(frames, new, part, work / f"new{at}")) for at, part in enumerate(PARTS)]
        number = 0
        for (title, *_), (before, now) in zip(PARTS, runs):
            pairs = list(zip(before.result(), now.result(), strict=True))
            for at, (left, right) in enumerate(pairs):
                sheet = Image.new("RGB", (1920, 640), (12, 12, 13))
                pen = ImageDraw.Draw(sheet)
                pen.text((14, 14), title, font=BIG, fill="white")
                pen.text((1906, 20), f"{round(at * 1000 / 60)} ms after the press, played four times slower", font=SMALL, fill=GREY, anchor="ra")
                pen.text((12, 64), "Before", font=SMALL, fill=GREY)
                pen.text((968, 64), "Now", font=SMALL, fill="white")
                sheet.paste(left, (12, 96))
                sheet.paste(right, (968, 96))
                # The last picture of each part stays a little.
                for _ in range(10 if at == len(pairs) - 1 else 1):
                    sheet.save(pictures / f"{number:04d}.png", compress_level=1)
                    number += 1
        subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-framerate", "15", "-i", str(pictures / "%04d.png"), "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", "-movflags", "+faststart", out], check=True)


if __name__ == "__main__":
    main()
