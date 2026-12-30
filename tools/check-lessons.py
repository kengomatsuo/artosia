"""Walks every guide lesson and every stop of the tour in the real program, and fails if a lesson cannot
reach its end or a card is not whole inside the window.

    python -I tools/check-lessons.py [--all] [lesson ...]

For each lesson the operator renders headless from the scene `lesson-from-env`. The checker reads
the element tree, presses what the guide asks for (the ringed control, or Next on an explanation)
and renders again with every press so far, until the lesson's card is gone. A step whose card
stands in the middle with nothing ringed means the guide found no control for it: the lesson
fails there. The tour's stops are drawn at each size of `SIZES` in every language; the lessons are
walked at a laptop's size in English, and with --all at every size in every language too, which
takes long. Needs a debug build; ARTOSIA_EXE names another one, such as a build made from HEAD.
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
LESSONS = ["basics", "service", "screens", "calendar", "people", "giving", "notices", "look", "plan", "phone", "listen", "stream", "web", "pptx", "songs", "bible"]
# The stops of the tour, each a scene of its own.
STOPS = ["tour-plan", "tour-preview", "tour-show", "tour-live", "tour-search"]
# The smallest window there is, a church laptop's, and a laptop's at 125 per cent.
SIZES = ["1120x640", "1366x768", "1536x864"]
LANGUAGES = ["en", "id", "es", "fr", "ja", "ko", "pt-BR", "vi", "zh-Hans", "zh-Hant"]
CARD = {"lesson-card", "lesson-skip", "lesson-next", "lesson-search", "tour-card", "tour-next", "tour-end"}
# Long enough for the poll, which wakes once a second, to scroll a ringed control into view.
GAP = 1.6
WORK = Path(tempfile.gettempdir()) / "artosia-check-lessons"


def elements(tree) -> list[dict]:
    found = []

    def walk(node):
        if isinstance(node, dict):
            if "key" in node:
                found.append(node)
            for value in node.values():
                walk(value)
        elif isinstance(node, list):
            for value in node:
                walk(value)

    walk(tree)
    return found


def look(lesson: str, events: list[dict], at: float, size: str, language: str) -> list[dict]:
    name = f"{lesson}-{size}-{language}"
    script = WORK / f"{name}.json"
    tree = WORK / f"{name}-tree.json"
    script.write_text(json.dumps({"events": events + [{"t": at, "type": "mark", "name": "end"}]}), encoding="utf-8")
    env = dict(os.environ, ARTOSIA_LESSON=lesson)
    scene = lesson if lesson in STOPS else "lesson-from-env"
    subprocess.run([str(EXE), "--scene", scene, "--script", str(script), "--tree", str(tree), "--at", str(at), "--fps", "10", "--size", size, "--scale", "1", "--language", language],
                   check=True, capture_output=True, env=env)
    return elements(json.loads(tree.read_text(encoding="utf-8")))


def outside(found: list[dict], size: str) -> list[str]:
    """The card and the buttons of it that are not whole inside the window, with where they are."""
    width, height = map(int, size.split("x"))
    out = []
    for element in found:
        if element.get("key") in CARD and "rect" in element:
            x, y, w, h = element["rect"]
            if x < 0 or y < 0 or x + w > width or y + h > height:
                out.append(f"{element['key']} at {x:.0f},{y:.0f} to {x + w:.0f},{y + h:.0f}")
    return out


def draw_stop(stop: str, size: str, language: str) -> tuple[bool, list[str]]:
    found = look(stop, [], 1.5, size, language)
    if not any(element.get("key") == "tour-card" for element in found):
        return False, ["no card"]
    bad = outside(found, size)
    return not bad, bad or ["whole"]


def walk_lesson(lesson: str, size: str, language: str) -> tuple[bool, list[str]]:
    events: list[dict] = []
    seen: list[str] = []
    at = 0.8
    for _ in range(12):
        found = look(lesson, events, at, size, language)
        keys = {element.get("key"): element for element in found}
        step = next((key[len("lesson-step-"):] for key in keys if isinstance(key, str) and key.startswith("lesson-step-")), None)
        if step is None:
            return bool(seen), seen
        seen.append(step)
        if bad := outside(found, size):
            return False, seen + ["outside the window:"] + bad
        # A person moves the pointer to a control before pressing it.
        if "lesson-next" in keys:
            events += [{"t": at + 0.1, "type": "move", "key": "lesson-next"}, {"t": at + 0.3, "type": "tap", "key": "lesson-next"}]
        elif "lesson-ring" in keys:
            x, y, w, h = keys["lesson-ring"]["rect"]
            events += [{"t": at + 0.1, "type": "move", "x": x + w / 2, "y": y + h / 2}, {"t": at + 0.3, "type": "tap", "x": x + w / 2, "y": y + h / 2}]
        elif "lesson-search" in keys:
            # The control is not on screen: the card opens the search with its name typed.
            events += [{"t": at + 0.1, "type": "move", "key": "lesson-search"}, {"t": at + 0.3, "type": "tap", "key": "lesson-search"},
                       {"t": at + 0.9, "type": "key", "name": "Enter"}]
            seen.append("by search")
        else:
            seen.append("nothing ringed")
            return False, seen
        at += GAP
        if len(seen) > 2 and seen[-1] == seen[-2] == seen[-3]:
            seen.append("stuck")
            return False, seen
    return False, seen + ["too long"]


def main() -> None:
    WORK.mkdir(parents=True, exist_ok=True)
    named = [name for name in sys.argv[1:] if name != "--all"]
    everywhere = [(size, language) for size in SIZES for language in LANGUAGES]
    places = everywhere if "--all" in sys.argv else [("1366x768", "en")]
    runs = [(lesson, *place) for lesson in named or LESSONS if lesson not in STOPS for place in places]
    runs += [(stop, *place) for stop in STOPS if not named or stop in named for place in everywhere]
    failed = 0
    # Each run has files of its own, so several go at once.
    with ThreadPoolExecutor(4) as pool:
        for run, (passed, steps) in zip(runs, pool.map(lambda run: (draw_stop if run[0] in STOPS else walk_lesson)(*run), runs)):
            failed += not passed
            print(("pass " if passed else "FAIL ") + " ".join(run) + ": " + " > ".join(steps), flush=True)
    print(f"{len(runs) - failed} of {len(runs)} passed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
