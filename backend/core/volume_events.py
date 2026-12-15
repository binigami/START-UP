"""IAudioEndpointVolumeCallback adapter. Native callbacks only enqueue work."""
import ctypes as c
from uuid import UUID
from backend.workers.media_devices import P, I, call

QUERY = c.WINFUNCTYPE(I, P, P, c.POINTER(P))
REF = c.WINFUNCTYPE(c.c_ulong, P)
NOTIFY = c.WINFUNCTYPE(I, P, P)
SUPPORTED = (UUID("00000000-0000-0000-c000-000000000046").bytes_le,
             UUID("657804FA-D6AD-4496-8A60-352752AF4F89").bytes_le)


class VolumeEvents:
    def __init__(self, queue):
        self.count = 1
        self.queue = queue
        self.methods = (QUERY(self.query), REF(self.acquire), REF(self.release), NOTIFY(self.notify))
        self.table = (P*4)(*(c.cast(fn,P) for fn in self.methods))
        self.vptr = c.cast(self.table,P)
        self.ptr = c.cast(c.pointer(self.vptr),P)

    def query(self, this, iid, result):
        if c.string_at(iid,16) not in SUPPORTED:
            result[0] = None
            return -2147467262
        result[0] = this
        self.acquire(this)
        return 0

    def acquire(self, this):
        self.count += 1
        return self.count

    def release(self, this):
        self.count -= 1
        return self.count

    def notify(self, this, data):
        self.queue.put(("read", None))
        return 0

    def listen(self, endpoint, stack):
        call(endpoint, 3, self.ptr)
        stack.callback(self.detach, endpoint)

    def detach(self, endpoint):
        try:
            call(endpoint, 4, self.ptr)
        except OSError:
            pass
