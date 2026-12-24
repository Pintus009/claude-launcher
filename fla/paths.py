"""Percorsi di fla e del suo hook. Le variabili FLA_* servono ai test per puntare a dati finti."""
import json
import os
import time
from pathlib import Path

# Installato dal launcher, avvia-claude.ps1 mette tutte queste variabili sulla cartella dei dati.
HERE = Path(__file__).resolve().parent
CLAUDE_DIR = Path(os.environ.get("FLA_CLAUDE_DIR") or Path.home() / ".claude")
# Cache in comune con l'indicatore (claude-stato.exe) e con hook.js: quota, modalità, stato di FreeLLMAPI.
CACHE = Path(os.environ.get("FLA_CACHE") or HERE.parent / "statusline" / "cache")
# Stato dei flussi in corso: lo legge anche la mod fla/riga, che conosce solo la cartella dell'utente.
FLOWS = Path(os.environ.get("FLA_FLOWS") or Path.home() / ".claude" / "freellm" / "flow")
JOBS = Path(os.environ.get("FLA_JOBS") or HERE / "jobs")
# Modelli a riposo e ultimo esito: li scrive freellmapi-ask.js, li legge flapoll.py.
STATE = Path(os.environ.get("FREELLM_STATE") or CLAUDE_DIR / "freellm" / "state")


def write_json(path, data):
    """Scrittura atomica: chi legge non vede mai un file a metà."""
    path = Path(path)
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
        return json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return default
