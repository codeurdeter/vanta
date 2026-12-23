const test = require('node:test');
const assert = require('node:assert/strict');
const {execute,state,filled} = require('../extension/worker.js');

test('tiles use existing tab identity, target the focused window and merge without reload', async () => {
  let seq=30;
  let windows=[{id:1,focused:true,tabs:[{id:11,windowId:1,active:true,index:0,url:'https://example.com/a'},{id:12,windowId:1,active:false,index:1,url:'https://example.com/b'},{id:13,windowId:1,active:false,index:2,url:'https://example.com/c'}]}];
  const calls=[];
  const win=id=>windows.find(w=>w.id===id);
  const tab=id=>windows.flatMap(w=>w.tabs).find(t=>t.id===id);
  function focus(id) { windows.forEach(w=>w.focused=w.id===id); }
  function detach(id) {
    const t=tab(id), source=win(t.windowId);
    source.tabs=source.tabs.filter(v=>v.id!==id);
    if(!source.tabs.length) windows=windows.filter(w=>w.id!==source.id);
    else if(!source.tabs.some(t=>t.active)) source.tabs[0].active=true;
    return t;
  }
  global.chrome={
    windows:{
      getAll:async q=>structuredClone(windows.filter(w=>!q?.windowTypes||q.windowTypes.includes(w.type||'normal'))),
      update:async(id,options)=>{if(options.focused) focus(id); return win(id);},
      create:async(options)=>{
        const id=++seq,t=options.tabId?detach(options.tabId):{id:++seq,url:options.url};
        calls.push(['create',options]);
        t.windowId=id; t.active=true; windows.push({id,focused:true,tabs:[t]}); focus(id); return win(id);
      }
    },
    tabs:{
      update:async(id,options)=>{const t=tab(id); if(options.active) win(t.windowId).tabs.forEach(x=>x.active=x.id===id); Object.assign(t,options); calls.push(['update',id,options]); return t;},
      move:async(id,options)=>{const t=detach(id); t.windowId=options.windowId; t.active=false; win(t.windowId).tabs.push(t); calls.push(['move',id]); return t;},
      create:async options=>{const t={id:++seq,...options,active:true};win(t.windowId).tabs.forEach(x=>x.active=false);win(t.windowId).tabs.push(t);return t;},
      reload:async id=>calls.push(['reload',id]),
      goBack:async id=>calls.push(['back',id]),
      goForward:async id=>calls.push(['forward',id]),
      remove:async id=>{detach(id);}
    }
  };
  await execute({op:'split_tab',id:12});
  assert.equal(windows.length,2);
  assert.equal(tab(12).url,'https://example.com/b');
  assert.equal(calls[0][1].tabId,12);
  await execute({op:'split_tab',id:13});
  assert.equal(windows.length,3);
  assert.deepEqual((await state()).filter(t=>t.paneActive).map(t=>t.id).sort(),[11,12,13]);
  await execute({op:'split_tab',id:12}); // already a single-tab pane
  assert.equal(windows.length,3);
  await execute({op:'reload'});
  assert.deepEqual(calls.at(-1),['reload',12]);
  await execute({op:'activate_tab',id:13});
  await execute({op:'go_back'});
  assert.deepEqual(calls.at(-1),['back',13]);
  await execute({op:'new_pane',url:'https://example.com/d'});
  assert.equal(windows.length,4);
  await execute({op:'merge_panes'});
  assert.equal(windows.length,1);
  assert.deepEqual((await state()).map(t=>t.url).sort(),['https://example.com/a','https://example.com/b','https://example.com/c','https://example.com/d']);
  assert.ok([11,12,13].every(id=>tab(id)));
  delete global.chrome;
});

test('the shape of what fills a page comes from the frame on full screen, or from the one it holds', () => {
  const none={full:false,holds:false,area:0,shape:0,loose:false}, film={...none,area:900,shape:16/9};
  assert.equal(filled([none,film]),null);
  assert.deepEqual(filled([{...none,full:true},{...film,full:true}]),{shape:1.7778,loose:false});
  assert.deepEqual(filled([{...none,full:true,holds:true},{...film,area:5,shape:3},film]),{shape:1.7778,loose:false});
  assert.deepEqual(filled([{...film,full:true,shape:2,area:1},film]),{shape:2,loose:false}); assert.equal(filled([null,undefined]),null);
});
