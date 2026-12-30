"""Measures how long the window keeps moving after each thing a volunteer does.

    python -I tools/check-motion.py [name ...]

Each action runs headless on the practice library; Rune's trace says until which frame anything still
changed. What is done all through a service is there on the next frame; a dialog, a message, a menu and
what the room sees have moved for good within the limit beside them. Rune draws a
spring to its very end, about twice the time in which the eye sees it arrive. Exits 1 when one takes longer.
"""
import json
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXE = Path(os.environ.get("ARTOSIA_EXE", ROOT / "target" / "debug" / ("artosia.exe" if os.name == "nt" else "artosia")))
OUTPUT = Path(os.environ.get("ARTOSIA_OUTPUT_EXE", ROOT / "target" / "debug" / ("artosia-output.exe" if os.name == "nt" else "artosia-output")))
WORK = Path(tempfile.mkdtemp(prefix="artosia-check-motion-"))


def key(name, **mods):
    event = {"type": "key", "name": name}
    if mods.get("ctrl"):
        event |= {"cmd": True, "ctrl": True}
    return event


def tap(name):
    return {"type": "tap", "key": name}


# An action, the scene it is done in, what sets it up, the action itself, and the most milliseconds it may move.
ACTIONS = [
    ("next slide", "song", [], key(" "), 0),
    ("ring in Preview", "song", [], key("Down", ctrl=True), 0),
    ("black", "song", [], key("F2"), 0),
    ("plan item into Preview", "song", [], {"type": "tap", "x": 220, "y": 372}, 0),
    ("another page", "song", [], tap("tab-calendar"), 0),
    ("announcements page", "song", [], tap("tab-notices"), 0),
    ("another card", "tab-notices", [], {"type": "tap", "x": 210, "y": 330}, 0),
    ("another style", "tab-notices", [], tap("notice-style-warm"), 0),
    ("a part of Settings", "settings", [], tap("settings-part-2"), 0),
    ("a design background", "look", [], {"type": "tap", "x": 1156, "y": 140}, 0),
    ("search opens", "song", [], key("k", ctrl=True), 0),
    ("search closes", "song", [key("k", ctrl=True)], key("Escape"), 0),
    ("a menu opens", "start", [], tap("plan-add-button"), 0),
    ("a menu closes", "start", [tap("plan-add-button")], key("Escape"), 100),
    ("a dialog opens", "tab-notices", [], tap("notice-add"), 370),
    ("a dialog closes", "gallery", [], key("Escape"), 120),
    ("a message comes", "song", [], key("Delete"), 370),
    ("the first run's next page", "onboard-language", [], key("Enter"), 17),
]

# The projector: a key goes to the next of the things `demo::step` puts up.
ROOM = [("words to words", 0, 380), ("words to Black", 1, 380), ("Black to words", 2, 480), ("words to a sheet", 3, 480), ("a sheet to a sheet", 4, 480), ("a sheet to a message", 5, 480)]


def moving(name, scene, before, action):
    """Milliseconds from the action to the last frame that still changed."""
    at, events = 0.8, []
    for event in before:
        events.append({"t": at, **event})
        at += 1.2
    events += [{"t": at, **action}, {"t": at + 1.6, "type": "mark", "name": "end"}]
    script, trace = WORK / f"{name}.json", WORK / f"{name}.jsonl"
    script.write_text(json.dumps({"events": events}), encoding="utf-8")
    program = [str(OUTPUT), "--window", "audience"] if scene == "steps" else [str(EXE)]
    subprocess.run([*program, "--scene", scene, "--script", str(script), "--trace", str(trace), "--size", "1366x768", "--scale", "1"], check=True, capture_output=True, timeout=120)
    frames = [json.loads(line) for line in trace.read_text(encoding="utf-8").splitlines()][1:]
    return frames, at


def moves(frame):
    """Whether anything but the shade of the button just pressed is still on its way. That shade is Rune's
    own and leaves the button by itself."""
    if not set(frame["quality"].get("why", [])) - {"scale-settle"}:
        return False
    tracks = {track[1] for track in frame.get("tk") or [] if isinstance(track, list)}
    return tracks != {"press"}


def main():
    wanted, slow = set(sys.argv[1:]), 0
    unknown = wanted - {name for name, *_ in ACTIONS} - {name for name, *_ in ROOM}
    if unknown:
        sys.exit(f"no such action: {', '.join(sorted(unknown))}")
    every = ACTIONS + [(name, "steps", [key(" ")] * steps, key(" "), limit) for name, steps, limit in ROOM]
    asked = [one for one in every if not wanted or one[0] in wanted]
    # A headless run keeps its own clock, so a busy machine changes no time and several run at once.
    with ThreadPoolExecutor(4) as pool:
        runs = [pool.submit(moving, *one[:4]) for one in asked]
    for (name, _, _, action, limit), run in zip(asked, runs):
        # One that does not run is named, and the others are still measured.
        try:
            frames, at = run.result()
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
            slow += 1
            print(f"FAIL {name}: {error} {(error.stderr or b'')[-400:].decode(errors='replace')}", flush=True)
            continue
        # A tap is let go 83 ms after it is pressed, and what it does begins then. A picture drawn
        # small is redrawn sharp a moment later (`scale-settle`), which is not a movement.
        begins = at * 1000 + (84 if action["type"] == "tap" else 0)
        still_moving = [frame["t"] for frame in frames if frame["t"] > begins and moves(frame)]
        took = round(max(still_moving) - begins) if still_moving else 0
        happened = any(set(frame) - {"n", "t", "quality"} for frame in frames if frame["t"] >= at * 1000)
        late = took > limit + 17 or not happened
        slow += late
        print(f"{'SLOW' if late else 'ok  '} {name}: {f'{took} ms, at most {limit}' if happened else 'nothing happened'}", flush=True)
    sys.exit(1 if slow else 0)


if __name__ == "__main__":
    main()
