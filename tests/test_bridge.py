import hashlib
import json
import os
import pathlib
import struct
import subprocess
import sys
import tempfile
import time
import unittest
import urllib.error
import urllib.request
import zipfile
import io
import xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parents[1]


def varint(data, i):
    n = shift = 0
    while True:
        b = data[i]; i += 1
        n |= (b & 127) << shift
        if b < 128:
            return n, i
        shift += 7


def fields(data):
    result = {}
    i = 0
    while i < len(data):
        tag, i = varint(data, i)
        assert tag & 7 == 2
        n, i = varint(data, i)
        result[tag >> 3] = data[i:i+n]; i += n
    return result


class BridgeTest(unittest.TestCase):
    def test_build_and_http(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = pathlib.Path(tmp)
            src = ROOT / 'extension'
            subprocess.run([sys.executable, str(ROOT/'tools/build_crx.py'), str(src), str(out)], check=True)
            eid = (out / 'extension-id').read_text().strip()
            crx = (out / 'ext' / eid / 'extension.crx').read_bytes()
            self.assertEqual(crx[:4], b'Cr24')
            version, n = struct.unpack('<II', crx[4:12])
            self.assertEqual(version, 3)
            header = fields(crx[12:12+n]); proof = fields(header[2]); signed = header[10000]
            public = proof[1]; rawid = hashlib.sha256(public).digest()[:16]
            self.assertEqual(fields(signed)[1], rawid)
            self.assertEqual(eid, ''.join(chr(97+int(x,16)) for x in rawid.hex()))
            archive = crx[12+n:]
            with zipfile.ZipFile(io.BytesIO(archive)) as z:
                self.assertEqual(z.testzip(), None)
                self.assertEqual(set(z.namelist()), {'manifest.json','worker.js'})
            (out/'public.der').write_bytes(public); (out/'sig').write_bytes(proof[2])
            subprocess.run(['openssl','pkey','-pubin','-inform','DER','-in',str(out/'public.der'),'-out',str(out/'public.pem')], check=True)
            payload = b'CRX3 SignedData\x00' + struct.pack('<I', len(signed)) + signed + archive
            subprocess.run(['openssl','dgst','-sha256','-verify',str(out/'public.pem'),'-signature',str(out/'sig')],input=payload,check=True)
            policy = json.loads((out/'policy.json').read_text())
            self.assertEqual(policy['ExtensionSettings'][eid]['installation_mode'],'force_installed')
            self.assertEqual(set(policy),{'ExtensionSettings'})
            ET.parse(out/'ext'/eid/'update.xml')
            rust=ROOT/'service/target/release/vanta-service'
            self.assertTrue(rust.exists(),'build it first: cargo build --release in service/')
            self.talk(out, eid, crx, [str(rust)])

    def talk(self, out, eid, crx, command):
        env=dict(os.environ,VANTA_BRIDGE_ROOT=str(out),VANTA_UI_TOKEN='test-ui-token',VANTA_SETTINGS_PATH=str(out/'settings.json')); env.pop('DISPLAY',None)
        base='http://127.0.0.1:9999'
        served=subprocess.Popen(command,env=env,stdin=subprocess.PIPE,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        try:
            for _ in range(100):
                try: urllib.request.urlopen(base+'/health',timeout=3).close(); break
                except OSError: time.sleep(.05)
            def get(path):
                with urllib.request.urlopen(base+path, timeout=3) as r: return r.read()
            def post(path, data, authorized=True, browser=''):
                headers={'Content-Type':'application/json','Origin':'chrome-extension://'+eid,'X-Vanta-Bridge':eid,'X-Vanta-Browser':browser} if authorized else {}
                req=urllib.request.Request(base+path, data=json.dumps(data).encode(),headers=headers)
                with urllib.request.urlopen(req,timeout=3) as r:return json.load(r)
            def ui(path, data=None):
                req=urllib.request.Request(base+path,data=None if data is None else json.dumps(data).encode(),headers={'X-Vanta-UI':'test-ui-token','Content-Type':'application/json'})
                with urllib.request.urlopen(req,timeout=3) as r: return json.load(r)
            def refused(code, call):
                with self.assertRaises(urllib.error.HTTPError) as err: call()
                self.assertEqual(err.exception.code,code)
            self.assertEqual(json.loads(get('/health')),{'ready':True})
            self.assertEqual(get(f'/ext/{eid}/extension.crx'),crx)
            refused(404,lambda:get('/ext/other/extension.crx'))
            refused(403,lambda:post('/state',[],False))
            self.assertEqual(post('/poll',{})['needState'],True)
            post('/state',[{'id':42,'active':True}])
            self.assertEqual(ui('/ui/state'),{'tabs':[{'id':42,'active':True}],'popups':[],'online':True})
            # A second browser does not take the place of the first one.
            refused(409,lambda:post('/state',[{'id':1}],browser='other'))
            for path, data in [('/ui/state', None), ('/ui/command', b'{"op":"reload"}')]:
                refused(403,lambda:urllib.request.urlopen(urllib.request.Request(base+path, data=data),timeout=3))
            refused(403,lambda:urllib.request.urlopen(urllib.request.Request(base+'/health',headers={'Host':'evil.example'}),timeout=3))
            post('/state',[{'id':42},{'id':7,'title':'Sign in','popup':True}])
            self.assertEqual([[t['id'] for t in ui('/ui/state')[k]] for k in ('tabs','popups')],[[42],[7]])
            for order in [{'op':'activate_tab','id':42,'quick':True},{'op':'go_back'},{'op':'sound','id':7,'volume':40},{'op':'sound','id':7,'play':False},{'op':'sound','id':7,'time':12.5},{'op':'sound','id':7,'step':-1},{'op':'create_tab','url':'https://a.b/?q=1','quiet':True},{'op':'move_tab','id':7,'index':0}]:
                self.assertEqual(ui('/ui/command',order),{})
                self.assertEqual(post('/poll',{})['commands'],[order])
            for wrong in [{'op':'sound','id':7,'volume':400},{'op':'sound','id':7,'mute':1},{'op':'sound','id':7,'play':1},{'op':'sound','id':7,'time':-4},{'op':'sound','id':7,'time':'1'},{'op':'sound','id':7,'step':3},{'op':'bad'},{'op':'close_tab'},{'op':'create_tab','url':'file:///etc/passwd'},{'op':'move_tab','id':7,'index':-1},{'op':'set_bar','width':'wide'}]:
                refused(400,lambda:ui('/ui/command',wrong))
            since=ui('/ui/events?since=-1')
            self.assertEqual((since['extension'],since['online'],since['settings']['compact']),(eid,True,False))
            ui('/ui/command',{'op':'set_bar','width':333})
            self.assertEqual(ui(f"/ui/events?since={since['revision']}")['settings']['width'],333)
            self.assertEqual(json.loads((out/'settings.json').read_text())['width'],333)
        finally:
            served.kill(); served.wait(); served.stdin.close()

if __name__ == '__main__': unittest.main()
