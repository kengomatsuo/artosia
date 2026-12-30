"""Records the guide's clips from the real program: one for every card, in every language.

    python -I tools/record-guide.py [--languages id en ...] [--jobs 4] [--steps tour-show ...]

A card's clip plays what the card talks about: the pointer goes to the control, presses it, and the view
moves on to what that causes. Every clip shows the window at one scale (`SCALE`), so a button is as large
in one card as in the next, and is drawn at the pixels a dense screen has, so its words can be read.

Each is played headless from a named scene and written as two files in assets/guide/<language>/:
<step>.webp, the part of the window the view passes over, without a pointer, and <step>.json, where the
view and the pointer are and when it presses. The card draws the second over the first as it plays
(`crates/artosia/src/guide/clip.rs`), so both move at the window's own rate. Run it again whenever a
screen a lesson points at changes. Needs a build, Pillow, and the streaming program beside it
(`cargo build -p artosia-stream`), without which its page has no fields.
"""
import argparse
import json
import os
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
# ARTOSIA_EXE names another build, such as one made from HEAD while the tree holds unfinished work.
EXE = Path(os.environ.get("ARTOSIA_EXE", ROOT / "target" / "debug" / ("artosia.exe" if os.name == "nt" else "artosia")))
OUT = ROOT / "assets" / "guide"
LANGUAGES = ["id", "en", "es", "fr", "pt-BR", "vi", "ja", "ko", "zh-Hans", "zh-Hant"]
W, H, FPS = 1366, 768, 10
# The clip's pixels, and how many of them a point of the window takes. A card shows a clip 480 points wide,
# so the window is seen at 1.2 * 480 / 720 = 0.8 of its size, and stays sharp on a screen at up to 150%.
CW, CH, SCALE = 720, 405, 1.2
VW, VH = CW / SCALE, CH / SCALE

# Where the view starts or goes, as the window's point in its upper left corner.
PLAN, SLIDES, PREVIEW, LIVE = (100, 44), (340, 44), (312, 402), (766, 402)
PALETTE, RAIL, SETTINGS, FOOT = (230, 0), (0, 40), (340, 44), (0, 430)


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


def look(place):
    """The view goes to what the last press caused."""
    return {"do": "look", "to": place}


def wait(seconds):
    return {"do": "wait", "for": seconds}


