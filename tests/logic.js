const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), vm = require('node:vm'), path = require('node:path');
const L = {};
vm.runInNewContext(fs.readFileSync(path.join(__dirname,'../bar/logic.js'),'utf8').replace('.pragma library',''),L);
const plain = v => JSON.parse(JSON.stringify(v));
const chrome = (address,title,ws,focus,x=0) => ({address,class:'google-chrome',title:title+' - Google Chrome',workspace:{id:ws},focusHistoryID:focus,at:[x,0],floating:false,mapped:true});
const foot = (address,ws,focus,x=0) => ({address,class:'foot',title:'shell',workspace:{id:ws},focusHistoryID:focus,at:[x,0],floating:false,mapped:true});
const tab = (id,windowId,title,paneActive,index=0) => ({id,windowId,title,paneActive,index,url:'https://example.com/'+id});

test('two Chrome windows with the same title are told apart by the focus', () => {
  const tabs=[tab(1,10,'Same',true),{...tab(2,20,'Same',true),active:true}], w=[chrome('0xa','Same',1,3),chrome('0xb','Same',2,0)];
  assert.deepEqual(plain(L.mapWindows(tabs,w,{})),{10:'0xa',20:'0xb'});
  assert.deepEqual(plain(L.mapWindows([tabs[0],{...tabs[1],active:false}],w,{})),{});
});
test('windows that float by themselves join the floating pages', () => {
  const dialog={address:'0xd',class:'xdg-desktop-portal-gtk',title:'Open File',workspace:{id:1},focusHistoryID:0,at:[500,200],size:[800,500],floating:true,mapped:true};
  assert.equal(L.arrivals([dialog,foot('0xf',1,1)]).length,1);
  assert.equal(L.arrivals([{...dialog,tags:['hover','born']}]).length,0);
  assert.equal(L.arrivals([{...dialog,size:[90,40]},{...dialog,xwayland:true,title:''},{...dialog,mapped:false}]).length,0);
  const items=L.buildItems([],[{...dialog,tags:['hover','born']},foot('0xf',1,1)],{},['w0xf']);
  assert.deepEqual(plain(items.map(i=>[i.key,i.hover,!!i.born])),[['w0xf',false,false],['w0xd',true,true]]);
  assert.equal(L.snapshot(items,{},[{...dialog,tags:['hover','born']},foot('0xf',1,1)]).length,1);
});
test('small windows of a page are recognised by the name the extension gives', () => {
  const w=[chrome('0xa','Mail',1,1),chrome('0xp','Sign in',2,0)], told=[{id:5,windowId:50,title:'Sign in',popup:true}];
  assert.deepEqual(plain(L.popups(told,w,{10:'0xa'}).map(c=>c.address)),['0xp']);
  assert.equal(L.popups([],w,{10:'0xa'}).length,0); assert.equal(L.popups(undefined,w,{}).length,0);
  assert.equal(L.popups(told,[w[0],{...w[1],floating:true,tags:['hover','born']}],{10:'0xa'}).length,0);
});
test('questions for Claude', () => {
  const ask=q=>plain(L.choices(q,[],[],[],[],{ask:true})).map(c=>c.kind);
  assert.deepEqual(ask('? why'),['ask']);
  assert.deepEqual(ask('why is it so?'),['ask','web']);
  assert.deepEqual(ask('weather paris').slice(0,2),['web','ask']);
  assert.deepEqual(ask('claude.ai'),['web']);
  assert.ok(!plain(L.choices('why?',[],[],[],[],{})).some(c=>c.kind==='ask'));
  assert.equal(L.choices('? why',[],[],[],[],{ask:true})[0].question,'why');
});
test('an answer is put together from its events', () => {
  let t={id:'',busy:true,doing:'…',turns:[{question:'q',answer:''}]};
  const say=e=>t=L.heard(t,JSON.stringify(e));
  say({type:'system',subtype:'init',session_id:'s1'});
  say({type:'stream_event',event:{type:'content_block_delta',delta:{type:'text_delta',text:'Hel'}}});
  say({type:'stream_event',event:{type:'content_block_delta',delta:{type:'text_delta',text:'lo'}}});
  assert.equal(t.turns[0].answer,'Hello'); assert.ok(t.busy); assert.equal(t.id,'s1');
  t=L.heard(t,'not json'); say({type:'result',is_error:false,result:'Hello.',session_id:'s1'});
  assert.equal(t.turns[0].answer,'Hello.'); assert.ok(!t.busy);
});
test('the sound of an application is found from its player', () => {
  assert.ok(L.sameApp('Google Chrome','Chrome google-chrome org.mpris.MediaPlayer2.chromium.instance12'));
  assert.ok(L.sameApp('Firefox','Mozilla Firefox firefox'));
  assert.ok(!L.sameApp('Firefox','Chrome google-chrome')); assert.ok(!L.sameApp('Audio stream','Media Player vlc'));
});
test('addresses, hosts and searches', () => {
  assert.equal(L.toUrl('claude.ai'),'https://claude.ai');
  assert.equal(L.toUrl('localhost:3000/x'),'http://localhost:3000/x');
  assert.equal(L.toUrl('192.168.1.1'),'http://192.168.1.1');
  assert.equal(L.toUrl('météo paris'),'https://www.google.com/search?q=m%C3%A9t%C3%A9o%20paris');
  assert.equal(L.toUrl(' '),'chrome://newtab/');
  assert.equal(L.shortUrl('https://www.claude.ai/new?x=1'),'claude.ai');
});
test('Chrome windows are matched by title, elimination and memory', () => {
  const tabs=[tab(1,10,'Mail',true),tab(2,20,'New Tab',true),tab(3,30,'New Tab',true)];
  let clients=[chrome('0xa','Mail',1,0),chrome('0xb','New Tab',2,1),chrome('0xc','New Tab',3,2)];
  assert.deepEqual(plain(L.mapWindows(tabs,clients,{})),{10:'0xa'}); // identical titles stay unknown
  assert.deepEqual(plain(L.mapWindows(tabs,clients,{20:'0xb'})),{10:'0xa',20:'0xb',30:'0xc'});
  clients[0].title='Loading - Google Chrome';
  assert.equal(L.mapWindows(tabs,clients,{10:'0xa',20:'0xb',30:'0xc'})[10],'0xa');
  const two=[tab(1,10,'A',true),tab(2,20,'B',true)];
  assert.deepEqual(plain(L.mapWindows(two,[chrome('0xa','A',1,0),chrome('0xb','B',2,1)],{10:'0xb',20:'0xa'})),{10:'0xa',20:'0xb'});
});
test('things shown together form one block, in the order of the list', () => {
  const tabs=[tab(1,10,'A',true,0),tab(2,10,'B',false,1)];
  const clients=[chrome('0xa','A',1,1,960),foot('0xf',1,0,0),foot('0xe',2,2)];
  const items=L.buildItems(tabs,clients,{10:'0xa'},['t1','t2','w0xe','w0xf']);
  assert.deepEqual(plain(items.map(i=>[i.key,i.block,i.shown,i.active])),[['t1','first',true,false],['w0xf','last',true,true],['t2','',false,false],['w0xe','',false,false]]);
});
test('new rows go last and popups are listed only when identified', () => {
  const tabs=[tab(1,10,'A',true)], main=chrome('0xa','A',1,1), popup=chrome('0xp','Sign in',2,0);
  assert.deepEqual(plain(L.buildItems(tabs,[main,popup],{10:'0xa'},[]).map(i=>i.key)),['t1','w0xp']);
  assert.deepEqual(plain(L.buildItems(tabs,[main,popup],{},[]).map(i=>i.key)),['t1']);
});
test('drag positions', () => {
  assert.deepEqual(plain(L.moved(['a','b','c','d'],'a',3)),['b','c','a','d']);
  assert.deepEqual(plain(L.moved(['a','b','c','d'],'d',0)),['d','a','b','c']);
  const items=[{key:'t1',kind:'tab',windowId:1},{key:'w',kind:'window'},{key:'t2',kind:'tab',windowId:1},{key:'t3',kind:'tab',windowId:2}];
  assert.equal(L.tabIndex(items,['t2','w','t3','t1'],items[0]),1);
});
test('dividers and snapping', () => {
  const main={...foot('0xa',1,0,240),at:[240,0],size:[840,1080]}, up={...foot('0xb',1,1),at:[1080,0],size:[840,540]}, down={...foot('0xc',1,2),at:[1080,540],size:[840,540]};
  assert.deepEqual(plain(L.dividers([main])),[]);
  const two=L.dividers([main,{...up,size:[840,1080]}]);
  assert.deepEqual([two.length,two[0].at,two[0].from,two[0].size],[1,1080,240,1680]);
  const three=L.dividers([down,main,up]);
  assert.deepEqual(plain(three.map(l=>[l.key,l.vertical,l.at])),[['main',true,1080],['0xb',false,540]]);
  assert.deepEqual(L.dividers([{...main,fullscreen:1},up]).length,0);
  assert.deepEqual(plain(L.snap(.34,1680)),{ratio:1/3,label:'1/3'});
  assert.deepEqual(plain(L.snap(.42,1680)),{ratio:.42,label:''});
  assert.equal(L.snap(.01,1680).ratio,.1);
});

