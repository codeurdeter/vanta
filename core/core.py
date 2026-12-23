"""Local persistent settings shared by Linux and Windows. No browsing history or tokens."""
import json, os, pathlib, re, tempfile, uuid
from urllib.parse import urlsplit

def web_url(url):
    if not isinstance(url,str) or len(url)>8192: return False
    try:
        u=urlsplit(url)
        return u.scheme in ('http','https') and bool(u.hostname) and not u.username and not u.password
    except ValueError: return False

def app_id(value):
    return isinstance(value,str) and re.fullmatch(r'[\w.+-]{1,200}',value) is not None

def icon(value):
    return isinstance(value,str) and re.fullmatch(r'data:image/(png|jpeg|webp|gif|x-icon|vnd\.microsoft\.icon);base64,[A-Za-z0-9+/=]{1,24000}',value) is not None

def clock(value):
    return isinstance(value,dict) and isinstance(value.get('format'),str) and 0<len(value['format'])<=80 and isinstance(value.get('names'),list) and len(value['names']) in (0,7) and all(isinstance(n,str) and 0<len(n)<=24 for n in value['names'])

def spaces(value):
    """Named groups of pages: none, or at least two with different identities."""
    return isinstance(value,list) and len(value)!=1 and len(value)<=12 and all(isinstance(s,dict) and isinstance(s.get('id'),str) and re.fullmatch(r'[a-z0-9]{1,32}',s['id']) and isinstance(s.get('name'),str) and 0<len(s['name'])<=24 for s in value) and len({s['id'] for s in value})==len(value)

class Settings:
    def __init__(self,path):
        self.path=pathlib.Path(path) if path else None
        self.data={'pins':[], 'width':240, 'compact':False, 'workspaces':[], 'used':{}, 'spaces':[]}
        if self.path:
            try:
                raw=json.loads(self.path.read_text(encoding='utf-8'))
                if isinstance(raw,dict):
                    self.data['pins']=[p for p in raw.get('pins',[]) if isinstance(p,dict) and isinstance(p.get('id'),str) and isinstance(p.get('name'),str) and web_url(p.get('url'))][:256] if isinstance(raw.get('pins'),list) else []
                    self.data['workspaces']=[w for w in raw.get('workspaces',[]) if isinstance(w,dict) and isinstance(w.get('name'),str) and isinstance(w.get('panes'),list) and all(isinstance(p,list) and all(web_url(u) for u in p) for p in w['panes'])][:64] if isinstance(raw.get('workspaces'),list) else []
                    if type(raw.get('width')) is int: self.data['width']=max(180,min(8000,raw['width']))
                    self.data['compact']=raw.get('compact') is True
                    if clock(raw.get('clock')): self.data['clock']={k:raw['clock'][k] for k in ('format','names')}
                    if spaces(raw.get('spaces')): self.data['spaces']=[{k:x[k] for k in ('id','name')} for x in raw['spaces']]
                    if isinstance(raw.get('used'),dict): self.data['used']={k:n for k,n in raw['used'].items() if app_id(k) and type(n) is int and n>0}
            except (OSError,ValueError): pass

    def save(self):
        if not self.path: return
        self.path.parent.mkdir(parents=True,exist_ok=True)
        fd,name=tempfile.mkstemp(dir=self.path.parent)
        try:
            with os.fdopen(fd,'w',encoding='utf-8') as f: json.dump(self.data,f,ensure_ascii=False)
            os.replace(name,self.path)
        finally:
            if os.path.exists(name): os.unlink(name)

    def apply(self,op,body,tabs):
        pins=self.data['pins']
        if op=='pin_tab':
            t=next((x for x in tabs if x.get('id')==body.get('id')),None)
            if not t or not web_url(t.get('url')): raise ValueError('Web page required')
            if len(pins)>=256: raise ValueError('Too many pins')
            if not any(p['url']==t['url'] for p in pins):
                pins.append({'id':uuid.uuid4().hex,'url':t['url'],'name':str(t.get('title') or t['url'])[:120]})
        elif op=='pin_icon':
            if not icon(body.get('icon')): raise ValueError('Invalid icon')
            for p in pins:
                if p['id']==body.get('pinId'): p['icon']=body['icon']
        elif op=='unpin':
            self.data['pins']=[p for p in pins if p['id']!=body.get('pinId')]
        elif op=='rename_pin':
            name=body.get('name')
            if not isinstance(name,str) or not name.strip(): raise ValueError('Name required')
            for p in pins:
                if p['id']==body.get('pinId'): p['name']=name.strip()[:120]
        elif op=='reorder_pin':
            idx=next((i for i,p in enumerate(pins) if p['id']==body.get('pinId')),None)
            target=body.get('index')
            if idx is None or not isinstance(target,int): raise ValueError('Invalid pin position')
            pins.insert(max(0,min(target,len(pins)-1)),pins.pop(idx))
        elif op=='set_bar':
            if 'width' in body:
                w=body['width']
                if type(w) is not int: raise ValueError('Invalid width')
                self.data['width']=max(180,min(8000,w))
            if 'compact' in body: self.data['compact']=bool(body['compact'])
        elif op=='count_app':
            # Only a number of openings per application, to list the usual ones first.
            if not app_id(body.get('id')): raise ValueError('Invalid application')
            used=self.data['used']; used[body['id']]=used.get(body['id'],0)+1
            if len(used)>200: del used[min(used,key=used.get)]
        elif op=='set_clock':
            if not clock(body): raise ValueError('Invalid date format')
            self.data['clock']={k:body[k] for k in ('format','names')}
        elif op=='set_spaces':
            if not spaces(body.get('spaces')): raise ValueError('Invalid spaces')
            self.data['spaces']=[{k:x[k] for k in ('id','name')} for x in body['spaces']]
        elif op=='save_workspace':
            name=body.get('name')
            if not isinstance(name,str) or not name.strip(): raise ValueError('Name required')
            groups={}
            for t in tabs:
                if web_url(t.get('url')): groups.setdefault(t.get('windowId'),[]).append(t['url'])
            if not groups: raise ValueError('No web pages')
            self.data['workspaces']=[w for w in self.data['workspaces'] if w['name']!=name.strip()[:80]]
            if len(self.data['workspaces'])>=64: raise ValueError('Too many saved groups')
            self.data['workspaces'].append({'name':name.strip()[:80],'panes':[p[:128] for p in list(groups.values())[:16]]})
        elif op=='delete_workspace':
            self.data['workspaces']=[w for w in self.data['workspaces'] if w['name']!=body.get('name')]
        else: raise ValueError('Unknown settings operation')
        self.save()
