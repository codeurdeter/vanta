const base = 'http://127.0.0.1:9999';
let lastWindowId, busy = false, running = false, dirty = false, debounceTimer, lastSnapshot = '';
async function browserWindows() {
  const wins = (await chrome.windows.getAll({windowTypes:['normal'],populate:true})).filter(w=>!w.incognito);
  const focused = wins.find(w=>w.focused);
  if(focused) lastWindowId=focused.id;
  else if(!wins.some(w=>w.id===lastWindowId)) lastWindowId=wins[0]?.id;
  return wins;
}
async function send(path, data) {
  const r = await fetch(base+path,{method:'POST',headers:{'Content-Type':'application/json','X-Vanta-Bridge':chrome.runtime.id},body:JSON.stringify(data),cache:'no-store'});
  if (!r.ok) throw Error('bridge '+r.status); return r.json();
}
async function state() {
  const wins=await browserWindows();
  return wins.flatMap(w=>(w.tabs||[]).map(({id,title,url,favIconUrl,active,audible,discarded,index,pinned,mutedInfo})=>({
    id,title,url,favIconUrl,active:active&&w.id===lastWindowId,paneActive:active,
    windowId:w.id,audible,discarded,index,pinned,muted:!!mutedInfo?.muted
  })));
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
      if(selected && tabs.length>1) await chrome.tabs.remove(selected.id);
      else if(selected) await chrome.tabs.update(selected.id,{url:'chrome://newtab/'});
      break;
    case 'create_tab': await chrome.tabs.create({windowId:w.id,url:c.url||'chrome://newtab/'}); await focus(w.id); break;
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
        const {commands,needState}=await send('/poll',{});
        if(needState) {lastSnapshot='';await publish();}
        for(const c of commands) {try {await execute(c);} catch(e) {console.warn(e);}}
        if(commands.length) await publish();
      } catch {lastSnapshot='';await new Promise(r=>setTimeout(r,1500));}
    }
  } finally {running=false;}
}
if(typeof module!=='undefined' && module.exports) {
  module.exports={execute,state};
} else {
  const schedule=()=>{clearTimeout(debounceTimer);debounceTimer=setTimeout(publish,45);};
  for(const event of ['onCreated','onRemoved','onActivated','onMoved','onAttached','onDetached','onReplaced']) chrome.tabs[event].addListener(schedule);
  chrome.tabs.onUpdated.addListener((id,change)=>{if(['title','url','favIconUrl','audible','mutedInfo','discarded','pinned'].some(k=>k in change))schedule();});
  for(const event of ['onCreated','onRemoved','onFocusChanged']) chrome.windows[event].addListener(schedule);
  chrome.alarms.create('vanta',{periodInMinutes:0.5});
  chrome.alarms.onAlarm.addListener(loop); chrome.runtime.onStartup.addListener(loop); chrome.runtime.onInstalled.addListener(loop); loop();
}
