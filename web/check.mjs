// node web/check.mjs [query] [port]: plays the web version (after web/build.sh) in headless Chrome, e.g.
// "play&level=newyork"; walks a bit, then measures 8 s. Prints the log, frames per second and the page's
// CPU time per frame; the picture is target/web-<port>.png. Exits 1 on an exception or a panic.
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
const here = dirname(fileURLToPath(import.meta.url));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const query = process.argv[2] ?? "play", port = process.argv[3] ?? "8091";
const server = spawn("python3", [join(here, "serve.py"), port], { stdio: "inherit" });
const profile = mkdtempSync(join(tmpdir(), "web-spike-"));
const chrome = spawn("google-chrome-stable", ["--headless=new", "--no-first-run", `--user-data-dir=${profile}`, "--remote-debugging-port=0",
  "--window-size=1280,720", "--enable-unsafe-webgpu", "--enable-features=Vulkan", "--ozone-platform=headless", "--use-angle=vulkan", "--ignore-gpu-blocklist", "about:blank"]);
let failed = false;
try {
  const browser = await new Promise((ok, no) => {
    let err = "";
    chrome.stderr.on("data", (d) => { err += d; const m = err.match(/listening on (ws:\S+)/); if (m) ok(m[1]); });
    chrome.on("exit", () => no(new Error(err)));
  });
  const tabs = await (await fetch(`http://${new URL(browser).host}/json`)).json();
  const ws = new WebSocket(tabs.find((t) => t.type === "page").webSocketDebuggerUrl);
  await new Promise((r) => { ws.onopen = r; });
  let id = 0; const waiting = new Map();
  const send = (method, params = {}) => new Promise((r) => { waiting.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) return waiting.get(m.id)?.(m.result);
    if (m.method === "Runtime.exceptionThrown") {
      const e = m.params.exceptionDetails;
      const text = e.exception?.description ?? e.text;
      // winit leaves run() by throwing this
      if (text.includes("Using exceptions for control flow")) return;
      console.log("EXCEPTION", text); failed = true;
    }
    if (m.method === "Runtime.consoleAPICalled") {
      const text = m.params.args.map((a) => a.value ?? a.description).join(" ");
      console.log(text.replace(/%c|color: \S+( background: \S+)?/g, "").slice(0, 600));
      if (text.includes("panicked at")) failed = true;
    }
  };
  const js = async (expression) => (await send("Runtime.evaluate", { expression, awaitPromise: true })).result.value;
  await send("Runtime.enable"); await send("Page.enable"); await send("Performance.enable");
  await send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 720, deviceScaleFactor: 1, mobile: false });
  const t0 = Date.now();
  await send("Page.navigate", { url: `http://127.0.0.1:${port}/?${query}` });
  while (!failed && Date.now() - t0 < 30000 && !await js(`document.readyState === "complete" && !document.getElementById("note")`)) await sleep(100);
  if (!await js(`!document.getElementById("note")`)) throw new Error("not started: " + await js(`document.getElementById("note").textContent`));
  console.log(`started after ${((Date.now() - t0) / 1000).toFixed(1)} s`);
  await sleep(8000); // the level and its textures
  const key = (type) => send("Input.dispatchKeyEvent", { type, key: "w", code: "KeyW", windowsVirtualKeyCode: 87 });
  await js(`document.getElementById("game").focus()`);
  await key("keyDown"); await sleep(1500); await key("keyUp");
  const busy = async () => (await send("Performance.getMetrics")).metrics.find((m) => m.name === "TaskDuration").value;
  const before = await busy();
  const times = JSON.parse(await js(`new Promise((ok) => { const t = []; const f = (n) => { t.push(n); n - t[0] < 8000 ? requestAnimationFrame(f) : ok(JSON.stringify(t)); }; requestAnimationFrame(f); })`));
  const cpu = await busy() - before, n = times.length - 1;
  const gaps = times.slice(1).map((t, i) => t - times[i]).sort((a, b) => a - b);
  console.log(`${query}: ${(n / (times[n] - times[0]) * 1000).toFixed(1)} fps, 99% of frames within ${gaps[Math.floor(n * 0.99)].toFixed(0)} ms, ${(cpu / n * 1000).toFixed(1)} ms CPU per frame`);
  // F5 (the editor) and Tab (the map) must not be the browser's
  await js(`window.taken = []; addEventListener("keydown", (e) => setTimeout(() => taken.push(e.key + ":" + e.defaultPrevented)), true)`);
  for (const [k, code] of [["Tab", 9], ["Tab", 9], ["F5", 116], ["F5", 116]]) {
    for (const type of ["rawKeyDown", "keyUp"]) await send("Input.dispatchKeyEvent", { type, key: k, code: k, windowsVirtualKeyCode: code });
    await sleep(700);
  }
  console.log("keys the game took:", await js("taken.join(' ')"), "| sound:", await js("sounds.map((s) => s.state + ' at ' + s.currentTime.toFixed(1) + ' s').join()"));
  if (await js("taken.some((t) => t.endsWith('false')) || !sounds.some((s) => s.state === 'running')")) failed = true;
  console.log("kept:", await js("Object.keys(localStorage).join(' ')"));
  // a save in slot 2 must show on the title screen of a new visit
  await js(`localStorage.setItem("geetheeaah2/save-2.json", Date.now() - 7200000 + "\\n" + JSON.stringify({ level: "newyork", money: 1250 }))`);
  await send("Page.navigate", { url: `http://127.0.0.1:${port}/` });
  await sleep(4000);
  const shot = await send("Page.captureScreenshot");
  mkdirSync(join(here, "../target"), { recursive: true });
  writeFileSync(join(here, `../target/web-${port}.png`), Buffer.from(shot.data, "base64"));
} catch (e) { console.log(String(e)); failed = true; }
server.kill();
await new Promise((r) => { if (chrome.exitCode !== null) return r(); chrome.on("exit", r); chrome.kill(); });
rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
console.log(failed ? "FAIL" : "PASS");
process.exit(failed ? 1 : 0);
