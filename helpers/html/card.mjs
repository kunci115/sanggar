// Renders a page to PNG frames through headless Chrome: for each frame it calls seek(t) in the
// page and takes a screenshot, so the frames do not depend on how fast the machine is.
// Usage: node card.mjs <page.html> <frames folder> <seconds> <fps> <width> <height>
// Chrome is taken from $CHROME. Needs Node 22 or newer (its own WebSocket).
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const [page, out, seconds, fps, width, height] = process.argv.slice(2);
const [S, F, W, H] = [Number(seconds), Number(fps), Number(width), Number(height)];
fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(out, { recursive: true });
const profile = path.join(out, 'profile');
const chrome = spawn(process.env.CHROME, [
  '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`,
  '--no-first-run', '--hide-scrollbars', `--window-size=${W},${H}`, 'about:blank',
], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const finish = (code) => { chrome.kill(); process.exit(code); };
try {
  let port;
  for (let i = 0; i < 100 && !port; i++) {
    try { port = fs.readFileSync(path.join(profile, 'DevToolsActivePort'), 'utf8').split('\n')[0]; } catch { await sleep(100); }
  }
  if (!port) throw new Error('Chrome did not start');
  let pages = [];
  for (let i = 0; i < 50 && !pages.length; i++) {
    try { pages = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).filter((x) => x.type === 'page'); } catch { await sleep(100); }
  }
  const ws = new WebSocket(pages[0].webSocketDebuggerUrl);
  await new Promise((r) => { ws.onopen = r; });
  let id = 0;
  const waiting = new Map();
  ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id && waiting.has(m.id)) { waiting.get(m.id)(m); waiting.delete(m.id); } };
  const call = (method, params = {}) => new Promise((r) => { const i = ++id; waiting.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
  await call('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: 1, mobile: false });
  await call('Page.navigate', { url: 'file://' + path.resolve(page) });
  await sleep(600);
  const frames = Math.round(S * F);
  for (let f = 0; f < frames; f++) {
    await call('Runtime.evaluate', { expression: `seek(${f / F})` });
    const shot = await call('Page.captureScreenshot', { format: 'png' });
    fs.writeFileSync(path.join(out, `f${String(f).padStart(4, '0')}.png`), Buffer.from(shot.result.data, 'base64'));
  }
  finish(0);
} catch (error) {
  console.error(String(error));
  finish(1);
}
