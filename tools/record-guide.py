"""Records the guide's clips from the real program: one for every card, in every language.

    python -I tools/record-guide.py [--languages id en ...] [--jobs 2] [--steps tour-show ...]

A card's clip plays what the card talks about: the pointer goes to the control, presses it, and what
that causes follows, in the window and, where it reaches the projector, on a drawn wall beside it. Each
one is played headless from a named scene, drawn at ten pictures a second, and written as
assets/guide/<language>/<step>.webp, which the card plays by itself in a loop. Run it again whenever a
screen a lesson points at changes. Needs a debug build, Pillow,
and the streaming program beside it (`cargo build -p artosia-stream`), without which its page has no fields.
"""
import argparse
import json
import os
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
# ARTOSIA_EXE names another build, such as one made from HEAD while the tree holds unfinished work.
EXE = Path(os.environ.get("ARTOSIA_EXE", ROOT / "target" / "debug" / ("artosia.exe" if os.name == "nt" else "artosia")))
OUT = ROOT / "assets" / "guide"
LANGUAGES = ["id", "en", "es", "fr", "pt-BR", "vi", "ja", "ko", "zh-Hans", "zh-Hant"]
# The pointer moves in every picture of the clip; the window itself, whose changes are single steps, is drawn in every other one.
W, H, FPS, DRAWN = 1366, 768, 10, 5
# The clip, and the part of it the drawn wall takes when the step reaches the room.
CW, CH, WALL = 480, 270, 212
# Where the operator draws what the room sees: under Live on the service's page, and in the foot of the others.
LIVE, FOOT = (895, 409, 442, 248), (108, 658, 121, 68)

# The parts of the window a clip shows, as x, y and width; the height follows from the clip's shape.
PLAN_AND_PREVIEW, PREVIEW, LIVE_PANE = (100, 44, 762), (361, 223, 500), (866, 223, 500)
TAB = (0, 40, 1000)  # a page of the window, with the rail its plate is in
DIALOG = (170, 0, 1010)  # what opens in the middle of the window
START = (100, 0, 1130)  # the service's page, with what it opens
WINDOW = (0, 0, W)  # a dialog as tall as the window, whose title and last button both belong in the picture


def tap(key, dx=0.5, dy=0.5):
    return {"do": "tap", "key": key, "at": (dx, dy)}


def point(key):
    """The pointer presses here in the clip alone: what it starts must not start while recording."""
    return {"do": "point", "key": key, "at": (0.5, 0.5)}


def key(name, **mods):
    return {"do": "key", "name": name, **mods}


def write(text):
    return {"do": "type", "text": text}


def drag(source, target):
    return {"do": "drag", "key": source, "to": target}


def wait(seconds):
    return {"do": "wait", "for": seconds}


