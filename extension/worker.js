const base = 'http://127.0.0.1:9999';
let lastWindowId, busy = false, running = false, dirty = false, debounceTimer, lastSnapshot = '';
async function browserWindows() {
  const wins = (await chrome.windows.getAll({windowTypes:['normal'],populate:true})).filter(w=>!w.incognito);
  const focused = wins.find(w=>w.focused);
  if(focused) lastWindowId=focused.id;
  else if(!wins.some(w=>w.id===lastWindowId)) lastWindowId=wins[0]?.id;
  return wins;
}
// F11 or "exit full screen" would bring back a second tab strip beside the sidebar.
let keepFull=false;
async function hideStrip(w) {
  if(!keepFull || w.type!=='normal' || w.incognito || w.state==='fullscreen' || w.state==='minimized') return;
  try {await chrome.windows.update(w.id,{state:'fullscreen'});} catch {}
}
async function send(path, data) {
  const r = await fetch(base+path,{method:'POST',headers:{'Content-Type':'application/json','X-Vanta-Bridge':chrome.runtime.id},body:JSON.stringify(data),cache:'no-store'});
  if (!r.ok) throw Error('bridge '+r.status); return r.json();
}
// Icons come from Chrome's own favicon cache as small data URLs: the sidebar never contacts a site.
const icons=new Map();
async function icon({url,favIconUrl}) {
  if(!url || !favIconUrl) return '';
  if(icons.has(favIconUrl)) return icons.get(favIconUrl);
  try {
    const r=await fetch(chrome.runtime.getURL('/_favicon/?size=32&pageUrl='+encodeURIComponent(url)));
    const bytes=new Uint8Array(await r.arrayBuffer());
    if(!r.ok || bytes.length>16384) return '';
    const data='data:image/png;base64,'+btoa(String.fromCharCode(...bytes));
    if(icons.size>=500) icons.clear();
    icons.set(favIconUrl,data); return data;
  } catch {return '';}
}
// A page put at the bottom of the sidebar shows its video alone. Only that page is looked into, only when the sidebar
// asks, and nothing leaves it but the place and the size of the picture.
let watched=0, place=null;
function lookForVideo() {
  if(globalThis.vantaLook) return globalThis.vantaLook();
  let last='', timer=0;
  const tell=()=>{
    clearTimeout(timer);
    let best=null, area=160*90;
    for(const v of document.querySelectorAll('video')) {
      const r=v.getBoundingClientRect();
      if(v.readyState<1 || !v.videoWidth || r.width*r.height<area) continue;
      // Without the black bands around the picture.
      const k=Math.min(r.width/v.videoWidth,r.height/v.videoHeight), w=v.videoWidth*k, h=v.videoHeight*k;
      area=r.width*r.height; best={x:r.left+(r.width-w)/2,y:r.top+(r.height-h)/2,w,h};
    }
    if(best) {for(const k in best) best[k]=Math.round(best[k]); best.iw=innerWidth; best.ih=innerHeight;}
    const now=JSON.stringify(best);
    try {if(now!==last) {last=now; chrome.runtime.sendMessage({video:best}).catch(()=>{});}} catch {return;}
    timer=setTimeout(tell,1000);
  };
  globalThis.vantaLook=()=>{last='';tell();}; tell();
}
async function watchVideo(id) {
  if(watched!==id) place=null;
  watched=id;
  if(id) try {await chrome.scripting.executeScript({target:{tabId:id,allFrames:true},func:lookForVideo});} catch {}
}
// A player inside a frame gives its place in that frame: added to the place of the frame, found by its size.
async function videoPlace(video, sender) {
  if(sender.tab?.id!==watched) return;
  if(video && sender.frameId) {
    const [found]=await chrome.scripting.executeScript({target:{tabId:watched},args:[video.iw,video.ih],func:(w,h)=>{
      const f=[...document.querySelectorAll('iframe')].find(f=>Math.abs(f.clientWidth-w)<2 && Math.abs(f.clientHeight-h)<2), r=f?.getBoundingClientRect();
      return r && {x:Math.round(r.left+f.clientLeft),y:Math.round(r.top+f.clientTop),iw:innerWidth,ih:innerHeight};
    }}).catch(()=>[]);
    if(!found?.result) return;
    video={...video,x:video.x+found.result.x,y:video.y+found.result.y,iw:found.result.iw,ih:found.result.ih};
  } else if(!video && (sender.frameId || place?.frame)) return;
  place=video && {...video,frame:sender.frameId?1:0};
}
async function state() {
  const wins=await browserWindows(), focusedId=lastWindowId;
  for(const w of wins) hideStrip(w);
  // Small windows opened by a page (sign-in, payment) are told apart: the sidebar lets them float.
  const small=(await chrome.windows.getAll({windowTypes:['popup'],populate:true})).filter(w=>!w.incognito).flatMap(w=>(w.tabs||[]).map(t=>({id:t.id,windowId:w.id,title:t.title,url:t.url,popup:true})));
  const tabs=await Promise.all(wins.flatMap(w=>(w.tabs||[]).map(async t=>({
    id:t.id,title:t.title,url:t.url,favIconUrl:await icon(t),active:t.active&&w.id===focusedId,paneActive:t.active,
    windowId:w.id,audible:t.audible,discarded:t.discarded,index:t.index,pinned:t.pinned,muted:!!t.mutedInfo?.muted,loading:t.status==='loading',...(t.id===watched && place && {video:place})
  }))));
  return tabs.concat(small);
}
async function focus(id) {
  await chrome.windows.update(id,{focused:true});
  lastWindowId=id;
}
async function activate(tab) {
  await chrome.tabs.update(tab.id,{active:true});
  await focus(tab.windowId);
}
async function execute(c) {
  // The compositor has already shown the window: only its page is left to change.
  if(c.op==='activate_tab' && c.quick) { lastWindowId=(await chrome.tabs.update(c.id,{active:true})).windowId; return; }
  if(c.op==='watch_video') return watchVideo(c.id);
  const wins=await browserWindows(), w=wins.find(w=>w.id===lastWindowId);
  const tabs=wins.flatMap(w=>w.tabs||[]), active=w?.tabs?.find(t=>t.active), selected=tabs.find(t=>t.id===c.id);
  if(c.op==='new_pane' || (!w && ['create_tab','focus_browser','focus_or_open_pinned'].includes(c.op))) {
    const created=await chrome.windows.create({url:c.url||'chrome://newtab/',type:'normal',focused:true});
    lastWindowId=created.id; return;
  }
  if(c.op==='undo_close') { await chrome.sessions.restore(); return; }
  if(c.op==='restore_workspace') {
    // Restore pages in new windows, never close existing tabs; exact geometry belongs to the compositor.
    for(const urls of c.panes||[]) {
      const safe=urls.filter(u=>typeof u==='string' && /^https?:\/\//i.test(u));
      if(safe.length) {const pane=await chrome.windows.create({url:safe,type:'normal',focused:true}); lastWindowId=pane.id;}
    }
    return;
  }
  if(c.op==='open_pin') {
    const t=tabs.find(t=>t.url===c.url);
    if(t) await activate(t);
    else if(w) {await chrome.tabs.create({windowId:w.id,url:c.url});await focus(w.id);}
    else {const pane=await chrome.windows.create({url:c.url,type:'normal',focused:true});lastWindowId=pane.id;}
    return;
  }
  if(!w) return;
  switch(c.op) {
    case 'focus_browser': await focus(w.id); break;
    case 'duplicate_tab': if(selected) {const t=await chrome.tabs.duplicate(selected.id);await activate(t);} break;
    case 'mute_tab': if(selected) await chrome.tabs.update(selected.id,{muted:!selected.mutedInfo?.muted}); break;
    case 'discard_tab': if(selected && !selected.active && !selected.audible) await chrome.tabs.discard(selected.id); break;
    case 'activate_tab': if(selected) await activate(selected); break;
    case 'close_tab':
      if(selected) await chrome.tabs.remove(selected.id);
      break;
    case 'move_tab': if(selected) await chrome.tabs.move(selected.id,{index:c.index}); break;
    case 'create_tab': {
      // The sidebar may name the browser window, so a side-by-side page is not disturbed.
      const target=wins.some(win=>win.id===c.windowId)?c.windowId:w.id;
      await chrome.tabs.create({windowId:target,url:c.url||'chrome://newtab/',active:!c.quiet}); if(!c.quiet) await focus(target); break;
    }
    case 'split_tab': {
      if(!selected) break;
      const source=wins.find(win=>win.id===selected.windowId);
      if(source.tabs.length===1) { await activate(selected); break; }
      // Move the existing tab instead of loading its URL again. Hyprland tiles the new native window.
      const pane=await chrome.windows.create({tabId:selected.id,type:'normal',focused:true});
      if(selected.pinned) await chrome.tabs.update(selected.id,{pinned:true});
      lastWindowId=pane.id; break;
    }
    case 'pin_native': if(selected) await chrome.tabs.update(selected.id,{pinned:!selected.pinned}); break;
    case 'merge_panes': {
      // Merge into the focused Chrome window; preserve tab identity and pinned state.
      for(const win of wins) {
        if(win.id===w.id || (Array.isArray(c.windowIds) && !c.windowIds.includes(win.id))) continue;
        for(const t of win.tabs||[]) {
          const moved=await chrome.tabs.move(t.id,{windowId:w.id,index:-1});
          if(t.pinned && !moved.pinned) await chrome.tabs.update(t.id,{pinned:true});
        }
      }
      if(active) await chrome.tabs.update(active.id,{active:true});
      await focus(w.id); break;
    }
    case 'navigate_active': if(active) await chrome.tabs.update(active.id,{url:c.url}); await focus(w.id); break;
    case 'go_back': if(active) await chrome.tabs.goBack(active.id); await focus(w.id); break;
    case 'go_forward': if(active) await chrome.tabs.goForward(active.id); await focus(w.id); break;
    case 'reload': if(active) await chrome.tabs.reload(active.id); await focus(w.id); break;
    case 'focus_or_open_pinned': {
      const t=tabs.find(t=>{try {const u=new URL(t.url);return c.matches.some(([host,p])=>u.hostname===host && u.pathname.startsWith(p));}catch{return false;}});
      if(t) await activate(t);
      else {await chrome.tabs.create({windowId:w.id,url:c.url}); await focus(w.id);}
      break;
    }
  }
}
async function publish() {
  dirty=true;
  if(busy) return;
  busy=true;
  try {while(dirty) {dirty=false; const snapshot=await state(); const json=JSON.stringify(snapshot); if(json!==lastSnapshot){await send('/state',snapshot);lastSnapshot=json;} }}
  catch {lastSnapshot='';} finally {busy=false;}
}
async function loop() {
  if(running) return;
  running=true;
  try {
    await publish();
    while(true) {
      try {
        const {commands,needState,keepFullscreen}=await send('/poll',{});
        if(keepFullscreen!==keepFull) {keepFull=!!keepFullscreen; for(const w of await browserWindows()) await hideStrip(w);}
        if(needState) {lastSnapshot='';await publish();}
        if(!commands.length) for(const w of await browserWindows()) hideStrip(w);
        for(const c of commands) {try {await execute(c);} catch(e) {console.warn(e);}}
        // The next command does not wait for this report.
        if(commands.length) publish();
      } catch {lastSnapshot='';await new Promise(r=>setTimeout(r,1500));}
    }
  } finally {running=false;}
}
if(typeof module!=='undefined' && module.exports) {
  module.exports={execute,state};
} else {
  const schedule=()=>{clearTimeout(debounceTimer);debounceTimer=setTimeout(publish,20);};
  for(const event of ['onCreated','onRemoved','onActivated','onMoved','onAttached','onDetached','onReplaced']) chrome.tabs[event].addListener(schedule);
  chrome.runtime.onMessage.addListener((m,sender)=>{if(sender.id===chrome.runtime.id && 'video' in m) videoPlace(m.video,sender).then(schedule);});
  chrome.tabs.onUpdated.addListener((id,change)=>{if(id===watched && change.status) {if(change.status==='loading') place=null; else watchVideo(id);}if(['status','title','url','favIconUrl','audible','mutedInfo','discarded','pinned'].some(k=>k in change))schedule();});
  for(const event of ['onCreated','onRemoved','onFocusChanged']) chrome.windows[event].addListener(schedule);
  chrome.windows.onBoundsChanged?.addListener(hideStrip);
  chrome.alarms.create('vanta',{periodInMinutes:0.5});
  chrome.alarms.onAlarm.addListener(loop); chrome.runtime.onStartup.addListener(loop); chrome.runtime.onInstalled.addListener(loop); loop();
}
