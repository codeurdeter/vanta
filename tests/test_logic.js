const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs'), vm = require('node:vm'), path = require('node:path');
const L = {};
vm.runInNewContext(fs.readFileSync(path.join(__dirname,'../linux/logic.js'),'utf8').replace('.pragma library',''),L);
const plain = v => JSON.parse(JSON.stringify(v));
const chrome = (address,title,ws,focus,x=0) => ({address,class:'google-chrome',title:title+' - Google Chrome',workspace:{id:ws},focusHistoryID:focus,at:[x,0],floating:false,mapped:true});
const foot = (address,ws,focus,x=0) => ({address,class:'foot',title:'shell',workspace:{id:ws},focusHistoryID:focus,at:[x,0],floating:false,mapped:true});
const tab = (id,windowId,title,paneActive,index=0) => ({id,windowId,title,paneActive,index,url:'https://example.com/'+id});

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
test('things shown together form one block, left to right', () => {
  const tabs=[tab(1,10,'A',true,0),tab(2,10,'B',false,1)];
  const clients=[chrome('0xa','A',1,1,960),foot('0xf',1,0,0),foot('0xe',2,2)];
  const items=L.buildItems(tabs,[],clients,{10:'0xa'},['t1','t2','w0xe','w0xf']);
  assert.deepEqual(plain(items.map(i=>[i.key,i.block,i.shown,i.active])),[['w0xf','first',true,true],['t1','last',true,false],['t2','',false,false],['w0xe','',false,false]]);
});
test('new rows go last and popups are listed only when identified', () => {
  const tabs=[tab(1,10,'A',true)], main=chrome('0xa','A',1,1), popup=chrome('0xp','Sign in',2,0);
  assert.deepEqual(plain(L.buildItems(tabs,[],[main,popup],{10:'0xa'},[]).map(i=>i.key)),['t1','w0xp']);
  assert.deepEqual(plain(L.buildItems(tabs,[],[main,popup],{},[]).map(i=>i.key)),['t1']);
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


test('a pin stays with its tab wherever the tab goes', () => {
  const pin = (id,url) => ({id,url,name:id}), page = (id,url) => ({id,url});
  const pins = [pin('d','https://discord.com/channels/1'),pin('w','https://web.whatsapp.com/')];
  let links = plain(L.linkPins(pins,[page(1,'https://discord.com/channels/1'),page(2,'https://claude.ai')],{},false));
  assert.deepEqual(links,{d:1,w:null});
  // moving inside the page keeps the link, and another page of the same site is not taken
  links = plain(L.linkPins(pins,[page(1,'https://discord.com/channels/9'),page(3,'https://web.whatsapp.com/x')],links,false));
  assert.deepEqual(links,{d:1,w:null});
  // a redirected page opened from its pin
  links = plain(L.linkPins(pins,[page(1,'https://discord.com/a'),page(4,'https://web.whatsapp.com/login')],links,false,{pin:'w',tab:4}));
  assert.deepEqual(links,{d:1,w:4});
  // closed: the pin sleeps
  links = plain(L.linkPins(pins,[page(1,'https://discord.com/a')],links,false));
  assert.deepEqual(links,{d:1,w:null});
  // restart: same site, each tab used once
  assert.deepEqual(plain(L.linkPins([...pins,pin('e','https://discord.com/z')],[page(8,'https://discord.com/q'),page(9,'https://web.whatsapp.com/y')],{},true)),{d:8,w:9,e:null});
  // pinning one of two identical pages
  assert.deepEqual(plain(L.linkPins([pins[0]],[page(1,pins[0].url),page(5,pins[0].url)],{},false,{tab:5})),{d:5});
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
test('views and their width are remembered', () => {
  const clients=[{...foot('0x1',5,0,240),size:[600,800]},{...foot('0x2',5,1,840),size:[200,800]},{...foot('0x3',6,2,240),size:[800,800],floating:true}];
  const items=L.buildItems([],[],clients,{},[]), rows=plain(L.snapshot(items,{w0x1:'dev'},clients));
  assert.deepEqual(rows.map(r => [r.key,r.home,r.view,r.ratio]),[['w0x1','dev',5,.75],['w0x2','',5,undefined]]);
  assert.deepEqual(plain(L.joins({a:rows[1],b:rows[0],c:{n:4}})),[{left:'b',right:'a',ratio:.75}]);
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
