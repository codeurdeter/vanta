#!/usr/bin/env python3
"""Join a protected Wi-Fi network: wifi.py NAME, with the password on standard input.
Prints nothing when connected, otherwise one short reason. A failed attempt leaves no saved network."""
import sys
import gi
gi.require_version('NM','1.0')
from gi.repository import GLib, NM

def profile(name,password,wpa3):
    con=NM.SimpleConnection.new()
    main=NM.SettingConnection.new()
    main.props.id=name; main.props.uuid=NM.utils_uuid_generate(); main.props.type='802-11-wireless'
    wifi=NM.SettingWireless.new(); wifi.props.ssid=GLib.Bytes.new(name.encode())
    key=NM.SettingWirelessSecurity.new(); key.props.key_mgmt='sae' if wpa3 else 'wpa-psk'; key.props.psk=password
    for s in (main,wifi,key,NM.SettingIP4Config.new(),NM.SettingIP6Config.new()):
        if isinstance(s,(NM.SettingIP4Config,NM.SettingIP6Config)): s.props.method='auto'
        con.add_setting(s)
    con.verify()
    return con

def main():
    name,password=sys.argv[1],sys.stdin.readline().rstrip('\n')
    client=NM.Client.new(None)
    card=next((d for d in client.get_devices() if d.get_device_type()==NM.DeviceType.WIFI),None)
    points=[a for a in card.get_access_points() if a.get_ssid() and a.get_ssid().get_data()==name.encode()] if card else []
    if not points: return 'This network is out of reach'
    best=max(points,key=lambda a:a.get_strength())
    modes=best.get_rsn_flags(); key=getattr(NM,'80211ApSecurityFlags')
    wpa3=bool(modes & key.KEY_MGMT_SAE) and not modes & key.KEY_MGMT_PSK
    loop=GLib.MainLoop(); answer=['No answer from this network']; live=[None]
    def end(text): answer[0]=text; loop.quit()
    def changed(active,*_):
        state=active.get_state()
        if state==NM.ActiveConnectionState.ACTIVATED: end('')
        elif state==NM.ActiveConnectionState.DEACTIVATED:
            end('Wrong password' if active.get_state_reason() in (NM.ActiveConnectionStateReason.NO_SECRETS,NM.ActiveConnectionStateReason.LOGIN_FAILED,NM.ActiveConnectionStateReason.DEVICE_DISCONNECTED) else 'Could not connect')
    def started(source,result):
        try: live[0]=source.add_and_activate_connection_finish(result)
        except GLib.Error as e: return end(e.message)
        live[0].connect('state-changed',changed); changed(live[0])
    client.add_and_activate_connection_async(profile(name,password,wpa3),card,best.get_path(),None,started)
    GLib.timeout_add_seconds(40,loop.quit); loop.run()
    if answer[0] and live[0]:
        saved=live[0].get_connection()
        if saved: saved.delete(None)
    return answer[0]

if __name__=='__main__':
    try: print(main())
    except (GLib.Error,ValueError) as e: print(getattr(e,'message',str(e)))
