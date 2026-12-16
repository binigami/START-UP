"""Keep expensive document inspection out of the Qt process."""
import json
import sys
from math import ceil
from PySide6.QtCore import QProcess, QTimer


def inspect_bounds(view) -> None:
    if not view.file or not view.size:
        return
    path = view.file
    view.safe_floor = view.size
    view.c_slider.setRange(100,100)
    view.value = 100
    view.c_now.setEnabled(False)
    process = QProcess(view)
    view.inspection = process
    timeout = QTimer(process,singleShot=True,interval=30000)
    timeout.timeout.connect(process.kill)
    timeout.start()

    def finish(*_):
        timeout.stop()
        try:
            if process != view.inspection or path != view.file:
                return
            result = json.loads(bytes(process.readAllStandardOutput()))
            view.safe_floor = round(result["safe_min_mb"]*1e6)
            minimum = ceil(100*view.safe_floor/view.size)
            view.c_slider.setRange(minimum,100)
            view.c_now.setEnabled(True)
            view._set_preset(view.preset)
        except (ValueError,KeyError):
            view.c_name.setText("Cannot estimate a safe range")
        finally:
            process.deleteLater()

    process.finished.connect(finish)
    process.start(sys.executable,["-m","backend.workers.doc_optimizer",str(path)])
