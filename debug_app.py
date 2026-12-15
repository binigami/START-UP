"""Debug the full app flow with fixes identified"""
import sys
sys.path.insert(0, r"D:\Projects\First Startup")

from PySide6.QtCore import QPoint
from backend.service import BackendService
from frontend.app import FrontendApp

with BackendService() as service:
    ui = FrontendApp(service)
    w = ui.window
    print(f'Window visible: {w.isVisible()}')
    print(f'Window opacity: {w.windowOpacity()}')
    print(f'Window width: {w.width()}, height: {w.height()}')
    print(f'Mask contains (95,0): {w.mask().contains(QPoint(95, 0))}')
    print(f'Mask contains (0,0): {w.mask().contains(QPoint(0, 0))}')
    print(f'suppressed: {w.suppressed}')
    print(f'hidden_by_user: {w.hidden_by_user}')
    print(f'is_fullscreen (cached): {w.is_fullscreen}')

    # Try to check what the machine state is
    from frontend.state_machine import SIZES
    print(f"\nCurrent machine active state: {w.machine.active}")
    print(f"SIZES: {SIZES}")

    # Check the offset
    print(f"\npill_top_offset from config: {service.config.get('pill_top_offset')}")

    # Try revealing
    w.reveal()
    import time
    time.sleep(1)
    print(f"\nAfter reveal() - visible: {w.isVisible()}")
    print(f'After reveal() - opacity: {w.windowOpacity()}')
    print(f'After reveal() - mask contains (95,0): {w.mask().contains(QPoint(95, 0))}')
    print(f'After reveal() - width: {w.width()}, height: {w.height()}')
