"""Thread-safe in-process event delivery."""
import logging
from threading import RLock


class ContextBus:
    def __init__(self):
        self._lock = RLock()
        self._listeners = {}
        self._latest = {}

    def subscribe(self, topic, callback):
        with self._lock:
            self._listeners.setdefault(topic, []).append(callback)

        def unsubscribe():
            with self._lock:
                listeners = self._listeners[topic]
                if callback in listeners:
                    listeners.remove(callback)
        return unsubscribe

    def publish(self, topic, payload):
        with self._lock:
            self._latest[topic] = payload
            callbacks = tuple(self._listeners.get(topic, ()))
        for callback in callbacks:
            try:
                callback(payload)
            except Exception:
                logging.exception("Subscriber failed for %s", topic)

    def has_subscribers(self, topic: str) -> bool:
        with self._lock:
            return bool(self._listeners.get(topic))

    def get_latest(self, topic):
        with self._lock:
            return self._latest.get(topic)
