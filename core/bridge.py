"""Loopback-only bridge; browser writes require the exact extension Origin."""
import collections, json, pathlib, threading, time, hmac, os, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit, parse_qs
from core import Settings, web_url

class Bridge:
    def __init__(self, root, ui_token=None, settings_path=None):
        self.ui_token=ui_token
        self.root=pathlib.Path(root); self.eid=(self.root/'extension-id').read_text().strip()
        self.settings=Settings(settings_path); self.revision=0
        # The compositor hides Chrome's own tab strip through client-only fullscreen.
        self.keep_fullscreen=os.environ.get('VANTA_KEEP_FULLSCREEN')=='1'
        self.browser=None
        self.tabs=[]; self.last=0; self.initialized=False; self.cv=threading.Condition(); self.commands=collections.deque(maxlen=64)
    def queue(self, op, **args):
        with self.cv:
            self.commands.append((time.monotonic(),dict(op=op,**args))); self.cv.notify_all()
    def snapshot(self):
        with self.cv: return list(self.tabs), time.monotonic()-self.last<20
    def start(self):
        bridge=self
        class Handler(BaseHTTPRequestHandler):
            # Each answer leaves in one packet. One request per connection on purpose: with reused
            # connections, the unread body of a refused request could pass for the next request.
            wbufsize=-1; disable_nagle_algorithm=True
            def log_message(self,*args): pass
            def reply(self,status,data=b'',mime='application/json'):
                self.send_response(status); self.send_header('Content-Type',mime); self.send_header('Content-Length',str(len(data))); self.send_header('Cache-Control','no-store'); self.end_headers(); self.wfile.write(data); self.wfile.flush()
            def valid_host(self): return self.headers.get('Host')=='127.0.0.1:9999'
            def ui_authorized(self):
                return bool(bridge.ui_token) and hmac.compare_digest(self.headers.get("X-Vanta-UI", ""), bridge.ui_token)
            def do_GET(self):
                path=urlsplit(self.path).path
                if not self.valid_host(): return self.reply(403)
                if path in ('/ui/state','/ui/events'):
                    if not self.ui_authorized(): return self.reply(403)
                    with bridge.cv:
                        if path=='/ui/events':
                            try: since=int(parse_qs(urlsplit(self.path).query).get('since',['-1'])[0])
                            except ValueError: return self.reply(400)
                            bridge.cv.wait_for(lambda:bridge.revision!=since,timeout=10)
                        tabs,online=bridge.snapshot()
                        result=dict(tabs=[t for t in tabs if not t.get('popup')],popups=[t for t in tabs if t.get('popup')],online=online)
                        if path=='/ui/events': result.update(revision=bridge.revision,settings=bridge.settings.data,extension=bridge.eid)
                        data=json.dumps(result).encode()
                    return self.reply(200,data)
                if path=='/health': return self.reply(200,b'{"ready":true}')
                for name,mime in [('update.xml','text/xml'),('extension.crx','application/x-chrome-extension')]:
                    if path==f'/ext/{bridge.eid}/{name}': return self.reply(200,(bridge.root/'ext'/bridge.eid/name).read_bytes(),mime)
                self.reply(404)
            def do_POST(self):
                if self.path=='/ui/command':
                    if not self.valid_host() or not self.ui_authorized(): return self.reply(403)
                    try:
                        n=int(self.headers.get('Content-Length','0'))
                        if not 0<n<=65536: return self.reply(413)
                        body=json.loads(self.rfile.read(n))
                        op=body.pop('op')
                        if op in {'pin_tab','unpin','rename_pin','reorder_pin','set_bar','pin_icon','count_app','set_clock','set_spaces','save_workspace','delete_workspace'}:
                            with bridge.cv:
                                bridge.settings.apply(op,body,[t for t in bridge.tabs if not t.get('popup')])
                                bridge.revision+=1; bridge.cv.notify_all()
                            return self.reply(200,b'{}')
                        if op=='restore_workspace':
                            with bridge.cv:
                                workspace=next((w for w in bridge.settings.data['workspaces'] if w['name']==body.get('name')),None)
                                if not workspace: return self.reply(400)
                                body={'panes':workspace['panes']}
                            bridge.queue(op,**body)
                            return self.reply(200,b'{}')
                        if op not in {'activate_tab','close_tab','create_tab','navigate_active','go_back','go_forward','reload','focus_or_open_pinned','focus_browser','new_pane','split_tab','merge_panes','duplicate_tab','mute_tab','discard_tab','undo_close','open_pin','pin_native','move_tab','sound'}: return self.reply(400)
                        if op in {'sound','activate_tab','close_tab','split_tab','duplicate_tab','mute_tab','discard_tab','pin_native','move_tab'} and type(body.get('id')) is not int: return self.reply(400)
                        if op=='sound' and not (body.get('volume') is None or type(body['volume']) is int and 0<=body['volume']<=100) or type(body.get('mute',True)) is not bool: return self.reply(400)
                        if op=='move_tab' and (type(body.get('index')) is not int or body['index']<0): return self.reply(400)
                        if 'windowId' in body and type(body['windowId']) is not int: return self.reply(400)
                        if 'url' in body and not (web_url(body['url']) or (isinstance(body['url'],str) and body['url'].startswith('chrome://'))): return self.reply(400)
                        if op=='merge_panes' and 'windowIds' in body and (not isinstance(body['windowIds'],list) or not all(type(x) is int for x in body['windowIds'])): return self.reply(400)
                        bridge.queue(op,**body)
                    except (ValueError,TypeError,KeyError,AttributeError): return self.reply(400)
                    except OSError: return self.reply(500)
                    return self.reply(200,b'{}')
                if not self.valid_host() or self.headers.get('Origin')!='chrome-extension://'+bridge.eid or self.headers.get('X-Vanta-Bridge')!=bridge.eid: return self.reply(403)
                # The first browser stays the one of the sidebar as long as it answers.
                who=self.headers.get('X-Vanta-Browser','')[:64]
                with bridge.cv:
                    if who!=bridge.browser and bridge.last and time.monotonic()-bridge.last<12: return self.reply(409)
                    bridge.browser=who
                try:
                    n=int(self.headers.get('Content-Length','0'))
                    if not 0<n<=2_000_000: return self.reply(413)
                    body=json.loads(self.rfile.read(n))
                except (ValueError,TypeError): return self.reply(400)
                if self.path=='/state' and isinstance(body,list):
                    tabs=[t for t in body if isinstance(t,dict) and isinstance(t.get('id'),int)]
                    with bridge.cv:
                        changed=bridge.tabs!=tabs or time.monotonic()-bridge.last>=20
                        bridge.tabs=tabs; bridge.last=time.monotonic(); bridge.initialized=True
                        if changed: bridge.revision+=1; bridge.cv.notify_all()
                    return self.reply(200,b'{}')
                if self.path=='/poll':
                    with bridge.cv:
                        # A new bridge asks for the tabs at once instead of after a full wait.
                        bridge.cv.wait_for(lambda:bool(bridge.commands),timeout=10 if bridge.initialized else .2)
                        needState=not bridge.initialized
                        if not needState:
                            was_offline=time.monotonic()-bridge.last>=20
                            bridge.last=time.monotonic()
                            if was_offline: bridge.revision+=1;bridge.cv.notify_all()
                        cmds=[c for t,c in bridge.commands if time.monotonic()-t<15]; bridge.commands.clear()
                    return self.reply(200,json.dumps({'commands':cmds,'needState':needState,'keepFullscreen':bridge.keep_fullscreen}).encode())
                self.reply(404)
        self.server=ThreadingHTTPServer(('127.0.0.1',9999),Handler)
        self.server.daemon_threads=True
        threading.Thread(target=self.server.serve_forever,daemon=True).start()

if __name__ == "__main__":
    bridge = Bridge(os.environ["VANTA_BRIDGE_ROOT"], os.environ["VANTA_UI_TOKEN"], os.environ.get("VANTA_SETTINGS_PATH") or pathlib.Path(os.environ.get("XDG_CONFIG_HOME",pathlib.Path.home()/".config"))/"vanta"/"settings.json")
    # Never outlive the sidebar: a leftover bridge would keep the port with an outdated token.
    if sys.platform=='linux':
        import ctypes, signal
        ctypes.CDLL(None).prctl(1,signal.SIGTERM)  # PR_SET_PDEATHSIG
    for attempt in range(50):
        try: bridge.start(); break
        except OSError:
            if attempt==49: raise
            time.sleep(.1)  # The previous bridge is still closing.
    threading.Event().wait()
