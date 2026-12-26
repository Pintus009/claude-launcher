"""fla: delega a FreeLLMAPI. Avvolge freellmapi-ask.js (scelta modello, fallback silenzioso, filtro segreti),
aggiunge job in parallelo, risultato su file e un riassunto di una riga per Claude.
  fla run <codice|piano|ricerca|riassunto|review|doc|traduzione|json|analisi|classifica|piccolo> ["compito"] [--file f ...] [--bg]
  fla wait <id> [<id> ...]     fla status     fla fix <id> "correzione" (max 3)
  fla flow <file.json | ->     più agenti insieme (formato in flow.py)"""
import os
import shutil
import subprocess
import sys
import time

from paths import CACHE, CLAUDE_DIR, HERE, JOBS, STATE, read_json, write_json

WRAPPER = next((f for f in (HERE / "freellmapi-ask.js", CLAUDE_DIR / "freellmapi-ask.js") if f.is_file()), HERE / "freellmapi-ask.js")
MAX_FIXES = 3
TYPES = {
    "codice": ("code", "Scrivi il codice richiesto, completo e pronto da usare."),
    "piano": ("plan", "Prepara un piano a passi numerati, breve."),
    "ricerca": ("research", "Raccogli i fatti utili in punti brevi; segnala ciò che non è verificato."),
    "riassunto": ("summary", "Riassumi in punti brevi."),
    "review": ("review", "Fai una review: bug e rischi in ordine di gravità, con la correzione per ciascuno."),
    "doc": ("docs", "Scrivi la documentazione richiesta in Markdown."),
    "traduzione": ("translate", "Traduci il testo mantenendo formato e significato."),
    "json": ("json", "Rispondi solo con JSON valido, senza testo attorno."),
    "analisi": ("analysis", "Analizza a fondo passo per passo, poi conclusioni in punti brevi."),
    "classifica": ("classify", "Classifica il contenuto: categoria e motivo in una riga."),
    "piccolo": ("small", "Rispondi in poche righe."),
}


def meta_path(jid):
    return JOBS / f"{jid}.json"


def new_id():
    JOBS.mkdir(parents=True, exist_ok=True)
    while True:
        jid = os.urandom(2).hex()
        if not meta_path(jid).exists():
            return jid


def cooled():
    fla = read_json(CACHE / "fla.json", {}) or {}
    if time.time() - fla.get("at", 0) > 300:
        return []
    out, size = [], 0
    for m in fla.get("cooled", []):
        size += len(m) + 1
        if size > 8000:  # limite della riga di comando di Windows
            break
        out.append(m)
    return out


def summary(meta):
    if meta["status"] != "ok":
        return f"FALLITO {meta['id']}: {meta.get('error', '?')} -> fai tu"
    text = (JOBS / f"{meta['id']}.md").read_text(encoding="utf-8")
    lines = [l.strip() for l in text.splitlines() if l.strip()]
    first = (lines[0] if lines else "(vuoto)").lstrip("#`* ")[:100]
    return f"ok {meta['id']} [{meta.get('model')}] {len(lines)} righe · {first} -> {JOBS / (meta['id'] + '.md')}"


def work(jid):
    meta = read_json(meta_path(jid))
    role, instruction = TYPES[meta["type"]]
    task = f"{instruction}\n\n{meta['task']}" if meta["task"] else instruction
    files = list(meta["files"])
    prev = JOBS / f"{jid}.prev.md"
    if meta.get("note") and prev.is_file():
        task += f"\n\nIl file {prev.name} contiene il tuo risultato precedente. Correggilo così: {meta['note']}\nRestituisci il risultato completo corretto."
        files.append(str(prev))
    elif meta.get("note"):  # il primo tentativo era fallito: non c'è niente da correggere
        task += f"\n\nTieni conto di questo: {meta['note']}"
    if len(task) > 8000:  # limite della riga di comando di Windows: il testo lungo va in un file allegato
        long = JOBS / f"{jid}.task.md"
        long.write_text(task, encoding="utf-8")
        files.append(str(long))
        task = f"Il compito completo è nel file {long.name}: eseguilo."
    cmd = [shutil.which("node") or "node", str(WRAPPER), task, *files, "--role", role]
    ex = cooled()
    if ex:
        cmd += ["--exclude", ",".join(ex)]
    try:
        r = subprocess.run(cmd, capture_output=True, timeout=600, env={**os.environ, "FREELLM_STATE": str(STATE), "FREELLM_PROGRESS": str(JOBS / f"{jid}.now")})
        out, code = r.stdout.decode("utf-8", "replace").strip(), r.returncode
    except subprocess.TimeoutExpired:
        out, code = "timeout dopo 600 s", 2
    try:
        (JOBS / f"{jid}.now").unlink()
    except OSError:
        pass  # assente, o aperto in quell'istante da fla flow: il risultato conta di più
    lines = out.splitlines()
    if code == 0 and lines and lines[-1].startswith("[modello: "):
        (JOBS / f"{jid}.md").write_text("\n".join(lines[:-1]).strip() + "\n", encoding="utf-8")
        meta.update(status="ok", model=lines[-1][10:-1])
    else:
        meta.update(status="fail", error=(lines[-1] if lines else f"exit {code}")[:200])
    meta["ended"] = time.time()
    write_json(meta_path(jid), meta)
    return meta