CTRL = {"cmd": True, "ctrl": True}
LIVE_SONG = [tap("plan-3"), tap("show-key")]
# step: scene, what is done before the clip begins, what the clip shows, its part of the window, and where the room is read.
CLIPS = {
    # The tour's five stops.
    "tour-plan": ("start", [], [tap("plan-3", 0.4), tap("plan-4", 0.4), tap("plan-7", 0.4)], PLAN_AND_PREVIEW, None),
    "tour-preview": ("start", [tap("plan-3")], [tap("slide-1", 0.4), wait(0.3), tap("slide-0", 0.4)], PREVIEW, LIVE),
    "tour-show": ("start", [tap("plan-3")], [tap("show-key")], PREVIEW, LIVE),
    "tour-live": ("start", LIVE_SONG, [tap("next-key"), tap("next-key"), key("F6"), wait(0.6), key("F6")], LIVE_PANE, LIVE),
    "tour-search": ("start", [], [tap("search-button", 0.3), write("river"), wait(0.6), key("Enter")], (100, 0, 1100), None),
    # The service, done once.
    "service-pick": ("start", [], [tap("plan-3", 0.4)], PLAN_AND_PREVIEW, None),
    "service-preview": ("start", [tap("plan-3")], [tap("slide-1", 0.4), wait(0.3), tap("slide-0", 0.4)], PREVIEW, LIVE),
    "service-show": ("start", [tap("plan-3")], [tap("show-key")], PREVIEW, LIVE),
    "service-next": ("start", LIVE_SONG, [tap("next-key"), tap("next-key"), tap("next-key")], LIVE_PANE, LIVE),
    "service-black": ("start", LIVE_SONG, [tap("black-key")], LIVE_PANE, LIVE),
    "service-back": ("start", LIVE_SONG + [tap("black-key")], [tap("black-key")], LIVE_PANE, LIVE),
    "service-colours": ("start", LIVE_SONG, [key("F1"), wait(1.0), key("F1"), wait(0.4), key("F2"), wait(1.0), key("F2")], LIVE_PANE, LIVE),
    "service-after": ("start", LIVE_SONG + [tap("next-key")], [wait(0.6), tap("show-key")], PREVIEW, LIVE),
    # The plan.
    "plan-tab": ("tab-calendar", [], [tap("tab-plan")], TAB, None),
    "plan-explain": ("start", [], [tap("plan-3", 0.4), tap("plan-7", 0.4), tap("plan-1", 0.4)], PLAN_AND_PREVIEW, None),
    "plan-order": ("start", [], [drag("plan-5", "plan-3")], (100, 44, 470), None),
    "plan-others": ("start", [], [tap("plans-strip", 0.92, 0.16)], (100, 180, 980), None),
    "plan-add": ("start", [], [tap("plan-add-button")], (100, 340, 700), None),
    # Songs and the Bible.
    "song-new": ("start", [], [tap("anchor-NewSong-Panel-0", 0.2)], START, None),
    "song-words": ("new-song-title", [], [tap("part-first", 0.3), write("Morning comes over the hill"), key("Enter"), write("Every bird begins to sing")], (361, 112, 900), None),
    "song-parts": ("editor", [], [tap("part-kind-1"), wait(0.5)], (361, 112, 900), None),
    "song-save": ("editor", [], [tap("editor-save")], (300, 0, 1066), None),
    "bible-open": ("start", [], [tap("anchor-Bible-Panel-0", 0.2)], START, None),
    "bible-books": ("browse-bible", [], [tap("hit-42"), tap("hit-2"), tap("hit-3")], (220, 0, 926), None),
    "bible-type": ("browse-bible", [], [tap("palette-query", 0.1), write("john 3:16"), wait(0.8), key("Enter")], (100, 0, 1040), None),
    "web-open": ("start", [], [tap("anchor-WebSongs-Panel-0", 0.2)], START, None),
    "web-find": ("web-songs", [], [tap("web-result-1"), tap("web-result-2")], (223, 84, 920), None),
    "web-browser": ("web-songs", [], [tap("web-browser")], (223, 168, 920), None),
    "web-import": ("web-songs", [], [tap("web-go")], WINDOW, None),
    # Announcements.
    "notices-tab": ("start", [], [tap("tab-notices")], TAB, None),
    "notices-new": ("tab-notices", [], [tap("notice-add")], DIALOG, None),
    "templates-use": ("gallery", [], [tap("tpl-use")], DIALOG, None),
    "notices-style": ("tab-notices", [], [tap("notice-style-warm"), tap("notice-style-serif"), tap("notice-apply-all")], (297, 44, 1069), None),
    "notices-show": ("tab-notices", [tap("notice-style-warm")], [tap("notice-show-now")], (297, 44, 720), FOOT),
    "pptx-open": ("gallery", [], [tap("anchor-ImportPptx-Panel-0")], WINDOW, None),
    "pptx-way": ("pptx-import", [], [tap("pptx-tile-serif"), tap("pptx-tile-warm"), tap("pptx-tile-made")], (243, 18, 880), None),
    "pptx-import": ("pptx-import", [], [tap("pptx-go")], WINDOW, None),
    # The church's pages.
    "calendar-tab": ("start", [], [tap("tab-calendar")], TAB, None),
    "calendar-new": ("tab-calendar", [], [tap("cal-new")], (320, 44, 1046), None),
    "calendar-save": ("calendar-new", [], [write("Choir practice"), wait(0.4), tap("event-save")], (320, 60, 1046), None),
    "people-tab": ("start", [], [tap("tab-people")], TAB, None),
    "people-add": ("tab-people", [], [tap("people-add")], (320, 44, 1046), None),
    "people-save": ("tab-people", [tap("people-add")], [write("Sample Echo"), wait(0.4), tap("person-save")], (320, 60, 1046), None),
    "giving-tab": ("start", [], [tap("tab-giving")], TAB, None),
    "giving-add": ("tab-giving", [], [tap("giving-add")], (100, 44, 1000), None),
    "giving-save": ("giving-gift", [], [tap("gift-save")], (100, 44, 1200), None),
    "look-tab": ("start", [], [tap("tab-look")], TAB, None),
    "look-pick": ("tab-look", [], [tap("look-Ember"), tap("moving-aurora"), tap("look-Midnight")], (173, 44, 1193), None),
    "look-for": ("tab-look", [], [tap("look-for-plan"), tap("look-Forest"), tap("look-for-usual")], (173, 44, 1193), None),
    # The projector, the phone, the microphone, the stream.
    "screens-open": ("start", [], [tap("anchor-Screens-Bar-0")], (0, 0, W), None),
    "screens-switch": ("screens-two", [], [tap("projector-switch", 0.96), wait(0.5), tap("projector-switch", 0.96)], (333, 44, 700), None),
    "screens-jobs": ("screens-two", [], [tap("screen-jobs", 0.5), wait(0.4), tap("screen-jobs", 0.17)], (333, 180, 700), None),
    "phone-open": ("start", [], [tap("anchor-Remote-Bar-0")], (0, 0, W), None),
    "phone-switch": ("remote", [], [tap("remote-switch")], (333, 44, 700), None),
    "listen-open": ("start", [], [tap("anchor-Listen-Bar-0")], (0, 0, W), None),
    "listen-mics": ("listen-heard", [], [tap("microphone-1", 0.3), tap("microphone-0", 0.3)], (333, 160, 700), None),
    "stream-open": ("start", [], [tap("anchor-Stream-Bar-0")], (0, 0, W), None),
    "stream-fields": ("stream", [], [tap("stream-fields", 0.3, 0.3), write("rtmp://a.rtmp.youtube.com/live2"), tap("stream-fields", 0.3, 0.85), write("abcd-efgh-1234")], (333, 60, 700), None),
    "stream-start": ("stream", [], [tap("record-switch", 0.97), point("stream-start")], (333, 60, 700), None),
}
# How long the pointer travels, how long before it presses, and how long what it caused can be looked at.
TRAVEL, REST, SHOWN = 0.7, 0.2, 1.1
SETTLE = 0.9