test('the open list: usual apps first, Enter does the first row', () => {
  const app = (id,name,generic='') => ({id,name,generic});
  const apps = L.byUse([app('b','Blender'),app('g','Godot'),app('c','Google Chrome'),app('f','Terminal'),app('e','Éditeur de texte')],{g:3,b:1},['c','f']);
  assert.deepEqual(plain(apps.map(a => a.id)),['g','b','c','f','e']);
  const items = [{key:'t1',title:'Godot docs',url:'https://docs.godotengine.org'}];
  const keys = q => plain(L.choices(q,items,apps).map(r => r.key));
  assert.deepEqual(keys(''),['new','ag','ab','ac','af','ae']);
  assert.deepEqual(keys('god'),['ag','web','t1']);
  assert.deepEqual(keys('chrome'),['ac','web']);
  assert.deepEqual(keys('editeur'),['ae','web']);
  assert.deepEqual(keys('claude.ai'),['web']);
  const commands = [{id:'poweroff',text:'Éteindre l’ordinateur',words:'session arreter'}];
  assert.deepEqual(plain(L.choices('eteindre',items,apps,commands).map(r => r.key)),['web','cpoweroff']);
  assert.deepEqual(plain(L.choices('arr',items,apps,commands).map(r => r.key)),['web','cpoweroff']);
  assert.equal(L.choices('claude.ai',[],[])[0].url,'https://claude.ai');
  assert.equal(L.choices('météo paris',[],apps)[0].text,'Search “météo paris”');
});

test('keyboard: next row, moving rows and blocks, sizes', () => {
  const row = (key,view=null) => ({key,view});
  const items = [row('a'),row('b',5),row('c',5),row('d')];
  assert.equal(L.neighbour(items,'d',1).key,'a');
  assert.equal(L.neighbour(items,'a',-1).key,'d');
  assert.equal(L.neighbour(items,'?',1).key,'a');
  assert.equal(L.neighbour([],'a',1),null);
  assert.deepEqual(plain(L.shifted(items,'a',1)),['b','c','a','d']);
  assert.deepEqual(plain(L.shifted(items,'d',-1)),['a','d','b','c']);
  assert.deepEqual(plain(L.shifted(items,'c',-1)),['b','c','a','d']);
  assert.deepEqual(plain(L.shifted(items,'b',1)),['a','d','b','c']);
  assert.deepEqual(plain(L.shifted(items,'a',-1)),['a','b','c','d']);
  assert.equal(L.nextRatio(.5,1),2/3);
  assert.equal(L.nextRatio(.4,-1),1/3);
  assert.equal(L.nextRatio(.25,-1),1/4);
});

test('shortcut help comes from the described binds', () => {
  const bind = (modmask,key,description,keycode=0) => ({modmask,key,keycode,description});
  assert.deepEqual(plain(L.shortcuts([bind(64,'Up','Onglet'),bind(64,'Down','Onglet'),bind(8,'F4',''),bind(65,'Print','Écran'),bind(64,'','Onglet n°',10),bind(64,'','Onglet n°',11),bind(64,'','Onglet n°',12)])),
    [{text:'Onglet',keys:'Super ↑ ↓'},{text:'Écran',keys:'Super Shift PrtSc'},{text:'Onglet n°',keys:'Super 1…3'}]);
});


