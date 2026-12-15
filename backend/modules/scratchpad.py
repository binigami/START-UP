"""Local draft with trailing-edge commits and explicit clipboard exports."""
from sqlite3 import IntegrityError, Error
from threading import RLock, Timer, current_thread

from backend.core import clipboard
from backend.core.models import ModuleCapabilities
from backend.modules.base import BaseModule


def bounded(value):
    return value.replace("\0", "")[:10000] if isinstance(value, str) else ""


class Scratchpad(BaseModule):
    def capabilities(self):
        return ModuleCapabilities("scratchpad", ("scratchpad.command",))

    def on_load(self, bus, db, config):
        self.bus, self.db = bus, db
        self.lock = RLock()
        self.timer = None
        self.dirty = False
        with db.lock:
            row = db.conn.execute("SELECT content FROM scratchpad_notes WHERE id=1").fetchone()
        self.note = row[0] if row else ""
        self.rows = self.list_snippets()
        self._state()

    def on_drop(self, payload):
        return False

    def on_event(self, topic, command):
        if not isinstance(command, (tuple, list)) or not command or not isinstance(command[0], str):
            return
        name, args = command[0], command[1:]
        arity = {"save_note": 1, "clear_note": 0, "copy_note": 0, "add_snippet": 2,
                 "update_snippet": 3, "delete_snippet": 1, "copy_snippet": 1}
        if name == "save_note" and args and not isinstance(args[0], str):
            return
        if name not in arity or len(args) != arity[name]:
            return
        with self.lock:
            try:
                getattr(self, name)(*args)
            except Error:
                self._state("Storage unavailable")

    def _state(self, message=""):
        self.bus.publish("scratchpad.state", dict(note=self.note, snippets=tuple(self.rows),
                                                saved=not self.dirty, message=message))

    def get_note(self):
        return self.note

    def save_note(self, text):
        with self.lock:
            self.note = bounded(text)
            self.dirty = True
            if self.timer:
                self.timer.cancel()
            self.timer = Timer(.4, self._commit)
            self.timer.daemon = True
            self.timer.start()
            self._state()

    def _commit(self):
        with self.lock:
            if current_thread() is not self.timer:
                return
            self.timer = None
            try:
                self._flush()
            except Error:
                self._state("Save failed")
            else:
                self._state()

    def _flush(self):
        if self.dirty:
            with self.db.lock, self.db.conn:
                self.db.conn.execute("REPLACE INTO scratchpad_notes VALUES(1,?)", (self.note,))
            self.dirty = False

    def on_unload(self):
        with self.lock:
            if self.timer:
                self.timer.cancel()
                self.timer = None
            self._flush()

    def clear_note(self):
        self.save_note("")

    def list_snippets(self):
        with self.db.lock:
            return self.db.conn.execute(
                "SELECT id,label,content FROM pinned_snippets ORDER BY id DESC").fetchall()

    def _change(self, sql, params):
        with self.lock:
            try:
                with self.db.lock, self.db.conn:
                    cursor = self.db.conn.execute(sql, params)
            except IntegrityError:
                self._state("Already pinned")
                return False
            self.rows = self.list_snippets()
            self._state("Updated" if cursor.rowcount else "Item unavailable")
            return cursor.lastrowid if sql.startswith("INSERT") else bool(cursor.rowcount)

    def add_snippet(self, label, content):
        return self.update_snippet(None, label, content)

    def update_snippet(self, snippet_id, label, content):
        label, content = bounded(label).strip(), bounded(content)
        if not label or not content.strip():
            self._state("Enter label and text")
            return False
        if snippet_id is None:
            return self._change("INSERT INTO pinned_snippets(label,content) VALUES(?,?)",
                                (label, content))
        return self._change("UPDATE pinned_snippets SET label=?,content=? WHERE id=?",
                            (label, content, snippet_id))

    def delete_snippet(self, snippet_id):
        return self._change("DELETE FROM pinned_snippets WHERE id=?", (snippet_id,))

    def _copy(self, text):
        ok = bool(text and clipboard.copy_text(text))
        self._state("Copied · Ready to Paste (Ctrl+V)" if ok else "Cannot copy")
        return ok

    def copy_note(self):
        return self._copy(self.note)

    def copy_snippet(self, snippet_id):
        return self._copy(next((text for key, _, text in self.rows if key == snippet_id), ""))
