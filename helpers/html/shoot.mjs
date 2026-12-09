import {spawn} from 'node:child_process'; import fs from 'node:fs'; import {execSync} from 'node:child_process';
// Spike: renders helpers/html/example.html to PNG frames through headless Chrome, one `seek(t)` call
// per frame, and prints the speed and the memory of the Chrome it started. Needs Node 22+.
const FPS=24, SECONDS=4, out='frames'; fs.rmSync(out,{recursive:true,force:true}); fs.mkdirSync(out);
const chrome=spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',['--headless=new','--remote-debugging-port=9333','--user-data-dir=/private/tmp/claude-501/s/509885527931/scratchpad/html/profile','--no-first-run','--disable-gpu-sandbox','--hide-scrollbars','--window-size=540,960','about:blank'],{stdio:'ignore'});
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
let list; for(let i=0;i<50;i++){try{list=await (await fetch('http://127.0.0.1:9333/json')).json();if(list.length)break}catch{}await sleep(200)}
const ws=new WebSocket(list.find(x=>x.type==='page').webSocketDebuggerUrl); await new Promise(r=>ws.onopen=r);
let id=0; const wait=new Map(); ws.onmessage=e=>{const m=JSON.parse(e.data); if(m.id&&wait.has(m.id)){wait.get(m.id)(m);wait.delete(m.id)}};
const call=(method,params={})=>new Promise(r=>{const i=++id;wait.set(i,r);ws.send(JSON.stringify({id:i,method,params}))});
await call('Emulation.setDeviceMetricsOverride',{width:540,height:960,deviceScaleFactor:1,mobile:false});
await call('Page.navigate',{url:'file://'+process.cwd()+'/example.html'}); await sleep(800);
const t0=Date.now(); const n=FPS*SECONDS;
for(let f=0;f<n;f++){
  await call('Runtime.evaluate',{expression:`seek(${f/FPS})`});
  const r=await call('Page.captureScreenshot',{format:'png'});
  fs.writeFileSync(`${out}/f${String(f).padStart(4,'0')}.png`,Buffer.from(r.result.data,'base64'));
}
const ms=Date.now()-t0;
const rss=execSync("ps -axo rss,command | grep 'html/profile' | grep -v grep | awk '{s+=$1} END {print s/1024}'").toString().trim();
console.log(JSON.stringify({frames:n,ms,msPerFrame:(ms/n).toFixed(1),chromeRssMB:rss}));
chrome.kill(); process.exit(0);
