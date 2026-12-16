"""Bounded local history with serialized WAL transactions."""
import sqlite3
from threading import RLock
from time import time

from backend.core.models import ContextItem
from backend.core.paths import DATA_DIR, ensure_safe_write_path


class Database:
    def __init__(self, path=DATA_DIR / "state.db"):
        self.path = ensure_safe_write_path(path)
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self.lock = RLock()
        self.conn = sqlite3.connect(self.path, check_same_thread=False)
        self.conn.executescript("""
            PRAGMA journal_mode=WAL;
            PRAGMA synchronous=NORMAL;
            PRAGMA journal_size_limit=1048576;
            PRAGMA max_page_count=8192;
            CREATE TABLE IF NOT EXISTS context_items (
                id INTEGER PRIMARY KEY, kind TEXT, text TEXT, created_at REAL);
            CREATE TABLE IF NOT EXISTS scratchpad_notes (
                id INTEGER PRIMARY KEY CHECK(id=1), content TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS pinned_snippets (
                id INTEGER PRIMARY KEY AUTOINCREMENT, label TEXT NOT NULL, content TEXT NOT NULL UNIQUE);
            CREATE TABLE IF NOT EXISTS transfer_logs (
                id INTEGER PRIMARY KEY, peer TEXT, status TEXT, created_at REAL);
        """)
        with self.conn:
            self.conn.execute("BEGIN IMMEDIATE")
            columns = {row[1] for row in self.conn.execute("PRAGMA table_info(context_items)")}
            if "source" not in columns:
                self.conn.execute("ALTER TABLE context_items ADD COLUMN source TEXT DEFAULT ''")
            if "pinned" not in columns:
                self.conn.execute("ALTER TABLE context_items ADD COLUMN pinned INTEGER DEFAULT 0")
            self.conn.execute("UPDATE context_items SET pinned=1 WHERE source IN ('pc_drop','file_transformer','ocr_hold') AND pinned=0")
        self.prune_stale_items()

    def _cap(self, table):
        eligible = "WHERE pinned=0" if table == "context_items" else ""
        self.conn.execute(f"""DELETE FROM {table} WHERE id IN
            (SELECT id FROM {table} {eligible} ORDER BY id LIMIT
            (SELECT MAX(0, COUNT(*) - 4096) FROM {table}))""")

    def record_context_item(self, item):
        with self.lock, self.conn:
            self.conn.execute("INSERT INTO context_items(kind,text,created_at,source,pinned) VALUES(?,?,?,?,?)",
                              (item.kind, item.text, item.created_at, item.source, item.pinned))
            self._cap("context_items")

    def record_transfer(self, peer, status):
        with self.lock, self.conn:
            self.conn.execute("INSERT INTO transfer_logs(peer,status,created_at) VALUES(?,?,?)",
                              (peer, status, time()))
            self._cap("transfer_logs")

    def query_recent_context(self, limit=50):
        with self.lock:
            rows = self.conn.execute("""SELECT kind,text,created_at,source,pinned FROM context_items
                ORDER BY created_at DESC,id DESC LIMIT ?""", (max(0, min(limit, 4096)),))
            return [ContextItem(*row) for row in rows]

    def history_limit(self):
        return self.settings.get("tools.clipboard_limit") if hasattr(self, "settings") else 100

    def clipboard_items(self):
        with self.lock:
            return [ContextItem(*row) for row in self.conn.execute("""
                SELECT kind,text,MAX(created_at),source,MAX(pinned) FROM context_items
                WHERE source='pc_clipboard' GROUP BY kind,text
                ORDER BY MAX(pinned) DESC,MAX(created_at) DESC LIMIT ?""", (self.history_limit(),))]

    def update_history(self, item, pin=False):
        with self.lock, self.conn:
            key = (item.kind, item.text)
            where = "source='pc_clipboard' AND kind=? AND text=?"
            old = self.conn.execute(f"SELECT MAX(pinned) FROM context_items WHERE {where}", key).fetchone()[0]
            self.conn.execute(f"DELETE FROM context_items WHERE {where}", key)
            self.conn.execute("""INSERT INTO context_items(kind,text,created_at,source,pinned)
                VALUES(?,?,?,'pc_clipboard',?)""", (*key,item.created_at,not old if pin else bool(old)))
            self.conn.execute("""DELETE FROM context_items WHERE id IN (
                SELECT id FROM context_items WHERE source='pc_clipboard'
                ORDER BY pinned DESC,created_at DESC,id DESC LIMIT -1 OFFSET ?)""", (self.history_limit(),))
            self._cap("context_items")

    def pinboard_add(self, item):
        with self.lock, self.conn:
            self.conn.execute("DELETE FROM context_items WHERE source='pinboard' AND text=?", (item.text,))
            self.conn.execute("""INSERT INTO context_items(kind,text,created_at,source,pinned)
                VALUES (?,?,?,'pinboard',1)""", (item.kind,item.text,item.created_at))
            old = self.conn.execute("""SELECT id,kind,text FROM context_items WHERE source='pinboard'
                ORDER BY id DESC LIMIT -1 OFFSET ?""",(min(50,self.history_limit()),)).fetchall()
            self.conn.executemany("DELETE FROM context_items WHERE id=?", [(row[0],) for row in old])
        return [text for _,kind,text in old if kind=='file']

    def recent_shelf(self):
        with self.lock:
            rows = self.conn.execute("""SELECT kind,text,created_at,source,pinned FROM context_items
                WHERE source IN ('pc_drop','file_transformer','ocr_hold','pinboard')
                ORDER BY created_at DESC,id DESC""")
            items = {}
            for row in rows:
                items.setdefault(row[1], ContextItem(*row))
            return list(items.values())

    def remove_shelf(self, item=None):
        with self.lock, self.conn:
            sql = "DELETE FROM context_items WHERE source IN ('pc_drop','file_transformer','ocr_hold','pinboard')"
            if item is None:
                self.conn.execute(sql)
            else:
                self.conn.execute(sql + " AND text=?", (item.text,))

    def prune_stale_items(self, max_age_days=7):
        cutoff = time() - max_age_days * 86400
        with self.lock, self.conn:
            for table in ("context_items", "transfer_logs"):
                condition = " AND pinned=0" if table == "context_items" else ""
                self.conn.execute(f"DELETE FROM {table} WHERE created_at < ?{condition}", (cutoff,))

    def pin_shelf_item(self, text):
        with self.lock, self.conn:
            self.conn.execute("""UPDATE context_items SET pinned=1 WHERE text=?
                AND source IN ('pc_clipboard','pc_drop')""", (text,))

    def clear_shelf(self):
        with self.lock, self.conn:
            rows = self.conn.execute("SELECT text FROM context_items WHERE source='pc_drop' AND pinned=0").fetchall()
            self.conn.execute("DELETE FROM context_items WHERE pinned=0 AND source IN ('pc_clipboard','pc_drop')")
            return [row[0] for row in rows]

    def clear_clipboard_history(self):
        with self.lock, self.conn:
            self.conn.execute("DELETE FROM context_items WHERE source='pc_clipboard' AND pinned=0")

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def close(self):
        with self.lock:
            self.conn.close()
