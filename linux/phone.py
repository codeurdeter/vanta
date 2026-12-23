#!/usr/bin/env python3
"""The phone, through KDE Connect: phone.py list | ring ID | pair ID | accept ID | unpair ID | page ID URL | file ID.
"list" prints JSON; the others print nothing, or one short reason."""
import json, os, sys
import gi
from gi.repository import Gio, GLib

NAME, ROOT, DEV = 'org.kde.kdeconnect', '/modules/kdeconnect', 'org.kde.kdeconnect.device'
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)

def call(path, face, method, args=None, wait=4000):
    return bus.call_sync(NAME, path, face, method, args, None, Gio.DBusCallFlags.NONE, wait, None).unpack()

def props(path, face):
    try: return call(path, 'org.freedesktop.DBus.Properties', 'GetAll', GLib.Variant('(s)', (face,)))[0]
    except GLib.Error: return {}

def listing():
    # Look around again each time the panel asks.
    try: call(ROOT, NAME + '.daemon', 'forceOnNetworkChange')
    except GLib.Error: pass
    found = []
    for i in call(ROOT, NAME + '.daemon', 'devices', GLib.Variant('(bb)', (False, False)))[0]:
        path = f'{ROOT}/devices/{i}'
        d = props(path, DEV)
        paired, near = bool(d.get('isPaired')), bool(d.get('isReachable'))
        if not paired and not near: continue
        b = props(path + '/battery', DEV + '.battery') if paired and near else {}
        found.append({'id': i, 'name': d.get('name', '?'), 'type': d.get('type', ''), 'paired': paired, 'near': near,
            'asked': bool(d.get('isPairRequested')), 'asks': bool(d.get('isPairRequestedByPeer')), 'code': d.get('verificationKey', '') if d.get('isPairRequested') or d.get('isPairRequestedByPeer') else '',
            'charge': b.get('charge', -1), 'charging': bool(b.get('isCharging'))})
    return sorted(found, key=lambda d: (not d['paired'], not d['near'], d['name']))

def pick():
    """The file chooser of the desktop."""
    loop, chosen, token = GLib.MainLoop(), [], f'vanta{os.getpid()}'
    path = f"/org/freedesktop/portal/desktop/request/{bus.get_unique_name()[1:].replace('.', '_')}/{token}"
    def answered(*a):
        code, values = a[5].unpack()
        if code == 0: chosen.extend(values.get('uris', []))
        loop.quit()
    bus.signal_subscribe(None, 'org.freedesktop.portal.Request', 'Response', path, None, Gio.DBusSignalFlags.NONE, answered)
    bus.call_sync('org.freedesktop.portal.Desktop', '/org/freedesktop/portal/desktop', 'org.freedesktop.portal.FileChooser', 'OpenFile',
        GLib.Variant('(ssa{sv})', ('', 'Send to the phone', {'handle_token': GLib.Variant('s', token), 'multiple': GLib.Variant('b', True)})), None, Gio.DBusCallFlags.NONE, 10000, None)
    loop.run()
    return chosen

def main(what, device='', more=''):
    if what == 'list': return json.dumps(listing())
    if not device.replace('_', '').replace('-', '').isalnum(): return 'Unknown phone'
    path = f'{ROOT}/devices/{device}'
    share = lambda url: call(path + '/share', DEV + '.share', 'shareUrl', GLib.Variant('(s)', (url,)))
    if what == 'ring': call(path + '/findmyphone', DEV + '.findmyphone', 'ring')
    elif what == 'pair': call(path, DEV, 'requestPairing')
    elif what == 'accept': call(path, DEV, 'acceptPairing')
    elif what == 'unpair': call(path, DEV, 'unpair')
    elif what == 'page': share(more)
    elif what == 'file':
        for uri in pick(): share(uri)
    else: return 'Unknown command'
    return ''

try: print(main(*sys.argv[1:4]))
except GLib.Error as e: print('[]' if sys.argv[1:2] == ['list'] else e.message.split(': ')[-1]); sys.exit(1)
