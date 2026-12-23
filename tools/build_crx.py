#!/usr/bin/env python3
"""CRX3 signed header, RSA proof, deterministic ZIP; private key stays temporary."""
import hashlib, io, json, os, pathlib, struct, subprocess, sys, tempfile, zipfile

def varint(n):
    out = bytearray()
    while n >= 128:
        out.append((n & 127) | 128); n >>= 7
    return bytes(out + bytes([n]))

def field(n, data):
    return varint(n * 8 + 2) + varint(len(data)) + data

def run(*args, **kw):
    return subprocess.check_output(args, **kw)

def build(src, out):
    src, out = pathlib.Path(src), pathlib.Path(out)
    with tempfile.TemporaryDirectory() as tmp:
        key = os.environ.get('VANTA_CRX_KEY_FILE')
        if not key:
            key = str(pathlib.Path(tmp) / 'signing.pem')
            run('openssl','genpkey','-algorithm','RSA','-pkeyopt','rsa_keygen_bits:2048','-out',key,stderr=subprocess.DEVNULL)
        public = run('openssl','pkey','-in',key,'-pubout','-outform','DER')
        rawid = hashlib.sha256(public).digest()[:16]
        eid = ''.join(chr(97+int(x,16)) for x in rawid.hex())
        buf=io.BytesIO()
        with zipfile.ZipFile(buf,'w',zipfile.ZIP_DEFLATED) as z:
            for name in ('manifest.json','worker.js'):
                z.writestr(zipfile.ZipInfo(name), (src/name).read_bytes())
        archive=buf.getvalue(); signed=field(1,rawid)
        payload=b'CRX3 SignedData\x00'+struct.pack('<I',len(signed))+signed+archive
        signature=run('openssl','dgst','-sha256','-sign',key,input=payload)
        header=field(2,field(1,public)+field(2,signature))+field(10000,signed)
        d=out/'ext'/eid; d.mkdir(parents=True,exist_ok=True)
        (d/'extension.crx').write_bytes(b'Cr24'+struct.pack('<II',3,len(header))+header+archive)
        url=f'http://127.0.0.1:9999/ext/{eid}'
        version=json.loads((src/'manifest.json').read_text())['version']
        (d/'update.xml').write_text(f'<?xml version="1.0" encoding="UTF-8"?><gupdate xmlns="http://www.google.com/update2/response" protocol="2.0"><app appid="{eid}"><updatecheck codebase="{url}/extension.crx" version="{version}"/></app></gupdate>')
        settings={eid:{'installation_mode':'force_installed','update_url':url+'/update.xml','override_update_url':True}}
        (out/'policy.json').write_text(json.dumps({'ExtensionSettings':settings},indent=2))
        (out/'extension-id').write_text(eid+'\n')
        print(eid)
if __name__=='__main__': build(*sys.argv[1:])
