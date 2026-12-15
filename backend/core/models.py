"""Immutable event, presentation and plugin contracts."""
from dataclasses import dataclass, field
from time import time


@dataclass(frozen=True, slots=True)
class CardAction:
    label: str
    topic: str
    payload: "DropPayload | None" = None


@dataclass(frozen=True, slots=True)
class SurfaceCard:
    title: str
    subtitle: str = ""
    progress: int | None = None
    actions: tuple[CardAction, ...] = ()
    state: str = "peek"
    priority: int = 0
    ttl_ms: int = 4000
    status: str = ""


@dataclass(frozen=True, slots=True)
class ContextItem:
    kind: str
    text: str
    created_at: float = field(default_factory=time)
    source: str = ""
    pinned: bool = False


@dataclass(frozen=True, slots=True)
class DropPayload:
    paths: tuple[str, ...] = ()
    text: str = ""
    urls: tuple[str, ...] = ()
    action: str = ""


@dataclass(frozen=True, slots=True)
class ModuleCapabilities:
    name: str
    topics: tuple[str, ...] = ()
    accepts_drops: bool = False
    accepted_extensions: frozenset[str] = frozenset()

    @property
    def module_id(self):
        return self.name

    @property
    def subscribes_to(self):
        return self.topics
