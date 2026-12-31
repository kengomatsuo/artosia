// The phone page's own script, run in a headless Chrome against a made-up computer: no server listens.
// `bun crates/artosia-remote/tests/page.ts [page.html]`; CHROME names the browser when it is elsewhere.
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const page = readFileSync(process.argv[2] ?? join(import.meta.dir, "../src/page.html"), "utf8");
const chrome = [process.env.CHROME, "C:/Program Files/Google/Chrome/Application/chrome.exe", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/usr/bin/google-chrome", "/usr/bin/chromium"].find((path) => path && existsSync(path));
if (!chrome) throw new Error("no Chrome found: set CHROME");

// The computer: holds a question about the version it has, as the server does, and answers the rest at once.
const computer = String.raw`
window.pc = { version: 5, line: "up", answers: {}, black: false, commands: [], holds: [], asked: 0 };
pc.state = () => ({ version: pc.version, now: Date.now() / 1000, title: "Sample", slides: [{ label: "Verse 1", text: "one", more: [] }, { label: "Verse 2", text: "two", more: [] }], live: 0,
  next_title: "", hidden: false, black: pc.black, off: !!pc.off, logo: false, logo_ready: true, plan: pc.plan || [], sections: [], languages: [], only_language: null,
  hits: pc.found ? [{ id: "song:1", title: "Other", detail: "", kind: "song" }] : [], hits_for: pc.found || "", message: "", countdown_ends_at: null, level: "control" });
pc.change = () => { pc.version++; pc.holds.splice(0).forEach((go) => go()); };
pc.cut = () => { pc.line = "down"; pc.holds.splice(0).forEach((go) => go(true)); };
window.fetch = (url, options = {}) => new Promise((yes, no) => {
  const lost = () => no(new TypeError("no network"));
  if (options.signal) options.signal.addEventListener("abort", () => no(new DOMException("aborted", "AbortError")));
  if (pc.line === "down") return setTimeout(lost, 5);
  if (pc.line === "dead") return;
  if (url === "/api/command") {
    if (pc.failNext) { pc.failNext = false; return setTimeout(lost, 5); }
    const command = JSON.parse(options.body); pc.commands.push(command);
    if (command.cmd === "search") { pc.found = command.text; setTimeout(pc.change, 5); }
    return yes({ ok: true, status: 204 });
  }
  pc.asked++;
  const answer = () => yes({ ok: true, status: 200, json: async () => pc.state() });
  if (Number(url.split("since=")[1]) !== pc.version) return answer();
  pc.holds.push((broken) => broken ? lost() : answer());
});
Object.defineProperty(window, "localStorage", { value: { getItem: (key) => (key.includes("token") ? "a-token" : null), setItem() {}, removeItem() {} } });
`;

const cases: [string, string][] = [
  ["the plan names a PowerPoint, and its live row is yellow while the projector is off", `
    const row = () => document.querySelector("#plan-list .prow"), colour = () => getComputedStyle(row()).backgroundColor;
    pc.plan = [{ id: 1, title: "Lesson", kind: "slides", live: true }, { id: 2, title: "Film", kind: "video", live: false }]; pc.change(); await wait(200);
    check([...document.querySelectorAll("#plan-list .d")].map((d) => d.textContent).join() === "PowerPoint,Video", "each line says what it is");
    const red = colour(); pc.off = true; pc.change(); await wait(200);
    check(colour() !== red && row().parentElement.classList.contains("kept"), "off the projector it is not red");`],
  ["after a loss of several tries every button works again", `
    pc.cut(); await wait(5000);
    check(isLost(), "the banner is up while the line is down");
    press("[data-act=next]"); check(!pc.commands.length, "nothing is sent while it is down");
    pc.line = "up"; await wait(2000);
    check(!isLost(), "the banner goes");
    for (const one of ["[data-act=next]", "[data-act=prev]", "[data-toggle=black]", "[data-toggle=text]"]) check(can(one), one + " can be pressed");
    press("[data-act=next]"); await wait(50); check(pc.commands.length === 1, "and sends");`],
  ["one failed press is over at once, with no slide changing", `
    pc.failNext = true; press("[data-act=next]"); await wait(300);
    check(!isLost() && can("[data-act=next]"), "the remote is back within a moment");`],
  ["a line that died in a pocket is let go when the phone is looked at", `
    pc.line = "dead"; await wait(100); pc.line = "up"; pc.version++; pc.black = true;
    document.dispatchEvent(new Event("visibilitychange")); await wait(200);
    check(document.querySelector("[data-toggle=black]").classList.contains("on"), "the newest state shows");
    check(!isLost(), "with no banner");`],
  ["a search whose answer was lost is asked again", `
    setScreen("search"); const box = document.getElementById("search"); box.value = "grace";
    pc.failNext = true; box.dispatchEvent(new Event("input")); await wait(1500);
    check(document.querySelectorAll(".hit").length === 1, "the answer is there");`],
  ["a state button says what is wanted, however often it is pressed", `
    press("[data-toggle=black]"); press("[data-toggle=black]"); await wait(50);
    check(JSON.stringify(pc.commands) === '[{"cmd":"black","on":true},{"cmd":"black","on":true}]', JSON.stringify(pc.commands));`],
  ["the PIN is six figures", `
    unpair(); const pin = document.getElementById("pin"); let sent = ""; const real = fetch;
    window.fetch = (url, options) => { if (url === "/api/pair") sent = JSON.parse(options.body).pin; return real(url, options); };
    pin.value = "12345"; pin.dispatchEvent(new Event("input")); check(sent === "", "five are not sent");
    pin.value = "123456"; pin.dispatchEvent(new Event("input")); check(sent === "123456", "six are");`],
];

const helpers = `
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const isLost = () => !document.getElementById("lost").hidden;
const can = (which) => { const b = document.querySelector(which); return !b.disabled && getComputedStyle(b).pointerEvents !== "none"; };
const press = (which) => document.querySelector(which).click();
const failed = []; const check = (right, what) => { if (!right) failed.push(what); };
`;

const folder = mkdtempSync(join(tmpdir(), "artosia-page-"));
let bad = 0;
try {
  for (const [at, [name, steps]] of cases.entries()) {
    // In a function of its own, so the test's names never clash with the page's, which it can read.
    const script = `<script>(async () => { ${helpers}
      try { await wait(200); ${steps} } catch (error) { failed.push(String(error)); }
      document.title = "RESULT " + JSON.stringify(failed); })();</script>`;
    const file = join(folder, `${at}.html`);
    writeFileSync(file, page.replace("<head>", () => `<head><script>${computer}</script>`).replace("</body>", () => `${script}</body>`));
    const run = Bun.spawnSync([chrome, "--headless=new", "--disable-gpu", `--user-data-dir=${join(folder, "profile")}`, "--virtual-time-budget=15000", "--dump-dom", pathToFileURL(file).href], { timeout: 60000 });
    const said = /<title>RESULT (.*?)<\/title>/.exec(run.stdout.toString())?.[1];
    const right = said === "[]";
    if (!right) bad++;
    console.log(`${right ? "ok  " : "FAIL"} ${name}${right ? "" : `: ${said ?? "the page never ended"}`}`);
  }
} finally {
  rmSync(folder, { recursive: true, force: true });
}
console.log(`${cases.length - bad} passed, ${bad} failed`);
process.exit(bad ? 1 : 0);
