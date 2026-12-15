"""Discover local plugins and isolate plugin lifecycle failures."""
from importlib import import_module
from inspect import isabstract, signature
import logging
from pkgutil import iter_modules

from backend import modules
from backend.modules.base import BaseModule
from backend.core.models import ModuleCapabilities, DropPayload


class ModuleRegistry:
    def __init__(self, bus, db, config):
        self.bus, self.db, self.config = bus, db, config
        self.loaded = []
        self.subscriptions = []
        self.drop_handlers = []
        self.owners = {}

    def discover(self):
        result = {}
        for info in iter_modules(modules.__path__, modules.__name__ + "."):
            try:
                module = import_module(info.name)
                for cls in vars(module).values():
                    if (isinstance(cls, type) and cls.__module__ == info.name
                            and issubclass(cls, BaseModule) and not isabstract(cls)):
                        instance = cls()
                        caps = instance.capabilities()
                        if not isinstance(caps, ModuleCapabilities) or not caps.name:
                            raise ValueError("Invalid module capabilities")
                        for method, argc in (("on_load", 3), ("on_drop", 1),
                                             ("on_event", 2), ("on_unload", 0)):
                            signature(getattr(instance, method)).bind(*([None] * argc))
                        if caps.name in result or not all(isinstance(t, str) for t in caps.topics):
                            raise ValueError("Duplicate name or invalid topic")
                        result[caps.name] = (instance, caps)
            except Exception:
                logging.exception("Discovery failed for %s", info.name)
        return result

    def start(self):
        self.subscriptions.append(self.bus.subscribe("shell.drop", self.dispatch_drop))
        enabled = self.config.get("enabled_modules")
        for name, (module, caps) in self.discover().items():
            if name not in enabled:
                continue
            try:
                module.on_load(self.bus, self.db, self.config)
                self.loaded.append(module)
                self.owners[name] = (module, [])
                for topic in caps.topics:
                    def receive(payload, owner=module, channel=topic):
                        owner.on_event(channel, payload)
                    self.owners[name][1].append(self.bus.subscribe(topic, receive))
                if caps.accepts_drops:
                    self.drop_handlers.append(module)
            except Exception:
                logging.exception("Load failed for %s", name)

    def dispatch_drop(self, payload):
        failure = None
        if isinstance(payload, DropPayload):
            for module in self.drop_handlers:
                try:
                    outcome = module.on_drop(payload)
                    if outcome:
                        return outcome
                except Exception as exc:
                    logging.exception("Drop failed in %s", type(module).__name__)
                    failure = exc
        if failure:
            raise failure
        return False

    def unregister(self, name):
        entry = self.owners.pop(name, None)
        if not entry:
            return False
        module, stops = entry
        for stop in stops:
            stop()
        if module in self.drop_handlers:
            self.drop_handlers.remove(module)
        self.loaded.remove(module)
        try:
            module.on_unload()
        except Exception:
            logging.exception("Plugin shutdown failed")
        return True

    def close(self):
        self.drop_handlers.clear()
        for unsubscribe in self.subscriptions:
            unsubscribe()
        self.subscriptions.clear()
        for name in reversed(tuple(self.owners)):
            self.unregister(name)
