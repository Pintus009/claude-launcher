"""FreeLLMAPI finto: DB SQLite con lo schema minimo usato da wrapper e poller, e server HTTP locale."""
import json
import sqlite3
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

SCHEMA = """
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE api_keys (id INTEGER PRIMARY KEY, platform TEXT, status TEXT DEFAULT 'healthy', enabled INTEGER DEFAULT 1, last_health_error TEXT);
CREATE TABLE models (id INTEGER PRIMARY KEY, platform TEXT, model_id TEXT, intelligence_rank INTEGER, context_window INTEGER, tpm_limit INTEGER, enabled INTEGER DEFAULT 1);
CREATE TABLE rate_limit_cooldowns (platform TEXT, model_id TEXT, key_id INTEGER, expires_at_ms INTEGER);
CREATE TABLE provider_quota_state (platform TEXT, key_id INTEGER, metric TEXT, limit_value INTEGER, remaining_value INTEGER, reset_at TEXT);
CREATE TABLE server_logs (id INTEGER PRIMARY KEY, level TEXT, message TEXT, created_at_ms INTEGER);
"""

# modello -> comportamento del server finto
MODELS = [("prov-a", "m-down", 10), ("prov-a", "m-quota", 20), ("prov-b", "m-ok", 30), ("prov-b", "m-ok2", 31),
          ("custom", "m-paid", 5), ("prov-c", "m-nokey", 15)]


def make_db(path, cooled=(), quota=(), errors=()):
    db = sqlite3.connect(path)
    db.executescript(SCHEMA)
    db.execute("INSERT INTO settings VALUES ('unified_api_key', 'test-unified-key')")
    for plat in ("prov-a", "prov-b", "custom"):
        db.execute("INSERT INTO api_keys (platform) VALUES (?)", (plat,))
    db.executemany("INSERT INTO models (platform, model_id, intelligence_rank, context_window) VALUES (?,?,?,100000)", MODELS)
    now_ms = int(time.time() * 1000)
    db.executemany("INSERT INTO rate_limit_cooldowns VALUES (?,?,1,?)", [(p, m, now_ms + 60000) for p, m in cooled])
    db.executemany("INSERT INTO provider_quota_state VALUES (?,1,'requests',?,?,?)", quota)
    db.executemany("INSERT INTO server_logs (level, message, created_at_ms) VALUES ('error', ?, ?)", [(e, now_ms) for e in errors])
    db.commit()
    db.close()


class Server:
    def __init__(self, delay=0.0):
        self.delay, self.calls = delay, []
        outer = self

        class H(BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def send(self, code, body):
                data = json.dumps(body).encode()
                self.send_response(code)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def do_GET(self):
                self.send(200, {"data": []})

            def do_POST(self):
                req = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                model = req["model"]
                outer.calls.append((model, req["messages"][-1]["content"]))
                if model == "m-down":
                    return self.send(503, {"error": "down"})
                if model == "m-quota":
                    return self.send(429, {"error": "rate limit, reset ~30s"})
                time.sleep(outer.delay)
                self.send(200, {"choices": [{"message": {"content": f"risultato di {model}\nseconda riga\nterza riga"}}]})

        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), H)
        self.url = f"http://127.0.0.1:{self.httpd.server_address[1]}"
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()

    def close(self):
        self.httpd.shutdown()
        self.httpd.server_close()
