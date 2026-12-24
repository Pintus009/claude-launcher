"""fla flow: più agenti FreeLLMAPI insieme. Lo stato dal vivo lo mostra la righetta sotto quella del modello (mod in fla/riga).
Formato (file JSON, oppure - per leggerlo da stdin):
  {"nome": "...", "agenti": [{"nome": "...", "tipo": "ricerca", "compito": "...", "file": ["..."], "dopo": ["altro agente"]}]}
"nome" del flusso è il titolo che vede l'utente: dice a cosa serve il lavoro, come l'oggetto di una mail.
Il "nome" di un agente è il suo passo. "file" e "dopo" sono facoltativi. Con "dopo" l'agente aspetta quelli indicati e ne riceve i risultati."""
import json
import os
import re
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import fla
from paths import FLOWS, JOBS, write_json

MAX_PARALLEL = 5
BEAT = 5        # secondi tra due scritture dello stato, anche se non cambia niente
KEEP = 3600     # secondi dopo cui gli stati vecchi si cancellano
VAGUE = {"flusso", "workflow", "prova", "test", "lavoro", "agenti", "compiti"}  # titoli che non dicono niente


def check(spec):
    """Agenti normalizzati, oppure ValueError con il motivo."""
    if not isinstance(spec, dict) or not isinstance(spec.get("agenti"), list) or not spec["agenti"]:
        raise ValueError('serve {"nome": "...", "agenti": [...]} con almeno un agente')
    title = spec.get("nome")
    if not isinstance(title, str) or not title.strip() or title.strip().lower() in VAGUE:
        raise ValueError('«nome» deve dire a cosa serve il lavoro, come l\'oggetto di una mail (es. "Riassemblaggio del codice")')
    out = []
    for n, a in enumerate(spec["agenti"], 1):
        if not isinstance(a, dict):
            raise ValueError(f"agente {n}: non è un oggetto")
        name = str(a.get("nome") or "").strip()
        who = name or f"agente {n}"
        extra = set(a) - {"nome", "tipo", "compito", "file", "dopo"}
        if extra:
            raise ValueError(f"{who}: campi sconosciuti: {', '.join(sorted(extra))}")
        if not name or not isinstance(a.get("compito"), str) or not a["compito"].strip():
            raise ValueError(f"{who}: servono nome e compito")
        if not isinstance(a.get("tipo"), str) or a["tipo"] not in fla.TYPES:
            raise ValueError(f"{who}: tipo non valido, usa {', '.join(fla.TYPES)}")
        lists = {}
        for key in ("file", "dopo"):
            v = a.get(key) or []
            v = [v] if isinstance(v, str) else v
            if not isinstance(v, list) or not all(isinstance(x, str) for x in v):
                raise ValueError(f"{who}: «{key}» deve essere un elenco di testi")
            lists[key] = v
        files = [os.path.abspath(f) for f in lists["file"]]
        for f in files:
            if not os.path.isfile(f):
                raise ValueError(f"{who}: file non trovato: {f}")
        out.append({"name": name, "type": a["tipo"], "task": a["compito"], "files": files,
                    "after": [d.strip() for d in lists["dopo"]], "status": "attesa"})
    names = [a["name"] for a in out]
    if len(set(names)) != len(names):
        raise ValueError("due agenti hanno lo stesso nome")
    done, left = set(), list(out)
    for a in out:
        for d in a["after"]:
            if d not in names:
                raise ValueError(f"{a['name']}: «dopo» indica un agente che non c'è: {d}")
    while left:
        ready = [a for a in left if set(a["after"]) <= done]
        if not ready:
            raise ValueError("«dopo» gira in tondo tra: " + ", ".join(a["name"] for a in left))
        done |= {a["name"] for a in ready}
        left = [a for a in left if a["name"] not in done]
    return out


def launch(agent, by_name):
    """Prepara il job (gli id si creano qui, nel thread principale) e restituisce i suoi dati."""
    jid, task, files = fla.new_id(), agent["task"], list(agent["files"])
    for d in agent["after"]:
        path = JOBS / f"{by_name[d]['id']}.md"
        task += f"\n\nIl file {path.name} è il risultato dell'agente «{d}»."
        files.append(str(path))
    meta = {"id": jid, "type": agent["type"], "task": task, "files": files, "fixes": 0, "status": "running", "started": time.time()}
    write_json(fla.meta_path(jid), meta)
    agent.update(id=jid, status="lavora", started=meta["started"])
    return meta


def finish(agent, meta, future):
    try:
        meta = future.result()
    except Exception as e:  # un agente rotto non ferma gli altri
        meta.update(status="fail", error=str(e)[:200], ended=time.time())
        write_json(fla.meta_path(meta["id"]), meta)
    agent.update(status=meta["status"], model=meta.get("model"), ended=meta["ended"])
    print(f"{agent['name']}: {fla.summary(meta)}", flush=True)


def state_path(fid):
    """Lo stato di un flusso, con davanti l'id della sessione di Claude Code: ogni chat mostra solo i suoi."""
    FLOWS.mkdir(parents=True, exist_ok=True)
    for old in FLOWS.glob("*.json"):
        try:
            if time.time() - old.stat().st_mtime > KEEP:
                old.unlink()
        except OSError:
            pass
    sid = re.sub(r"[^\w-]", "", os.environ.get("CLAUDE_CODE_SESSION_ID", "")) or "fuori"
    return FLOWS / f"{sid}.{fid}.json"


def cmd_flow(args):
    if len(args) != 1:
        return fla.usage()
    try:
        raw = sys.stdin.buffer.read() if args[0] == "-" else Path(args[0]).read_bytes()
        spec = json.loads(raw.decode("utf-8-sig"))
        agents = check(spec)
    except (OSError, ValueError) as e:
        print(f"flusso non valido: {e}")
        return 1
    by_name = {a["name"]: a for a in agents}
    fid = os.urandom(3).hex()
    path = state_path(fid)
    state = {"id": fid, "name": spec["nome"].strip(), "agents": agents, "ended": None}

    def save():
        state["at"] = time.time()
        try:
            write_json(path, state)
        except OSError:
            pass  # lo stato serve solo alla righetta

    save()
    print(f"flusso {fid}: {len(agents)} agenti", flush=True)
    running = {}
    with ThreadPoolExecutor(MAX_PARALLEL) as pool:
        while True:
            changed = False
            for name, (meta, future) in list(running.items()):
                if future.done():
                    del running[name]
                    finish(by_name[name], meta, future)
                    changed = True
                else:
                    try:
                        model = (JOBS / f"{meta['id']}.now").read_text(encoding="utf-8")
                    except OSError:
                        model = ""
                    if model and model != by_name[name].get("model"):
                        by_name[name]["model"] = model
                        changed = True
            for a in agents:
                if a["status"] != "attesa":
                    continue
                before = [by_name[d]["status"] for d in a["after"]]
                if "fail" in before or "saltato" in before:
                    a["status"] = "saltato"
                    print(f"{a['name']}: SALTATO, manca il risultato di un agente precedente -> fai tu", flush=True)
                    changed = True
                elif all(s == "ok" for s in before) and len(running) < MAX_PARALLEL:
                    meta = launch(a, by_name)
                    running[a["name"]] = (meta, pool.submit(fla.work, meta["id"]))
                    changed = True
            if not running and not any(a["status"] == "attesa" for a in agents):
                break
            if changed or time.time() - state["at"] > BEAT:
                save()
            time.sleep(0.2)
    state["ended"] = time.time()
    save()
    return 0 if all(a["status"] == "ok" for a in agents) else 2