test('sums are read, everything else stays a search', () => {
  for (const [q,v] of [['12*1.2','14.4'],['2+3*4','14'],['(2+3)*4','20'],['2(3+4)','14'],['200+15%','230'],['200*15%','30'],['1,5 + 1,5','3'],['2^3^2','512'],['-2^2','-4'],['3x4','12'],['0.1+0.2','0.3'],['=8/4','2'],['10-3-2','5'],['50%','0.5']]) assert.equal(L.sum(q),v,q);
  for (const q of ['2024-12-23','23/12/2024','127.0.0.1','06 12 34 56 78','42','abc','1/0','2+','(2+3','-5','c++','','3 4','alert(1)']) assert.equal(L.sum(q),null,q);
  assert.deepEqual(plain(L.choices('12*1.2',[],[],[],[])).map(r => r.kind),['sum','web']);
});
test('projects open first by name, other files come after the search', () => {
  const files=[{name:'vantaos',path:'/h/vantaos',project:true},{name:'my-vanta.txt',path:'/h/my-vanta.txt'}];
  assert.deepEqual(plain(L.choices('vanta',[],[],[],files)).map(r => r.key),['f/h/vantaos','web','f/h/my-vanta.txt']);
  assert.equal(L.choices('vantaos.com',[],[],[],files)[0].kind,'web');
});
test('remembered rows are found again by identity, then by page', () => {
  const t=(key,url) => ({key,kind:'tab',url}), rows=[{key:'t1',kind:'tab',url:'a',home:'x',n:0},{key:'t2',kind:'tab',url:'a',home:'y',n:1},{key:'w1',kind:'window',app:'foot',home:'y',n:2}];
  let r=plain(L.recall(rows,[t('t2','a'),t('t1','a')],{}));
  assert.equal(r.found.t1.home,'x'); assert.equal(r.found.t2.home,'y'); assert.equal(r.left.length,1);
  // After a restart every identity is new.
  r=plain(L.recall(rows,[t('t9','a'),{key:'w7',kind:'window',app:'foot'},t('t5','b')],{}));
  assert.equal(r.found.t9.home,'x'); assert.equal(r.found.w7.home,'y'); assert.equal(r.found.t5,undefined); assert.deepEqual(r.left.map(x => x.key),['t2']);
  // Undoing a close never takes a page that was already there.
  assert.deepEqual(plain(L.recall([rows[0]],[t('t8','a')],{t8:true})).found,{});
});
test('a window that places itself under the bar comes out of it', () => {
  const area={x:711,y:0,w:1209,h:1080};
  assert.equal(L.aside(area,960,[720,100],[738,468]),null);
  assert.deepEqual(plain(L.aside(area,960,[591,253],[738,468])),{x:947,y:253,w:738,h:468});
  assert.deepEqual(plain(L.aside(area,960,[300,40],[500,300])),{x:711,y:40,w:500,h:300});
  assert.deepEqual(plain(L.aside(area,960,[0,0],[1920,1080])),{x:711,y:0,w:1209,h:1080});
  // Over the bar when it was put there, never outside of the screen.
  const all={x:0,y:0,w:1920,h:1080}; assert.equal(L.aside(area,960,[300,40],[500,300],all),null); assert.deepEqual(plain(L.aside(area,960,[-40,900],[500,300],all)),{x:0,y:780,w:500,h:300});
  assert.deepEqual(plain(L.aside(area,960,[1700,40],[500,300])),{x:1420,y:40,w:500,h:300});
});
test('views and their width are remembered', () => {
  const clients=[{...foot('0x1',5,0,240),size:[600,800]},{...foot('0x2',5,1,840),size:[200,800]},{...foot('0x3',6,2,240),size:[800,800],floating:true}];
  const items=L.buildItems([],clients,{},[]), rows=plain(L.snapshot(items,{w0x1:'dev'},clients));
  assert.deepEqual(rows.map(r => [r.key,r.home,r.view,r.ratio]),[['w0x1','dev',5,.75],['w0x2','',5,undefined]]);
  assert.deepEqual(plain(L.joins({a:rows[1],b:rows[0],c:{n:4}})),[{left:'b',right:'a',side:'left'},{holder:'b',side:'left',ratio:.75}]);
});
test('battery warnings come once for each step', () => {
  assert.deepEqual(plain(L.batteryStep(15,true,100)),{warned:15,step:15});
  assert.deepEqual(plain(L.batteryStep(12,true,15)),{warned:15,step:0});
  assert.deepEqual(plain(L.batteryStep(5,true,15)),{warned:5,step:5});
  assert.deepEqual(plain(L.batteryStep(4,true,100)),{warned:5,step:5});
  assert.deepEqual(plain(L.batteryStep(4,false,5)),{warned:100,step:0});
  assert.deepEqual([L.duration(4000),L.duration(300),L.duration(3600),L.duration(0)],['1 h 07','5 min','1 h','']);
  assert.deepEqual([L.batteryState(false,'Charging'),L.batteryState(false,'Not charging'),L.batteryState(true,'Discharging')],['charging','held','battery']);
});
test('floating pages keep their row, their tab and their place', () => {
  const tabs=[tab(1,10,'A',true),tab(2,20,'B',true)], b={...chrome('0xb','B',5,0,500),floating:true,tags:['hover'],size:[600,400]}, a={...chrome('0xa','A',5,1,240),size:[1000,800]};
  const map=plain(L.mapWindows(tabs,[a,b],{})); assert.deepEqual(map,{10:'0xa',20:'0xb'});
  const items=plain(L.buildItems(tabs,[a,b],map,[]));
  assert.deepEqual(items.map(i => [i.key,i.hover,i.shown,i.view]),[['t1',false,true,null],['t2',true,true,null]]);
  // Picture in picture and other dialogs are not pages.
  assert.equal(L.isChrome({...b,tags:[]}),false);
  assert.deepEqual(plain(L.snapshot(items,{},[a,b]))[1].hover,[500,0,600,400]);
  // Put away, then kept in front of another view.
  assert.equal(L.buildItems(tabs,[{...a,focusHistoryID:0},{...b,focusHistoryID:1,workspace:{id:-98,name:'special:hover'}}],map,[])[1].shown,false);
  assert.equal(L.buildItems(tabs,[{...a,focusHistoryID:0},{...b,focusHistoryID:1,workspace:{id:9},pinned:true}],map,[])[1].shown,true);
});
test('a floating page always stays within reach', () => {
  const area={x:240,y:0,w:1296,h:864};
  assert.deepEqual(plain(L.floatBox(area)),{x:564,y:164,w:648,h:536});
  assert.equal(L.floatBox(area,{x:1536,y:900}).y,area.y+area.h-536);
  // Always whole on the screen, smaller when it is larger than that.
  assert.deepEqual(plain(L.keepInside(area,-5000,-50,600,400)),{x:240,y:0,w:600,h:400});
  assert.deepEqual(plain(L.keepInside({x:8,y:28,w:1000,h:700},900,900,5000,400)),{x:8,y:328,w:1000,h:400});
});
test('levels move by steps and reach the lowest value', () => {
  assert.deepEqual([[7,1],[7,-1],[5,-1],[10,1],[10,-1],[1,1],[100,1]].map(([v,by]) => L.stepped(v,by,5)),[10,5,0,15,5,5,105]);
});
test('a pinned row is remembered as pinned', () => {
  assert.equal(plain(L.snapshot([{key:'t1',kind:'tab',url:'a',view:null,locked:true}],{},[]))[0].pin,true);
});
test('a long date loses its last words, never the time', () => {
  const fit = (t,n) => L.shorter(t,n,x => x.length);
  assert.deepEqual([99,20,16,12,3].map(n => fit('13:16:05  Wed 23 Dec',n)),['13:16:05  Wed 23 Dec','13:16:05  Wed 23 Dec','13:16:05  Wed 23','13:16:05','13:16:05']);
  assert.equal(fit('Wed 23 Dec · 1:16 PM',8),'1:16 PM');
});
test('places: empty ones are made, taken and forgotten', () => {
  const keys = plain(L.padded(['a'],2,n => 'gap'+n)); assert.deepEqual(keys,['a','gap1','gap2']);
  // The first goes third and leaves its place empty.
  assert.deepEqual(plain(L.swapped(['a','b','gap2'],'a',2)),['gap2','b','a']);
  assert.deepEqual(plain(L.swapped(['a','b'],'a',1)),['a','b']);
  const rows = plain(L.buildItems([],[chrome('0xa','x',1,0)].map(w => ({...w,class:'foot'})),{},['gap1','w0xa','gap2','gap3']));
  assert.deepEqual(rows.map(i => i.key),['gap1','w0xa','gap2','gap3']);
  assert.deepEqual(plain(L.trailing(rows,'gap2')),['gap3']); assert.deepEqual(plain(L.trailing(rows,'')),['gap2','gap3']);
  assert.deepEqual(plain(L.snapshot(rows,{},[chrome('0xa','x',1,0)])).map(r => r.key),['w0xa']);
});
test('age of a notification', () => { assert.deepEqual([5e3,6e4*7,36e5*3,864e5*2].map(L.ago),['now','7m','3h','2d']) });
test('the field completes from what was visited, then from Google', () => {
  const web = {sites:[['github.com','https://github.com/','GitHub',300],['web.whatsapp.com','https://web.whatsapp.com/','WhatsApp Web',90],['whatwg.org','https://whatwg.org/','WHATWG',2],['rare.net','https://rare.net/','',1]],
    pages:[['https://github.com/codeurdeter/vanta','vanta repository',40,'vanta repository github.com/codeurdeter/vanta']], hints:[{text:'whatsapp web',url:''},{text:'what',url:''}]};
  const go = (q,items) => plain(L.choices(q,items || [],[],[],[],web));
  // Enter goes to the site used most, even when its address starts with "web."
  assert.deepEqual([go('what')[0].url,go('what')[0].rest],['https://web.whatsapp.com/','']);
  assert.deepEqual([go('gi')[0].url,go('gi')[0].rest],['https://github.com/','thub.com']);
  assert.deepEqual(go('what').map(r => r.key),['hhttps://web.whatsapp.com/','web','swhatsapp web']);
  // Open already: go there first.
  assert.equal(go('what',[{key:'t1',kind:'tab',title:'WhatsApp',url:'https://web.whatsapp.com/'}])[0].kind,'open');
  // A whole address, a question and a site seen once stay what was typed.
  assert.equal(go('github.com')[0].key,'web'); assert.equal(go('what is love')[0].key,'web'); assert.equal(go('rare')[0].key,'web');
  assert.equal(go('github.com/cod')[0].rest,'eurdeter/vanta');
  assert.ok(go('vanta repo').some(r => r.url === 'https://github.com/codeurdeter/vanta'));
  assert.deepEqual(plain(L.hints('["wha",["whatsapp","https://web.whatsapp.com/"],[],[],{"google:suggesttype":["QUERY","NAVIGATION"]}]')),[{text:'whatsapp',url:''},{text:'web.whatsapp.com',url:'https://web.whatsapp.com/'}]);
  assert.deepEqual(plain(L.hints('<html>')),[]);
});
test('a floating page is resized from any corner, the opposite one stays', () => {
  const area={x:240,y:0,w:1296,h:864}, g={x:500,y:200,w:600,h:400};
  assert.deepEqual(plain(L.stretched(area,g,'rb',50,20)),{x:500,y:200,w:650,h:420});
  assert.deepEqual(plain(L.stretched(area,g,'lt',50,20)),{x:550,y:220,w:550,h:380});
  assert.deepEqual(plain(L.stretched(area,g,'lb',900,-900)),{x:840,y:200,w:260,h:140});
  assert.equal(L.within({at:[500,200],size:[600,400]},495,300,10),true); assert.equal(L.within({at:[500,200],size:[600,400]},480,300,10),false);
});
test('a page at the bottom of the bar: mapped like the others, remembered, never adopted as a dialog', () => {
  const low={...chrome('0xb','Film',1,1),floating:true,pinned:true,tags:['low'],size:[512,384]}, main={...chrome('0xa','Mail',1,0),size:[1300,860]};
  const tabs=[{id:1,windowId:10,title:'Mail',url:'https://m',paneActive:true,index:0},{id:2,windowId:20,title:'Film',url:'https://f',paneActive:true,index:0}];
  const map=L.mapWindows(tabs,[main,low],{});
  assert.equal(map[20],'0xb'); assert.equal(L.arrivals([main,low]).length,0);
  const items=L.buildItems(tabs,[main,low],map,[]); items.find(i=>i.id===2).low=120;
  assert.equal(items.find(i=>i.id===2).shown,true); assert.equal(items.find(i=>i.id===1).view,null);
  // On the screen whatever the view.
  assert.equal(L.buildItems(tabs,[{...main,workspace:{id:4}},low],map,[]).find(i=>i.id===2).shown,true);
  assert.equal(plain(L.snapshot(items,{},[main,low])).find(r=>r.url==='https://f').low,120);
  // Text follows the width; a game or a player only gets smaller.
  assert.equal(L.bends(low),true); assert.equal(L.bends(foot('0xc',1,2)),true); assert.equal(L.bends({class:'mpv'}),false); assert.equal(L.bends({class:'hearthstone.exe',xwayland:true}),false);
});
test('time of a player, and short lines two by two', () => {
  assert.equal(L.clock(0),'0:00'); assert.equal(L.clock(75.9),'1:15'); assert.equal(L.clock(3725),'1:02:05'); assert.equal(L.clock(NaN),'0:00');
  assert.deepEqual(plain(L.paired(['a','b','LONG','c'],v=>v.length>1)),[['a','b'],['LONG'],['c']]);
});
test('a window without tabs made by our own extension is a page of Chrome, the ones of others are not', () => {
  const w={...chrome('0xb','x',1,0),class:'chrome-abcdef-Default',title:'Film'};
  assert.equal(L.isChrome(w),false); L.setOwn('abcdef'); assert.equal(L.isChrome(w),true); assert.equal(L.isChrome({...w,class:'chrome-other-Default'}),false);
  assert.equal(L.mapWindows([{id:2,windowId:20,title:'Film',paneActive:true}],[w],{})[20],'0xb'); L.setOwn('');
});
test('the whole name of a command comes before a search', () => {
  const actions=[{id:'r',text:'Restart Chrome',words:'relaunch',glyph:''},{id:'s',text:'Sound',words:'volume',glyph:''}];
  assert.deepEqual(L.choices('restart chrome',[],[],actions,[],{}).filter(c=>c.kind==='action').map(c=>c.key),['cr']);
  assert.equal(L.choices('Restart Chrome',[],[],actions,[],{})[0].key,'cr');
  assert.equal(L.choices('restart',[],[],actions,[],{})[0].kind,'web');
});
test('a small map tells where each page is', () => {
  const at=(a,x,y,w,h)=>({...foot(a,5,1,x),at:[x,y],size:[w,h]}), four=[at('0xa',240,0,840,540),at('0xb',240,540,840,540),at('0xc',1080,0,840,540),at('0xd',1080,540,840,540)];
  assert.equal(L.sketch({address:'0xb',view:5},four),'0,0,.2,1= 0.2,0,0.4,0.5 0.2,0.5,0.4,0.5* 0.6,0,0.4,0.5 0.6,0.5,0.4,0.5');
  assert.equal(L.sketch({address:'0xb',view:null},four),''); assert.equal(L.sketch({low:1},four),''); assert.ok(L.sketch({hover:true},four).endsWith('*'));
  const map=plain(L.drawn(L.sketch({address:'0xb',view:5},four),29,13,1));
  // The bar on the left, always as wide, then the pages.
  assert.deepEqual(map.map(m=>[m.bar,m.mine,m.x,m.y,m.w,m.h]),[[true,false,0,0,5,13],[false,false,6,0,11,6],[false,true,6,7,11,6],[false,false,18,0,11,6],[false,false,18,7,11,6]]);
  for (const k in L.shapes) { const d=plain(L.drawn(L.shapes[k],40,25,1)); assert.deepEqual([d[0].bar,d[0].x,d[0].w],[true,0,7]); assert.equal(d.filter(m=>m.mine).length,1); }
  // Two columns from four pages on, one page alone on the left before.
  const cols=l=>{const c=plain(L.columns(l.map((w,i)=>({...w,focusHistoryID:i}))));return [c.left.length,c.right.length,c.change];};
  assert.deepEqual(cols(four),[2,2,0]);
  assert.deepEqual(cols([four[0],four[2],{...four[3],at:[1080,300]},{...four[3],at:[1080,700]}]),[1,3,1]);
  assert.deepEqual(cols([four[0],four[1],four[2]]),[2,1,-1]); assert.deepEqual(cols([four[0]]),[1,0,0]);
  assert.deepEqual(plain(L.dividers(four.map((w,i)=>({...w,focusHistoryID:i})))).map(l=>[l.key,l.vertical,l.at,l.length]),[['main',true,1080,1080],['0xa',false,540,840],['0xc',false,540,840]]);
});
test('what plays is found with its own row', () => {
  const node=(name,binary,pid)=>({name,properties:{'application.name':name,'application.process.binary':binary,'application.process.id':String(pid)}});
  const items=[{key:'t1',kind:'tab',title:'Song A - YouTube',audible:true},{key:'t2',kind:'tab',title:'Mail',audible:false},{key:'t3',kind:'tab',title:'Other',audible:true},{key:'w1',kind:'window',address:'0x1',app:'hearthstone.exe'},{key:'w2',kind:'window',address:'0x2',app:'mpv'}];
  const chromeNode=node('Google Chrome','chrome',9), game=node('Hearthstone.exe','wine64-preloader',3), film=node('mpv','mpv',22), lost=node('Radio','radio',5);
  const web={identity:'Chrome',desktopEntry:'google-chrome',dbusName:'org.mpris.MediaPlayer2.chromium.instance9',trackTitle:'Song A'}, proxy={identity:'Chrome',dbusName:'org.mpris.MediaPlayer2.playerctld'}, music={identity:'Spotify',desktopEntry:'spotify',dbusName:'org.mpris.MediaPlayer2.spotify'};
  const p=L.playing(items,[proxy,web,music],[chromeNode,game,film,lost],[{address:'0x1',pid:2},{address:'0x2',pid:22}]);
  assert.deepEqual(Object.keys(p.rows).sort(),['t1','t3','w1','w2']);
  assert.ok(p.rows.t1.player===web && p.rows.t3.player===null && p.rows.w1.nodes[0]===game && p.rows.w2.nodes[0]===film);
  assert.deepEqual(plain(p.rest.map(r=>r.name)),['Spotify','Radio']);
  assert.equal(L.playing([],[web],[chromeNode],[]).rest.length,0);
});
test('a page asked by a program is found again', () => {
  const at='http://127.0.0.1:9990/?folder=/home/me/my%20work';
  assert.ok(L.samePage(at,'http://127.0.0.1:9990/?tkn=abc&folder=/home/me/my%20work')); assert.ok(L.samePage(at.replace(/\/home/g,'%2Fhome'),at));
  assert.ok(!L.samePage(at,'http://127.0.0.1:9990/?folder=/home/me')); assert.ok(!L.samePage('',''));
  assert.ok(!L.samePage(at,at+'&payload=x'));
});
test('the screen follows the order of the list', () => {
  const at=(a,x,y,w,h,f=1)=>({...foot(a,5,f,x),at:[x,y],size:[w,h]});
  const three=[at('0xa',240,0,840,1080,0),at('0xb',1080,0,840,540),at('0xc',1080,540,840,540)];
  assert.deepEqual(plain(L.exchanges(three,['0xa','0xb','0xc'])),[]); assert.deepEqual(plain(L.exchanges(three,['0xc','0xa','0xb'])),[['0xa','0xc'],['0xb','0xa']]);
  assert.deepEqual(plain(L.exchanges(three,['0xa','0xb'])),[]);
});
test('a video that nobody sees goes behind another page, never into a group', () => {
  const page=(id,windowId,more)=>({key:'t'+id,kind:'tab',id,windowId,view:null,shown:false,paneActive:true,...more}), film={sound:{video:true,playing:true}};
  const of=l=>plain(L.tuckable(l,l));
  assert.deepEqual(of([page(1,10,film),page(2,20,{shown:true})]),{id:1,windowId:20});
  assert.equal(of([page(1,10,{...film,shown:true}),page(2,20)]),null); assert.equal(of([page(1,10,film),page(3,10,{paneActive:false}),page(2,20)]),null);
  assert.equal(of([page(1,10,film),page(2,20,{view:4}),page(3,30,{low:true})]),null); assert.equal(of([page(1,10,{sound:{video:false,playing:true}}),page(2,20)]),null);
});

