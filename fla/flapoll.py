"""Stato di FreeLLMAPI in <cache>/fla.json: modelli attivi/totali, quota per provider, errori recenti.
Legge il DB in sola lettura e prova solo la porta locale per sapere se l'app è accesa. Uso: flapoll.py <cartella cache>
(lo avvia claude-stato.exe, al massimo una volta al minuto; `fla status` se la lettura è vecchia)."""
import json
import os
import socket
import sqlite3
import sys
import time
from pathlib import Path
from urllib.parse import urlsplit

CACHE = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "statusline" / "cache"
FREELLM_DB = Path(os.environ.get("FREELLM_DB") or Path(os.environ.get("APPDATA", "")) / "FreeLLMAPI" / "freeapi.db")
FREELLM_STATE = Path(os.environ.get("FREELLM_STATE") or Path.home() / ".claude" / "freellm" / "state")


def freellm_port():
    """Se 31415 è occupata FreeLLMAPI ne prende un'altra e la scrive in config.json."""
    try:
        cfg = json.loads((Path(os.environ.get("APPDATA", "")) / "FreeLLMAPI" / "config.json").read_text(encoding="utf-8"))
        return int(cfg.get("port") or 31415)
    except (OSError, ValueError, TypeError, AttributeError):
        return 31415


FREELLM_BASE = os.environ.get("FREELLM_BASE") or f"http://127.0.0.1:{freellm_port()}"


def write_json(path, data):
    """Scrittura atomica: chi legge non vede mai un file a metà."""
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f"{path.name}.{os.getpid()}.tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
    for left in range(20, -1, -1):
        try:
            return os.replace(tmp, path)
        except PermissionError:  # su Windows fallisce se in quell'istante qualcuno legge il file
            if not left:
                raise
            time.sleep(0.02)


def read_json(path, default=None):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return default


USABLE = """SELECT m.platform, m.model_id FROM models m
  WHERE m.enabled = 1 AND m.platform != 'custom'
  AND m.platform IN (SELECT platform FROM api_keys WHERE enabled = 1)"""


def is_up(timeout=1.0):
    """Basta che la porta accetti: durante un lavoro lungo l'app può metterci secondi a rispondere, ed è accesa lo stesso."""
    try:
        u = urlsplit(FREELLM_BASE)
        socket.create_connection((u.hostname, u.port or (443 if u.scheme == "https" else 80)), timeout).close()
    except (OSError, ValueError):
        return False
    return True


def poll(now=None):
    now = now or time.time()
    now_ms = int(now * 1000)
    out = {"at": now, "up": is_up(), "active": 0, "total": 0, "cooled": [], "providers": [], "errors": []}
    try:
        db = sqlite3.connect(f"file:{FREELLM_DB.as_posix()}?mode=ro", uri=True, timeout=1)
    except sqlite3.Error:
        write_json(CACHE / "fla.json", out)
        return out
    try:
        rows = db.execute(USABLE).fetchall()
        cooled_rows = set(db.execute("SELECT platform, model_id FROM rate_limit_cooldowns WHERE expires_at_ms > ?", (now_ms,)))
        health = read_json(FREELLM_STATE / "health.json", {}) or {}
        cooled_ids = {m for m, until in health.items() if isinstance(until, (int, float)) and until > now_ms}
        live = {}  # model_id -> almeno una piattaforma utilizzabile
        prov = {}
        for plat, mid in rows:
            ok = (plat, mid) not in cooled_rows and mid not in cooled_ids
            live[mid] = live.get(mid, False) or ok
            p = prov.setdefault(plat, {"platform": plat, "active": 0, "total": 0, "remaining": None, "limit": None, "reset": None})
            p["total"] += 1
            p["active"] += ok
        for plat, rem, lim, reset in db.execute(
                "SELECT platform, remaining_value, limit_value, reset_at FROM provider_quota_state WHERE remaining_value IS NOT NULL"):
            p = prov.get(plat)
            if p and (p["remaining"] is None or rem < p["remaining"]):
                p.update(remaining=rem, limit=lim, reset=reset)
        for plat, status, err in db.execute("SELECT platform, status, last_health_error FROM api_keys WHERE enabled = 1"):
            if plat in prov:
                prov[plat]["status"] = status
                prov[plat]["error"] = (err or "")[:120]
        out["errors"] = [m[:120] for (m,) in db.execute(
            "SELECT message FROM server_logs WHERE level = 'error' AND created_at_ms > ? ORDER BY created_at_ms DESC LIMIT 5",
            (now_ms - 15 * 60000,))]
        out.update(active=sum(live.values()), total=len(live), cooled=sorted(m for m, ok in live.items() if not ok),
                   providers=sorted(prov.values(), key=lambda p: p["platform"]))
    except sqlite3.Error as e:
        out["errors"] = [f"DB non leggibile: {e}"[:120]]
    finally:
        db.close()
    write_json(CACHE / "fla.json", out)
    return out


if __name__ == "__main__":
    try:
        poll()
    except Exception as e:  # il poller gira staccato: un errore non deve mostrare finestre
        print(json.dumps({"error": str(e)}), file=sys.stderr)