CTRL = {"cmd": True, "ctrl": True}
LIVE_SONG = [tap("plan-3"), tap("show-key")]
# step: scene, what is done before the clip begins, what the clip shows, and where its view starts.
CLIPS = {
    # The tour's stops; Preview and Show play the service's own (`clip` in `lessons.rs`).
    "tour-plan": ("start", [], [tap("plan-3", 0.4), tap("plan-4", 0.4), tap("plan-7", 0.4)], PLAN),
    "tour-live": ("start", LIVE_SONG, [tap("next-key"), tap("next-key"), key("F6"), wait(0.6), key("F6")], LIVE),
    "tour-search": ("start", [], [tap("search-button", 0.3), write("river"), wait(0.6), key("Enter"), look(SLIDES)], PALETTE),
    # The service, done once.
    "service-pick": ("start", [], [tap("plan-3", 0.4)], PLAN),
    "service-preview": ("start", [tap("plan-3")], [tap("slide-1", 0.4), look(PREVIEW)], SLIDES),
    "service-show": ("start", [tap("plan-3")], [tap("show-key"), look(LIVE)], PREVIEW),
    "service-next": ("start", LIVE_SONG, [tap("next-key"), tap("next-key"), tap("next-key")], LIVE),
    "service-black": ("start", LIVE_SONG, [tap("black-key")], LIVE),
    "service-back": ("start", LIVE_SONG + [tap("black-key")], [tap("black-key")], LIVE),
    "service-colours": ("start", LIVE_SONG, [key("F1"), wait(1.0), key("F1"), wait(0.4), key("F2"), wait(1.0), key("F2")], LIVE),
    "service-after": ("start", LIVE_SONG + [tap("next-key")], [wait(0.6), tap("show-key"), look(LIVE)], PREVIEW),
    # The plan.
    "plan-tab": ("tab-calendar", [], [tap("tab-plan")], RAIL),
    "plan-explain": ("start", [], [tap("plan-3", 0.4), tap("plan-7", 0.4), tap("plan-1", 0.4)], PLAN),
    "plan-order": ("start", [], [drag("plan-5", "plan-3")], PLAN),
    "plan-others": ("start", [], [tap("plans-strip", 0.92, 0.16), look((380, 250))], (100, 430)),
    "plan-add": ("start", [], [tap("plan-add-button")], (100, 315)),
    # Songs and the Bible.
    "song-new": ("start", [], [tap("anchor-NewSong-Panel-0", 0.2)], (340, 44)),
    "song-words": ("new-song-title", [], [tap("part-first", 0.3), write("Morning comes over the hill"), key("Enter"), write("Every bird begins to sing")], (361, 100)),
    "song-parts": ("editor", [], [tap("part-kind-1"), wait(0.5)], (361, 230)),
    "song-save": ("editor", [], [tap("editor-save"), look(SLIDES)], (766, 44)),
    "bible-open": ("start", [], [tap("anchor-Bible-Panel-0", 0.2), look(PALETTE)], (340, 44)),
    "bible-books": ("browse-bible", [], [tap("hit-42"), look(PALETTE), tap("hit-2"), tap("hit-3"), look(SLIDES)], (230, 200)),
    "bible-type": ("browse-bible", [], [tap("palette-query", 0.1), write("john 3:16"), wait(0.8), key("Enter"), look(SLIDES)], PALETTE),
    "web-open": ("start", [], [tap("anchor-WebSongs-Panel-0", 0.2), look((223, 84))], (340, 44)),
    "web-find": ("web-songs", [], [tap("web-result-1"), tap("web-result-2")], (223, 180)),
    "web-browser": ("web-songs", [], [tap("web-browser")], (223, 370)),
    "web-import": ("web-songs", [], [tap("web-go"), look(SLIDES)], (540, 370)),
    # Announcements.
    "notices-tab": ("start", [], [tap("tab-notices")], RAIL),
    "notices-new": ("tab-notices", [], [tap("notice-add"), look((200, 108))], (100, 44)),
    "templates-use": ("gallery", [], [tap("tpl-use"), look((297, 44))], (200, 108)),
    "notices-style": ("tab-notices", [], [tap("notice-style-warm"), look((297, 180)), tap("notice-style-serif"), look((297, 180)), tap("notice-apply-all"), look((100, 90))], (766, 100)),
    "notices-show": ("tab-notices", [tap("notice-style-warm")], [tap("notice-show-now"), look((100, 430))], (297, 44)),
    "pptx-open": ("gallery", [], [tap("anchor-ImportPptx-Panel-0"), look((243, 10))], (200, 380)),
    "pptx-way": ("pptx-import", [], [tap("pptx-tile-serif"), tap("pptx-tile-warm"), tap("pptx-tile-made")], (243, 150)),
    "pptx-import": ("pptx-import", [], [tap("pptx-go"), look((100, 44))], (540, 430)),
    # The church's pages.
    "calendar-tab": ("start", [], [tap("tab-calendar")], RAIL),
    "calendar-new": ("tab-calendar", [], [tap("cal-new"), look((380, 146))], (766, 44)),
    "calendar-save": ("calendar-new", [], [write("Choir practice"), wait(0.4), tap("event-save"), look((600, 330))], (380, 140)),
    "people-tab": ("start", [], [tap("tab-people")], RAIL),
    "people-add": ("tab-people", [], [tap("people-add"), look((420, 200))], (440, 44)),
    "people-save": ("tab-people", [tap("people-add")], [write("Sample Echo"), wait(0.4), tap("person-save"), look((100, 44))], (420, 200)),
    "giving-tab": ("start", [], [tap("tab-giving")], RAIL),
    "giving-add": ("tab-giving", [], [tap("giving-add"), look((400, 180))], (100, 330)),
    "giving-save": ("giving-gift", [], [tap("gift-save"), look((440, 44))], (400, 260)),
    "look-tab": ("start", [], [tap("tab-look")], RAIL),
    "look-pick": ("tab-look", [], [tap("look-Ember"), look((219, 110)), tap("moving-aurora"), look((219, 110))], (766, 90)),
    "look-for": ("tab-look", [], [tap("look-for-plan"), tap("look-Forest"), look((222, 44)), tap("look-for-usual")], (222, 44)),
    # The projector, the phone, the microphone, the stream.
    "screens-open": ("screens-two", [key("Escape")], [tap("anchor-Screens-Bar-0"), look(SETTINGS)], FOOT),
    "screens-switch": ("screens-two", [], [wait(0.8), tap("projector-switch", 0.96), wait(0.5), tap("projector-switch", 0.96)], (340, 100)),
    "screens-jobs": ("screens-two", [], [tap("screen-jobs", 0.5), wait(0.4), tap("screen-jobs", 0.17)], (340, 200)),
    "phone-open": ("start", [], [tap("anchor-Remote-Bar-0"), look(SETTINGS)], FOOT),
    "phone-switch": ("remote", [], [wait(0.8), tap("remote-switch"), look((340, 100))], (340, 100)),
    "listen-open": ("start", [], [tap("anchor-Listen-Bar-0"), look(SETTINGS)], FOOT),
    "listen-mics": ("listen-heard", [], [tap("microphone-1", 0.3), tap("microphone-0", 0.3)], (333, 200)),
    "stream-open": ("start", [], [tap("anchor-Stream-Bar-0"), look(SETTINGS)], FOOT),
    "stream-fields": ("stream", [], [tap("stream-fields", 0.3, 0.3), write("rtmp://a.rtmp.youtube.com/live2"), tap("stream-fields", 0.3, 0.85), write("abcd-efgh-1234")], (333, 130)),
    "stream-start": ("stream", [], [wait(0.8), tap("record-switch", 0.97), point("stream-start")], (340, 250)),
}
# Words stay as sharp as they were drawn; a photograph or a gradient may lose what no one sees.
PACKED = {"allow_mixed": True, "quality": 75, "method": 6}
# A backdrop that never rests changes every picture; more of them than this are thinned to every third.
MANY = 60
# How long the pointer travels, how long before it presses, and how long what it caused can be looked at.
TRAVEL, REST, SHOWN = 0.7, 0.2, 1.1
# How long the view takes to what a press caused, and how long the last picture stays.
LOOK, SETTLE = 0.6, 1.4
# The least of the window seen around a press, across and down.
EDGE = (40, 40)