test('the pages of the bar share its height without ever being drawn over each other', () => {
  const p=(key,want,kind,least=60)=>({key,want,kind,least}), H=(pages,room,rows)=>{ const h=plain(L.heights(pages,room,rows,33)); for(const k in h) h[k]=Math.round(h[k]); return h };
  // Enough room: what each one wants.
  assert.deepEqual(H([p('a',504,'firm'),p('b',200,'loose')],1000,5),{a:504,b:200});
  // An ordinary page gives way first, the video keeps its shape, five lines of the list stay.
  assert.deepEqual(H([p('a',504,'firm'),p('b',400,'loose')],937,9),{a:504,b:268});
  // Two videos: three lines stay, both are smaller.
  assert.deepEqual(H([p('a',504,'firm'),p('b',504,'firm')],937,9),{a:419,b:419});
  // A game that refuses to go under 400 leads, the other one gives the rest.
  assert.deepEqual(H([p('a',400,'firm',400),p('b',504,'firm')],937,9),{a:400,b:438});
  // By hand: kept as they are down to one line of the list.
  assert.deepEqual(H([p('a',500,'hand'),p('b',400,'hand')],937,9),{a:500,b:400});
  // No room at all: smaller than they want rather than outside.
  const all=H([p('a',400,'firm',400),p('b',400,'firm',400)],600,2); assert.ok(all.a+all.b<=600);
});