def start(meta, bg):
    meta.update(status="running", started=time.time())
    write_json(meta_path(meta["id"]), meta)
    if bg:
        flags = 0x00000008 | 0x00000200 | 0x08000000  # DETACHED_PROCESS | NEW_PROCESS_GROUP | NO_WINDOW
        subprocess.Popen([sys.executable, os.path.abspath(__file__), "_work", meta["id"]], creationflags=flags,
                         stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, close_fds=True)
        print(f"job {meta['id']} avviato")
        return 0
    meta = work(meta["id"])
    print(summary(meta))
    return 0 if meta["status"] == "ok" else 2


def cmd_run(args):
    if not args or args[0] not in TYPES:
        return usage()
    kind, files, task, bg, rest = args[0], [], [], False, args[1:]
    while rest:
        a = rest.pop(0)
        if a == "--bg":
            bg = True
        elif a == "--file":
            if not rest:
                return usage()
            files.append(os.path.abspath(rest.pop(0)))
        else:
            task.append(a)
    for f in files:
        if not os.path.isfile(f):
            print(f"file non trovato: {f}")
            return 1
    meta = {"id": new_id(), "type": kind, "task": " ".join(task), "files": files, "fixes": 0}
    return start(meta, bg)


def cmd_fix(args):
    bg, args = "--bg" in args, [a for a in args if a != "--bg"]
    if len(args) < 2:
        return usage()
    jid, note = args[0], " ".join(args[1:])
    meta = read_json(meta_path(jid))
    if not meta:
        print(f"job {jid} non trovato")
        return 1
    if meta.get("status") == "running":
        print(f"job {jid} ancora in corso: usa fla wait {jid}")
        return 1
    if meta.get("fixes", 0) >= MAX_FIXES:
        print(f"limite di {MAX_FIXES} correzioni raggiunto per {jid}: decidi tu")
        return 3
    if meta.get("status") == "ok":
        shutil.copyfile(JOBS / f"{jid}.md", JOBS / f"{jid}.prev.md")
    meta.update(fixes=meta.get("fixes", 0) + 1, note=note)
    return start(meta, bg)


def cmd_wait(args, timeout=600):
    if not args:
        return usage()
    end, code = time.time() + timeout, 0
    for jid in args:
        while True:
            meta = read_json(meta_path(jid))
            if not meta:
                print(f"job {jid} non trovato")
                code = 1
                break
            if meta["status"] != "running":
                print(summary(meta))
                code = code or (0 if meta["status"] == "ok" else 2)
                break
            if time.time() > end:
                print(f"ancora in corso: {jid}")
                return 4
            time.sleep(0.3)
    return code


def cmd_status(args):
    fla = read_json(CACHE / "fla.json", {}) or {}
    if fla and (not fla.get("up") or abs(time.time() - fla.get("at", 0)) > 60):
        # a sé: flapoll legge la cartella dai suoi argomenti
        subprocess.run([sys.executable, str(HERE / "flapoll.py"), str(CACHE)], capture_output=True, timeout=30)
        fla = read_json(CACHE / "fla.json", {}) or {}
    if fla:
        state = f"{fla.get('active', 0)}/{fla.get('total', 0)} modelli" if fla.get("up") else "spento"
        print(f"FreeLLMAPI: {state} (aggiornato {int(time.time() - fla.get('at', 0))} s fa)")
    metas = sorted((m for p in JOBS.glob("*.json") if (m := read_json(p)) and "id" in m), key=lambda m: m.get("started", 0))[-10:]
    for m in metas:
        extra = f" [{m.get('model')}]" if m.get("status") == "ok" else f" {m.get('error', '')}" if m.get("status") == "fail" else ""
        print(f"{m['id']} {m['type']:<10} {m['status']:<7}{extra} {m.get('task', '')[:50]}")
    return 0


def usage():
    print(__doc__.split("\n", 2)[2])
    return 1


def main(argv):
    sys.stdout.reconfigure(encoding="utf-8")
    if not argv:
        return usage()
    cmd, args = argv[0], argv[1:]
    if cmd == "_work":
        work(args[0])
        return 0
    if cmd == "flow":
        import flow
        return flow.cmd_flow(args)
    handlers = {"run": cmd_run, "wait": cmd_wait, "status": cmd_status, "fix": cmd_fix}
    return handlers[cmd](args) if cmd in handlers else usage()


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
