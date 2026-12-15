"""Plugin lifecycle and routing contract."""
from abc import ABC, abstractmethod
from backend.core.models import ModuleCapabilities, DropPayload


class BaseModule(ABC):
    @abstractmethod
    def capabilities(self) -> ModuleCapabilities: ...

    @abstractmethod
    def on_load(self, bus, db, config): ...

    @abstractmethod
    def on_drop(self, payload: DropPayload): ...

    @abstractmethod
    def on_event(self, topic, payload): ...

    @abstractmethod
    def on_unload(self): ...