test('two columns filled from left to right, pages shown together in the same one, what is unfolded under its own row', () => {
  const i=(key,view=null,block='')=>({key,view,block}), none=()=>0, at=Math.round;
  const lay=(items,two,extra=none,page=none)=>plain(L.lines(items,two,480,33,1,at,extra,page)), xy=l=>Object.fromEntries(Object.entries(l.rows).map(([k,r])=>[k,[r.x,r.y,r.w]]));
  assert.deepEqual(xy(lay([i('a'),i('b'),i('c')],false)),{a:[0,0,480],b:[0,33,480],c:[0,66,480]});
  const l=lay([i('a'),i('b'),i('c')],true); assert.deepEqual(xy(l),{a:[0,0,240],b:[240,0,240],c:[0,33,240]}); assert.deepEqual([l.count,l.height],[2,66]);
  assert.deepEqual(xy(lay([i('a')],true)),{a:[0,0,480]});
  // Together: one under the other, in the column with fewer rows; the next ones fill the other column.
  const g=lay([i('a'),i('x',5,'first'),i('y',5,'last'),i('b'),i('c')],true); assert.deepEqual(xy(g),{a:[0,0,240],x:[240,0,240],y:[240,33,240],b:[0,33,240],c:[0,66,240]});
  assert.deepEqual([g.rows.x.down,g.rows.y.down,g.rows.a.cut,g.rows.x.cut],[true,false,true,false]);
  // Unfolded: only what is under it in its column goes down, and nothing changes column.
  const e=lay([i('a'),i('b'),i('c'),i('d')],true,k=>k.key==='b'?50:0); assert.deepEqual(xy(e),{a:[0,0,240],b:[240,0,240],c:[0,33,240],d:[240,83,240]});
  // Two pages of the bar under both titles, a line between them, and nothing empty beside the controls of one.
  const p=lay([i('a'),i('b')],true,k=>k.key==='b'?50:0,()=>200); assert.deepEqual([p.rows.a.page,p.rows.b.page,p.rows.a.fill,p.rows.b.second,p.height],[83,284,50,true,484]);
  const o=lay([i('a'),i('b')],false,none,()=>200); assert.deepEqual([o.rows.a.page,o.rows.b.y,o.rows.b.page,o.height],[33,233,33,466]);
  const u=(l,items,x,y)=>plain(L.under(l,items,480,33,x,y)), abc=[i('a'),i('b'),i('c'),i('d')];
  assert.deepEqual(u(e,abc,300,41.5),{index:1,part:.5}); assert.equal(u(l,abc.slice(0,3),300,40),null); assert.equal(u(e,abc,-40,40).index,2); assert.equal(u(p,[i('a'),i('b')],10,300).index,1);
  // Dropped, a row takes the place under the pointer.
  const land=(items,key,x,y)=>{ const r=L.landing(items,key,480,33,at,none,x,y); return [r.index,r.x,r.y]; };
  assert.deepEqual(land(abc,'a',300,40),[4,240,33]); assert.deepEqual(land(abc,'d',10,5),[0,0,0]); assert.deepEqual(land(abc,'a',10,40),[3,0,33]);
  assert.deepEqual(land([i('a'),i('x',5,'first'),i('y',5,'last'),i('b')],'b',300,10),[1,240,0]);
});