# No clip may ever show what the internet answers: a real song's words belong to someone. Every way out is shut.
SHUT = {name: "http://127.0.0.1:9" for name in ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy")}


def run(args):
    done = subprocess.run([str(EXE), "--size", f"{W}x{H}", "--scale", "1", *args], capture_output=True, text=True, env=dict(os.environ, NO_PROXY="", no_proxy="", **SHUT))
    if done.returncode:
        raise SystemExit(f"{args}: {done.stderr[-600:]}")


def overlap(a, b):
    """The part of one rectangle inside another."""
    x, y = max(a[0], b[0]), max(a[1], b[1])
    return [x, y, max(0, min(a[0] + a[2], b[0] + b[2]) - x), max(0, min(a[1] + a[3], b[1] + b[3]) - y)]


def bounds(node, wanted):
    """Where each wanted key is drawn, and the part of the window it can be seen in: a list cuts off its rows."""
    found = {}

    def walk(part, seen):
        if isinstance(part, dict):
            if part.get("key") in wanted and part.get("bounds"):
                found.setdefault(part["key"], (part["bounds"], seen))
            if part.get("bounds") and "clips" in part.get("states", []):
                seen = overlap(seen, part["bounds"])
            for value in part.values():
                walk(value, seen)
        elif isinstance(part, list):
            for value in part:
                walk(value, seen)

    walk(node, [0, 0, W, H])
    return found


class Player:
    """Plays a step's actions, asking the program where each control is once the ones before it are done."""

    def __init__(self, scene, language, work):
        self.scene = ["--scene", scene, "--dark", "--language", language]
        self.work, self.events, self.t = work, [], 0.3
        # Where the pointer is from when on: time, x, y; and when it presses.
        self.path, self.presses = [], []

    def where(self, wanted):
        script, tree = self.work / "ask.json", self.work / "tree.json"
        script.write_text(json.dumps({"events": self.events + [{"t": self.t, "type": "mark", "name": "end"}]}), encoding="utf-8")
        run([*self.scene, "--script", str(script), "--tree", str(tree), "--at", str(round(self.t, 2)), "--fps", str(DRAWN)])
        found = bounds(json.loads(tree.read_text(encoding="utf-8")), wanted)
        for name in wanted:
            if name not in found:
                raise SystemExit(f"{name} is not drawn in {self.scene}")
        return found

    def spot(self, name, place, at):
        rect, seen = place
        x, y = rect[0] + rect[2] * at[0], rect[1] + rect[3] * at[1]
        if not (seen[0] <= x <= seen[0] + seen[2] and seen[1] <= y <= seen[1] + seen[3]):
            raise SystemExit(f"{name} is scrolled out of sight in {self.scene}: a press there lands on something else")
        return x, y

    def go(self, x, y):
        if self.path:
            self.path.append((self.t, *self.path[-1][1:]))
        self.t += TRAVEL
        self.path.append((self.t, x, y))
        self.events.append({"t": round(self.t, 2), "type": "move", "x": x, "y": y})
        self.t += REST

    def do(self, action, shown):
        kind = action["do"]
        if kind == "wait":
            self.t += action["for"]
        elif kind == "key":
            self.events.append({"t": round(self.t, 2), "type": "key", **{k: v for k, v in action.items() if k != "do"}})
            self.t += shown
        elif kind == "type":
            self.events.append({"t": round(self.t, 2), "type": "type", "text": action["text"], "every": 0.07})
            self.t += 0.07 * len(action["text"]) + 0.5
        elif kind in ("tap", "point"):
            x, y = self.spot(action["key"], self.where([action["key"]])[action["key"]], action["at"])
            self.go(x, y)
            if kind == "tap":
                self.events.append({"t": round(self.t, 2), "type": "tap", "x": x, "y": y})
            self.presses.append(self.t)
            self.t += 0.1 + shown
        elif kind == "drag":
            found = self.where([action["key"], action["to"]])
            (x, y), (tx, ty) = self.spot(action["key"], found[action["key"]], (0.4, 0.5)), self.spot(action["to"], found[action["to"]], (0.4, 0.45))
            self.go(x, y)
            self.presses.append(self.t)
            self.events.append({"t": round(self.t, 2), "type": "down", "x": x, "y": y})
            self.path.append((self.t, x, y))
            steps = 12
            for step in range(1, steps + 1):
                # As the drawn pointer eases (`pointer_at`), so the row stays under it.
                part, when = 1 - (1 - step / steps) ** 3, step / steps
                self.events.append({"t": round(self.t + 1.2 * when, 2), "type": "move", "x": x + (tx - x) * part, "y": y + (ty - y) * part})
            self.t += 1.2
            self.path.append((self.t, tx, ty))
            self.t += 0.3
            self.events.append({"t": round(self.t, 2), "type": "up", "x": tx, "y": ty})
            self.t += shown


def pointer_at(path, t):
    """The pointer on its way, slowing into each control."""
    if t <= path[0][0]:
        return path[0][1:]
    for (t0, x0, y0), (t1, x1, y1) in zip(path, path[1:]):
        if t <= t1:
            part = (t - t0) / (t1 - t0) if t1 > t0 else 1
            eased = 1 - (1 - part) ** 3
            return x0 + (x1 - x0) * eased, y0 + (y1 - y0) * eased
    return path[-1][1:]


ARROW = [(0, 0), (0, 16), (4, 12.5), (7, 19), (9.5, 18), (6.5, 11.5), (12, 11.5)]


def draw_pointer(image, x, y, pressed):
    """The pointer, and a ring that opens where it presses. Drawn four times as large, so its edges are clean."""
    size, big = 56, 4
    layer = Image.new("RGBA", (size * big, size * big), (0, 0, 0, 0))
    pen = ImageDraw.Draw(layer)
    middle = size * big / 2
    if pressed is not None:
        radius = (6 + pressed * 34) * big
        pen.ellipse([middle - radius, middle - radius, middle + radius, middle + radius], outline=(255, 255, 255, int(255 * (1 - pressed))), width=3 * big)
    shape = [(middle + px * 1.15 * big, middle + py * 1.15 * big) for px, py in ARROW]
    pen.polygon(shape, fill=(255, 255, 255, 255), outline=(10, 10, 10, 255), width=big)
    layer = layer.resize((size, size), Image.LANCZOS)
    image.paste(layer, (round(x - size / 2), round(y - size / 2)), layer)


def room(picture):
    """The projector's picture on the wall of a dark room, over the heads of the people looking at it."""
    big = 3
    view = Image.new("RGB", (WALL * big, CH * big), (9, 9, 10))
    pen = ImageDraw.Draw(view)
    sw, sh, sx, sy = (WALL - 24) * big, round((WALL - 24) * 9 / 16) * big, 12 * big, 34 * big
    lit = sum(picture.resize((1, 1)).getpixel((0, 0))) / 765
    glow = tuple(int(9 + 34 * min(1, lit * 2.4)) for _ in range(3))
    pen.rectangle([sx - 5 * big, sy - 5 * big, sx + sw + 5 * big, sy + sh + 5 * big], fill=glow)
    view.paste(picture.resize((sw, sh), Image.LANCZOS), (sx, sy))
    for row, (y, size, shade) in enumerate([(196, 15, 26), (226, 20, 18)]):
        count = 6 if row == 0 else 5
        for at in range(count):
            cx = (WALL * (at + 0.5) / count) * big
            cy, r = y * big, size / 2 * big
            pen.ellipse([cx - r, cy - r, cx + r, cy + r * 1.15], fill=(shade,) * 3)
            pen.rounded_rectangle([cx - r * 1.9, cy + r * 1.05, cx + r * 1.9, CH * big + 40], radius=int(r), fill=(shade,) * 3)
    return view.resize((WALL, CH), Image.LANCZOS)


def follow(start, size, whole, spots, edge):
    """Where a view of `size` begins so that every spot is in it, with `edge` around it, moved from `start` no more than that takes."""
    start = min(start, min(spots) - edge)
    start = max(start, max(spots) + edge - size)
    return max(0, min(start, whole - size))


def record(step, language):
    scene, before, shows, part, seen = CLIPS[step]
    with tempfile.TemporaryDirectory(prefix="artosia-clip-") as folder:
        work = Path(folder)
        player = Player(scene, language, work)
        for action in before:
            player.do(action, 0.3)
        player.path, player.presses = [], []
        start = player.t + 0.2
        width = CW - WALL if seen else CW
        x, y, w = part
        h = w * CH / width
        if y + h > H:
            y = H - h
        player.t = start
        player.path = [(start, x + w * 0.62, y + h * 0.55)]
        for action in shows:
            player.do(action, SHOWN)
        # Longer words move a control, so the view goes with it as far as the last press needs.
        spots = [pointer_at(player.path, press) for press in player.presses]
        if spots:
            x, y = follow(x, w, W, [spot[0] for spot in spots], 24), follow(y, h, H, [spot[1] for spot in spots], 60)
        outside = [spot for spot in spots if not (x <= spot[0] <= x + w and y <= spot[1] <= y + h)]
        if outside:
            raise SystemExit(f"{step} in {language}: a press falls outside the part of the window its clip shows")
        end = player.t + SETTLE
        script, frames = work / "script.json", work / "frames"
        frames.mkdir()
        script.write_text(json.dumps({"events": sorted(player.events, key=lambda e: e["t"]) + [{"t": end, "type": "mark", "name": "end"}]}), encoding="utf-8")
        run([*player.scene, "--script", str(script), "--fps", str(DRAWN), "--frames", str(round((end - start) * DRAWN)), "--start", str(round(start, 2)), "--out", str(frames)])
        shown, lasts = [], []
        for at, file in enumerate(file for file in sorted(frames.glob("frame_*.png")) for _ in range(FPS // DRAWN)):
            t = start + at / FPS
            whole = Image.open(file).convert("RGB")
            wall = whole.crop((seen[0], seen[1], seen[0] + seen[2], seen[1] + seen[3])) if seen else None
            cut = whole.crop((round(x), round(y), round(x + w), round(y + h))).resize((width, CH), Image.LANCZOS)
            px, py = pointer_at(player.path, t)
            pressed = next((t - press for press in player.presses if 0 <= t - press < 0.5), None)
            draw_pointer(cut, (px - x) * width / w, (py - y) * width / w, None if pressed is None else pressed / 0.5)
            image = cut
            if seen:
                image = Image.new("RGB", (CW, CH), (0, 0, 0))
                image.paste(cut, (0, 0))
                image.paste(room(wall), (CW - WALL, 0))
            if shown and shown[-1].tobytes() == image.tobytes():
                lasts[-1] += 1000 // FPS
            else:
                shown.append(image)
                lasts.append(1000 // FPS)
        out = OUT / language / f"{step}.webp"
        out.parent.mkdir(parents=True, exist_ok=True)
        shown[0].save(out, "WEBP", save_all=True, append_images=shown[1:], duration=lasts, loop=0, quality=62, method=6)
        print(f"{language} {step}: {len(shown)} pictures, {sum(lasts) / 1000:.1f} s, {out.stat().st_size // 1024} KB", flush=True)


def main():
    asked = argparse.ArgumentParser(description="Records the guide's clips from the real program.")
    asked.add_argument("--languages", nargs="+", choices=LANGUAGES, default=LANGUAGES)
    asked.add_argument("--jobs", type=int, default=2)
    asked.add_argument("--steps", nargs="+", choices=list(CLIPS), default=list(CLIPS))
    asked = asked.parse_args()
    work = [(step, language) for language in asked.languages for step in asked.steps]
    with ThreadPoolExecutor(asked.jobs) as pool:
        # The first failure is raised here and stops the clips not yet begun.
        for _ in pool.map(lambda one: record(*one), work):
            pass


if __name__ == "__main__":
    main()
