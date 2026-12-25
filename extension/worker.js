const base = 'http://127.0.0.1:9999';
let lastWindowId, busy = false, running = false, dirty = false, debounceTimer, lastSnapshot = '';
async function browserWindows() {
  const wins = (await chrome.windows.getAll({windowTypes:['normal'],populate:true})).filter(w=>!w.incognito).filter(w=>{w.tabs=(w.tabs||[]).filter(t=>!isBlank(t)); return w.tabs.length;});
  const focused = wins.find(w=>w.focused);
  if(focused) lastWindowId=focused.id;
  else if(!wins.some(w=>w.id===lastWindowId)) lastWindowId=wins[0]?.id;
  return wins;
}
// Windows that are always open, empty and out of sight: a page that goes alone finds one ready. Nothing has to be opened, and
// what Chrome writes over every new full screen window ("To exit full screen...") has come and gone long before. Several, for
// searches made one right after the other: each new one has to wait until Chrome has said it.
const SPARES=3;
const blank=()=>chrome.runtime?.getURL?.('spare.html');
// A page that was just given to it: what was asked, until Chrome says it too.
const taken=new Map();
const isBlank=t=>!!t && !taken.has(t.id) && (t.pendingUrl||t.url||'-')===blank();
async function spares() {return (await chrome.windows.getAll({windowTypes:['normal'],populate:true})).filter(w=>!w.incognito && w.tabs?.length===1 && isBlank(w.tabs[0]));}
let keeping;
function keepSpare() {
  if(!keepFull || keeping) return keeping;
  return keeping=(async()=>{
    try {
      const have=await spares();
      for(let more=have.length;more<SPARES;more++) {
        // It is known by its title, which a new window only has a moment after it is shown. So the page is loaded first, unseen behind
        // the one of another window, and leaves it with its title.
        // (one that stayed there, when the extension was stopped in the middle, is used first)
        const [home]=await browserWindows();
        const left=(await chrome.windows.getAll({windowTypes:['normal'],populate:true})).filter(w=>!w.incognito && w.tabs?.length>1).flatMap(w=>w.tabs).find(isBlank);
        let id=left?.id ?? (home?(await chrome.tabs.create({windowId:home.id,url:blank(),active:false})).id:null);
        for(let n=0;id!==null && n<60 && !(await chrome.tabs.get(id)).title?.includes('ready');n++) await new Promise(r=>setTimeout(r,25));
        const w=await chrome.windows.create({...(id===null?{url:blank()}:{tabId:id}),type:'normal',focused:false});
        // Asleep, it could not leave at once.
        id??=w?.tabs?.[0]?.id;
        if(id) await chrome.tabs.update(id,{autoDiscardable:false});
      }
      for(const w of have.slice(SPARES)) await chrome.windows.remove(w.id);
    } catch {} finally {keeping=null;}
  })();
}
async function openWindow(page) {
  await keeping;
  const [spare]=keepFull?await spares():[];
  if(!spare) {const w=await chrome.windows.create({...page,type:'normal',focused:true}); lastWindowId=w.id; return;}
  const left=spare.tabs[0].id;
  if(page.tabId) {await chrome.tabs.move(page.tabId,{windowId:spare.id,index:-1}); await chrome.tabs.update(page.tabId,{active:true});}
  else await chrome.tabs.create({windowId:spare.id,url:page.url,active:true});
  lastWindowId=spare.id;
  // The empty page leaves for a window of its own: the next one is ready.
  await chrome.windows.create({tabId:left,type:'normal',focused:false});
}
// A search or an address typed in the sidebar: the empty page becomes that page. The sidebar has already put its window on the
// screen, and says which one it is.
async function take({url,title,id:own}) {
  if(!(await spares()).length) await keeping;
  const all=await spares(), spare=all.find(w=>w.tabs[0].id===own)||all[0];
  if(!spare) return openWindow({url});
  const id=spare.tabs[0].id;
  taken.set(id,{url,title}); lastWindowId=spare.id;
  const left=await Promise.race([chrome.runtime.sendMessage({go:url,tab:id}).catch(()=>false),new Promise(r=>setTimeout(r,80))]);
  if(!left) await chrome.tabs.update(id,{url});
  await chrome.tabs.update(id,{autoDiscardable:true});
  // The next one is made ready once this page is there, never while it loads.
  nextSpare(3000);
}
let nextTimer;
function nextSpare(ms) {clearTimeout(nextTimer); nextTimer=setTimeout(()=>{nextTimer=null; keepSpare();},ms);}
// F11 or "exit full screen" would bring back a second tab strip beside the sidebar.
let keepFull=false;
async function hideStrip(w) {
  if(!keepFull || w.type!=='normal' || w.incognito || w.state==='fullscreen' || w.state==='minimized') return;
  try {await chrome.windows.update(w.id,{state:'fullscreen'});} catch {}
}
// One browser at a time: a second one (another profile, a test) must not take the place of the first in the sidebar.
let self;
async function browserId() {
  if(!self) {self=(await chrome.storage.local.get('browser')).browser; if(!self) {self=crypto.randomUUID(); await chrome.storage.local.set({browser:self});}}
  return self;
}
async function send(path, data) {
  const r = await fetch(base+path,{method:'POST',headers:{'Content-Type':'application/json','X-Vanta-Bridge':chrome.runtime.id,'X-Vanta-Browser':await browserId()},body:JSON.stringify(data),cache:'no-store'});
  if (r.status===409) await new Promise(r=>setTimeout(r,8000));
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
// The volume of a video is the one of its own player, so that its slider follows. Only the page whose player is in the
// sidebar is looked into, and only its volume comes out. Runs inside the page: YouTube and Twitch keep a volume of
// their own, elsewhere it is the one of the video. `volume` from 0 to 100, `mute` and `play` true or false, `time` in
// seconds, `step` 1 or -1 for the next or the previous one.
function playerSound({volume:set=null, mute=null, play=null, time=null, step=null}) {
  const media=[...document.querySelectorAll('video,audio')].filter(m=>m.readyState>0 || m.currentSrc);
  const size=m=>m.clientWidth*m.clientHeight, m=media.sort((a,b)=>a.paused-b.paused || size(b)-size(a))[0];
  if(!m) return null;
  const given=v=>v!==null && v!==undefined;
  const tube=m.closest('.html5-video-player');
  if(given(play)) play?m.play().catch(()=>{}):m.pause();
  if(given(time)) m.currentTime=time;
  if(given(step)) step>0?tube?.nextVideo?.():tube?.previousVideo?.();
  const live=!(m.duration<360000) || !!tube?.getVideoData?.()?.isLive;
  const now={playing:!m.paused && !m.ended,time:live?0:m.currentTime,duration:live?0:m.duration,rate:m.playbackRate,steps:!!tube?.nextVideo,video:m.videoWidth>0};
  if(tube?.setVolume && tube.getVolume) {
    if(given(set)) {tube.setVolume(set); if(set>0) tube.unMute();}
    if(given(mute)) mute?tube.mute():tube.unMute();
    return {volume:Math.round(given(set)?set:tube.getVolume()),muted:given(mute)?mute:given(set)&&set>0?false:tube.isMuted(),...now};
  }
  let player=m;
  if(/(^|\.)twitch\.tv$/.test(location.hostname)) for(let n=m,up=0;n && player===m && up<12;n=n.parentElement,up++) {
    const key=Object.keys(n).find(k=>k.startsWith('__reactFiber$') || k.startsWith('__reactInternalInstance$'));
    for(let f=key && n[key],k=0;f && k<30;f=f.return,k++) {
      const p=f.memoizedProps?.mediaPlayerInstance, core=p?.playerInstance || p;
      if(core?.setVolume && core.getVolume) {player={get volume() {return core.getVolume();},set volume(v) {core.setVolume(v);},get muted() {return core.isMuted?core.isMuted():m.muted;},set muted(v) {core.setMuted?core.setMuted(v):m.muted=v;}}; break;}
    }
  }
  if(given(set)) {player.volume=set/100; if(set>0) player.muted=false;}
  if(given(mute)) player.muted=mute;
  return {volume:Math.round(player.volume*100),muted:!!player.muted,...now};
}
// Tells when the page itself changes the volume, plays, stops or moves.
function listenSound() {
  if(globalThis.vantaSound) return; globalThis.vantaSound=true;
  let timer;
  for(const e of ['volumechange','playing','pause','ended','seeked','ratechange','loadedmetadata']) document.addEventListener(e,()=>{clearTimeout(timer); timer=setTimeout(()=>{try {chrome.runtime.sendMessage({sound:true}).catch(()=>{});} catch {}},60);},true);
}
const sounds=new Map(), frames=new Map();
// What takes the full screen of a page, and its shape (width for a height of 1): a video has its own, a game the one it
// draws itself in. `loose` when a game already fills the page: its shape cannot be told from the one of the page.
// Runs in every frame, and tells again when it changes.
function filling() {
  const tell=()=>{clearTimeout(globalThis.vantaShapeTimer); globalThis.vantaShapeTimer=setTimeout(()=>{try {chrome.runtime.sendMessage({shape:true}).catch(()=>{});} catch {}},80);};
  if(!globalThis.vantaShape) {
    globalThis.vantaShape=true; document.addEventListener('fullscreenchange',tell,true); addEventListener('resize',()=>{if(globalThis.vantaFull) tell();},true);
    for(const e of ['resize','loadedmetadata']) document.addEventListener(e,()=>{if(globalThis.vantaFull) tell();},true);
  }
  const inside=n=>n?.shadowRoot || globalThis.chrome?.dom?.openOrClosedShadowRoot?.(n) || null;
  let top=document.fullscreenElement;
  for(let r=top && inside(top);r?.fullscreenElement;r=inside(top)) top=r.fullscreenElement;
  const all=kind=>!top?[...document.querySelectorAll(kind)]:top.matches(kind)?[top]:[...top.querySelectorAll(kind),...(inside(top)?.querySelectorAll(kind)||[])];
  const near=(a,b)=>Math.abs(a-b)<=3, box=m=>m.getBoundingClientRect(), area=m=>box(m).width*box(m).height;
  const touches=m=>area(m)>0 && (box(m).width>=innerWidth-3 || box(m).height>=innerHeight-3);
  const largest=list=>list.sort((a,b)=>area(b)-area(a))[0];
  const video=largest(all('video').filter(m=>m.videoWidth>0 && touches(m))), game=video?null:largest(all('canvas').filter(touches));
  const holds=!video && !game && !!top && (top.matches('iframe') || !!top.querySelector('iframe'));
  globalThis.vantaFull=!!top || !!video || !!game;
  if(video && !video.vantaShape) {video.vantaShape=true; video.addEventListener('resize',tell);}
  const m=video||game;
  return {full:!!top,holds,area:m?area(m):0,shape:video?video.videoWidth/video.videoHeight:game?box(game).width/box(game).height:0,loose:!!game && near(box(game).width,innerWidth) && near(box(game).height,innerHeight)};
}
const shapes=new Map();
// The frame on full screen, or the one it holds.
function filled(found) {
  const some=found.filter(f=>f?.shape>0), own=some.filter(f=>f.full), best=(own.length?own:found.some(f=>f?.holds)?some:[]).sort((a,b)=>b.area-a.area)[0];
  return best?{shape:Math.round(best.shape*10000)/10000,loose:best.loose}:null;
}
async function shape(id) {
  if(!shapes.has(id)) shapes.set(id,null);
  try {shapes.set(id,filled((await chrome.scripting.executeScript({target:{tabId:id,allFrames:true},func:filling})).map(r=>r.result)));} catch {shapes.set(id,null);}
}
// Without anything asked: looks for the player of this page, in all its frames, then only that frame is spoken to.
async function sound(id, ask=null) {
  const target={tabId:id,...(ask && frames.has(id)?{frameIds:[frames.get(id)]}:{allFrames:true})};
  if(!sounds.has(id)) sounds.set(id,null);
  try {
    if(!ask) await chrome.scripting.executeScript({target,func:listenSound});
    const found=(await chrome.scripting.executeScript({target,world:'MAIN',args:[ask||{}],func:playerSound})).filter(r=>r.result);
    const best=found.find(r=>r.result.playing) || found.find(r=>r.frameId===frames.get(id)) || found[0];
    if(best) frames.set(id,best.frameId); else frames.delete(id);
    sounds.set(id,best?{...best.result,at:Date.now()}:null);
  } catch {sounds.set(id,null); frames.delete(id);}
}
async function state() {
  const wins=await browserWindows(), focusedId=lastWindowId;
  for(const w of wins) hideStrip(w);
  // Small windows are told apart: those opened by a page (sign-in, payment) float, the others are at the bottom of the sidebar.
  const small=(await chrome.windows.getAll({windowTypes:['popup'],populate:true})).filter(w=>!w.incognito);
  const now=t=>t.url===blank() && taken.get(t.id) || t;
  return Promise.all(wins.concat(small).flatMap(w=>(w.tabs||[]).map(async t=>({
    id:t.id,title:now(t).title,url:now(t).url,favIconUrl:await icon(t),active:t.active&&w.id===focusedId,paneActive:t.active,popup:w.type==='popup',
    windowId:w.id,audible:t.audible,discarded:t.discarded,index:t.index,pinned:t.pinned,muted:!!t.mutedInfo?.muted,loading:t.status==='loading',...(sounds.get(t.id) && {sound:sounds.get(t.id)}),...(shapes.get(t.id) && {fill:shapes.get(t.id)})
  }))));
}
async function focus(id) {
  const w=await chrome.windows.update(id,{focused:true});
  if(w?.type!=='popup') lastWindowId=id;
}
async function activate(tab) {
  await chrome.tabs.update(tab.id,{active:true});
  await focus(tab.windowId);
}
async function execute(c) {
  // The compositor has already shown the window: only its page is left to change.
  if(c.op==='activate_tab' && c.quick) { lastWindowId=(await chrome.tabs.update(c.id,{active:true})).windowId; return; }
  if(c.op==='sound') {
    const ask=Object.fromEntries(['volume','mute','play','time','step'].filter(k=>c[k]!==undefined && c[k]!==null).map(k=>[k,c[k]]));
    return sound(c.id,Object.keys(ask).length?ask:null);
  }
  if(c.op==='shape') return shape(c.id);
  if(c.op==='take') return take(c);
  const wins=await browserWindows(), w=wins.find(w=>w.id===lastWindowId);
  const small=(await chrome.windows.getAll({windowTypes:['popup'],populate:true})).filter(w=>!w.incognito);
  const tabs=wins.concat(small).flatMap(w=>w.tabs||[]), selected=tabs.find(t=>t.id===c.id);
  // The sidebar may name the page, which is not always in the last window with tabs.
  const active=selected || w?.tabs?.find(t=>t.active);
  if(c.op==='new_pane' || (!w && ['create_tab','focus_browser','focus_or_open_pinned'].includes(c.op))) {
    return openWindow({url:c.url||'chrome://newtab/'});
  }
  if(c.op==='undo_close') {
    // (never the empty window, which is closed too when there are two)
    const last=(await chrome.sessions.getRecentlyClosed()).find(s=>s.tab?s.tab.url!==blank():s.window?.tabs?.some(t=>t.url!==blank()));
    if(last) await chrome.sessions.restore((last.tab||last.window).sessionId);
    return;
  }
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
    else await openWindow({url:c.url});
    return;
  }
  if(!w && !selected) return;
  switch(c.op) {
    case 'focus_browser': if(w) await focus(w.id); break;
    case 'duplicate_tab': if(selected) {const t=await chrome.tabs.duplicate(selected.id);await activate(t);} break;
    case 'mute_tab': if(selected) await chrome.tabs.update(selected.id,{muted:!selected.mutedInfo?.muted}); break;
    case 'discard_tab': if(selected && !selected.active && !selected.audible) await chrome.tabs.discard(selected.id); break;
    case 'activate_tab': if(selected) await activate(selected); break;
    case 'close_tab':
      if(selected) await chrome.tabs.remove(selected.id);
      break;
    // Alone in a window that is not on the screen, a page still counts as seen for Chrome, which goes on drawing its video.
    // Behind the page of another window it is really hidden: ten seconds later only its sound goes on. Nothing reloads.
    case 'tuck': {
      const from=wins.find(win=>win.id===selected?.windowId), to=wins.find(win=>win.id!==from?.id && win.id===c.windowId) || wins.find(win=>win.id!==from?.id);
      if(from?.tabs.length===1 && to && !selected.pinned) await chrome.tabs.move(selected.id,{windowId:to.id,index:-1});
      break;
    }
    case 'move_tab': if(selected) await chrome.tabs.move(selected.id,{index:c.index}); break;
    case 'create_tab': {
      // The sidebar may name the browser window, so a side-by-side page is not disturbed.
      const target=wins.some(win=>win.id===c.windowId)?c.windowId:w?.id;
      await chrome.tabs.create({windowId:target,url:c.url||'chrome://newtab/',active:!c.quiet}); if(!c.quiet) await focus(target); break;
    }
    case 'split_tab': {
      if(!selected) break;
      // small: a window without tabs, the only kind that Chrome lets be narrow.
      const source=wins.concat(small).find(win=>win.id===selected.windowId), type=c.small?'popup':'normal';
      if(source.tabs.length===1 && (source.type||'normal')===type) { await activate(selected); break; }
      // Move the existing tab instead of loading its URL again. Hyprland places the new native window.
      if(c.small) {await chrome.windows.create({tabId:selected.id,type,focused:true}); break;}
      await openWindow({tabId:selected.id});
      if(selected.pinned) await chrome.tabs.update(selected.id,{pinned:true});
      break;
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
      if(w) await focus(w.id); break;
    }
    case 'navigate_active': if(active) {await chrome.tabs.update(active.id,{url:c.url}); await focus(active.windowId);} break;
    case 'go_back': if(active) {await chrome.tabs.goBack(active.id); await focus(active.windowId);} break;
    case 'go_forward': if(active) {await chrome.tabs.goForward(active.id); await focus(active.windowId);} break;
    case 'reload': if(active) {await chrome.tabs.reload(active.id); await focus(active.windowId);} break;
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
        if(!commands.length) {for(const w of await browserWindows()) hideStrip(w); if(!nextTimer) keepSpare();}
        for(const c of commands) {try {await execute(c);} catch(e) {console.warn(e);}}
        // The next command does not wait for this report.
        if(commands.length) publish();
      } catch {lastSnapshot='';await new Promise(r=>setTimeout(r,1500));}
    }
  } finally {running=false;}
}
if(typeof module!=='undefined' && module.exports) {
  module.exports={execute,state,playerSound,filled};
} else {
  const schedule=()=>{clearTimeout(debounceTimer);debounceTimer=setTimeout(publish,20);};
  for(const event of ['onCreated','onRemoved','onActivated','onMoved','onAttached','onDetached','onReplaced']) chrome.tabs[event].addListener(schedule);
  chrome.runtime.onMessage.addListener((m,sender)=>{if(sender.id===chrome.runtime.id && m.sound && sounds.has(sender.tab?.id)) sound(sender.tab.id).then(schedule); if(sender.id===chrome.runtime.id && m.shape && shapes.has(sender.tab?.id)) shape(sender.tab.id).then(schedule);});
  chrome.tabs.onUpdated.addListener((id,change)=>{if(sounds.has(id) && change.status==='complete') sound(id).then(schedule);if(shapes.has(id) && change.status==='complete') shape(id).then(schedule);if(['status','title','url','favIconUrl','audible','mutedInfo','discarded','pinned'].some(k=>k in change))schedule();});
  for(const event of ['onCreated','onRemoved','onFocusChanged']) chrome.windows[event].addListener(schedule);
  chrome.tabs.onUpdated.addListener((id,change,t)=>{
    if(taken.has(id) && change.status==='complete' && t.url!==blank()) {taken.delete(id); if(nextTimer) nextSpare(400);}
    // The empty page is no visit.
    if(change.status==='complete' && t.url===blank()) chrome.history?.deleteUrl({url:blank()}).catch(()=>{});
  });
  chrome.tabs.onRemoved.addListener(id=>{taken.delete(id);sounds.delete(id);frames.delete(id);shapes.delete(id);});
  chrome.windows.onBoundsChanged?.addListener(hideStrip);
  // A new version waits for a moment without work, which never comes here: it takes over at once.
  // (its empty window goes first: Chrome would leave a new tab in its place)
  chrome.runtime.onUpdateAvailable.addListener(async()=>{keepFull=false; for(const w of await spares()) await chrome.windows.remove(w.id).catch(()=>{}); chrome.runtime.reload();});
  chrome.alarms.create('vanta',{periodInMinutes:0.5});
  // "Download started. To see it, exit full screen": Chrome shows its downloads only in the strip that is hidden here.
  chrome.downloads?.setUiOptions?.({enabled:false}).catch(()=>{});
  chrome.alarms.onAlarm.addListener(loop); chrome.runtime.onStartup.addListener(loop); chrome.runtime.onInstalled.addListener(loop); loop();
}