test('one page has a side of the screen, the others share the rest', () => {
  const w=(address,x,y,width,height,n)=>({...foot(address,5,n,x),at:[x,y],size:[width,height]}), a=w('0xa',240,0,1680,540,0), b=w('0xb',240,540,1680,540,1), on={5:true};
  const side=l=>[L.sideOf(l,5),(L.sideHolder(l,5)||{}).address];
  assert.deepEqual(side([a,b]),['up','0xa']); assert.deepEqual(side([a]),['',undefined]); assert.deepEqual(side([{...a,fullscreen:1},b]),['',undefined]);
  assert.deepEqual(side([w('0xa',240,0,840,1080,0),w('0xb',1080,0,840,1080,1)]),['left','0xa']);
  assert.deepEqual(plain(L.dividers([a,b])),[{key:'main',vertical:false,at:540,from:0,size:1080,start:240,length:1680}]);
  const up=[a,w('0xb',240,540,840,540,1),w('0xc',1080,540,840,540,2)], c=plain(L.columns(up)); assert.deepEqual([c.left.length,c.right.length,c.change,c.stacked,c.turn],[1,2,0,true,false]);
  assert.deepEqual(plain(L.dividers(up)).map(l=>[l.key,l.vertical,l.at]),[['main',false,540],['0xb',true,1080]]);
  assert.equal(L.columns(up.concat([w('0xd',1500,540,420,540,3)])).turn,true);
  assert.deepEqual(plain(L.exchanges([a,b],['0xb','0xa'])),[['0xa','0xb']]);
  // The two others: the compositor's first page is the second part, and its share is told the other way round.
  const right=[w('0xa',240,0,840,540,0),w('0xb',240,540,840,540,1),w('0xx',1080,0,840,1080,2)], down=[w('0xa',240,0,840,540,0),w('0xb',1080,0,840,540,1),w('0xx',240,540,1680,540,2)];
  assert.deepEqual(side(right),['right','0xx']); assert.deepEqual(side(down),['down','0xx']);
  assert.deepEqual(plain(L.dividers(right,on)).map(l=>[l.key,l.vertical,l.at,!!l.flip]),[['main',true,1080,true],['0xa',false,540,false]]);
  assert.deepEqual(plain(L.dividers(down,on)).map(l=>[l.key,l.vertical,l.at,!!l.flip]),[['main',false,540,true],['0xa',true,1080,false]]);
  // Not turned, it is what is left of two columns: one page goes back to the right.
  assert.deepEqual([L.columns(right,on).change,L.columns(right).change,L.columns(down,on).change],[0,-1,0]);
});

