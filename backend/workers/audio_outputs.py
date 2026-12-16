"""Core Audio endpoint access, isolated from the resident UI."""
import json
import sys
from pycaw.utils import AudioUtilities
from pycaw.constants import EDataFlow, ERole


def list_audio_outputs() -> list[dict]:
    endpoints = AudioUtilities.GetAllDevices(EDataFlow.eRender.value, 1)
    if not endpoints:
        return []
    current = AudioUtilities.GetSpeakers().id
    return [dict(id=d.id, name=d.FriendlyName or "Output device", active=d.id==current)
            for d in endpoints]


def set_default_audio_output(device_id: str) -> bool:
    if not any(row["id"] == device_id for row in list_audio_outputs()):
        return False
    AudioUtilities.SetDefaultDevice(device_id, [ERole.eConsole,ERole.eMultimedia])
    return AudioUtilities.GetSpeakers().id == device_id


if __name__ == "__main__":
    result = set_default_audio_output(sys.argv[1]) if len(sys.argv)>1 else list_audio_outputs()
    print(json.dumps(result))
