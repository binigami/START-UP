"""Run native clipboard cases outside the interactive desktop station."""
import ctypes
import subprocess
import sys
import unittest
from ctypes import wintypes
from functools import wraps


def private_clipboard(method):
    @wraps(method)
    def run(case):
        if sys.argv[-1:] == ["--private-station"]:
            return method(case)
        subprocess.run([sys.executable,"-m","tests.backend.private_clipboard",
                        case.id(),"--private-station"],check=True,timeout=60)
    return run


if __name__ == "__main__":
    user = ctypes.windll.user32
    user.CreateWindowStationW.restype = wintypes.HANDLE
    station = user.CreateWindowStationW(None,0,0xF037F,None)
    assert station and user.SetProcessWindowStation(wintypes.HANDLE(station))
    suite = unittest.defaultTestLoader.loadTestsFromName(sys.argv[1])
    result = unittest.TextTestRunner().run(suite)
    sys.exit(not result.wasSuccessful())