test('a page takes the side that was drawn', () => {
  const w=(address,x,y,width,height,n)=>({...foot(address,5,n,x),at:[x,y],size:[width,height]}), one=[w('0xa',240,0,1680,1080,0)], give=(l,a,s,t)=>plain(L.giveSide(l,5,a,s,t));
  assert.deepEqual(give(one,'0xx','left'),{way:'left',swaps:[['0xa','0xx']],list:['0xx','0xa']}); assert.deepEqual(give(one,'0xx','right'),{way:'left',swaps:[],list:['0xa','0xx']});
  assert.deepEqual(give(one,'0xx','up').way,'up'); assert.deepEqual(give(one,'0xx','down'),{way:'up',swaps:[],list:['0xa','0xx']});
  // Two pages one above the other keep their order whatever the side of the third one; the list is in the order of the screen.
  const pile=[w('0xa',240,0,1680,540,0),w('0xb',240,540,1680,540,1)], after=(l,a,s)=>{const g=give(l,a,s),n=l.map(c=>c.address).concat(a);if(g.masters)n.splice(1,0,n.pop());for(const [x,y] of g.swaps){const i=n.indexOf(x),j=n.indexOf(y);[n[i],n[j]]=[n[j],n[i]]}return [g.way,n.join(),g.list.join()]};
  assert.deepEqual(['left','right','up','down'].map(s=>after(pile,'0xx',s)),[['left','0xx,0xa,0xb','0xx,0xa,0xb'],['right','0xx,0xa,0xb','0xa,0xx,0xb'],['up','0xx,0xa,0xb','0xx,0xa,0xb'],['down','0xx,0xa,0xb','0xa,0xb,0xx']]);
  // The fourth one: two by two at once. The compositor fills the first column, then the second; the list reads line by line.
  const three=[w('0xa',240,0,840,1080,0),w('0xb',1080,0,840,540,1),w('0xc',1080,540,840,540,2)], four=[w('0xa',240,0,840,540,0),w('0xb',240,540,840,540,1),w('0xc',1080,0,840,540,2),w('0xx',1080,540,840,540,3)];
  assert.deepEqual([after(three,'0xx','left'),give(three,'0xx','left').masters],[['left','0xx,0xb,0xa,0xc','0xx,0xa,0xb,0xc'],1]);
  assert.deepEqual([after(three,'0xx','right'),give(three,'0xx','right').masters],[['left','0xa,0xb,0xx,0xc','0xa,0xx,0xb,0xc'],1]);
  assert.equal(give(four,'0xx','left').masters,0); assert.equal(give(four,'0xx','left').list.join(),'0xx,0xa,0xc,0xb');
  assert.deepEqual(plain(L.gathered(['p','a','b','q','x'],['x','a','b'],'x')),['p','x','a','b','q']); assert.deepEqual(plain(L.gathered(['x','p','a'],['a','x'],'x')),['p','a','x']);
  // What is drawn is what happens: as many parts, one of them its own, the bar first.
  assert.equal(L.sided('left',2),'0,0,.2,1= 0.2,0,0.4,1* 0.6,0,0.4,1'); assert.equal(L.sided('right',3),'0,0,.2,1= 0.6,0,0.4,1* 0.2,0,0.4,0.5 0.2,0.5,0.4,0.5');
  assert.equal(L.sided('down',2),'0,0,.2,1= 0.2,0.5,0.8,0.5* 0.2,0,0.8,0.5'); assert.equal(L.sided('right',4).split(' ').filter(p=>p.endsWith('*')).join(),'0.6,0,0.4,0.5*');
});