# No clip may ever show what the internet answers: a real song's words belong to someone. Every way out is shut.
SHUT = {name: "http://127.0.0.1:9" for name in ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy")}


def run(args):
    done = subprocess.run([str(EXE), "--size", f"{W}x{H}", "--scale", str(SCALE), *args], capture_output=True, text=True, env=dict(os.environ, NO_PROXY="", no_proxy="", **SHUT))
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
        # Where the pointer is from when on (time, x, y), when it presses, and where the view is from when on.
        self.path, self.presses, self.views = [], [], []

    def where(self, wanted):
        script, tree = self.work / "ask.json", self.work / "tree.json"
        script.write_text(json.dumps({"events": self.events + [{"t": self.t, "type": "mark", "name": "end"}]}), encoding="utf-8")
        run([*self.scene, "--script", str(script), "--tree", str(tree), "--at", str(round(self.t, 2)), "--fps", str(FPS)])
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

    def see(self, x, y, lasts):
        """The view goes there, held inside the window."""
        x, y = max(0, min(x, W - VW)), max(0, min(y, H - VH))
        if self.views and (x, y) != self.views[-1][1:]:
            self.views += [(self.t, *self.views[-1][1:]), (self.t + lasts, x, y)]

    def go(self, x, y):
        if self.views:
            _, vx, vy = self.views[-1]
            self.see(near(vx, x, VW, EDGE[0]), near(vy, y, VH, EDGE[1]), TRAVEL)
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
        elif kind == "look":
            self.see(*action["to"], LOOK)
            self.t += LOOK + shown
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
                # As the drawn pointer eases (`clip.rs`), so the row stays under it.
                part, when = 1 - (1 - step / steps) ** 3, step / steps
                self.events.append({"t": round(self.t + 1.2 * when, 2), "type": "move", "x": x + (tx - x) * part, "y": y + (ty - y) * part})
            self.t += 1.2
            self.path.append((self.t, tx, ty))
            self.t += 0.3
            self.events.append({"t": round(self.t, 2), "type": "up", "x": tx, "y": ty})
            self.t += shown


def near(start, spot, size, edge):
    """Where a view of `size` begins so that the spot is in it with `edge` around it, moved from `start` no more than that takes."""
    return min(max(start, spot + edge - size), spot - edge)


def record(step, language):
    scene, before, shows, begins = CLIPS[step]
    with tempfile.TemporaryDirectory(prefix="artosia-clip-") as folder:
        work = Path(folder)
        player = Player(scene, language, work)
        for action in before:
            player.do(action, 0.3)
        start = player.t = player.t + 0.2
        x, y = max(0, min(begins[0], W - VW)), max(0, min(begins[1], H - VH))
        player.path, player.presses, player.views = [(start, x + VW * 0.62, y + VH * 0.6)], [], [(start, x, y)]
        for action in shows:
            player.do(action, SHOWN)
        end = player.t + SETTLE
        script, frames = work / "script.json", work / "frames"
        frames.mkdir()
        script.write_text(json.dumps({"events": sorted(player.events, key=lambda e: e["t"]) + [{"t": end, "type": "mark", "name": "end"}]}), encoding="utf-8")
        run([*player.scene, "--script", str(script), "--fps", str(FPS), "--frames", str(round((end - start) * FPS)), "--start", str(round(start, 2)), "--out", str(frames)])

        # Everything the view passes over, in whole pixels.
        left, top = (int(min(view[at] for view in player.views) * SCALE) for at in (1, 2))
        right, foot = (round(max(view[at] for view in player.views) * SCALE) + size for at, size in ((1, CW), (2, CH)))
        shown, lasts = [], []
        for file in sorted(frames.glob("frame_*.png")):
            image = Image.open(file).convert("RGB")
            image = image.crop((left, top, min(right, image.width), min(foot, image.height)))
            if shown and shown[-1].tobytes() == image.tobytes():
                lasts[-1] += 1000 // FPS
            else:
                shown.append(image)
                lasts.append(1000 // FPS)
        if len(shown) > MANY:
            lasts = [sum(lasts[at:at + 3]) for at in range(0, len(lasts), 3)]
            shown = shown[::3]
        out = OUT / language / f"{step}.webp"
        out.parent.mkdir(parents=True, exist_ok=True)
        shown[0].save(out, "WEBP", save_all=True, append_images=shown[1:], duration=lasts, loop=0, **PACKED)

        def placed(points):
            return [[round(t - start, 3), round(x * SCALE - left), round(y * SCALE - top)] for t, x, y in points]

        path = {"view": placed(player.views), "pointer": placed(player.path), "presses": [round(press - start, 3) for press in player.presses]}
        out.with_suffix(".json").write_text(json.dumps(path, separators=(",", ":")), encoding="utf-8")
        print(f"{language} {step}: {shown[0].width}x{shown[0].height}, {len(shown)} pictures, {sum(lasts) / 1000:.1f} s, {out.stat().st_size // 1024} KB", flush=True)


def main():
    asked = argparse.ArgumentParser(description="Records the guide's clips from the real program.")
    asked.add_argument("--languages", nargs="+", choices=LANGUAGES, default=LANGUAGES)
    asked.add_argument("--jobs", type=int, default=4)
    asked.add_argument("--steps", nargs="+", choices=list(CLIPS), default=list(CLIPS))
    asked = asked.parse_args()
    work = [(step, language) for language in asked.languages for step in asked.steps]
    with ThreadPoolExecutor(asked.jobs) as pool:
        # The first failure is raised here and stops the clips not yet begun.
        for _ in pool.map(lambda one: record(*one), work):
            pass


if __name__ == "__main__":
    main()
