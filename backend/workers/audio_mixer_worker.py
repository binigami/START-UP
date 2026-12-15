"""Page-scoped per-app Core Audio bridge: sessions, master volume, output switching.

Runs only while the mixer surface is open. Every pycaw/comtypes import stays in
this short-lived child so the resident app never loads the COM stack. Device
enumeration uses device state 1 (ACTIVE) via pycaw's AudioUtilities wrappers.
"""
import json
import os
from queue import Queue
from threading import Thread

APP_NAMES = {"chrome": "Google Chrome", "msedge": "Microsoft Edge", "spotify": "Spotify",
             "discord": "Discord", "vlc": "VLC", "firefox": "Firefox", "teams": "Teams",
             "zoom": "Zoom", "code": "VS Code", "slack": "Slack", "telegram": "Telegram",
             "whatsapp": "WhatsApp", "audiosrv": "System Sounds"}

ROLES = (0, 1, 2)  # eConsole, eMultimedia, eCommunications


def label_for(exe, pid=None):
    if pid == 0:
        return "System Sounds"
    name = (exe or "").replace("\\", "/").rsplit("/", 1)[-1]
    stem = name.casefold().removesuffix(".exe")
    return APP_NAMES.get(stem, stem.replace("-", " ").title() or "System Sounds")


def read_commands(queue):
    pending = b""
    try:
        while chunk := os.read(0, 8192):
            pending += chunk
            while b"\n" in pending:
                line, pending = pending.split(b"\n", 1)
                queue.put(json.loads(line))
    finally:
        queue.put(("exit", None))


class Mixer:
    def __init__(self):
        import comtypes
        from pycaw.constants import EDataFlow, CLSID_CPolicyConfigClient
        from pycaw.utils import AudioUtilities
        from pycaw.api.policyconfig import IPolicyConfig

        self.AU, self.comtypes, self.EDataFlow = AudioUtilities, comtypes, EDataFlow
        self.policy_clsid, self.policy_iid = CLSID_CPolicyConfigClient, IPolicyConfig._iid_
        self.exe_cache = {}

    # ------------------------------------------------------------ sessions

    def sessions(self):
        rows, seen = [], set()
        for session in self.AU.GetAllSessions():
            if int(session.State) != 1:  # AudioSessionStateActive only
                continue
            pid = int(session.ProcessId)
            if pid in seen:
                continue
            seen.add(pid)
            volume = session.SimpleAudioVolume
            exe = self.exe_cache.get(pid)
            if exe is None:
                exe = self.exe_cache[pid] = self.exe_for(pid)
            rows.append(dict(pid=pid, name=label_for(exe, pid),
                             volume=round(volume.GetMasterVolume() * 100),
                             muted=bool(volume.GetMute())))
        return sorted(rows, key=lambda row: row["name"].casefold())

    @staticmethod
    def exe_for(pid):
        import ctypes
        from ctypes import wintypes

        if pid == 0:
            return ""
        handle = ctypes.windll.kernel32.OpenProcess(0x1000, False, pid)
        exe = ""
        if handle:
            try:
                size = wintypes.DWORD(1024)
                buffer = ctypes.create_unicode_buffer(1024)
                if ctypes.windll.kernel32.QueryFullProcessImageNameW(
                        handle, 0, buffer, ctypes.byref(size)):
                    exe = buffer.value
            finally:
                ctypes.windll.kernel32.CloseHandle(handle)
        return exe

    def find_volume(self, pid):
        for session in self.AU.GetAllSessions():
            if int(session.ProcessId) == int(pid):
                return session.SimpleAudioVolume
        return None

    # ------------------------------------------------------------ endpoint

    def default_device(self):
        return self.AU.GetSpeakers()

    def master(self):
        volume = self.default_device().EndpointVolume
        return round(volume.GetMasterVolumeLevelScalar() * 100), bool(volume.GetMute())

    def set_master(self, value):
        self.default_device().EndpointVolume.SetMasterVolumeLevelScalar(
            max(0, min(100, int(value))) / 100, None)

    def toggle_master_mute(self):
        volume = self.default_device().EndpointVolume
        volume.SetMute(not bool(volume.GetMute()), None)

    def devices(self):
        default_id = self.default_device().id
        rows = []
        for device in self.AU.GetAllDevices(self.EDataFlow.eRender.value, 1):
            rows.append(dict(id=device.id, name=device.FriendlyName or "Output device",
                             active=device.id == default_id))
        return rows

    def set_device(self, device_id):
        policy = self.comtypes.CoCreateInstance(
            self.policy_clsid, interface=None, clsctx=self.comtypes.CLSCTX_ALL)
        policy_qi = policy._com_query_interface if hasattr(policy, "_com_query_interface") else None
        # CoCreate with the IPolicyConfig IID directly (supported on Windows 10/11).
        policy = self.comtypes.CoCreateInstance(
            self.policy_clsid, self.policy_iid, self.comtypes.CLSCTX_ALL)
        for role in ROLES:
            policy.SetDefaultEndpoint(device_id, role)
        del policy_qi


def snapshot(mixer, error=""):
    try:
        master, muted = mixer.master()
        return dict(ready=True, supported=True, sessions=mixer.sessions(),
                    devices=mixer.devices(), master=master, master_muted=muted, error=error)
    except Exception as exc:  # noqa: BLE001 - reported to the UI, never fatal to the shell
        return dict(ready=True, supported=False, sessions=[], devices=[], master=None,
                    master_muted=False, error=str(exc))


def run():
    queue = Queue()
    Thread(target=read_commands, args=(queue,), daemon=True).start()
    mixer = Mixer()

    def emit(error=""):
        print(json.dumps(snapshot(mixer, error)), flush=True)

    queue.get()  # the opening "open" command; state follows immediately
    emit()
    while True:
        item = queue.get()
        if item is None or item[0] == "exit":
            return
        action, value = item
        try:
            if action == "set_volume":
                volume = mixer.find_volume(value[0])
                if volume is not None:
                    volume.SetMasterVolume(max(0, min(100, int(value[1]))) / 100, None)
            elif action == "set_mute":
                volume = mixer.find_volume(value[0])
                if volume is not None:
                    volume.SetMute(bool(value[1]), None)
            elif action == "set_master":
                mixer.set_master(value)
            elif action == "toggle_master_mute":
                mixer.toggle_master_mute()
            elif action == "set_device":
                mixer.set_device(value)
            emit()
        except Exception as exc:  # noqa: BLE001
            emit(str(exc))


if __name__ == "__main__":
    import comtypes

    comtypes.CoInitialize()
    try:
        run()
    finally:
        comtypes.CoUninitialize()