test('the way of pages shown together comes back after a restart', () => {
  const w=(address,x,y,width,height,n)=>({...foot(address,5,n,x),at:[x,y],size:[width,height]});
  const kept=l=>{const r=plain(L.snapshot(L.buildItems([],l,{},[]),{},l));return [r,plain(L.joins(Object.fromEntries(r.map(o=>[o.key,o]))))]};
  const [up,again]=kept([w('0xa',240,0,1680,810,0),w('0xb',240,810,1680,270,1)]); assert.deepEqual(up.map(r=>[r.side,r.ratio]),[['up',.75],['up',undefined]]);
  assert.deepEqual(again,[{left:'w0xa',right:'w0xb',side:'up'},{holder:'w0xa',side:'up',ratio:.75}]);
  const [,right]=kept([w('0xa',240,0,630,540,0),w('0xx',870,0,1050,1080,2),w('0xb',240,540,630,540,1)]); assert.deepEqual(right[2],{holder:'w0xx',side:'right',ratio:.375});
  // Written by an earlier version.
  assert.equal(plain(L.joins({a:{view:3,n:0,stack:true,ratio:.5},b:{view:3,n:1,stack:true}}))[1].side,'up');
});

test('a line that is held follows the ones it touches', () => {
  const main={key:'main',vertical:true,at:1080,from:240,size:1680,start:0,length:1080}, side={key:'a',vertical:false,at:540,from:0,size:1080,start:1080,length:840};
  assert.deepEqual(plain(L.guides([{line:main,ratio:.75,label:'3/4'},{line:side,ratio:.25,label:''}],null)),[{vertical:true,at:1500,start:0,length:1080,label:'3/4'},{vertical:false,at:270,start:1500,length:420,label:''}]);
  assert.deepEqual(plain(L.guides([{line:{...side,start:240,length:840},ratio:.5,label:''}],{was:240,now:400})),[{vertical:false,at:540,start:400,length:680,label:''}]);
  // The line beside keeps its share of what the bar leaves: half of 240..1920 is at 1080, half of 400..1920 at 1160.
  assert.deepEqual(plain(L.guides([{line:{...side,start:240,length:840},ratio:.5,label:''}],{was:240,now:400},[main]))[0].length,760);
});

test('the page beside this one, or above and under it', () => {
  const w=(address,x,y,width,height)=>({...foot(address,5,0,x),at:[x,y],size:[width,height]}), n=(l,a,by)=>(L.sideways(l,a,by)||{}).address;
  const side=[w('0xa',240,0,840,1080),w('0xb',1080,0,840,400),w('0xc',1080,400,840,680)];
  assert.deepEqual([n(side,'0xb',-1),n(side,'0xc',-1),n(side,'0xa',1),n(side,'0xa',-1),n(side,'0xc',1)],['0xa','0xa','0xc',undefined,undefined]);
  const pile=[w('0xa',240,0,1680,540),w('0xb',240,540,840,540),w('0xc',1080,540,840,540)];
  assert.deepEqual([n(pile,'0xb',-1),n(pile,'0xc',-1),n(pile,'0xa',1),n(pile,'0xb',1)],['0xa','0xb','0xb','0xc']);
});

test('the pages of the bar are a stack of rows with one page under them', () => {
  const i=(key,view=null)=>({key,view}), at=Math.round, none=()=>0, of=(items,two,tall,extra=none)=>plain(L.stack(items,two,480,33,1,at,extra,tall,5));
  const one=of([i('a'),i('b')],false,300); assert.deepEqual([one.rows.a.y,one.rows.b.y,one.page,one.tall,one.height],[5,38,71,300,371]);
  // Two columns: the last one alone on its line takes all of it.
  const three=of([i('a'),i('b'),i('c')],true,300); assert.deepEqual([three.rows.c.x,three.rows.c.y,three.rows.c.w,three.rows.a.w,three.page],[0,38,480,240,71]);
  const four=of([i('a'),i('b'),i('c'),i('d')],true,0); assert.deepEqual([four.rows.d.w,four.height],[240,71]);
  assert.equal(of([i('a')],true,200).rows.a.w,480); assert.equal(of([],true,200).height,0);
  // What a row unfolds stays under it.
  assert.equal(of([i('a'),i('b')],false,100,i=>i.key==='a'?40:0).rows.b.y,78);
});

test('lines that meet are pulled together', () => {
  const v=(key,at,start,length)=>({key,vertical:true,at,start,length}), h=(key,at,start,length)=>({key,vertical:false,at,start,length}), of=(...l)=>plain(L.crossings(l,10));
  // Four pages: the two lines across meet the one down at the same place, or a little apart.
  assert.deepEqual(of(v('main',1080,0,1080),h('l',540,240,840),h('r',540,1080,840)),[{x:1080,y:540,keys:['main','l','r']}]);
  assert.deepEqual(of(v('main',1080,0,1080),h('l',300,240,840),h('r',700,1080,840)).map(c=>c.keys),[['main','l'],['main','r']]);
  // The edge of the bar meets the line above its stack, and that of the pages beside it.
  assert.deepEqual(of(v('bar',480,0,1080),v('main',1080,0,1080),h('l',544,480,600),h('stack',540,0,479)).map(c=>c.keys),[['bar','l','stack'],['main','l']]);
  assert.deepEqual(of(v('bar',240,0,1080),v('main',1080,0,1080)),[]);
});
