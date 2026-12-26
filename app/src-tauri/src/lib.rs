// Claude Launcher 5 (Tauri): backend. Legge solo file locali (~/.claude, trascrizioni), git e configurazione;
// non chiama mai il modello. Le sessioni partono in un terminale esterno.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{Emitter, Manager};

mod barra;
mod orologio;
mod prepara;
mod update;

const NO_WINDOW: u32 = 0x0800_0000;
const NEW_CONSOLE: u32 = 0x0000_0010;

// ---------- percorsi ----------
fn home() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())
}
/// Cartella dei sorgenti (terminale/) se l'exe sta lì dentro, in release/ o in target/: lì restano i dati di sempre.
/// Si riconosce da dove sta l'exe: dentro l'exe non c'è nessun percorso di chi l'ha compilato.
fn dev_dir() -> Option<PathBuf> {
    static D: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    D.get_or_init(|| source_dir(&std::env::current_exe().ok()?)).clone()
}
fn source_dir(exe: &Path) -> Option<PathBuf> {
    exe.ancestors().skip(1).take(6).find(|d| d.join("avvia-claude.ps1").is_file() && d.join("app").join("src-tauri").is_dir()).map(Path::to_path_buf)
}
/// Cartella dei dati (projects.json, launcher-ui.json, wiki-docs, script di avvio): CLAUDE_LAUNCHER_HOME,
/// poi terminale/ su questo PC, altrimenti %APPDATA%\it.mattia.claude-launcher (la toglie anche il disinstallatore).
fn here() -> PathBuf {
    static H: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    H.get_or_init(|| {
        let d = std::env::var("CLAUDE_LAUNCHER_HOME")
            .map(PathBuf::from)
            .ok()
            .or_else(dev_dir)
            .unwrap_or_else(|| PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("it.mattia.claude-launcher"));
        let _ = fs::create_dir_all(&d);
        d
    })
    .clone()
}
fn is_dev() -> bool {
    dev_dir().is_some_and(|d| d == here())
}
/// Cartella dei progetti (le sottocartelle diventano progetti, «New project» crea qui): settings.workspace,
/// poi quella che contiene terminale/ su questo PC, altrimenti %USERPROFILE%\Claude Projects.
fn base_from(settings: &Value) -> PathBuf {
    match settings["workspace"].as_str().map(str::trim).filter(|w| !w.is_empty()) {
        Some(w) => PathBuf::from(w),
        None if is_dev() => here().parent().map(Path::to_path_buf).unwrap_or_else(here),
        None => home().join("Claude Projects"),
    }
}
fn base() -> PathBuf {
    base_from(&load_db_raw()["settings"])
}
fn db_file() -> PathBuf {
    here().join("projects.json")
}
fn prefs_file() -> PathBuf {
    here().join("launcher-ui.json")
}
/// Cartella di configurazione predefinita di Claude Code: CLAUDE_CONFIG_DIR dell'utente se c'è, altrimenti ~/.claude.
fn default_claude_dir() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home().join(".claude"))
}
/// Cartella dell'account con quell'id in settings.accounts ([{id, name, dir}]); "" o id sconosciuto = None (predefinito).
fn account_dir(settings: &Value, id: &str) -> Option<PathBuf> {
    if id.is_empty() {
        return None;
    }
    settings["accounts"].as_array()?.iter().find(|a| a["id"].as_str() == Some(id))?["dir"].as_str().map(str::trim).filter(|d| !d.is_empty()).map(PathBuf::from)
}
/// Account scelto nel launcher (None = predefinito): letto da projects.json al primo uso, poi lo cambia solo set_account.
fn account() -> &'static Mutex<Option<PathBuf>> {
    static A: std::sync::OnceLock<Mutex<Option<PathBuf>>> = std::sync::OnceLock::new();
    A.get_or_init(|| {
        let s = load_db_raw()["settings"].clone();
        Mutex::new(account_dir(&s, s["account"].as_str().unwrap_or("")))
    })
}
/// Cartella di configurazione dell'account scelto: sessioni, impostazioni, skill e plugin si leggono da qui.
fn claude_dir() -> PathBuf {
    account().lock().unwrap().clone().unwrap_or_else(default_claude_dir)
}
fn proj_root() -> PathBuf {
    claude_dir().join("projects")
}
fn dir_for(path: &str) -> PathBuf {
    proj_root().join(dir_name(path))
}
/// Il nome che Claude Code dà alla cartella delle trascrizioni: un '-' per ogni unità UTF-16 che non è lettera o cifra ASCII
/// (un'emoji ne vale due); oltre 200 caratteri i primi 200 e un'impronta del percorso in base 36.
fn dir_name(path: &str) -> String {
    let u: Vec<u16> = path.encode_utf16().collect();
    let s: String = u.iter().map(|c| u8::try_from(*c).ok().filter(u8::is_ascii_alphanumeric).map_or('-', char::from)).collect();
    if s.len() <= 200 {
        return s;
    }
    let mut h = u.iter().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(*c as i32)).unsigned_abs();
    let mut tail = vec![];
    while h > 0 || tail.is_empty() {
        tail.insert(0, char::from_digit(h % 36, 36).unwrap_or('0'));
        h /= 36;
    }
    format!("{}-{}", &s[..200], tail.into_iter().collect::<String>())
}
fn claude_pkg_roots() -> Vec<PathBuf> {
    let la = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("Packages");
    let mut v = vec![];
    if let Ok(rd) = fs::read_dir(&la) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with("Claude_") {
                v.push(e.path().join("LocalCache").join("Roaming").join("Claude"));
            }
        }
    }
    // dal 2026-10-20 l'app tiene gli stessi dati in %LOCALAPPDATA%\Claude-Data\claude_<id>
    if let Some(cd) = la.parent().map(|l| l.join("Claude-Data")) {
        for e in fs::read_dir(&cd).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with("claude_") {
                v.push(e.path());
            }
        }
    }
    v
}

// ---------- utilita ----------
fn ms(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}
fn mtime(p: &Path) -> u64 {
    fs::metadata(p).and_then(|m| m.modified()).map(ms).unwrap_or(0)
}
fn read_text_file(p: &Path) -> Option<String> {
    let b = fs::read(p).ok()?;
    Some(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string())
}
fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_str(&read_text_file(p)?).ok()
}
/// Scrive un file di dati senza lasciarlo a metà: file temporaneo accanto, poi rename.
fn write_atomic(p: &Path, b: &[u8]) -> Result<(), String> {
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, b).map_err(|e| e.to_string())?;
    // antivirus o copia di sicurezza possono tenere il file un attimo
    for _ in 0..10 {
        if fs::rename(&tmp, p).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    fs::rename(&tmp, p).map_err(|e| e.to_string())
}
/// Avvisi per l'interfaccia (es. file di dati rovinato); li ritira il comando `warnings`.
static WARN: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Legge un file di dati del launcher prima di riscriverlo. Mancante o vuoto = {}; illeggibile = errore (non va riscritto);
/// JSON rovinato = {} dopo averne messo da parte una copia `<nome>.bad-<data>.json`.
fn read_store(p: &Path) -> Result<Value, String> {
    let name = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
    match fs::metadata(p) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(json!({})),
        _ => {}
    }
    let b = fs::read(p).map_err(|e| format!("Non riesco a leggere {name}: {e}"))?;
    let t = String::from_utf8_lossy(&b);
    let t = t.trim_start_matches('\u{feff}');
    if t.trim().is_empty() {
        return Ok(json!({}));
    }
    if let Some(v) = serde_json::from_str::<Value>(t).ok().filter(Value::is_object) {
        return Ok(v);
    }
    let bad = p.with_extension(format!("bad-{}.json", mtime(p)));
    if !bad.exists() {
        fs::copy(p, &bad).map_err(|e| format!("{name} è rovinato e non riesco a metterne da parte una copia: {e}"))?;
        let copy = bad.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        WARN.lock().unwrap().push(format!("{name} era rovinato: riparto da zero, la copia è in {copy}"));
    }
    Ok(json!({}))
}
/// Righe di un file di testo; i byte non UTF-8 non fermano la lettura.
fn lossy_lines(f: fs::File) -> impl Iterator<Item = String> {
    let mut r = BufReader::new(f);
    std::iter::from_fn(move || {
        let mut b = vec![];
        match r.read_until(b'\n', &mut b) {
            Ok(n) if n > 0 => Some(String::from_utf8_lossy(&b).trim_end_matches(['\r', '\n']).to_string()),
            _ => None,
        }
    })
}
fn hidden_cmd(prog: &str) -> Command {
    let mut c = Command::new(prog);
    #[cfg(windows)]
    c.creation_flags(NO_WINDOW);
    c
}
fn exec(prog: &str, args: &[&str]) -> Option<String> {
    let o = hidden_cmd(prog).args(args).output().ok()?;
    if !o.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&o.stdout).to_string())
}
fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>, pred: &dyn Fn(&Path) -> bool) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth > 0 {
                    walk(&p, depth - 1, out, pred)
                }
            } else if pred(&p) {
                out.push(p)
            }
        }
    }
}
fn jsonl_files(dir: &Path) -> Vec<(PathBuf, u64, u64)> {
    let mut v = vec![];
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map(|x| x == "jsonl").unwrap_or(false) {
                if let Ok(m) = e.metadata() {
                    if m.is_file() {
                        v.push((p, m.modified().map(ms).unwrap_or(0), m.len()));
                    }
                }
            }
        }
    }
    v
}
fn norm(s: &str) -> String {
    s.trim_end_matches('\\').to_lowercase()
}

// ---------- app Claude (MSIX) ----------
fn app_sessions() -> Vec<Value> {
    let mut files = vec![];
    for r in claude_pkg_roots() {
        walk(&r.join("claude-code-sessions"), 6, &mut files, &|p| {
            let n = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            n.starts_with("local_") && n.ends_with(".json")
        });
    }
    files
        .iter()
        .filter_map(|f| read_json(f))
        .map(|j| {
            let mcp: Vec<String> = j["remoteMcpServersConfig"]
                .as_array()
                .map(|a| a.iter().filter_map(|x| x["name"].as_str().map(String::from)).collect())
                .unwrap_or_default();
            json!({ "cwd": j["cwd"], "cli": j["cliSessionId"], "title": j["title"],
                "archived": j["isArchived"].as_bool().unwrap_or(false), "model": j["model"], "effort": j["effort"],
                "perm": j["permissionMode"], "turns": j["completedTurns"], "mcp": mcp, "act": j["lastActivityAt"] })
        })
        .collect()
}

// ---------- projects.json ----------
fn load_db_raw() -> Value {
    shape_db(read_json(&db_file()).unwrap_or(json!({})))
}
fn shape_db(mut v: Value) -> Value {
    if !v["settings"].is_object() {
        v["settings"] = json!({});
    }
    if !v["projects"].is_array() {
        let one = v["projects"].clone();
        v["projects"] = if one.is_object() { json!([one]) } else { json!([]) };
    }
    v
}
fn write_db(v: &Value) -> Result<(), String> {
    let s = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    let mut b = vec![0xEF, 0xBB, 0xBF];
    b.extend_from_slice(s.as_bytes());
    write_atomic(&db_file(), &b)
}
/// Scritture di projects.json una alla volta (sync_db gira fuori dal thread principale).
static DB_LOCK: Mutex<()> = Mutex::new(());
/// Cartella cancellata o spostata: manca, ma il suo disco c'è. Con il disco scollegato il progetto resta in elenco.
fn is_gone(path: &str) -> bool {
    let p = Path::new(path);
    !p.exists() && p.ancestors().last().is_some_and(Path::exists)
}
fn first_cwd(p: &Path) -> Option<String> {
    let f = fs::File::open(p).ok()?;
    for line in lossy_lines(f) {
        if line.contains("\"cwd\":\"") {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if let Some(c) = v["cwd"].as_str() {
                return Some(c.to_string());
            }
        }
    }
    None
}

// La ricerca delle cartelle (lenta) sta fuori dal lock; poi si rilegge il file, che intanto può essere cambiato.
#[tauri::command(async)]
fn sync_db() -> Result<Value, String> {
    let first = shape_db(read_store(&db_file())?);
    let gone: Vec<String> = first["projects"].as_array().into_iter().flatten().filter_map(|p| p["path"].as_str()).filter(|p| is_gone(p)).map(norm).collect();
    let mut found: Vec<String> = app_sessions()
        .iter()
        .filter(|s| !s["archived"].as_bool().unwrap_or(false))
        .filter_map(|s| s["cwd"].as_str().map(String::from))
        .collect();
    if let Ok(rd) = fs::read_dir(proj_root()) {
        for d in rd.flatten() {
            if !d.path().is_dir() {
                continue;
            }
            if let Some((p, _, _)) = jsonl_files(&d.path()).into_iter().max_by_key(|x| x.1) {
                if let Some(c) = first_cwd(&p) {
                    found.push(c);
                }
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    found.retain(|c| seen.insert(c.clone()) && !c.contains("scratch-workspaces") && Path::new(c).exists());

    let _g = DB_LOCK.lock().unwrap();
    let mut db = shape_db(read_store(&db_file())?);
    let st = db["settings"].clone();
    let hid: Vec<String> = st["hidden"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(norm)).collect())
        .unwrap_or_default();
    let mut projects: Vec<Value> = db["projects"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| {
            let path = p["path"].as_str().unwrap_or("");
            !path.is_empty() && !gone.contains(&norm(path))
        })
        .collect();
    let mut known: Vec<String> = projects.iter().map(|p| norm(p["path"].as_str().unwrap_or(""))).collect();
    let newp = |name: String, path: String| json!({ "name": name, "path": path, "pinned": false, "launches": 0, "lastUsed": null });
    let b = base_from(&st);
    if let Ok(rd) = fs::read_dir(&b) {
        let mut ents: Vec<_> = rd.flatten().filter(|e| e.path().is_dir()).collect();
        ents.sort_by_key(|e| e.file_name());
        for e in ents {
            let n = e.file_name().to_string_lossy().to_string();
            if n == "terminale" || n == "launcher" || n.starts_with('.') {
                continue;
            }
            let full = e.path().to_string_lossy().to_string();
            let k = norm(&full);
            if !known.contains(&k) && !hid.contains(&k) {
                projects.push(newp(n, full));
                known.push(k);
            }
        }
    }
    let bl = norm(&b.to_string_lossy());
    for c in found {
        let k = norm(&c);
        if !known.contains(&k) && !hid.contains(&k) && k != bl {
            let name = Path::new(&c).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| c.clone());
            projects.push(newp(name, c.clone()));
            known.push(k);
        }
    }
    // la cartella dei progetti stessa, in cima; altrove compare quando c'è (primo progetto, o «Apri» in Impostazioni)
    if b.is_dir() && !known.contains(&bl) && !hid.contains(&bl) {
        let name = b.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        projects.insert(0, newp(format!("{name} (base)"), b.to_string_lossy().to_string()));
    }
    db["projects"] = Value::Array(projects);
    write_db(&db)?;
    Ok(db)
}

#[tauri::command]
fn save_db(db: Value) -> Result<(), String> {
    let _g = DB_LOCK.lock().unwrap();
    write_db(&db)
}

#[tauri::command]
fn load_prefs() -> Result<Value, String> {
    read_store(&prefs_file())
}
#[tauri::command]
fn warnings() -> Vec<String> {
    std::mem::take(&mut *WARN.lock().unwrap())
}
#[tauri::command]
fn save_prefs(prefs: Value) -> Result<(), String> {
    write_atomic(&prefs_file(), serde_json::to_string_pretty(&prefs).map_err(|e| e.to_string())?.as_bytes())
}

// ---------- sessioni ----------
const HEAD_MAX: u64 = 1 << 20; // inizio del file letto per primo prompt e prima risposta
const TAIL_MAX: u64 = 512 << 10; // fine del file letta per contesto, modello e titoli

/// Dati ricavati da una trascrizione.
#[derive(Default, Clone, Debug)]
struct Scan {
    first: Option<String>,
    start_ctx: Option<u64>,
    model: Option<String>,
    ctx: Option<u64>,
    custom: Option<String>,
    ai: Option<String>,
}

fn collapse(s: &str, max: usize) -> String {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > max {
        t.chars().take(max.saturating_sub(3)).collect::<String>() + "..."
    } else {
        t
    }
}

/// Testo di un messaggio utente scritto dalla persona: stringa o primo blocco testo; None per risultati di strumenti
/// e messaggi di sistema (che iniziano con '<').
fn user_prompt(o: &Value) -> Option<String> {
    if o["isMeta"] == true || o["isSidechain"] == true {
        return None;
    }
    let c = &o["message"]["content"];
    let t = match c {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().find(|b| b["type"] == "text").and_then(|b| b["text"].as_str())?.to_string(),
        _ => return None,
    };
    let t = t.trim();
    if t.is_empty() || t.starts_with('<') {
        None
    } else {
        Some(t.to_string())
    }
}

/// Legge le righe JSONL (tollerante: righe rotte o sconosciute si saltano) e aggiorna `s`.
/// prompts = cerca anche il primo prompt.
fn scan_lines(text: &str, s: &mut Scan, prompts: bool) {
    for line in text.lines() {
        let assistant = line.contains("\"type\":\"assistant\"");
        let title = line.contains("\"type\":\"custom-title\"") || line.contains("\"type\":\"ai-title\"");
        let user = prompts && s.first.is_none() && line.contains("\"type\":\"user\"");
        if !(assistant || title || user) {
            continue;
        }
        let Ok(o) = serde_json::from_str::<Value>(line) else { continue };
        match o["type"].as_str().unwrap_or("") {
            "assistant" if o["isSidechain"] != true => {
                let m = o["message"]["model"].as_str().filter(|m| !m.is_empty() && !m.starts_with('<'));
                let u = &o["message"]["usage"];
                let ctx: u64 = ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"].iter().map(|k| u[*k].as_u64().unwrap_or(0)).sum();
                if let Some(m) = m {
                    s.model = Some(m.to_string());
                }
                if ctx > 0 {
                    s.ctx = Some(ctx);
                    if s.start_ctx.is_none() {
                        s.start_ctx = Some(ctx);
                    }
                }
            }
            "custom-title" => {
                if let Some(t) = o["customTitle"].as_str().filter(|t| !t.trim().is_empty()) {
                    s.custom = Some(t.to_string());
                }
            }
            "ai-title" => {
                if let Some(t) = o["aiTitle"].as_str().filter(|t| !t.trim().is_empty()) {
                    s.ai = Some(t.to_string());
                }
            }
            "user" => {
                if let Some(t) = user_prompt(&o) {
                    s.first = Some(collapse(&t, 160));
                }
            }
            _ => {}
        }
    }
}

fn read_range(f: &mut fs::File, start: u64, len: u64) -> Vec<u8> {
    let mut b = vec![];
    if f.seek(SeekFrom::Start(start)).is_ok() {
        let _ = f.take(len).read_to_end(&mut b);
    }
    b
}

/// Inizio (max 1 MB) e fine (ultimi 512 KB) della trascrizione, mai tutto il file.
fn scan_file(p: &Path, size: u64) -> Scan {
    let Ok(mut f) = fs::File::open(p) else { return Scan::default() };
    let head = String::from_utf8_lossy(&read_range(&mut f, 0, size.min(HEAD_MAX))).to_string();
    let mut h = Scan::default();
    scan_lines(&head, &mut h, true);
    if size <= HEAD_MAX {
        return h;
    }
    let start = size.saturating_sub(TAIL_MAX);
    let raw = read_range(&mut f, start, TAIL_MAX);
    let tail = String::from_utf8_lossy(&raw).to_string();
    // la prima riga letta può essere tagliata a metà
    let tail = if start > 0 { tail.split_once('\n').map(|x| x.1.to_string()).unwrap_or_default() } else { tail };
    let mut t = Scan::default();
    scan_lines(&tail, &mut t, false);
    Scan {
        first: h.first,
        start_ctx: h.start_ctx,
        // il contesto è quello dell'ultima risposta: se la fine non ne ha, resta ignoto
        ctx: t.ctx,
        model: t.model.or(h.model),
        custom: t.custom.or(h.custom),
        ai: t.ai.or(h.ai),
    }
}

type ScanCache = Mutex<HashMap<PathBuf, (u64, u64, Scan)>>;
/// Scansione con cache in memoria per (percorso, mtime, size).
fn session_scan(p: &Path, mt: u64, size: u64) -> Scan {
    static C: std::sync::OnceLock<ScanCache> = std::sync::OnceLock::new();
    let c = C.get_or_init(Default::default);
    if let Some((m, s, v)) = c.lock().unwrap().get(p) {
        if *m == mt && *s == size {
            return v.clone();
        }
    }
    let v = scan_file(p, size);
    c.lock().unwrap().insert(p.to_path_buf(), (mt, size, v.clone()));
    v
}

/// Titolo: custom nella trascrizione > ai nella trascrizione > custom-title.json > titolo dell'app > primo prompt.
fn pick_title(s: &Scan, json_title: Option<String>, app_title: Option<String>, id: &str) -> String {
    let t = s.custom.clone().or_else(|| s.ai.clone()).or(json_title).filter(|t| !t.trim().is_empty()).or(app_title.filter(|t| !t.trim().is_empty())).or_else(|| s.first.clone());
    match t {
        Some(t) => collapse(&t, 90),
        None => format!("(senza titolo) {}", &id[..8.min(id.len())]),
    }
}

// async: fuori dal thread principale (le trascrizioni arrivano a ~100 MB).
#[tauri::command(async)]
fn list_sessions(path: String) -> Vec<Value> {
    let dir = dir_for(&path);
    let mut files: Vec<_> = jsonl_files(&dir).into_iter().filter(|x| x.2 > 0).collect();
    files.sort_by_key(|x| std::cmp::Reverse(x.1));
    files.truncate(200);
    let app = app_sessions();
    files.iter().map(|(f, m, size)| session_row(&dir, f, *m, *size, &app)).collect()
}
fn session_row(dir: &Path, f: &Path, m: u64, size: u64, app: &[Value]) -> Value {
    let id = f.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
    let a = app.iter().find(|s| s["cli"].as_str() == Some(id.as_str()));
    let sc = session_scan(f, m, size);
    let json_title = read_json(&dir.join(&id).join("custom-title.json")).and_then(|v| v["customTitle"].as_str().map(String::from));
    let app_title = a.and_then(|s| s["title"].as_str()).map(String::from);
    let title = pick_title(&sc, json_title, app_title, &id);
    json!({ "id": id, "title": title, "mtime": m, "size": size, "model": sc.model, "ctx": sc.ctx,
        "first": sc.first, "startCtx": sc.start_ctx, "appArchived": a.map(|s| s["archived"] == true).unwrap_or(false) })
}

/// Circa 140 caratteri intorno alla prima occorrenza di q (già minuscola) in text; None se non c'è.
fn snippet(text: &str, q: &str) -> Option<String> {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = flat.to_lowercase();
    let idx = lower.find(q)?;
    let pos = lower[..idx].chars().count();
    let chars: Vec<char> = flat.chars().collect();
    let qn = q.chars().count();
    let start = pos.saturating_sub(50);
    let end = (pos + qn + 90).min(chars.len());
    let mut s: String = chars[start.min(chars.len())..end].iter().collect();
    if start > 0 {
        s.insert_str(0, "...");
    }
    if end < chars.len() {
        s.push_str("...");
    }
    Some(s)
}

/// Cerca q (senza maiuscole) nei titoli e nei messaggi dell'utente di tutte le trascrizioni del progetto.
/// Ogni risultato porta la sua riga (`session`): può stare oltre le 200 dell'elenco.
#[tauri::command(async)]
fn search_sessions(path: String, q: String) -> Vec<Value> {
    // spazi come nel testo dove si cerca (snippet)
    let q = q.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let dir = dir_for(&path);
    let mut files: Vec<_> = jsonl_files(&dir).into_iter().filter(|x| x.2 > 0).collect();
    files.sort_by_key(|x| std::cmp::Reverse(x.1));
    let app = app_sessions();
    let mut out = vec![];
    for (f, m, size) in files {
        let Ok(fh) = fs::File::open(&f) else { continue };
        let mut hit: Option<String> = None;
        for line in lossy_lines(fh) {
            let title = line.contains("\"type\":\"custom-title\"") || line.contains("\"type\":\"ai-title\"");
            let user = line.contains("\"type\":\"user\"") && !line.contains("\"tool_result\"");
            if !(title || user) {
                continue;
            }
            let Ok(o) = serde_json::from_str::<Value>(&line) else { continue };
            let text = if title { o["customTitle"].as_str().or(o["aiTitle"].as_str()).map(String::from) } else { user_prompt(&o) };
            if let Some(s) = text.and_then(|t| snippet(&t, &q)) {
                hit = Some(s);
                break;
            }
        }
        if let Some(s) = hit {
            let row = session_row(&dir, &f, m, size, &app);
            out.push(json!({ "id": row["id"], "snippet": s, "session": row }));
        }
    }
    out
}

// ---------- progetti ----------
/// Nome di cartella valido: senza caratteri vietati né punti finali (Windows li toglie). Un nome che inizia con un punto
/// uscirebbe dalla cartella dei progetti ("..") o sparirebbe dall'elenco, che salta le cartelle nascoste.
fn project_name(name: &str) -> Result<String, String> {
    let n: String = name.chars().filter(|c| !c.is_control() && !"\\/:*?\"<>|".contains(*c)).collect();
    let n = n.trim().trim_end_matches(['.', ' ']).to_string();
    if n.is_empty() {
        return Err("nome vuoto o non valido".into());
    }
    if n.starts_with('.') {
        return Err("il nome non può iniziare con un punto".into());
    }
    Ok(n)
}
#[tauri::command]
fn new_project(name: String) -> Result<Value, String> {
    let n = project_name(&name)?;
    let d = base().join(&n);
    let created = !d.exists();
    if !created && !d.is_dir() {
        return Err("Esiste già un file con questo nome".into());
    }
    if created {
        fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let note = format!("# {n}\n\nFatto:\n- (niente)\n\nProssimo passo:\n- (da definire)\n");
        fs::write(d.join("NOTE.md"), note).map_err(|e| e.to_string())?;
    }
    // una cartella che c'era già non si tocca: entra solo nell'elenco
    Ok(json!({ "path": d.to_string_lossy(), "created": created }))
}

/// Risultato di `git status --porcelain=v1 -b`: ramo, upstream, avanti/indietro e file (max 50).
fn parse_status(out: &str) -> Value {
    let (mut branch, mut upstream, mut ahead, mut behind) = (None::<String>, None::<String>, 0u64, 0u64);
    let mut files = vec![];
    let mut total = 0usize;
    for line in out.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            if let Some(b) = h.strip_prefix("No commits yet on ") {
                // clonato da un repository vuoto: "main...origin/main [gone]"
                branch = b.split("...").next().map(String::from);
            } else if h.starts_with("HEAD (no branch)") {
                branch = None;
            } else {
                let (names, info) = match h.split_once(" [") {
                    Some((a, b)) => (a, b.trim_end_matches(']')),
                    None => (h, ""),
                };
                match names.split_once("...") {
                    Some((b, u)) => {
                        branch = Some(b.to_string());
                        upstream = Some(u.to_string());
                    }
                    None => branch = Some(names.to_string()),
                }
                for part in info.split(',') {
                    let part = part.trim();
                    if let Some(n) = part.strip_prefix("ahead ") {
                        ahead = n.trim().parse().unwrap_or(0);
                    } else if let Some(n) = part.strip_prefix("behind ") {
                        behind = n.trim().parse().unwrap_or(0);
                    }
                }
            }
            continue;
        }
        let (Some(st), Some(p)) = (line.get(..2), line.get(3..)) else { continue };
        if p.is_empty() {
            continue;
        }
        total += 1;
        if files.len() < 50 {
            files.push(json!({ "status": st.trim(), "path": p }));
        }
    }
    json!({ "branch": branch, "upstream": upstream, "ahead": ahead, "behind": behind, "files": files, "total": total })
}

/// Git del progetto (una sola chiamata) e passi: STATE.md se c'è, altrimenti NOTE.md.
#[tauri::command(async)]
fn project_info(path: String) -> Value {
    let git = if Path::new(&path).join(".git").exists() {
        exec("git", &["--no-optional-locks", "-c", "core.quotepath=false", "-C", &path, "status", "--porcelain=v1", "-b"]).map(|s| parse_status(&s)).unwrap_or_else(|| json!({ "error": true }))
    } else {
        Value::Null
    };
    let steps = ["STATE.md", "NOTE.md"].iter().find_map(|n| {
        let t = read_text_file(&Path::new(&path).join(n))?;
        Some(json!({ "file": n, "text": t.chars().take(1_000_000).collect::<String>() }))
    });
    json!({ "git": git, "steps": steps })
}

// ---------- frontmatter di skill, comandi, agenti ----------
/// name e description dall'intestazione YAML; la descrizione può stare su più righe (`>`, `|` o righe indentate).
fn parse_frontmatter(t: &str) -> (Option<String>, Option<String>) {
    let mut lines = t.lines();
    if lines.next().map(|l| l.trim()) != Some("---") {
        return (None, None);
    }
    let unq = |s: &str| s.trim().trim_matches('"').trim_matches('\'').to_string();
    let (mut name, mut desc) = (None::<String>, None::<String>);
    let mut in_desc = false;
    for l in lines {
        if l.trim() == "---" {
            break;
        }
        if in_desc && (l.starts_with(' ') || l.starts_with('\t')) {
            let part = unq(l);
            if !part.is_empty() {
                let d = desc.get_or_insert_with(String::new);
                if !d.is_empty() {
                    d.push(' ');
                }
                d.push_str(&part);
            }
            continue;
        }
        in_desc = false;
        if let Some(v) = l.strip_prefix("name:") {
            name = Some(unq(v));
        } else if let Some(v) = l.strip_prefix("description:") {
            in_desc = true;
            let v = v.trim();
            // indicatori di blocco (>, |, >-, |+ ...): il testo è nelle righe indentate
            if !(v.starts_with('>') || v.starts_with('|')) && !unq(v).is_empty() {
                desc = Some(unq(v));
            }
        }
    }
    (name.filter(|n| !n.is_empty()), desc.filter(|d| !d.is_empty()))
}
/// Descrizione completa (per stimare i token).
fn frontmatter_full(p: &Path) -> (Option<String>, Option<String>) {
    read_text_file(p).map(|t| parse_frontmatter(&t)).unwrap_or((None, None))
}
/// Come frontmatter_full, con la descrizione tagliata a 220 caratteri (per l'elenco).
fn frontmatter(p: &Path) -> (Option<String>, Option<String>) {
    let (n, d) = frontmatter_full(p);
    (n, d.map(|d| d.chars().take(220).collect()))
}

#[tauri::command(async)]
fn skills(path: Option<String>) -> Vec<Value> {
    let mut out = vec![];
    let mut add = |name: String, desc: Option<String>, source: &str, kind: &str, enabled: bool| {
        out.push(json!({ "name": name, "description": desc, "source": source, "kind": kind, "enabled": enabled }));
    };
    // un comando in una sottocartella si chiama sottocartella:nome
    let cmd_name = |root: &Path, p: &Path| p.strip_prefix(root).unwrap_or(p).with_extension("").components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join(":");
    let parent_name = |p: &Path| p.parent().and_then(|d| d.file_name()).map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
    let is_skill = |p: &Path| p.file_name().map(|n| n == "SKILL.md").unwrap_or(false);
    let is_md = |p: &Path| p.extension().map(|e| e == "md").unwrap_or(false);
    let claude = claude_dir();
    // skill utente
    let mut fl = vec![];
    walk(&claude.join("skills"), 4, &mut fl, &is_skill);
    for f in fl {
        let (n, d) = frontmatter(&f);
        add(n.unwrap_or_else(|| parent_name(&f)), d, "user", "skill", true);
    }
    let mut fl = vec![];
    let root = claude.join("commands");
    walk(&root, 2, &mut fl, &is_md);
    for f in fl {
        let (_, d) = frontmatter(&f);
        add(cmd_name(&root, &f), d, "user", "command", true);
    }
    // plugin
    let project = path.as_deref().unwrap_or("");
    let enabled = get_enabled_plugins(project);
    if let Some(ip) = read_json(&claude.join("plugins").join("installed_plugins.json")) {
        if let Some(o) = ip["plugins"].as_object() {
            for (key, v) in o {
                let Some(root) = plugin_dir(v, project) else { continue };
                let pn = key.split('@').next().unwrap_or(key).to_string();
                let on = enabled.contains(key);
                let mut fl = vec![];
                walk(&root.join("skills"), 2, &mut fl, &is_skill);
                for f in fl {
                    let (n, d) = frontmatter(&f);
                    add(format!("{pn}:{}", n.unwrap_or_else(|| parent_name(&f))), d, &pn, "skill", on);
                }
                let mut fl = vec![];
                walk(&root.join("commands"), 1, &mut fl, &is_md);
                for f in fl {
                    let (_, d) = frontmatter(&f);
                    add(format!("{pn}:{}", cmd_name(&root.join("commands"), &f)), d, &pn, "command", on);
                }
            }
        }
    }
    // progetto
    if let Some(p) = path {
        let pc = Path::new(&p).join(".claude");
        let mut fl = vec![];
        walk(&pc.join("skills"), 2, &mut fl, &is_skill);
        for f in fl {
            let (n, d) = frontmatter(&f);
            add(n.unwrap_or_else(|| parent_name(&f)), d, "project", "skill", true);
        }
        let mut fl = vec![];
        walk(&pc.join("commands"), 2, &mut fl, &is_md);
        for f in fl {
            let (_, d) = frontmatter(&f);
            add(cmd_name(&pc.join("commands"), &f), d, "project", "command", true);
        }
    }
    out
}
#[tauri::command(async)]
fn summaries(paths: Vec<String>) -> Vec<Value> {
    paths
        .iter()
        .map(|p| {
            let f = jsonl_files(&dir_for(p));
            json!({ "count": f.len(), "last": f.iter().map(|x| x.1).max().unwrap_or(0) })
        })
        .collect()
}
/// Cartelle in uso, per Impostazioni e «New project»: dati del launcher e progetti.
#[tauri::command]
fn paths() -> Value {
    json!({ "data": here(), "workspace": base(), "claude": default_claude_dir() })
}
/// Script che avvia Claude nei terminali, incluso nell'exe. Su questo PC si usa il sorgente;
/// altrove la copia nella cartella dei dati, riscritta se manca o è diversa (exe aggiornato).
const RUNNER: &[u8] = include_bytes!("../../../avvia-claude.ps1");
fn runner() -> PathBuf {
    let f = here().join("avvia-claude.ps1");
    if !is_dev() && fs::read(&f).map(|b| b != RUNNER).unwrap_or(true) {
        let _ = fs::write(&f, RUNNER);
    }
    f
}
// ---------- barra di stato e fla ----------
// Ciò che le sessioni avviate da qui trovano già pronto: la barra (claude-stato.exe; per quelle aperte a mano c'è barra.rs)
// e, se l'utente lo accende, il comando fla. I file stanno in <dati>/bin, che avvia-claude.ps1 aggiunge al PATH.
const STATO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/claude-stato.exe"));
const STATO_EXE: &str = "claude-stato.exe";
/// File di fla, uno per uno: nella cartella dei sorgenti ci sono anche lavori e risultati dell'utente (jobs).
const FLA: [(&str, &[u8]); 14] = [
    ("fla.py", include_bytes!("../../../fla/fla.py")),
    ("flow.py", include_bytes!("../../../fla/flow.py")),
    ("paths.py", include_bytes!("../../../fla/paths.py")),
    ("flapoll.py", include_bytes!("../../../fla/flapoll.py")),
    ("freellmapi-ask.js", include_bytes!("../../../fla/freellmapi-ask.js")),
    ("freellm/common.js", include_bytes!("../../../fla/freellm/common.js")),
    ("fla", include_bytes!("../../../fla/comandi/fla")),
    ("fla.cmd", include_bytes!("../../../fla/comandi/fla.cmd")),
    ("plugin/.claude-plugin/plugin.json", include_bytes!("../../../fla/riga/.claude-plugin/plugin.json")),
    ("plugin/types/index.d.ts", include_bytes!("../../../fla/riga/types/index.d.ts")),
    ("plugin/hooks/hooks.json", include_bytes!("../../../fla/comandi/hooks.json")),
    ("plugin/hooks/hook.js", include_bytes!("../../../fla/hook.js")),
    ("plugin/hooks/register.tsx", include_bytes!("../../../fla/riga/hooks/register.tsx")),
    ("plugin/skills/delega/SKILL.md", include_bytes!("../../../fla/skill/SKILL.md")),
];
fn bin_dir() -> PathBuf {
    here().join("bin")
}
fn fla_dir() -> PathBuf {
    bin_dir().join("fla")
}
/// Scrive un file incluso nell'exe se manca o è di un'altra versione. Una sessione aperta può averlo in uso proprio adesso: si riprova.
fn place(p: &Path, b: &[u8]) -> Result<(), String> {
    if fs::read(p).is_ok_and(|x| x == b) {
        return Ok(());
    }
    let dir = p.parent().ok_or("percorso non valido")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{}.{}.tmp", p.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    let mut r = fs::write(&tmp, b).and_then(|_| fs::rename(&tmp, p));
    for _ in 0..10 {
        if r.is_ok() || !tmp.is_file() {
            break;
        }
        std::thread::sleep(Duration::from_millis(60));
        r = fs::rename(&tmp, p);
    }
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r.map_err(|e| e.to_string())
}
/// Mette a posto la barra e prova che parta (un antivirus può bloccarla). L'esito si ricorda; un errore si riprova.
fn stato_ready() -> Result<PathBuf, String> {
    static OK: Mutex<bool> = Mutex::new(false);
    let mut ok = OK.lock().unwrap();
    let exe = bin_dir().join(STATO_EXE);
    if *ok && exe.is_file() {
        return Ok(exe);
    }
    let placed = place(&exe, STATO);
    let _ = fs::create_dir_all(here().join("statusline").join("cache"));
    match hidden_cmd(&exe.to_string_lossy()).arg("--prova").stdin(Stdio::null()).output() {
        Ok(o) if o.status.success() && o.stdout.starts_with(b"claude-stato ") => {
            // la versione di prima funziona comunque: si cambia al prossimo avvio
            *ok = placed.is_ok();
            Ok(exe)
        }
        Ok(o) => Err(format!("{STATO_EXE} non parte ({})", o.status)),
        Err(e) => Err(placed.err().unwrap_or_else(|| e.to_string())),
    }
}
// ---------- controllo del PC ----------
/// Server MCP che vede lo schermo e usa mouse e tastiera (sorgenti in schermo/). Lo avvia Claude Code, solo nelle sessioni in cui è acceso.
const SCHERMO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/claude-schermo.exe"));
/// Nome del server: `computer-use` è riservato a quello di Anthropic, che nel terminale c'è solo su macOS.
const SCHERMO_MCP: &str = "schermo";
/// Con l'impronta nel nome: resta in uso per tutta la sessione, e un exe in uso non si può sostituire.
fn schermo_exe() -> PathBuf {
    bin_dir().join(format!("claude-schermo-{:016x}.exe", fnv1a_bytes(SCHERMO)))
}
/// Mette a posto il server e prova che parta (un antivirus può bloccarlo).
fn schermo_ready() -> Result<PathBuf, String> {
    let exe = schermo_exe();
    place(&exe, SCHERMO)?;
    match hidden_cmd(&exe.to_string_lossy()).arg("--prova").stdin(Stdio::null()).output() {
        Ok(o) if o.status.success() && o.stdout.starts_with(b"claude-schermo ") => Ok(exe),
        Ok(o) => Err(format!("il programma non parte ({})", o.status)),
        Err(e) => Err(e.to_string()),
    }
}
/// File per --mcp-config. Gli strumenti si caricano subito: sono pochi, e cercarli a ogni passo costerebbe di più.
fn schermo_config(exe: &Path) -> Value {
    json!({ "mcpServers": { SCHERMO_MCP: { "type": "stdio", "command": exe.to_string_lossy(), "args": [], "alwaysLoad": true } } })
}
/// Toglie le versioni di prima. Quelle in uso non si lasciano cancellare: tocca alla prossima apertura.
fn schermo_clean(dir: &Path, keep: &Path) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.starts_with("claude-schermo-") && n.ends_with(".exe") && e.path() != keep {
            let _ = fs::remove_file(e.path());
        }
    }
}
/// Perché l'amministratore non lo permette. Con le prime due Claude Code non partirebbe proprio.
fn schermo_blocked(settings: &[Value], managed: &Value, managed_mcp: bool) -> Option<&'static str> {
    let named = |l: &Value| l.as_array().is_some_and(|l| l.iter().any(|x| x["serverName"] == SCHERMO_MCP));
    if managed_mcp || no_plugins(managed) {
        return Some("L'amministratore del PC non permette di aggiungere strumenti a Claude Code");
    }
    if settings.iter().chain([managed]).any(|s| named(&s["deniedMcpServers"])) {
        return Some("Bloccato nelle impostazioni di Claude Code (deniedMcpServers)");
    }
    let only = managed["allowManagedMcpServersOnly"] == json!(true);
    let lists: Vec<&Value> = settings.iter().filter(|_| !only).chain([managed]).map(|s| &s["allowedMcpServers"]).filter(|l| l.is_array()).collect();
    // con un comando nell'elenco conta solo quello, e il nostro percorso non può esserci
    let by_command = lists.iter().filter_map(|l| l.as_array()).flatten().any(|x| x["serverCommand"].is_array());
    (!lists.is_empty() && (by_command || !lists.iter().any(|l| named(l)))).then_some("Non è tra i server MCP permessi dalle impostazioni (allowedMcpServers)")
}
fn managed_mcp() -> bool {
    managed_dir().join("managed-mcp.json").is_file()
}
/// Spento da /mcp in questo progetto: Claude Code se lo ricorda in .claude.json e non lo avvia più finché non si riaccende da lì.
fn schermo_disabled(state: &Value, project: &str) -> bool {
    let key = |s: &str| s.replace('\\', "/").trim_end_matches('/').to_lowercase();
    state["projects"].as_object().into_iter().flatten().filter(|(k, _)| key(k) == key(project)).any(|(_, v)| v["disabledMcpServers"].as_array().is_some_and(|l| l.iter().any(|x| x == SCHERMO_MCP)))
}
/// Disinstallando: chiude i server ancora aperti (solo quelli di questa cartella) e li toglie. Altrimenti Claude potrebbe ancora usare il PC.
fn schermo_end(dir: &Path) {
    let find = "Get-Process claude-schermo-* -ErrorAction SilentlyContinue | Where-Object { $_.Path -and (Split-Path $_.Path) -eq $env:SCHERMO_DIR }";
    let script = format!("$p = @({find}); if ($p) {{ $p | Stop-Process -Force; $p | Wait-Process -Timeout 5 }}");
    let _ = hidden_cmd("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &script]).env("SCHERMO_DIR", dir).stdin(Stdio::null()).output();
    schermo_clean(dir, Path::new(""));
}
/// File nominato in un comando che finisce con `name`, tra virgolette o no: node "C:/x y/statusline.js" -> C:/x y/statusline.js.
fn path_in(command: &str, name: &str) -> Option<PathBuf> {
    let c = command.replace('\\', "/");
    let head = &c[..c.to_ascii_lowercase().find(name)? + name.len()];
    let from = head.rfind(['"', '\'']).or_else(|| head.rfind(' ')).map_or(0, |i| i + 1);
    let p = &head[from..];
    Some(match p.strip_prefix("~/") {
        Some(r) => home().join(r),
        None => PathBuf::from(p),
    })
}
/// fla già collegato a mano nelle impostazioni (com'è sul PC dove nasce): hook che avvisa sulle quote, plugin con la riga degli agenti.
fn fla_wired(settings: &[Value]) -> (bool, bool) {
    let hooks = settings.iter().filter_map(|s| s["hooks"]["UserPromptSubmit"].as_array()).flatten().filter_map(|g| g["hooks"].as_array()).flatten();
    let hook = hooks.flat_map(|h| std::iter::once(&h["command"]).chain(h["args"].as_array().into_iter().flatten())).filter_map(Value::as_str).any(|c| {
        // negli argomenti separati c'è il percorso e basta, anche con spazi
        c.replace('\\', "/").ends_with("fla/hook.js") && Path::new(c).is_file() || path_in(c, "fla/hook.js").is_some_and(|p| p.is_file())
    });
    let riga = settings.iter().filter_map(|s| s["env"]["CLAUDE_CODE_PLUGIN_DIRS"].as_str()).flat_map(|d| d.split(';')).any(|d| {
        d.replace('\\', "/").trim_end_matches('/').ends_with("fla/riga") && Path::new(d).is_dir()
    });
    (hook, riga)
}
/// Impostazioni che valgono per una sessione: account, progetto, locali.
fn session_settings(cfg: &Path, project: &Path) -> Vec<Value> {
    let pc = project.join(".claude");
    [cfg.join("settings.json"), pc.join("settings.json"), pc.join("settings.local.json")].iter().filter_map(|f| read_json(f)).collect()
}
fn managed_dir() -> PathBuf {
    PathBuf::from(std::env::var("ProgramFiles").unwrap_or_default()).join("ClaudeCode")
}
/// Unisce come Claude Code: valori singoli, vince l'ultimo; elenchi insieme, senza doppioni; blocchi chiave per chiave.
fn merge_policy(a: &mut Value, b: Value) {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => b.into_iter().for_each(|(k, v)| merge_policy(a.entry(k).or_insert(Value::Null), v)),
        (Value::Array(a), Value::Array(b)) => b.into_iter().for_each(|v| if !a.contains(&v) { a.push(v) }),
        (a, b) => *a = b,
    }
}
/// managed-settings.json, poi i file di managed-settings.d in ordine alfabetico.
fn managed_files(dir: &Path) -> Value {
    let mut v = read_json(&dir.join("managed-settings.json")).unwrap_or(Value::Null);
    let mut more: Vec<PathBuf> = fs::read_dir(dir.join("managed-settings.d")).into_iter().flatten().flatten().map(|e| e.path()).collect();
    more.retain(|p| p.extension().is_some_and(|x| x == "json") && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')));
    more.sort();
    more.iter().filter_map(|p| read_json(p)).for_each(|x| merge_policy(&mut v, x));
    v
}
/// Vale la prima fonte che dice qualcosa, a meno che chiedano di unirle. `sources`: dalla più forte.
fn policy(sources: Vec<Value>) -> Value {
    let says = |v: &Value| v.as_object().is_some_and(|o| o.iter().any(|(k, v)| !v.is_null() && k != "wslInheritsWindowsSettings" && k != "managedSourcesBehavior"));
    if sources.iter().any(|v| v["managedSourcesBehavior"] == "merge") {
        let mut out = Value::Null;
        sources.into_iter().rev().filter(|v| v.is_object()).for_each(|v| merge_policy(&mut out, v));
        return out;
    }
    sources.into_iter().find(says).unwrap_or(Value::Null)
}
/// Impostazioni dell'amministratore: registro del PC, file, registro dell'utente. Quelle mandate da claude.ai non si vedono da qui.
fn managed() -> Value {
    let reg = |user| win::claude_policy(user).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    policy(vec![reg(false), managed_files(&managed_dir()), reg(true)])
}
/// Da questa versione Claude Code dà alla barra i limiti del piano.
const LIMITS_MIN: [u32; 3] = [2, 1, 80];
/// Aggiunge a --settings la barra. --settings vale più dell'account e del progetto: è sempre la nostra, anche se /statusline ne ha
/// creata un'altra. Con gli hook spenti Claude Code spegne anche la barra.
fn with_indicator(mut v: Value, exe: &Path) -> Value {
    if v["disableAllHooks"] != json!(true) {
        v["statusLine"] = json!({ "type": "command", "command": barra::command_or_name(exe), "refreshInterval": 30 });
    }
    v
}
/// Oltre questi token Claude Code riassume la conversazione. Di suo, con i modelli da 1M, la lascia crescere molto di più e ogni
/// messaggio la rilegge tutta: è la voce che consuma di più. Chi ha già scelto una soglia tiene la sua.
const COMPACT_AT: &str = "300000";
fn with_compact(mut v: Value, settings: &[Value], sys: &dyn Fn(&str) -> Option<String>) -> Value {
    let keys = ["CLAUDE_CODE_AUTO_COMPACT_WINDOW", "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE"];
    let chosen = settings.iter().any(|s| !s["autoCompactWindow"].is_null() || keys.iter().any(|k| !s["env"][k].is_null()));
    if !chosen && sys(keys[1]).is_none() {
        // --settings vale più dell'ambiente: la soglia messa in Windows va ripetuta qui
        v["env"][keys[0]] = json!(sys(keys[0]).unwrap_or_else(|| COMPACT_AT.to_string()));
    }
    v
}
/// Ultracode con fla: gli agenti sono i modelli gratuiti di `fla flow`, non i workflow di Claude, che consumano quota.
/// Passa dalla riga di comando di PowerShell e di wt: niente virgolette, punti e virgola, dollari o apici inversi.
const FLA_ULTRA: &str = "Ultracode con fla: dividi ogni lavoro importante in più agenti e lanciali con il comando fla flow (skill delega), mai con agenti o workflow di Claude. A Claude restano interfacce, architettura critica, sicurezza e controllo finale dei risultati. Se fla fallisce, continua Claude da solo.";
/// Le opzioni da dare a Claude Code: con fla ultracode resta spento e i workflow non si caricano nemmeno.
fn fla_ultra_settings(opts: &LaunchOpts, user_settings: &Value) -> Value {
    let mut v = settings_json(&LaunchOpts { ultracode: false, ..opts.clone() }, user_settings);
    v["enableWorkflows"] = json!(false);
    v
}
/// "2.1.354" è almeno `min`?
fn at_least(version: &str, min: [u32; 3]) -> bool {
    let n: Vec<u32> = version.split('.').map_while(|x| x.parse().ok()).collect();
    n.len() == 3 && n[..] >= min[..]
}
/// Versione di Claude Code che carica un plugin come quello di fla.
const PLUGIN_MIN: [u32; 3] = [2, 1, 287];
/// Con questa impostazione dell'amministratore Claude Code non partirebbe proprio con --plugin-dir.
fn no_plugins(managed: &Value) -> bool {
    managed["disableSideloadFlags"] == json!(true)
}
/// Cartella del plugin di fla per questa sessione, se è acceso e non è già collegato a mano.
fn fla_plugin(settings: &[Value], version: &str, managed: &Value) -> Option<PathBuf> {
    let (hook, riga) = fla_wired(settings);
    let dir = fla_dir().join("plugin");
    (!hook && !riga && dir.is_dir() && at_least(version, PLUGIN_MIN) && !no_plugins(managed)).then_some(dir)
}
/// Cosa manca perché fla funzioni su questo PC. Python e Node si provano: WindowsApps ha un python.exe finto e node:sqlite c'è dalla 22.13.
fn fla_missing() -> Vec<&'static str> {
    let works = |prog: &str, args: &[&str]| hidden_cmd(prog).args(args).stdin(Stdio::null()).output().is_ok_and(|o| o.status.success());
    let db = PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("FreeLLMAPI").join("freeapi.db");
    let mut v = vec![];
    if !db.is_file() {
        v.push("FreeLLMAPI, aperto almeno una volta");
    }
    if !works("py", &["-3", "-c", "import sys; sys.exit(sys.version_info < (3, 9))"]) {
        v.push("Python 3 da python.org");
    }
    if !works("node", &["-e", "require('node:sqlite')"]) {
        v.push("Node.js 22.13 o più recente");
    }
    if !at_least(&cli().version, PLUGIN_MIN) {
        v.push("Claude Code 2.1.287 o più recente");
    }
    if no_plugins(&managed()) {
        v.push("il permesso dell'amministratore per i plugin");
    }
    v
}
/// Perché la barra, e con lei i limiti, non c'è: off (spenta qui), blocked, hooks (Claude Code spegne anche lei), old. Altrimenti on.
fn bar_state(on: bool, ready: bool, settings: &[Value], managed: &Value, version: &str) -> &'static str {
    let no_hooks = settings.iter().rev().find_map(|s| s["disableAllHooks"].as_bool()) == Some(true)
        || ["disableAllHooks", "allowManagedHooksOnly"].iter().any(|k| managed[k] == json!(true));
    if !on {
        "off"
    } else if !ready {
        "blocked"
    } else if no_hooks {
        "hooks"
    } else if !version.is_empty() && !at_least(version, LIMITS_MIN) {
        "old"
    } else {
        "on"
    }
}
fn bar_now(on: bool, settings: &[Value]) -> (&'static str, Option<String>) {
    let ready = stato_ready();
    (bar_state(on, ready.is_ok(), settings, &managed(), &cli().version), ready.err())
}
/// Barra e fla per Impostazioni. bar: bar_state; outside: c'è anche nelle sessioni aperte a mano. fla: wired (collegato a mano), on, off.
#[tauri::command(async)]
fn extras() -> Value {
    extras_for(barra::on().unwrap_or(true))
}
fn extras_for(on: bool) -> Value {
    let settings: Vec<Value> = read_json(&claude_dir().join("settings.json")).into_iter().collect();
    let (bar, blocked) = bar_now(on, &settings);
    let outside = settings.iter().filter_map(|s| s["statusLine"]["command"].as_str()).any(barra::alive);
    let wired = fla_wired(&settings);
    let fla = if wired.0 || wired.1 { "wired" } else if fla_on() { "on" } else { "off" };
    json!({ "bar": bar, "outside": outside, "error": blocked.or_else(barra::error), "fla": fla, "missing": if fla == "wired" { vec![] } else { fla_missing() } })
}
/// Accende fla (ne scrive i file) o lo spegne (toglie solo quelli: i lavori in jobs restano).
#[tauri::command(async)]
fn set_fla(on: bool) -> Result<Value, String> {
    if on {
        let miss = fla_missing();
        if !miss.is_empty() {
            return Err(format!("Per fla serve: {}", miss.join("; ")));
        }
        fla_place()?;
    } else {
        // il plugin resta: le sessioni aperte lo stanno usando. Lo toglie refresh_extras
        for (f, _) in FLA.into_iter().filter(|(f, _)| !f.starts_with("plugin/")) {
            let p = fla_dir().join(f);
            if p.exists() {
                fs::remove_file(&p).map_err(|e| format!("{f}: {e}"))?;
            }
        }
        let _ = fs::remove_dir_all(fla_dir().join("__pycache__"));
    }
    Ok(extras())
}
fn fla_on() -> bool {
    fla_dir().join("fla.py").is_file()
}
fn fla_place() -> Result<(), String> {
    FLA.into_iter().try_for_each(|(f, b)| place(&fla_dir().join(f), b).map_err(|e| format!("{f}: {e}")))
}
/// All'apertura del launcher: barra pronta e collegata, fla aggiornato se è acceso.
fn refresh_extras() {
    let _ = stato_ready();
    // fino alla 5.4.2 la barra teneva qui la modalità di ogni sessione
    let _ = fs::remove_dir_all(here().join("statusline").join("cache").join("mode"));
    if let Some(on) = barra::on() {
        barra::sync(on);
    }
    schermo_clean(&bin_dir(), &schermo_exe());
    if fla_on() {
        let _ = fla_place();
    } else if open_sessions().is_empty() {
        let _ = fs::remove_dir_all(fla_dir().join("plugin"));
    }
}

/// Profilo "Claude" di Windows Terminal (creato a mano su questo PC): se manca, wt usa quello predefinito.
fn wt_claude_profile() -> bool {
    let la = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default());
    let mut files = vec![la.join("Microsoft").join("Windows Terminal").join("settings.json")];
    for e in fs::read_dir(la.join("Packages")).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with("Microsoft.WindowsTerminal") {
            files.push(e.path().join("LocalState").join("settings.json"));
        }
    }
    files.iter().filter_map(|f| read_text_file(f)).any(|t| t.contains("\"name\": \"Claude\"") || t.contains("\"name\":\"Claude\""))
}
/// Cartella tra virgolette nella riga di comando di wt/powershell: senza '\' finali, che renderebbero letterale
/// la virgoletta di chiusura ("D:\"); la radice di un disco diventa D:\. perché "D:" sarebbe la cartella corrente di quel disco.
fn dir_arg(p: &str) -> String {
    let t = p.trim().trim_end_matches('\\');
    if t.len() == 2 && t.ends_with(':') {
        format!("{t}\\.")
    } else {
        t.to_string()
    }
}
#[derive(Deserialize, Default, Clone)]
#[serde(default, rename_all = "camelCase")]
struct LaunchOff {
    claudemd: Vec<String>,
    memory: bool,
    hooks: bool,
    plugins: Vec<String>,
    skills: Vec<String>,
    mcp: Vec<String>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default, rename_all = "camelCase")]
struct LaunchOpts {
    path: String,
    session: Option<String>,
    model: String,
    effort: String,
    ultracode: bool,
    /// Controllo del PC: aggiunge il server `schermo`.
    screen: bool,
    perm: String,
    speed: String,
    language: Option<String>,
    off: LaunchOff,
    account: Option<String>,
    prompt: Option<String>,
    /// Shell nel riquadro in basso: "" (nessuna), powershell, cmd, gitbash, wsl.
    shell: String,
    /// Nome e colore della scheda di Windows Terminal: progetto e sua linea ("#rrggbb").
    title: String,
    color: String,
    /// Con `session`: apre una copia della conversazione e lascia com'è l'originale.
    fork: bool,
    /// ID (UUID) della sessione che nasce, nuova o copia.
    new_id: Option<String>,
    /// Nome della finestra di Windows Terminal, diverso a ogni avvio: con lo stesso nome la si ritrova (focus_session).
    window: Option<String>,
}

/// Le impostazioni del progetto valgono più di quelle dell'account: senza guardarle, un progetto con
/// `ultracode: true` partirebbe acceso anche con l'interruttore spento. Lo stesso per velocità, lingua e workflow.
fn with_project_settings(user: Option<Value>, project: &Path) -> Value {
    let mut v = user.filter(Value::is_object).unwrap_or_else(|| json!({}));
    for f in ["settings.json", "settings.local.json"] {
        let Some(s) = read_json(&project.join(".claude").join(f)) else { continue };
        for k in ["ultracode", "fastMode", "language", "enableWorkflows"] {
            if let Some(x) = s.get(k).filter(|x| !x.is_null()) {
                v[k] = x.clone();
            }
        }
    }
    v
}

fn settings_json(opts: &LaunchOpts, user_settings: &Value) -> Value {
    let mut v = serde_json::Map::new();

    // Standard esplicito: se /fast ha salvato fastMode=true, la sessione non parte veloce di nascosto
    if opts.speed == "fast" {
        v.insert("fastMode".to_string(), json!(true));
    } else if user_settings["fastMode"].as_bool() == Some(true) {
        v.insert("fastMode".to_string(), json!(false));
    }

    // Chiave a parte, non `--effort ultracode`: quello porterebbe lo sforzo a xhigh. Spento esplicito come sopra.
    if opts.ultracode {
        v.insert("ultracode".to_string(), json!(true));
        // senza i workflow ultracode non fa niente, e sul piano Pro sono spenti finché non lo si chiede: accesi solo per questa sessione
        if user_settings["enableWorkflows"] != json!(true) {
            v.insert("enableWorkflows".to_string(), json!(true));
        }
    } else if user_settings["ultracode"].as_bool() == Some(true) {
        v.insert("ultracode".to_string(), json!(false));
    }

    // il permesso lo chiede il server, app per app: qui si chiederebbe due volte
    if opts.screen {
        v.insert("permissions".to_string(), json!({ "allow": [format!("mcp__{SCHERMO_MCP}")] }));
    }

    if let Some(lang) = opts.language.as_deref().filter(|l| !l.is_empty()) {
        if user_settings["language"].as_str() != Some(lang) {
            v.insert("language".to_string(), json!(lang));
        }
    }

    if !opts.off.plugins.is_empty() {
        let mut m = serde_json::Map::new();
        for p in &opts.off.plugins {
            m.insert(p.clone(), json!(false));
        }
        v.insert("enabledPlugins".to_string(), Value::Object(m));
    }

    if !opts.off.skills.is_empty() {
        let mut m = serde_json::Map::new();
        for s in &opts.off.skills {
            m.insert(s.clone(), json!("off"));
        }
        v.insert("skillOverrides".to_string(), Value::Object(m));
    }

    if !opts.off.claudemd.is_empty() {
        let arr: Vec<Value> = opts.off.claudemd.iter().map(|s| json!(s)).collect();
        v.insert("claudeMdExcludes".to_string(), Value::Array(arr));
    }

    if opts.off.memory {
        v.insert("autoMemoryEnabled".to_string(), json!(false));
    }

    if !opts.off.mcp.is_empty() {
        let arr: Vec<Value> = opts.off.mcp.iter().map(|n| json!({"serverName": n})).collect();
        v.insert("deniedMcpServers".to_string(), Value::Array(arr));
    }

    if opts.off.hooks {
        v.insert("disableAllHooks".to_string(), json!(true));
    }

    Value::Object(v)
}

fn fnv1a_64(data: &str) -> u64 {
    fnv1a_bytes(data.as_bytes())
}
fn fnv1a_bytes(data: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in data {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn settings_file(v: &Value) -> Result<PathBuf, String> {
    let text = serde_json::to_string(v).map_err(|e| e.to_string())?;
    let h = fnv1a_64(&text);
    let h16 = format!("{:016x}", h);
    let dir = std::env::temp_dir().join("claude-launcher");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join(format!("launch-{}.json", h16));
    let existing = read_text_file(&p).unwrap_or_default();
    let day: u64 = 24 * 3600 * 1000;
    let now = ms(SystemTime::now());
    // riscritto anche se uguale ma vecchio: la data dice alla pulizia che è ancora in uso
    if existing != text || now.saturating_sub(mtime(&p)) > day {
        fs::write(&p, text).map_err(|e| e.to_string())?;
    }
    clean_old(&dir, now.saturating_sub(30 * day));
    Ok(p)
}
/// Toglie i launch-*.json non usati da prima di `limit` (millisecondi).
fn clean_old(dir: &Path, limit: u64) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.starts_with("launch-") && n.ends_with(".json") && mtime(&e.path()) < limit {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// `mcp`: file del controllo del PC. Va per primo: --mcp-config prende tutti i valori fino all'opzione dopo, e in fondo si mangerebbe il messaggio iniziale.
fn claude_args(opts: &LaunchOpts, settings: Option<&Path>, mcp: Option<&Path>) -> Vec<String> {
    let mut a = Vec::new();
    if let Some(p) = mcp {
        a.push("--mcp-config".to_string());
        a.push(p.to_string_lossy().to_string());
    }
    if !opts.model.is_empty() {
        a.push("--model".to_string());
        a.push(opts.model.clone());
    }
    if !opts.effort.is_empty() {
        a.push("--effort".to_string());
        a.push(opts.effort.clone());
    }
    // anche "default" (Chiedi sempre): senza, varrebbe il defaultMode delle impostazioni
    if !opts.perm.is_empty() {
        a.push("--permission-mode".to_string());
        a.push(opts.perm.clone());
    }
    let session = opts.session.as_deref().filter(|s| !s.is_empty());
    if let Some(s) = session {
        a.push("--resume".to_string());
        a.push(s.to_string());
        if opts.fork {
            a.push("--fork-session".to_string());
        }
    }
    // riprendendo l'originale l'id resta il suo
    if let Some(id) = opts.new_id.as_deref().filter(|id| is_uuid(id) && (session.is_none() || opts.fork)) {
        a.push("--session-id".to_string());
        a.push(id.to_string());
    }
    if let Some(p) = settings {
        a.push("--settings".to_string());
        a.push(p.to_string_lossy().to_string());
    }
    a
}

/// bash.exe di Git per Windows: cartelle di installazione solite, poi accanto al git.exe del PATH.
fn git_bash() -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = [("ProgramFiles", "Git"), ("LOCALAPPDATA", "Programs\\Git")]
        .iter()
        .filter_map(|(k, d)| std::env::var_os(k).map(|r| PathBuf::from(r).join(d)))
        .collect();
    if let Some(d) = in_path("git.exe").and_then(|g| g.parent().and_then(Path::parent).map(Path::to_path_buf)) {
        v.push(d);
    }
    v.into_iter().map(|d| d.join("bin").join("bash.exe")).find(|p| p.is_file())
}
fn in_path(exe: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(exe)).find(|e| e.is_file()))
}
/// Riga di comando della shell nel riquadro in basso; None = nessun riquadro.
fn shell_cmd(kind: &str) -> Result<Option<String>, String> {
    Ok(Some(match kind {
        "" => return Ok(None),
        "powershell" => "powershell.exe -NoLogo".to_string(),
        "cmd" => "cmd.exe".to_string(),
        "gitbash" => format!("\"{}\" -i -l", git_bash().ok_or("Git Bash non trovato: scegli un'altra shell in Impostazioni")?.display()),
        "wsl" => "wsl.exe".to_string(),
        _ => return Err("shell sconosciuta".to_string()),
    }))
}
/// Shell disponibili su questo PC. WSL solo con una distribuzione installata (wsl.exe c'è sempre).
#[tauri::command(async)]
fn shells() -> Vec<&'static str> {
    let mut v = vec!["powershell", "cmd"];
    if git_bash().is_some() {
        v.push("gitbash");
    }
    if hidden_cmd("wsl.exe").args(["-l", "-q"]).output().is_ok_and(|o| o.status.success() && o.stdout.iter().any(|b| b.is_ascii_alphanumeric())) {
        v.push("wsl");
    }
    v
}
fn is_uuid(s: &str) -> bool {
    s.len() == 36 && s.char_indices().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == '-' } else { c.is_ascii_hexdigit() })
}
/// Nome di finestra scelto dalla pagina: "cl-", inizio dell'id, ora dell'avvio. Finisce nella riga di comando di wt.
fn is_window(s: &str) -> bool {
    s.len() <= 32 && s.strip_prefix("cl-").is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
}
/// "#rrggbb" valido per --tabColor.
fn hex_color(s: &str) -> Option<&str> {
    (s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())).then_some(s)
}
/// Scheda e finestra in cui parte una sessione.
#[derive(Default)]
struct Tab<'a> {
    window: Option<String>,
    title: &'a str,
    color: &'a str,
}
/// Argomenti di wt.exe. `;` separa i comandi di wt anche tra virgolette: nei valori va scritto `\;`.
fn wt_line(claude_profile: bool, tab: &Tab, dir: &str, claude: &str, shell: Option<&str>) -> String {
    let esc = |s: &str| s.replace(';', "\\;");
    let mut l = tab.window.as_ref().map(|w| format!("-w {w} new-tab ")).unwrap_or_default();
    if claude_profile {
        l.push_str("-p Claude ");
    }
    // un nome di cartella non ha virgolette; una '\' finale renderebbe letterale quella di chiusura
    let title: String = tab.title.chars().filter(|c| !c.is_control() && *c != '"').collect();
    let title = title.trim().trim_start_matches('-').trim_end_matches('\\');
    if !title.is_empty() {
        l.push_str(&format!("--title \"{}\" ", esc(title)));
    }
    if let Some(c) = hex_color(tab.color) {
        l.push_str(&format!("--tabColor \"{c}\" "));
    }
    l.push_str(&format!("-d \"{}\" powershell {}", esc(dir), esc(claude)));
    if let Some(sh) = shell {
        // riquadro in basso al 30%, poi si torna su Claude
        l.push_str(&format!(" ; split-pane -H -s 0.3 -d \"{}\" {} ; move-focus up", esc(dir), esc(sh)));
    }
    l
}

/// { wt: aperta in Windows Terminal o nella console, bar: perché la barra non parte, screen: perché manca il controllo del PC }.
#[tauri::command(async)]
fn launch(opts: LaunchOpts) -> Result<Value, String> {
    let mut opts = opts;
    if !Path::new(&opts.path).is_dir() {
        return Err(format!("La cartella non c'è (disco scollegato o cartella spostata): {}", opts.path));
    }
    let shell = shell_cmd(&opts.shell)?;
    let acct_dir = opts
        .account
        .as_deref()
        .map(|d| d.trim())
        .filter(|d| !d.is_empty())
        .map(PathBuf::from);
    let cfg_dir = acct_dir.clone().unwrap_or_else(default_claude_dir);
    let user_settings = with_project_settings(read_json(&cfg_dir.join("settings.json")), Path::new(&opts.path));
    let settings = session_settings(&cfg_dir, Path::new(&opts.path));
    let managed = managed();
    // come la barra: se il controllo del PC non parte la sessione si apre senza, e l'interfaccia lo dice
    let (mut mcp, mut no_screen) = (None, None);
    if opts.screen {
        match schermo_blocked(&settings, &managed, managed_mcp()).map_or_else(schermo_ready, |w| Err(w.to_string())).and_then(|exe| settings_file(&schermo_config(&exe))) {
            Ok(f) => {
                mcp = Some(f);
                // si passa lo stesso: da /mcp si può riaccendere solo un server che c'è
                let state = if cfg_dir == home().join(".claude") { home().join(".claude.json") } else { cfg_dir.join(".claude.json") };
                if read_json(&state).is_some_and(|s| schermo_disabled(&s, &opts.path)) {
                    no_screen = Some("l'hai spento da /mcp in questo progetto, riaccendilo da lì".into());
                }
            }
            Err(e) => {
                opts.screen = false;
                no_screen = Some(e);
            }
        }
    }
    let plugin = if fla_on() && !opts.off.hooks { fla_plugin(&settings, &cli().version, &managed) } else { None };
    let fla_ultra = opts.ultracode && (plugin.is_some() || fla_wired(&settings).0);
    let v = if fla_ultra { fla_ultra_settings(&opts, &user_settings) } else { settings_json(&opts, &user_settings) };
    let mut v = with_compact(v, &[settings.as_slice(), &[managed.clone()]].concat(), &|k| std::env::var(k).ok());
    // se la barra non parte la sessione si apre lo stesso, senza, e l'interfaccia lo dice
    let mut no_bar = None;
    let bar = barra::on();
    if bar != Some(false) {
        match stato_ready() {
            Ok(exe) => v = with_indicator(v, &exe),
            Err(e) => no_bar = Some(e),
        }
        if bar.is_some() {
            barra::sync(true);
        }
    }
    // --settings solo se serve qualcosa
    let settings_path = if v.as_object().is_some_and(|o| !o.is_empty()) { Some(settings_file(&v)?) } else { None };
    let mut args = claude_args(&opts, settings_path.as_deref(), mcp.as_deref());
    if let Some(d) = &plugin {
        args.extend(["--plugin-dir".to_string(), d.to_string_lossy().to_string()]);
    }
    if fla_ultra {
        args.extend(["--append-system-prompt".to_string(), FLA_ULTRA.to_string()]);
    }

    let dir = dir_arg(&opts.path);
    let mut s = format!("-NoProfile -ExecutionPolicy Bypass -File \"{}\" -WorkDir \"{}\"", runner().display(), dir);
    // account non predefinito: lo script imposta CLAUDE_CONFIG_DIR (senza '\' finali, che renderebbero letterale la virgoletta)
    if let Some(d) = &acct_dir {
        let d = d.to_string_lossy();
        let d = d.trim_end_matches('\\');
        s.push_str(&format!(" -ConfigDir \"{}\"", d));
    }
    // lo stesso claude.exe di cui il launcher conosce versione e modalità
    if let Ok(exe) = claude_exe() {
        s.push_str(&format!(" -Exe \"{}\"", exe.display()));
    }
    // solo per l'indicatore: a Claude Code lo dice --settings. Con i workflow bloccati non parte, e la barra non deve dirlo acceso
    if fla_ultra || opts.ultracode && !workflows_blocked(&settings, &managed) {
        s.push_str(" -Ultracode");
    }
    for a in args {
        s.push(' ');
        if a.contains(' ') {
            s.push_str(&format!("\"{}\"", a));
        } else {
            s.push_str(&a);
        }
    }

    // una '\' finale renderebbe letterale la virgoletta di chiusura
    if let Some(p) = opts.prompt.as_deref().map(|p| p.trim_end_matches(['\\', ' '])).filter(|p| !p.trim().is_empty()) {
        s.push_str(&format!(" \"{}\"", p.replace('"', "'")));
    }

    let mut c = Command::new("wt.exe");
    #[cfg(windows)]
    {
        let tab = Tab { window: opts.window.clone().filter(|w| is_window(w)), title: &opts.title, color: &opts.color };
        c.raw_arg(wt_line(wt_claude_profile(), &tab, &dir, &s, shell.as_deref()));
    }
    if c.spawn().is_ok() {
        return Ok(json!({ "wt": true, "bar": no_bar, "screen": no_screen }));
    }

    let mut c = Command::new("powershell.exe");
    #[cfg(windows)]
    c.raw_arg(&s).creation_flags(NEW_CONSOLE);
    c.spawn().map(|_| json!({ "wt": false, "bar": no_bar, "screen": no_screen })).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_code(path: String) -> Result<(), String> {
    if !Path::new(&path).exists() {
        return Err(format!("La cartella non c'è: {path}"));
    }
    // code.cmd per intero: Command mette al sicuro gli argomenti dei file .cmd (es. '&' nel percorso)
    let code = in_path("code.cmd").ok_or("VS Code non trovato: serve il comando «code» nel PATH")?;
    hidden_cmd(&code.to_string_lossy()).arg(&path).spawn().map(|_| ()).map_err(|e| e.to_string())
}
/// La cartella dei progetti di partenza nasce col primo progetto: aprendola prima, si crea. Una scelta dall'utente e sparita no:
/// può essere su un disco staccato, o rinominata.
fn ready_dir(p: &Path, settings: &Value) -> Result<(), String> {
    if p.exists() {
        return Ok(());
    }
    if norm(&p.to_string_lossy()) == norm(&base_from(&Value::Null).to_string_lossy()) && base_from(settings) == base_from(&Value::Null) {
        return fs::create_dir_all(p).map_err(|e| format!("Cartella non creata: {e}"));
    }
    Err(format!("La cartella non c'è: {}", p.display()))
}
#[tauri::command]
fn open_dir(path: String) -> Result<(), String> {
    ready_dir(Path::new(&path), &load_db_raw()["settings"])?;
    let mut c = Command::new("explorer.exe");
    // sempre tra virgolette: explorer divide gli argomenti alle virgole
    #[cfg(windows)]
    c.raw_arg(format!("\"{path}\""));
    c.spawn().map(|_| ()).map_err(|e| e.to_string())
}
// ---------- account ----------
// Ogni account aggiuntivo è una cartella di configurazione di Claude Code (CLAUDE_CONFIG_DIR) con accesso,
// sessioni, impostazioni e plugin propri. Il launcher non legge né scrive credenziali: usa `claude auth`.

/// Ambiente dei comandi della CLI per un account: CLAUDE_CONFIG_DIR = cartella dell'account (None o vuota = predefinito: l'ambiente
/// resta com'è). Le variabili di una eventuale sessione Claude padre le ha già tolte drop_session_env; le CLAUDE_CODE_* che restano
/// le ha messe l'utente in Windows (accesso, Bedrock, Git Bash) e servono.
fn cli_env(c: &mut Command, dir: &Option<String>) {
    if let Some(d) = dir.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        c.env("CLAUDE_CONFIG_DIR", d);
    }
}

/// Cambia l'account in uso (cartella di configurazione; None = predefinito). Il frontend lo salva anche in projects.json.
#[tauri::command]
fn set_account(dir: Option<String>) -> Result<(), String> {
    let d = dir.map(|d| d.trim().trim_end_matches('\\').to_string()).filter(|d| !d.is_empty()).map(PathBuf::from);
    if d.as_ref().is_some_and(|p| !p.is_absolute()) {
        return Err("cartella dell'account non valida".to_string());
    }
    *account().lock().unwrap() = d;
    Ok(())
}

/// Nome della cartella di un account: minuscole, lettere e cifre ASCII, un '-' al posto del resto, max 32 caratteri.
fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
    }
    let s: String = s.chars().take(32).collect();
    s.trim_end_matches('-').to_string()
}

/// settings.json copiato in un account nuovo: senza le chiavi che gli farebbero usare l'accesso del predefinito.
fn sanitize_settings(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        // comandi che producono credenziali (chiave API, AWS)
        for k in ["apiKeyHelper", "awsAuthRefresh", "awsCredentialExport"] {
            o.shift_remove(k);
        }
        if let Some(env) = o.get_mut("env").and_then(Value::as_object_mut) {
            for k in [
                "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN", "CLAUDE_CODE_OAUTH_REFRESH_TOKEN", "CLAUDE_CONFIG_DIR",
                // Bedrock, Vertex, Foundry: chiavi e scelta del provider restano dell'account da cui si copia
                "AWS_BEARER_TOKEN_BEDROCK", "ANTHROPIC_FOUNDRY_API_KEY", "AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY", "AWS_SESSION_TOKEN",
                "CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_FOUNDRY",
            ] {
                env.shift_remove(k);
            }
        }
    }
    v
}

/// Copia una cartella (skill, comandi, agenti) senza sovrascrivere; profondità limitata contro i collegamenti circolari.
fn copy_tree(from: &Path, to: &Path, depth: usize) {
    let Ok(rd) = fs::read_dir(from) else { return };
    let _ = fs::create_dir_all(to);
    for e in rd.flatten() {
        let (p, q) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            if depth > 0 {
                copy_tree(&p, &q, depth - 1);
            }
        } else if !q.exists() {
            let _ = fs::copy(&p, &q);
        }
    }
}

/// Copia CLAUDE.md e i file che importa (@REGOLE.md), che Claude Code cerca accanto a lui. Mai fuori da `to`.
fn copy_claude_md(from: &Path, to: &Path) {
    let md = from.join("CLAUDE.md");
    let Some(text) = read_text_file(&md) else { return };
    let _ = fs::copy(&md, to.join("CLAUDE.md"));
    for (p, _) in md_imports(&md, &text, 0, &mut vec![]) {
        let Ok(rel) = p.strip_prefix(from) else { continue };
        if rel.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
            let q = to.join(rel);
            let _ = q.parent().map(fs::create_dir_all);
            let _ = fs::copy(&p, &q);
        }
    }
}

/// Nuovo account: cartella %USERPROFILE%\.claude-<nome>; se esiste già (es. usata a mano con CLAUDE_CONFIG_DIR) la riusa com'è.
/// copy: dal predefinito copia settings.json (senza chiavi di accesso), CLAUDE.md, skill, comandi e agenti.
/// Mai credenziali, .claude.json, sessioni o plugin: l'accesso si fa con `claude auth login`.
#[tauri::command(async)]
fn account_create(name: String, copy: bool) -> Result<Value, String> {
    let s = slug(&name);
    if s.is_empty() {
        return Err("Usa lettere o cifre nel nome".to_string());
    }
    let dir = home().join(format!(".claude-{s}"));
    if !dir.exists() {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        if copy {
            let src = default_claude_dir();
            if let Some(mut v) = read_json(&src.join("settings.json")) {
                let bar = barra::original(&src, &v["statusLine"]);
                if let Some(o) = v.as_object_mut() {
                    o.shift_remove("statusLine");
                    if !bar.is_null() {
                        o.insert("statusLine".into(), bar);
                    }
                }
                let _ = fs::write(dir.join("settings.json"), serde_json::to_string_pretty(&sanitize_settings(v)).unwrap_or_default());
            }
            copy_claude_md(&src, &dir);
            for sub in ["skills", "commands", "agents"] {
                copy_tree(&src.join(sub), &dir.join(sub), 8);
            }
        }
    }
    barra::put_new(&dir);
    Ok(json!({ "id": s, "name": name.trim(), "dir": dir }))
}

/// `claude auth status` dell'account (JSON: loggedIn, email, subscriptionType, …). Nessuna credenziale passa di qui.
#[tauri::command]
async fn account_status(dir: Option<String>) -> Value {
    tauri::async_runtime::spawn_blocking(move || {
        let Ok(exe) = claude_exe() else { return json!({ "loggedIn": false, "missing": true }) };
        let mut c = hidden_cmd(&exe.to_string_lossy());
        c.args(["auth", "status"]).env("NO_COLOR", "1").stdin(Stdio::null());
        cli_env(&mut c, &dir);
        match c.output() {
            Ok(o) => {
                let out = String::from_utf8_lossy(&o.stdout).to_string();
                let parsed = match (out.find('{'), out.rfind('}')) {
                    (Some(a), Some(b)) if b > a => serde_json::from_str::<Value>(&out[a..=b]).ok().filter(Value::is_object),
                    _ => None,
                };
                parsed.unwrap_or_else(|| json!({ "loggedIn": false, "error": String::from_utf8_lossy(&o.stderr).trim().to_string() }))
            }
            Err(e) => json!({ "loggedIn": false, "error": e.to_string() }),
        }
    })
    .await
    .unwrap_or(Value::Null)
}

/// `claude auth logout` dell'account: Claude Code dimentica l'accesso salvato nella sua cartella.
#[tauri::command]
async fn account_logout(dir: Option<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let exe = claude_exe()?;
        let mut c = hidden_cmd(&exe.to_string_lossy());
        c.args(["auth", "logout"]).env("NO_COLOR", "1").stdin(Stdio::null());
        cli_env(&mut c, &dir);
        let o = c.output().map_err(|e| e.to_string())?;
        if o.status.success() {
            return Ok(());
        }
        let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
        Err(if err.is_empty() { String::from_utf8_lossy(&o.stdout).trim().to_string() } else { err })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// `claude auth login` in una finestra console visibile: apre il browser (se non può, chiede di incollare il codice).
/// Restituisce il codice di uscita quando la finestra si chiude.
#[tauri::command]
async fn account_login(dir: Option<String>) -> Result<Option<i32>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let exe = claude_exe()?;
        let _wait = update::Waiting::new();
        let mut c = Command::new(&exe);
        c.args(["auth", "login"]);
        cli_env(&mut c, &dir);
        #[cfg(windows)]
        c.creation_flags(NEW_CONSOLE);
        let st = c.spawn().and_then(|mut ch| ch.wait()).map_err(|e| e.to_string())?;
        Ok(st.code())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// claude.exe in uso e la sua versione (prima riga di `claude --version`), o null.
fn claude_info_now() -> Value {
    match claude_exe() {
        Ok(p) => {
            let v = exec(&p.to_string_lossy(), &["--version"]).and_then(|s| s.lines().map(str::trim).find(|l| !l.is_empty()).map(String::from));
            json!({ "exe": p, "version": v })
        }
        // npm: una copia c'è, ma è di prima che Claude Code diventasse un programma a sé (o è rimasta a metà)
        Err(_) => json!({ "exe": null, "version": null, "npm": npm_roots().iter().any(|r| r.join("package.json").is_file()) }),
    }
}
#[tauri::command]
async fn claude_info() -> Value {
    tauri::async_runtime::spawn_blocking(claude_info_now).await.unwrap_or(Value::Null)
}

/// Installer ufficiale di Claude Code in una finestra PowerShell visibile; quando si chiude, cerca di nuovo claude.exe.
/// TLS 1.2 esplicito: Windows PowerShell 5.1 sui sistemi vecchi non lo usa da solo.
#[tauri::command]
async fn install_claude() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let _wait = update::Waiting::new();
        let script = format!(
            // try/finally: install.ps1 imposta ErrorActionPreference=Stop e chiama exit 1, che chiudevano la finestra prima dell'errore
            "[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072; try {{ irm https://claude.ai/install.ps1 | iex }} catch {{ Write-Host $_ -ForegroundColor Red }} finally {{ Write-Host ''; Read-Host '{}' }}",
            "Premi Invio per chiudere"
        );
        let mut c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]);
        #[cfg(windows)]
        c.creation_flags(NEW_CONSOLE);
        c.spawn().and_then(|mut ch| ch.wait()).map_err(|e| e.to_string())?;
        Ok(claude_info_now())
    })
    .await
    .map_err(|e| e.to_string())?
}
// ---------- CLI di Claude Code: plugin, connettori, wiki ----------
/// claude.exe delle sessioni, delle versioni e degli account; avvia-claude.ps1 lo riceve da qui. Si ricorda, e si sceglie di nuovo
/// quando una copia arriva, cambia o sparisce: si può installare o aggiornare con il launcher aperto.
fn claude_exe() -> Result<PathBuf, String> {
    type Seen = (std::time::Instant, Vec<(PathBuf, u64)>, Option<PathBuf>);
    static EXE: Mutex<Option<Seen>> = Mutex::new(None);
    let mut g = EXE.lock().unwrap();
    let recent = g.as_ref().is_some_and(|(at, _, p)| at.elapsed() < Duration::from_secs(3) && p.as_ref().is_some_and(|p| p.is_file()));
    if !recent {
        let found = claude_copies();
        let old = g.take().filter(|(_, l, _)| *l == found).map(|(_, _, p)| p);
        let exe = old.unwrap_or_else(|| pick_claude(found.iter().map(|(p, _)| p.clone()).collect()));
        *g = Some((std::time::Instant::now(), found, exe));
    }
    g.as_ref().and_then(|(_, _, p)| p.clone()).ok_or_else(|| "Claude Code non trovato. Installalo da PowerShell: irm https://claude.ai/install.ps1 | iex".to_string())
}
/// Le cartelle del pacchetto @anthropic-ai/claude-code installato con npm, pnpm o yarn. Nel PATH c'è solo claude.cmd, che dice
/// dov'è. %APPDATA%\npm si guarda sempre, perché appena installato Node il PATH del launcher è ancora quello di prima; e così la
/// versione predefinita di fnm, che mette Node nel PATH solo dentro i terminali.
fn npm_roots() -> Vec<PathBuf> {
    let pkg = |d: &Path| d.join("node_modules").join("@anthropic-ai").join("claude-code");
    let mut v = vec![];
    for d in std::env::var_os("PATH").iter().flat_map(std::env::split_paths) {
        if let Some(t) = read_text_file(&d.join("claude.cmd")) {
            v.extend(npm_root_in(&t, &d));
        }
    }
    let data = PathBuf::from(std::env::var("APPDATA").unwrap_or_default());
    v.push(pkg(&data.join("npm")));
    let fnm = std::env::var_os("FNM_DIR").filter(|d| !d.is_empty()).map(PathBuf::from);
    v.extend(fnm.into_iter().chain([data.join("fnm"), home().join(".fnm")]).map(|d| pkg(&d.join("aliases").join("default"))));
    v
}
/// I percorsi tra virgolette di un file .cmd, per intero.
fn cmd_paths(cmd: &str, dir: &Path) -> Vec<PathBuf> {
    cmd.split('"').filter_map(|s| {
        let s = s.replace('/', "\\");
        let p = match s.strip_prefix("%~dp0").or_else(|| s.strip_prefix("%dp0%")) {
            Some(r) => dir.join(r.trim_start_matches('\\')),
            None => Some(PathBuf::from(&s)).filter(|p| p.is_absolute())?,
        };
        std::path::absolute(p).ok()
    }).collect()
}
/// Da un claude.cmd scritto da npm o pnpm ("%dp0%\node_modules\@anthropic-ai\claude-code\bin\claude.exe") alla cartella del pacchetto.
fn npm_root_in(cmd: &str, dir: &Path) -> Option<PathBuf> {
    let root = |l: &[PathBuf]| l.iter().find_map(|p| p.ancestors().skip(1).find(|a| a.file_name().is_some_and(|n| n.eq_ignore_ascii_case("claude-code"))).map(Path::to_path_buf));
    let all = cmd_paths(cmd, dir);
    // yarn: il suo claude.cmd ne chiama un altro, ed è quello a dire dov'è
    root(&all).or_else(|| all.iter().filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("claude.cmd"))).find_map(|p| root(&cmd_paths(&read_text_file(p)?, p.parent()?))))
}
/// claude.exe di un pacchetto npm. Quello in bin è un segnaposto di testo finché npm non esegue lo script d'installazione, e da
/// npm 12 non lo fa da solo: il programma vero è comunque nel pacchetto per Windows, dentro o accanto.
fn npm_exe(root: &Path) -> Option<PathBuf> {
    let real = fs::canonicalize(root).ok()?; // con pnpm la cartella è un collegamento
    let real = PathBuf::from(real.to_string_lossy().trim_start_matches(r"\\?\"));
    let mut v = vec![root.join("bin").join("claude.exe")];
    for a in ["x64", "arm64"] {
        let name = format!("claude-code-win32-{a}");
        v.push(root.join("node_modules").join("@anthropic-ai").join(&name).join("claude.exe"));
        v.push(real.with_file_name(&name).join("claude.exe"));
    }
    v.into_iter().find(|p| {
        let mut b = [0u8; 2];
        fs::File::open(p).and_then(|mut f| f.read_exact(&mut b)).is_ok() && b == *b"MZ"
    })
}
/// Le copie di Claude Code con la loro data: app desktop (la più recente per prima), installazione nativa, PATH, npm.
fn claude_copies() -> Vec<(PathBuf, u64)> {
    let mut roots: Vec<PathBuf> = claude_pkg_roots().into_iter().map(|r| r.join("claude-code")).collect();
    roots.push(PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Claude").join("claude-code"));
    let mut found = vec![];
    for r in roots {
        walk(&r, 6, &mut found, &|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("claude.exe")));
    }
    let native = home().join(".local").join("bin").join("claude.exe");
    found.sort_by_key(|p| std::cmp::Reverse(mtime(p)));
    found.extend(Some(native).filter(|p| p.is_file()));
    found.extend(in_path("claude.exe"));
    found.extend(npm_roots().iter().filter_map(|r| npm_exe(r)));
    let mut seen = std::collections::HashSet::new();
    found.retain(|p| seen.insert(norm(&p.to_string_lossy())));
    found.into_iter().map(|p| { let at = mtime(&p); (p, at) }).collect()
}
/// La versione più alta: una copia dimenticata dall'app desktop può essere troppo vecchia per la barra e per i limiti. A parità
/// vale l'ordine di claude_copies.
fn pick_claude(mut found: Vec<PathBuf>) -> Option<PathBuf> {
    if found.len() < 2 {
        return found.pop();
    }
    // l'app desktop tiene ogni versione in una cartella col suo numero; alle altre si chiede
    newest(found.into_iter().map(|p| {
        let v = named_version(&p).or_else(|| version_of(exec(&p.to_string_lossy(), &["--version"])?.split_whitespace().next()?));
        (p, v)
    }).collect())
}
/// La versione scritta nel percorso, solo dell'app desktop (claude-code\<versione>\…): altrove può essere quella di Node.
fn named_version(p: &Path) -> Option<[u32; 3]> {
    let of_app = |d: &&Path| d.parent().and_then(Path::file_name).is_some_and(|n| n.eq_ignore_ascii_case("claude-code"));
    p.ancestors().skip(1).filter(of_app).find_map(|d| version_of(&d.file_name()?.to_string_lossy()))
}
/// "2.1.354" -> [2, 1, 354].
fn version_of(s: &str) -> Option<[u32; 3]> {
    s.split('.').map(|x| x.parse().ok()).collect::<Option<Vec<u32>>>()?.try_into().ok()
}
/// Il primo con la versione più alta; chi non la dice viene dopo.
fn newest(v: Vec<(PathBuf, Option<[u32; 3]>)>) -> Option<PathBuf> {
    v.into_iter().rev().max_by_key(|(_, n)| *n).map(|(p, _)| p)
}
const WIKI_DOCS: [(&str, &str); 3] = [
    ("commands", "commands"),
    ("interactive-mode", "interactive-mode"),
    ("cli-reference", "cli-reference"),
];
const WEEK: u64 = 7 * 24 * 3600 * 1000;
fn docs_dir() -> PathBuf {
    let d = here().join("wiki-docs");
    let _ = fs::create_dir_all(&d);
    d
}
fn doc_stale(f: &Path) -> bool {
    !f.exists() || ms(SystemTime::now()).saturating_sub(mtime(f)) > WEEK
}
/// Scarica una pagina della documentazione (curl di Windows); false se non riesce, e resta la copia di prima.
fn fetch_doc(f: &Path, page: &str) -> bool {
    let tmp = f.with_extension("part");
    let ok = hidden_cmd("curl.exe")
        .args(["-sSfL", "--max-time", "25", "-o"])
        .arg(&tmp)
        .arg(format!("https://code.claude.com/docs/en/{page}.md"))
        .status()
        .is_ok_and(|s| s.success())
        && fs::metadata(&tmp).is_ok_and(|m| m.len() > 2000)
        && fs::rename(&tmp, f).is_ok();
    if !ok {
        let _ = fs::remove_file(&tmp);
    }
    ok
}
/// Pagine della documentazione ufficiale per la wiki, in cache in terminale/wiki-docs.
/// Le scarica (curl di Windows) se mancano, se hanno più di 7 giorni o se force.
#[tauri::command]
async fn wiki_docs(force: bool) -> Value {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = docs_dir();
        let (mut docs, mut errors) = (serde_json::Map::new(), vec![]);
        for (k, p) in WIKI_DOCS {
            let f = dir.join(format!("{k}.md"));
            if (force || doc_stale(&f)) && !fetch_doc(&f, p) {
                errors.push(k);
            }
            if let Some(t) = read_text_file(&f) {
                docs.insert(k.into(), json!({ "text": t, "mtime": mtime(&f) }));
            }
        }
        json!({ "docs": docs, "errors": errors })
    })
    .await
    .unwrap_or(Value::Null)
}
/// Stima token: caratteri / 2.5 arrotondato per eccesso.
fn est_tokens(chars: usize) -> u64 {
    if chars == 0 {
        0
    } else {
        ((chars as f64) / 2.5).ceil() as u64
    }
}

/// Estrae i percorsi degli @import da un testo markdown, ignorando blocchi di codice e inline code.
fn find_imports(text: &str) -> Vec<String> {
    let mut res = vec![];
    let mut in_block = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_block = !in_block;
            continue;
        }
        if in_block {
            continue;
        }
        // rimuove i frammenti inline code
        let cleaned: String = trimmed
            .split('`')
            .enumerate()
            .filter_map(|(i, s)| if i % 2 == 0 { Some(s.to_string()) } else { None })
            .collect::<Vec<_>>()
            .join(" ");
        let mut chars_iter = cleaned.chars().peekable();
        let mut prev = ' ';
        while let Some(c) = chars_iter.next() {
            let word_start = !prev.is_alphanumeric();
            prev = c;
            if c == '@' && word_start {
                // @ solo a inizio parola: "a@b.it" non è un import
                let mut path_buf = String::new();
                while let Some(&nc) = chars_iter.peek() {
                    // ':' solo dopo la lettera del disco (C:/...)
                    let drive = nc == ':' && path_buf.len() == 1 && path_buf.chars().all(|c| c.is_ascii_alphabetic());
                    if drive || nc.is_alphanumeric() || nc == '/' || nc == '\\' || nc == '.' || nc == '_' || nc == '-' || nc == '~' {
                        path_buf.push(nc);
                        chars_iter.next();
                    } else {
                        break;
                    }
                }
                // rimuove punteggiatura finale
                let path_buf = path_buf.trim_end_matches(['.', ',', ';', ':', ')']).to_string();
                if !path_buf.is_empty() {
                    res.push(path_buf);
                }
            }
        }
    }
    res
}

/// File importati, anche a catena (al massimo quattro passaggi), ognuno una volta sola, con stima dei token.
fn md_imports(file: &Path, text: &str, depth: usize, seen: &mut Vec<PathBuf>) -> Vec<(PathBuf, u64)> {
    if depth >= 4 {
        return vec![];
    }
    if depth == 0 {
        seen.push(fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf()));
    }
    let mut res = vec![];
    let parent = file.parent().unwrap_or(Path::new("."));
    for p in find_imports(text) {
        let p = p.trim_end_matches(['.', ',', ';', ':', ')']);
        // con le barre rovesciate Claude Code non carica il file
        if p.is_empty() || p.contains('\\') {
            continue;
        }
        let path = if p.starts_with("~") {
            home().join(p.trim_start_matches('~').trim_start_matches('/'))
        } else if p.starts_with("/") {
            PathBuf::from(&p)
        } else {
            parent.join(p)
        };
        let Ok(key) = fs::canonicalize(&path) else { continue };
        if seen.contains(&key) {
            continue;
        }
        if let Some(txt) = read_text_file(&path) {
            seen.push(key);
            let toks = est_tokens(txt.chars().count());
            res.push((path.clone(), toks));
            let sub = md_imports(&path, &txt, depth + 1, seen);
            res.extend(sub);
        }
    }
    res
}

/// Elenco dei file CLAUDE.md caricati da Claude Code per un progetto.
fn claudemd_list(project: &str) -> Vec<Value> {
    let cd = claude_dir();
    let mut out = vec![];
    let mut seen_dirs = std::collections::HashSet::new();

    // 1. Scope utente
    let user_md = cd.join("CLAUDE.md");
    if let Some(text) = read_text_file(&user_md) {
        let mut seen = vec![];
        let imports = md_imports(&user_md, &text, 0, &mut seen);
        let toks = est_tokens(text.chars().count());
        let import_vals: Vec<Value> = imports
            .iter()
            .map(|(p, t)| json!({ "path": p.to_string_lossy(), "tokens": t }))
            .collect();
        out.push(json!({
            "path": user_md.to_string_lossy(),
            "scope": "utente",
            "tokens": toks,
            "imports": import_vals
        }));
    }

    // 2. Cartelle dalla radice fino al progetto (più esterno verso più interno)
    let proj_path = Path::new(project);
    let mut ancestors: Vec<PathBuf> = vec![proj_path.to_path_buf()];
    let mut p = proj_path.to_path_buf();
    while let Some(parent) = p.parent() {
        ancestors.insert(0, parent.to_path_buf());
        p = parent.to_path_buf();
    }

    for dir in &ancestors {
        let dir_key = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        if !seen_dirs.insert(dir_key.clone()) {
            continue;
        }
        let is_proj = dir_key == std::fs::canonicalize(proj_path).unwrap_or_else(|_| proj_path.to_path_buf());
        
        // CLAUDE.md e .claude/CLAUDE.md
        for md_path in [dir.join("CLAUDE.md"), dir.join(".claude").join("CLAUDE.md")] {
            // Il file utente (<claude_dir>/CLAUDE.md) compare anche risalendo da ~: si conta una volta sola.
            if let (Ok(a), Ok(b)) = (std::fs::canonicalize(&md_path), std::fs::canonicalize(&user_md)) {
                if a == b {
                    continue;
                }
            }
            if let Some(text) = read_text_file(&md_path) {
                let mut seen = vec![];
                let imports = md_imports(&md_path, &text, 0, &mut seen);
                let toks = est_tokens(text.chars().count());
                let import_vals: Vec<Value> = imports
                    .iter()
                    .map(|(p, t)| json!({ "path": p.to_string_lossy(), "tokens": t }))
                    .collect();
                let scope = if is_proj { "progetto" } else { "cartella superiore" };
                out.push(json!({
                    "path": md_path.to_string_lossy(),
                    "scope": scope,
                    "tokens": toks,
                    "imports": import_vals
                }));
            }
        }

        // CLAUDE.local.md (solo per il progetto stesso)
        if is_proj {
            let local_md = dir.join("CLAUDE.local.md");
            if let Some(text) = read_text_file(&local_md) {
                let mut seen = vec![];
                let imports = md_imports(&local_md, &text, 0, &mut seen);
                let toks = est_tokens(text.chars().count());
                let import_vals: Vec<Value> = imports
                    .iter()
                    .map(|(p, t)| json!({ "path": p.to_string_lossy(), "tokens": t }))
                    .collect();
                out.push(json!({
                    "path": local_md.to_string_lossy(),
                    "scope": "locale",
                    "tokens": toks,
                    "imports": import_vals
                }));
            }
        }
    }

    // 3. Regole dell'utente (<claude_dir>/rules) e del progetto (<progetto>/.claude/rules), anche in sottocartelle.
    // Quelle con `paths:` nell'intestazione si caricano solo quando servono: non contano all'avvio.
    let mut rule_dirs = vec![cd.join("rules"), proj_path.join(".claude").join("rules")];
    rule_dirs.dedup_by_key(|d| fs::canonicalize(&*d).unwrap_or_else(|_| d.to_path_buf()));
    for rules_dir in rule_dirs {
        let mut rules = vec![];
        walk(&rules_dir, 4, &mut rules, &|p| p.extension().is_some_and(|ext| ext == "md"));
        rules.sort();
        for rule in rules {
            if let Some(text) = read_text_file(&rule).filter(|t| !rule_has_paths(t)) {
                let mut seen = vec![];
                let imports = md_imports(&rule, &text, 0, &mut seen);
                let toks = est_tokens(text.chars().count());
                let import_vals: Vec<Value> = imports
                    .iter()
                    .map(|(p, t)| json!({ "path": p.to_string_lossy(), "tokens": t }))
                    .collect();
                out.push(json!({
                    "path": rule.to_string_lossy(),
                    "scope": "regole",
                    "tokens": toks,
                    "imports": import_vals
                }));
            }
        }
    }

    out
}

/// Regola con `paths:` nell'intestazione YAML.
fn rule_has_paths(t: &str) -> bool {
    let mut l = t.lines();
    l.next().map(str::trim) == Some("---") && l.take_while(|x| x.trim() != "---").any(|x| x.starts_with("paths:"))
}
/// Radice del repository che contiene p; da un worktree risale al repository principale.
fn git_root(p: &Path) -> Option<PathBuf> {
    for a in p.ancestors() {
        let g = a.join(".git");
        if g.is_dir() {
            return Some(a.to_path_buf());
        }
        if let Some(t) = read_text_file(&g) {
            let d = a.join(t.trim().strip_prefix("gitdir:").unwrap_or("").trim());
            let main = d.parent().filter(|w| w.file_name().is_some_and(|n| n == "worktrees")).and_then(Path::parent).and_then(Path::parent);
            // git scrive le barre dritte: components() le riporta a quelle di Windows
            return Some(main.unwrap_or(a).components().collect());
        }
    }
    None
}

/// Memoria automatica del progetto: MEMORY.md entra nel contesto con le prime 200 righe / 25 KB.
/// In un repository Claude Code ne tiene una sola per tutte le sottocartelle e i worktree.
fn memory_info(project: &str) -> Value {
    let root = git_root(Path::new(project)).map(|r| r.to_string_lossy().to_string()).unwrap_or_else(|| project.to_string());
    let f = dir_for(&root).join("memory").join("MEMORY.md");
    let text = read_text_file(&f);
    let tokens = text
        .as_deref()
        .map(|t| {
            let (mut n, mut bytes) = (0usize, 0usize);
            for l in t.lines().take(200) {
                bytes += l.len() + 1;
                if bytes > 25_000 {
                    break;
                }
                n += l.chars().count() + 1;
            }
            est_tokens(n)
        })
        .unwrap_or(0);
    json!({ "path": text.as_ref().map(|_| f.to_string_lossy().to_string()), "tokens": tokens, "instructions": 900 })
}
fn skill_tokens(full: &Option<String>, fallback_name: &str, desc: &Option<String>) -> u64 {
    let n = full.as_deref().unwrap_or(fallback_name);
    let d = desc.as_deref().unwrap_or("");
    ((n.chars().count() + d.chars().count()) as u64).div_ceil(3) + 8
}

fn skill_entry(p: &Path, source: &str) -> Value {
    let fallback = p.parent().and_then(|x| x.file_name().map(|y| y.to_string_lossy().to_string())).unwrap_or_default();
    let (full_name, full_desc) = frontmatter_full(p);
    let display_name = full_name.as_deref().unwrap_or(&fallback);
    let tokens = skill_tokens(&full_name, &fallback, &full_desc);
    let desc = full_desc.as_deref().map(|d| d.chars().take(220).collect::<String>()).unwrap_or_default();
    json!({ "name": display_name, "source": source, "tokens": tokens, "description": desc })
}

fn agent_entry(p: &Path, source: &str) -> Value {
    let fallback = p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
    let (full_name, full_desc) = frontmatter_full(p);
    let display_name = full_name.as_deref().unwrap_or(&fallback);
    let tokens = skill_tokens(&full_name, &fallback, &full_desc);
    json!({ "name": display_name, "source": source, "tokens": tokens })
}

fn parse_hooks_value(h: &Value) -> Vec<Value> {
    let mut out = vec![];
    if let Some(obj) = h.as_object() {
        for (ev, items) in obj {
            if let Some(arr) = items.as_array() {
                for item in arr {
                    if let Some(inner) = item["hooks"].as_array() {
                        for h in inner {
                            let ty = h["type"].as_str().unwrap_or("unknown");
                            // comando e argomenti possono stare separati ("args")
                            let args = h["args"].as_array().into_iter().flatten().filter_map(Value::as_str);
                            let cmd = std::iter::once(h["command"].as_str().unwrap_or("")).chain(args).collect::<Vec<_>>().join(" ");
                            let display = if ty == "command" {
                                cmd.chars().take(120).collect::<String>()
                            } else {
                                ty.to_string()
                            };
                            let context = matches!(ev.as_str(), "SessionStart" | "UserPromptSubmit" | "SubagentStart");
                            out.push(json!({ "event": ev, "command": display, "context": context }));
                        }
                    }
                }
            }
        }
    }
    out
}

fn plugin_name(key: &str) -> String {
    key.split('@').next().unwrap_or(key).to_string()
}

fn count_walk(dir: &Path, depth: usize, pred: &dyn Fn(&Path) -> bool) -> usize {
    let mut out = vec![];
    walk(dir, depth, &mut out, pred);
    out.len()
}

fn plugin_skill_tokens(dir: &Path) -> u64 {
    let mut files = vec![];
    walk(&dir.join("skills"), 2, &mut files, &|p| p.file_name().map(|x| x == "SKILL.md").unwrap_or(false));
    files.iter().map(|p| {
        let fallback = p.parent().and_then(|x| x.file_name().map(|y| y.to_string_lossy().to_string())).unwrap_or_default();
        let (full_name, full_desc) = frontmatter_full(p);
        skill_tokens(&full_name, &fallback, &full_desc)
    }).sum()
}

fn plugin_mcp_names(dir: &Path) -> Vec<String> {
    let mut names = vec![];
    if let Some(v) = read_json(&dir.join(".mcp.json")) {
        names.extend(mcp_names(&v));
    }
    if let Some(v) = read_json(&dir.join(".claude-plugin").join("plugin.json")) {
        // mcpServers: oggetto {nome:{...}} (o un elenco di nomi)
        match &v["mcpServers"] {
            Value::Object(o) => names.extend(o.keys().cloned()),
            Value::Array(a) => names.extend(a.iter().filter_map(|x| x.as_str().map(String::from))),
            _ => {}
        }
    }
    names.sort();
    names.dedup();
    names
}

/// Cartella di un plugin installato. Con più installazioni (utente, progetto) ne vale una: quella di questo progetto, poi
/// quella dell'utente.
fn plugin_dir(installs: &Value, project: &str) -> Option<PathBuf> {
    let a = installs.as_array()?;
    let here = |x: &&Value| x["projectPath"].as_str().is_some_and(|p| !project.is_empty() && norm(&p.replace('/', "\\")) == norm(project));
    let it = a.iter().find(here).or_else(|| a.iter().find(|x| x["projectPath"].is_null())).or(a.first())?;
    it["installPath"].as_str().filter(|p| !p.is_empty()).map(PathBuf::from)
}

/// Plugin abilitati: enabledPlugins {chiave: bool} dell'utente, poi quelli del progetto (che vincono).
fn get_enabled_plugins(project: &str) -> Vec<String> {
    let mut on: Vec<String> = vec![];
    let mut files = vec![claude_dir().join("settings.json")];
    if !project.is_empty() {
        let pc = Path::new(project).join(".claude");
        files.extend([pc.join("settings.json"), pc.join("settings.local.json")]);
    }
    for f in files {
        if let Some(o) = read_json(&f).and_then(|v| v["enabledPlugins"].as_object().cloned()) {
            for (k, v) in o {
                on.retain(|x| *x != k);
                if v.as_bool() == Some(true) {
                    on.push(k);
                }
            }
        }
    }
    on
}

fn skills_list(project: &str) -> Vec<Value> {
    let mut out = vec![];
    let user_skills = claude_dir().join("skills");
    let mut user_files = vec![];
    walk(&user_skills, 4, &mut user_files, &|p| p.file_name().map(|x| x == "SKILL.md").unwrap_or(false));
    out.extend(user_files.into_iter().map(|p| skill_entry(&p, "utente")));

    let proj_skills = Path::new(project).join(".claude").join("skills");
    let mut proj_files = vec![];
    walk(&proj_skills, 2, &mut proj_files, &|p| p.file_name().map(|x| x == "SKILL.md").unwrap_or(false));
    out.extend(proj_files.into_iter().map(|p| skill_entry(&p, "progetto")));
    out
}

fn agents_list(project: &str) -> Vec<Value> {
    let mut out = vec![];
    let user_agents = claude_dir().join("agents");
    if let Ok(rd) = fs::read_dir(&user_agents) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && p.extension().map(|x| x == "md").unwrap_or(false) {
                out.push(agent_entry(&p, "utente"));
            }
        }
    }
    let proj_agents = Path::new(project).join(".claude").join("agents");
    if let Ok(rd) = fs::read_dir(&proj_agents) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && p.extension().map(|x| x == "md").unwrap_or(false) {
                out.push(agent_entry(&p, "progetto"));
            }
        }
    }
    out
}

fn hooks_list(project: &str) -> Vec<Value> {
    let mut out = vec![];
    let user_settings = read_json(&claude_dir().join("settings.json")).unwrap_or(Value::Null);
    for mut h in parse_hooks_value(&user_settings["hooks"]) {
        h["source"] = json!("utente");
        out.push(h);
    }

    let enabled = get_enabled_plugins(project);
    let plugins = read_json(&claude_dir().join("plugins").join("installed_plugins.json")).unwrap_or(Value::Null);
    if let Some(arr) = plugins["plugins"].as_object() {
        for (key, val) in arr {
            let p_name = plugin_name(key);
            if !enabled.contains(key) {
                continue;
            }
            if let Some(dir) = plugin_dir(val, project) {
                for f in [dir.join("hooks").join("hooks.json"), dir.join(".claude-plugin").join("plugin.json")] {
                    let v = read_json(&f).unwrap_or(Value::Null);
                    for mut h in parse_hooks_value(&v["hooks"]) {
                        h["source"] = json!(p_name.clone());
                        out.push(h);
                    }
                }
            }
        }
    }

    for f in [".claude/settings.json", ".claude/settings.local.json"] {
        let p = Path::new(project).join(f);
        if let Some(v) = read_json(&p) {
            for mut h in parse_hooks_value(&v["hooks"]) {
                h["source"] = json!("progetto");
                out.push(h);
            }
        }
    }
    out
}

fn plugins_list(project: &str) -> Vec<Value> {
    let enabled = get_enabled_plugins(project);
    let plugins = read_json(&claude_dir().join("plugins").join("installed_plugins.json")).unwrap_or(Value::Null);
    let mut out = vec![];
    if let Some(obj) = plugins["plugins"].as_object() {
        for (key, val) in obj {
            let p_name = plugin_name(key);
            let is_enabled = enabled.contains(key);
            let mut total_tokens = 0u64;
            let mut skills_count = 0usize;
            let mut agents_count = 0usize;
            let mut commands_count = 0usize;
            let mut hooks_count = 0usize;
            let mut mcp_names = vec![];

            if let Some(dir) = plugin_dir(val, project).filter(|d| d.exists()) {
                skills_count = count_walk(&dir.join("skills"), 2, &|p| p.file_name().map(|x| x == "SKILL.md").unwrap_or(false));
                total_tokens = plugin_skill_tokens(&dir);
                agents_count = count_walk(&dir.join("agents"), 1, &|p| p.is_file() && p.extension().map(|x| x == "md").unwrap_or(false));
                commands_count = count_walk(&dir.join("commands"), 2, &|p| p.is_file() && p.extension().map(|x| x == "md").unwrap_or(false));
                let hooks_json = read_json(&dir.join("hooks").join("hooks.json")).unwrap_or(Value::Null);
                let plugin_json = read_json(&dir.join(".claude-plugin").join("plugin.json")).unwrap_or(Value::Null);
                hooks_count = parse_hooks_value(&hooks_json["hooks"]).len() + parse_hooks_value(&plugin_json["hooks"]).len();
                mcp_names = plugin_mcp_names(&dir);
            }
            out.push(json!({
                "key": key,
                "name": p_name,
                "enabled": is_enabled,
                "tokens": total_tokens,
                "skills": skills_count,
                "agents": agents_count,
                "commands": commands_count,
                "hooks": hooks_count,
                "mcp": mcp_names
            }));
        }
    }
    out
}

/// Nomi dei server MCP in un oggetto {mcpServers:{...}} oppure direttamente {nome:{...}}. Mai i valori (possono avere segreti).
fn mcp_names(v: &Value) -> Vec<String> {
    let srv = if v["mcpServers"].is_object() { &v["mcpServers"] } else { v };
    srv.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
}

/// Stato di Claude Code per l'account scelto.
fn claude_json() -> PathBuf {
    if claude_dir() == home().join(".claude") { home().join(".claude.json") } else { claude_dir().join(".claude.json") }
}
fn mcp_list(project: &str) -> Vec<Value> {
    let mut out = vec![];
    if let Some(v) = read_json(&claude_json()) {
        if let Some(o) = v["mcpServers"].as_object() {
            out.extend(o.keys().map(|k| json!({ "name": k, "source": "utente" })));
        }
        if let Some(ps) = v["projects"].as_object() {
            let want = project.replace('\\', "/").trim_end_matches('/').to_lowercase();
            for (k, pv) in ps {
                if k.replace('\\', "/").trim_end_matches('/').to_lowercase() == want {
                    if let Some(o) = pv["mcpServers"].as_object() {
                        out.extend(o.keys().map(|n| json!({ "name": n, "source": "locale" })));
                    }
                }
            }
        }
    }
    if let Some(v) = read_json(&Path::new(project).join(".mcp.json")) {
        out.extend(mcp_names(&v).into_iter().map(|n| json!({ "name": n, "source": "progetto" })));
    }
    out
}

fn measured(project: &str) -> Value {
    let dir = dir_for(project);
    let mut files: Vec<_> = jsonl_files(&dir).into_iter().filter(|x| x.2 > 0).collect();
    files.sort_by_key(|x| std::cmp::Reverse(x.1));
    files.truncate(30);
    for (f, m, size) in files {
        let sc = session_scan(&f, m, size);
        if let Some(ctx) = sc.start_ctx {
            let id = f.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            return json!({ "ctx": ctx, "id": id, "mtime": m });
        }
    }
    Value::Null
}

// ---------- avvio dell'app ----------
/// Cosa carica Claude Code all'avvio di una sessione nel progetto, con stime dei token (solo lettura di file locali).
#[tauri::command(async)]
fn startup_info(path: String) -> Value {
    json!({
        "claudemd": claudemd_list(&path),
        "memory": memory_info(&path),
        "hooks": hooks_list(&path),
        "plugins": plugins_list(&path),
        "skills": skills_list(&path),
        "agents": agents_list(&path),
        "mcp": mcp_list(&path),
        "measured": measured(&path),
    })
}

// ---------- sessioni aperte adesso ----------
// Claude Code tiene un file per ogni sessione in corso: <configurazione>/sessions/<pid>.json. Il formato non è documentato:
// ciò che manca o cambia si salta, e uno stato sconosciuto vale solo "aperta".

/// Funzioni di Windows che servono qui, dichiarate a mano: nessuna dipendenza in più.
#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    pub type Handle = *mut c_void;
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct FileTime {
        lo: u32,
        hi: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn GetProcessTimes(h: Handle, born: *mut FileTime, end: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
        fn GetExitCodeProcess(h: Handle, code: *mut u32) -> i32;
        fn CloseHandle(h: Handle) -> i32;
        fn CreateEventW(sec: *const c_void, manual: i32, on: i32, name: *const u16) -> Handle;
        fn SetEvent(h: Handle) -> i32;
        fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    }
    #[link(name = "ntdll")]
    extern "system" {
        fn NtQueryInformationProcess(h: Handle, class: u32, buf: *mut c_void, len: u32, used: *mut u32) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn AllowSetForegroundWindow(pid: u32) -> i32;
        fn GetForegroundWindow() -> Handle;
        fn GetWindowTextW(h: Handle, buf: *mut u16, len: i32) -> i32;
    }
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(h: Handle, attr: u32, value: *const c_void, size: u32) -> i32;
    }

    /// Un solo launcher per cartella dei dati: due insieme si cancellerebbero le modifiche a vicenda. Il primo tiene un evento
    /// con quel nome; chi arriva dopo lo accende e si chiude.
    pub struct Only(isize);
    impl Only {
        /// None: un altro launcher è già aperto, ed è stato chiamato.
        pub fn claim(name: &str) -> Option<Only> {
            let w: Vec<u16> = name.encode_utf16().chain([0]).collect();
            // SAFETY: nome terminato da zero; l'handle resta aperto finché vive il processo.
            unsafe {
                let h = CreateEventW(std::ptr::null(), 0, 0, w.as_ptr());
                let there = std::io::Error::last_os_error().raw_os_error() == Some(183);
                if !h.is_null() && there {
                    AllowSetForegroundWindow(u32::MAX);
                    SetEvent(h);
                    CloseHandle(h);
                    return None;
                }
                Some(Only(h as isize))
            }
        }
        /// Aspetta che un altro launcher chiami; false se non si può aspettare.
        pub fn called(&self) -> bool {
            // SAFETY: handle valido per tutta la vita del processo, o nullo (e allora ritorna subito un errore).
            self.0 != 0 && unsafe { WaitForSingleObject(self.0 as Handle, u32::MAX) } == 0
        }
    }

    /// Ora di avvio (FILETIME) di un processo ancora vivo.
    pub fn born(pid: u32) -> Option<u64> {
        const QUERY_LIMITED: u32 = 0x1000;
        const STILL_ACTIVE: u32 = 259;
        // SAFETY: handle controllato e chiuso, puntatori a variabili locali.
        unsafe {
            let h = OpenProcess(QUERY_LIMITED, 0, pid);
            if h.is_null() {
                return None;
            }
            let (mut t, mut code) = ([FileTime::default(); 4], 0u32);
            let p = t.as_mut_ptr();
            let ok = GetProcessTimes(h, p, p.add(1), p.add(2), p.add(3)) != 0 && GetExitCodeProcess(h, &mut code) != 0;
            CloseHandle(h);
            (ok && code == STILL_ACTIVE).then(|| ((t[0].hi as u64) << 32) | t[0].lo as u64)
        }
    }
    /// Riga di comando di un processo (da Windows 8.1).
    pub fn command_line(pid: u32) -> Option<String> {
        const QUERY_LIMITED: u32 = 0x1000;
        const COMMAND_LINE: u32 = 60;
        // u64: la struttura in testa (UNICODE_STRING) contiene un puntatore e va allineata
        let mut b = vec![0u64; 9000];
        let size = (b.len() * 8) as u32;
        // SAFETY: handle controllato e chiuso; Windows scrive al massimo `size` byte.
        let ok = unsafe {
            let h = OpenProcess(QUERY_LIMITED, 0, pid);
            if h.is_null() {
                return None;
            }
            let r = NtQueryInformationProcess(h, COMMAND_LINE, b.as_mut_ptr().cast(), size, &mut 0);
            CloseHandle(h);
            r >= 0
        };
        // lunghezza in byte nei primi 16 bit, testo subito dopo la struttura
        let n = (b[0] & 0xffff) as usize / 2;
        let head = 2 * std::mem::size_of::<usize>();
        (ok && head + n * 2 <= b.len() * 8).then(|| {
            // SAFETY: intervallo controllato qui sopra, dentro il buffer inizializzato.
            String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u8>().add(head).cast::<u16>(), n) })
        })
    }
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(root: Handle, key: *const u16, name: *const u16, flags: u32, kind: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
    }
    /// Variabile d'ambiente salvata in Windows, non quella ereditata: dell'utente, poi del PC.
    pub fn saved_env(name: &str) -> Option<String> {
        reg_env(true, name).or_else(|| reg_env(false, name))
    }
    /// PATH salvato in Windows: dell'utente e del PC.
    pub fn saved_path() -> (String, String) {
        (reg_env(true, "Path").unwrap_or_default(), reg_env(false, "Path").unwrap_or_default())
    }
    /// Regole di Claude Code messe dall'amministratore nel registro, in JSON.
    pub fn claude_policy(user: bool) -> Option<String> {
        // 1 MB: il massimo di un valore del registro
        reg_text(user, "SOFTWARE\\Policies\\ClaudeCode", "Settings", 1 << 19)
    }
    fn reg_env(user: bool, name: &str) -> Option<String> {
        // 32767 caratteri: il massimo per una variabile d'ambiente
        reg_text(user, if user { "Environment" } else { "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment" }, name, 32768)
    }
    fn reg_text(user: bool, key: &str, name: &str, max: usize) -> Option<String> {
        const TEXT: u32 = 2; // RRF_RT_REG_SZ: solo testo, con le %VARIABILI% già espanse
        const USER: i32 = 0x8000_0001u32 as i32;
        const MACHINE: i32 = 0x8000_0002u32 as i32;
        let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let root = if user { USER } else { MACHINE };
        let (key, name, mut b) = (w(key), w(name), vec![0u16; max]);
        let mut size = (b.len() * 2) as u32;
        // SAFETY: stringhe terminate da zero; Windows scrive al massimo `size` byte, quanti ne ha il buffer.
        let r = unsafe { RegGetValueW(root as isize as Handle, key.as_ptr(), name.as_ptr(), TEXT, std::ptr::null_mut(), b.as_mut_ptr().cast(), &mut size) };
        let s = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
        (r == 0 && !s.trim().is_empty()).then_some(s)
    }
    /// Titolo della finestra in primo piano.
    pub fn front_title() -> String {
        let mut b = [0u16; 512];
        // SAFETY: il buffer è lungo quanto dichiarato.
        let n = unsafe { GetWindowTextW(GetForegroundWindow(), b.as_mut_ptr(), b.len() as i32) };
        String::from_utf16_lossy(&b[..n.max(0) as usize])
    }
    /// Colori della barra del titolo (Windows 11; prima non fa niente). Pulsanti chiari se lo è il testo.
    pub fn caption(h: Handle, back: u32, text: u32, light_text: bool) {
        const DARK_MODE: u32 = 20;
        const CAPTION: u32 = 35;
        const TEXT: u32 = 36;
        for (attr, v) in [(DARK_MODE, light_text as u32), (CAPTION, back), (TEXT, text)] {
            // SAFETY: valore a 32 bit, come vuole ognuno di questi attributi.
            unsafe { DwmSetWindowAttribute(h, attr, &v as *const u32 as *const c_void, 4) };
        }
    }
}
#[cfg(not(windows))]
mod win {
    pub struct Only;
    impl Only {
        pub fn claim(_: &str) -> Option<Only> {
            Some(Only)
        }
        pub fn called(&self) -> bool {
            false
        }
    }
    pub fn born(_: u32) -> Option<u64> {
        None
    }
    pub fn command_line(_: u32) -> Option<String> {
        None
    }
    pub fn front_title() -> String {
        String::new()
    }
    pub fn saved_env(_: &str) -> Option<String> {
        None
    }
    pub fn saved_path() -> (String, String) {
        Default::default()
    }
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
struct LiveSession {
    id: String,
    pid: u32,
    cwd: String,
    title: String,
    /// busy (lavora), waiting (aspetta un permesso o una risposta), idle (ha finito il turno), open (stato non noto).
    status: &'static str,
    /// Da quando è in questo stato e avvio del processo, in millisecondi.
    since: u64,
    started: u64,
    /// Ha già ricevuto almeno un messaggio.
    prompted: bool,
    /// Sessione con cui è partito il processo: resta quella anche dopo /clear, che cambia `id`.
    origin: Option<String>,
}
/// Sessione chiesta all'avvio di Claude Code: `--session-id`, altrimenti quella ripresa.
fn origin_of(line: &str) -> Option<String> {
    let after = |flag: &str| line.split_whitespace().skip_while(|a| *a != flag).nth(1).map(|v| v.trim_matches('"')).filter(|v| is_uuid(v)).map(String::from);
    after("--session-id").or_else(|| after("--resume"))
}
/// `born`: ora di avvio del processo con quel pid, se è vivo. Un pid riusato da un altro programma ha un'altra ora.
fn live_session(v: &Value, born: &dyn Fn(u32) -> Option<u64>) -> Option<LiveSession> {
    if v["kind"].as_str().is_some_and(|k| k != "interactive") {
        return None;
    }
    let pid = u32::try_from(v["pid"].as_u64()?).ok()?;
    let id = v["sessionId"].as_str().filter(|s| is_uuid(s))?;
    let cwd = v["cwd"].as_str()?;
    let alive = born(pid)?;
    if v["procStart"].as_str().and_then(|s| s.parse::<u64>().ok()).is_some_and(|t| t != alive) {
        return None;
    }
    let started = v["startedAt"].as_u64().unwrap_or(0);
    let status = match v["status"].as_str() {
        _ if v["waitingFor"].as_str().is_some_and(|w| !w.is_empty()) => "waiting",
        Some("busy") => "busy",
        Some("waiting") => "waiting",
        Some("idle") => "idle",
        _ => "open",
    };
    let name = v["name"].as_str().map(|n| collapse(n, 90)).filter(|n| !n.is_empty());
    Some(LiveSession {
        id: id.to_string(),
        pid,
        cwd: cwd.to_string(),
        title: name.unwrap_or_else(|| "Sessione nuova".to_string()),
        status,
        since: v["statusUpdatedAt"].as_u64().or(v["updatedAt"].as_u64()).unwrap_or(started),
        started,
        prompted: v["promptedAt"].as_u64().is_some(),
        origin: None,
    })
}
/// Cartelle sessions di tutti gli account conosciuti, senza doppioni.
fn session_dirs() -> Vec<PathBuf> {
    // projects.json si rilegge solo se è cambiato: qui si passa ogni 2 s
    static SEEN: Mutex<(u64, Vec<PathBuf>)> = Mutex::new((0, Vec::new()));
    let mut v = vec![default_claude_dir(), claude_dir()];
    {
        let mut seen = SEEN.lock().unwrap();
        let at = mtime(&db_file());
        if at != seen.0 {
            if let Some(db) = read_json(&db_file()) {
                *seen = (at, db["settings"]["accounts"].as_array().into_iter().flatten().filter_map(|a| a["dir"].as_str()).filter(|d| !d.trim().is_empty()).map(PathBuf::from).collect());
            }
        }
        v.extend(seen.1.iter().cloned());
    }
    let mut seen = std::collections::HashSet::new();
    v.retain(|d| seen.insert(norm(&d.to_string_lossy())));
    v.into_iter().map(|d| d.join("sessions")).collect()
}
fn live_in(dirs: &[PathBuf], born: &dyn Fn(u32) -> Option<u64>) -> Vec<LiveSession> {
    let mut v: Vec<LiveSession> = dirs
        .iter()
        .filter_map(|d| fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| read_json(&p))
        .filter_map(|j| live_session(&j, born))
        .collect();
    v.sort_by_key(|s| s.pid);
    v
}
#[tauri::command(async)]
fn open_sessions() -> Vec<LiveSession> {
    let mut v = live_in(&session_dirs(), &win::born);
    for s in &mut v {
        s.origin = win::command_line(s.pid).and_then(|l| origin_of(&l));
    }
    v
}

/// Lavoro più breve di così: chi l'ha chiesto è ancora lì a guardare.
const NOTIFY_AFTER: u64 = 15_000;
/// Sessioni che hanno appena smesso di lavorare dopo un po': (sessione, true se aspetta una risposta).
fn finished<'a>(before: &[LiveSession], now: &'a [LiveSession]) -> Vec<(&'a LiveSession, bool)> {
    now.iter()
        .filter(|n| matches!(n.status, "idle" | "waiting"))
        .filter(|n| before.iter().any(|b| b.pid == n.pid && b.id == n.id && b.status == "busy" && n.since.saturating_sub(b.since) >= NOTIFY_AFTER))
        .map(|n| (n, n.status == "waiting"))
        .collect()
}
/// Notifica di Windows. Il testo passa via ambiente, mai dentro lo script. CLAUDE_LAUNCHER_TOAST_LOG: solo per le prove.
fn toast(title: &str, body: &str) {
    if let Some(f) = std::env::var_os("CLAUDE_LAUNCHER_TOAST_LOG") {
        use std::io::Write;
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(f) {
            let _ = writeln!(f, "{title} | {body}");
        }
        return;
    }
    const PS: &str = "[Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]>$null;\
        $m=[Windows.UI.Notifications.ToastNotificationManager];\
        $t=$m::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02);\
        $x=$t.GetElementsByTagName('text');\
        $x.Item(0).AppendChild($t.CreateTextNode($env:LAUNCHER_T))>$null;\
        $x.Item(1).AppendChild($t.CreateTextNode($env:LAUNCHER_B))>$null;\
        $m::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe').Show([Windows.UI.Notifications.ToastNotification]::new($t))";
    let _ = hidden_cmd("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", PS]).env("LAUNCHER_T", title).env("LAUNCHER_B", body).stdin(Stdio::null()).spawn();
}
/// Una sola notifica anche con due launcher aperti: vince chi crea per primo il file.
fn first_to_notify(s: &LiveSession) -> bool {
    let dir = std::env::temp_dir().join("claude-launcher");
    let _ = fs::create_dir_all(&dir);
    let day = 24 * 3600 * 1000;
    for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with("avviso-") && ms(SystemTime::now()).saturating_sub(mtime(&e.path())) > day {
            let _ = fs::remove_file(e.path());
        }
    }
    fs::OpenOptions::new().write(true).create_new(true).open(dir.join(format!("avviso-{}-{}", s.id, s.since))).is_ok()
}
/// Nome del progetto di una cartella: quello in projects.json, altrimenti la cartella.
fn project_title(cwd: &str) -> String {
    let k = norm(cwd);
    load_db_raw()["projects"].as_array().into_iter().flatten().find(|p| p["path"].as_str().is_some_and(|x| norm(x) == k)).and_then(|p| p["name"].as_str().map(String::from))
        .or_else(|| Path::new(cwd).file_name().map(|n| n.to_string_lossy().to_string())).unwrap_or_default()
}
/// Quella sessione è già davanti? Una scheda aperta dal launcher si chiama come il progetto: con due sessioni dello stesso
/// progetto non si sa quale sia, e si avvisa. Fuori dal launcher il titolo della finestra lo scrive Claude Code.
fn in_front(front: &str, s: &LiveSession, project: &str, all: &[LiveSession]) -> bool {
    let alone = all.iter().filter(|o| norm(&o.cwd) == norm(&s.cwd)).count() < 2;
    !project.is_empty() && front == project && alone || s.title.chars().count() > 3 && front.contains(&s.title)
}
/// Guarda le sessioni ogni 2 s: avvisa la pagina se cambia qualcosa e l'utente quando una smette di lavorare.
fn watch_sessions(app: tauri::AppHandle) {
    let mut before = open_sessions();
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let now = open_sessions();
        if now == before {
            continue;
        }
        let _ = app.emit("sessions", &now);
        let done = finished(&before, &now);
        if !done.is_empty() && read_json(&prefs_file()).is_none_or(|p| p["ui"]["notify"] != false) {
            let front = win::front_title();
            for (s, waits) in done {
                let project = project_title(&s.cwd);
                if in_front(&front, s, &project, &now) || !first_to_notify(s) {
                    continue;
                }
                toast(&if waits { format!("{project} ti aspetta") } else { format!("{project} ha finito") }, &s.title);
            }
        }
        before = now;
    }
}
/// Porta davanti la finestra di Windows Terminal di una sessione avviata dal launcher.
#[tauri::command(async)]
fn focus_session(pid: u32, window: String) -> Result<(), String> {
    if !is_window(&window) {
        return Err("finestra non valida".to_string());
    }
    // con la finestra già chiusa wt ne aprirebbe una nuova e vuota
    if !open_sessions().iter().any(|s| s.pid == pid) {
        return Err("La sessione non è più aperta".to_string());
    }
    Command::new("wt.exe").args(["-w", &window, "focus-tab", "-t", "0"]).spawn().map(|_| ()).map_err(|e| format!("Windows Terminal non risponde: {e}"))
}

// ---------- limiti del piano ----------
/// Una finestra di quota: percentuale usata e fine (secondi). Scaduta non vale più. La fine è un'ora del server: con l'orologio
/// di Windows avanti di `ahead` secondi si sposta con lui, così ora e conto alla rovescia tornano con quelli che l'utente vede.
fn limit(w: &Value, now: u64, ahead: i64) -> Value {
    let reset = w["resets_at"].as_f64().map(|t| (t as u64).saturating_add_signed(ahead));
    match w["used_percentage"].as_f64() {
        Some(p) if reset.is_none_or(|t| t > now) => json!({ "pct": p, "reset": reset }),
        _ => Value::Null,
    }
}
/// Quote salvate dall'indicatore (claude-stato.exe) per la cartella `account`: usage.json è del predefinito, gli altri file dicono di chi sono.
/// `who`: impronta dell'accesso di adesso (None = non si sa). Se le quote sono di un altro accesso non valgono.
fn snapshot(cache: &Path, account: &str, default: bool, who: Option<&str>) -> Value {
    if default {
        read_json(&cache.join("usage.json"))
    } else {
        fs::read_dir(cache).into_iter().flatten().flatten().map(|e| e.path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("usage-")))
            .filter_map(|p| read_json(&p)).find(|j| j["dir"].as_str().is_some_and(|d| norm(d) == norm(account)))
    }
    .filter(|j| who.is_none_or(|w| j["who"].as_str().is_none_or(|x| x == w)))
    .unwrap_or(Value::Null)
}
fn limits_from(snap: &Value, now: u64, ahead: i64) -> Value {
    let rl = &snap["rate_limits"];
    json!({ "fiveHour": limit(&rl["five_hour"], now, ahead), "sevenDay": limit(&rl["seven_day"], now, ahead), "at": if rl.is_object() { snap["rl_at"].as_f64().map(|t| t as u64) } else { None } })
}
/// Con `why` se le quote non ci sono: bar_state, oppure plan (Claude ha risposto senza darle: solo Pro, Max e Ultra le hanno).
#[tauri::command(async)]
fn plan_limits() -> Value {
    let snap = snapshot_now();
    let mut v = limits_from(&snap, ms(SystemTime::now()) / 1000, orologio::ahead());
    let (five, week) = (v["fiveHour"].is_null(), v["sevenDay"].is_null());
    // anche quando le ultime sono scadute: se la barra non c'è, di nuove non ne arrivano
    if five || week {
        let settings: Vec<Value> = read_json(&claude_dir().join("settings.json")).into_iter().collect();
        let (state, _) = bar_now(barra::on().unwrap_or(true), &settings);
        v["why"] = if state != "on" { json!(state) } else if five && week && snap["no_limits"] == json!(true) { json!("plan") } else { Value::Null };
    }
    v
}
/// Cartella dell'account scelto e se è quella predefinita. Come nell'indicatore: percorso completo, e solo ~/.claude usa usage.json.
fn snapshot_owner(dir: &Path, home: &Path) -> (String, bool) {
    let full = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_string();
    let me = full(dir);
    let default = norm(&me) == norm(&full(&home.join(".claude")));
    (me, default)
}
/// Impronta dell'accesso salvato in questa cartella, uguale a quella dell'indicatore (who in stato/src/main.rs).
fn who_in(dir: &Path) -> Option<String> {
    let a = &read_json(&dir.join(".claude.json"))?["oauthAccount"];
    let Some(id) = a["accountUuid"].as_str() else { return Some(String::new()) };
    Some(format!("{:016x}", fnv1a_64(&format!("{id}/{}", a["organizationUuid"].as_str().unwrap_or("")))))
}
fn snapshot_now() -> Value {
    // .claude.json sta nella cartella dell'account solo se CLAUDE_CONFIG_DIR è impostata, altrimenti accanto a .claude
    let set = account().lock().unwrap().is_some() || std::env::var_os("CLAUDE_CONFIG_DIR").is_some_and(|v| !v.is_empty());
    let (me, default) = snapshot_owner(&claude_dir(), &home());
    snapshot(&here().join("statusline").join("cache"), &me, default, who_in(&if set { claude_dir() } else { home() }).as_deref())
}

// ---------- modalità non disponibili ----------
// Una modalità che Claude Code, il piano o le impostazioni non offrono sparisce dalle opzioni e torna da sola quando la
// ragione cade. Ciò che non si riesce a leggere non nasconde niente.

const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
const PERMS: [&str; 5] = ["default", "acceptEdits", "auto", "plan", "bypassPermissions"];
const MODELS: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];
/// Pagine che dicono quale Opus è in uso e quali modelli hanno la modalità veloce.
const MODE_DOCS: [&str; 2] = ["fast-mode", "model-config"];

/// Valori accettati da questa versione di Claude Code (`claude --help`). Vuoto = non letto.
#[derive(Default, Clone, Debug, PartialEq)]
struct Cli {
    version: String,
    perms: Vec<String>,
    efforts: Vec<String>,
}
fn parse_help(help: &str) -> (Vec<String>, Vec<String>) {
    let flat = help.split_whitespace().collect::<Vec<_>>().join(" ");
    let list = |flag: &str, open: &str| -> Vec<String> {
        let Some((_, rest)) = flat.split_once(flag) else { return vec![] };
        let Some((_, rest)) = rest.split_once(open) else { return vec![] };
        rest.split(')').next().unwrap_or("").split(',').map(|x| x.trim().trim_matches('"').to_string()).filter(|x| !x.is_empty()).collect()
    };
    let known = |v: Vec<String>, sure: &str| if v.iter().any(|x| x == sure) { v } else { vec![] };
    (known(list("--permission-mode <mode>", "(choices:"), "plan"), known(list("--effort <level>", "("), "low"))
}
/// Riletto solo se cambia claude.exe.
fn cli() -> Cli {
    static C: Mutex<Option<(PathBuf, u64, Cli)>> = Mutex::new(None);
    let Ok(exe) = claude_exe() else { return Cli::default() };
    let at = mtime(&exe);
    let mut g = C.lock().unwrap();
    if let Some((p, m, c)) = g.as_ref() {
        if *p == exe && *m == at {
            return c.clone();
        }
    }
    let run = |a: &str| exec(&exe.to_string_lossy(), &[a]).unwrap_or_default();
    let (perms, efforts) = parse_help(&run("--help"));
    let c = Cli { version: run("--version").split_whitespace().next().unwrap_or("").to_string(), perms, efforts };
    // una lettura non riuscita si riprova
    if !c.version.is_empty() {
        *g = Some((exe, at, c.clone()));
    }
    c
}
/// L'Opus che `--model opus` avvia con questa versione, dalla «Version history» della pagina (dalla più nuova): lo stesso alias è
/// Opus 5.5 fino alla 2.1.353 e Opus 5.6 dopo. Le righe che valgono solo per altri fornitori non contano.
fn opus_of(models: &str, version: &str) -> Option<String> {
    let have = version_of(version)?;
    models.lines().find_map(|l| {
        let (v, said) = l.strip_prefix("| v")?.split_once(" | ")?;
        if version_of(v.trim())? > have {
            return None;
        }
        let rest = said.split_once("`opus` resolves to Opus ")?.1;
        let n = rest.split(|c: char| !c.is_ascii_digit() && c != '.').next()?;
        let after = &rest[n.len()..];
        (!after.starts_with(" on ") || after.starts_with(" on the Anthropic API")).then(|| format!("Opus {}", n.trim_end_matches('.')))
    })
}
/// L'Opus in uso ha la modalità veloce? None se le pagine mancano o sono cambiate.
fn opus_has_fast(fast: &str, models: &str, version: &str) -> Option<bool> {
    let opus = opus_of(models, version)?;
    let said = fast.lines().find_map(|l| l.split_once("fast mode is supported on "))?.1.split(". ").next()?;
    let names: Vec<&str> = said.split(',').map(|x| x.trim().trim_start_matches("and ").trim_end_matches('.').trim()).collect();
    names.iter().any(|n| n.starts_with("Opus ")).then(|| names.contains(&opus.as_str()))
}

struct ModeFacts<'a> {
    cli: &'a Cli,
    /// Impostazioni dalla meno alla più forte: utente, progetto, progetto locale, gestite.
    settings: &'a [Value],
    /// Solo le gestite: valgono più di --settings, quindi più di ciò che chiede il launcher.
    managed: &'a Value,
    /// C'è managed-mcp.json: Claude Code rifiuta --mcp-config.
    managed_mcp: bool,
    /// .claude.json: piano e crediti di utilizzo.
    state: &'a Value,
    opus_fast: Option<bool>,
    /// Chiave API nelle variabili di Windows: la sessione la eredita.
    env_key: bool,
    /// Modelli chiesti e non ottenuti, scritte dall'indicatore (claude-stato.exe).
    faults: &'a Value,
    /// Secondi.
    now: u64,
}
fn env_set(s: &Value, k: &str) -> bool {
    matches!(&s["env"][k], Value::String(x) if !matches!(x.as_str(), "" | "0" | "false"))
}
/// Workflow spenti da qualcosa che vale più di --settings: ultracode non partirebbe. Piano Pro o `enableWorkflows: false`
/// dell'utente non contano, perché con ultracode i workflow li accende settings_json.
fn workflows_blocked(settings: &[Value], managed: &Value) -> bool {
    let off = |s: &Value| s["disableWorkflows"] == true || env_set(s, "CLAUDE_CODE_DISABLE_WORKFLOWS");
    settings.iter().any(off) || off(managed) || managed["enableWorkflows"] == false
}
/// Prima versione di Claude Code con i workflow.
const WORKFLOWS_MIN: [u32; 3] = [2, 1, 154];
fn hidden_modes(f: &ModeFacts) -> Vec<Value> {
    let mut out: Vec<(&str, &str, String)> = vec![];
    let any = |t: &dyn Fn(&Value) -> bool| f.settings.iter().any(t);
    let env_on = |k: &str| any(&|s| env_set(s, k));
    let old = "Questa versione di Claude Code non lo accetta";

    for p in PERMS {
        let ok = f.cli.perms.is_empty() || f.cli.perms.iter().any(|x| x == p || p == "default" && x == "manual");
        let key = match p {
            "auto" => "disableAutoMode",
            "bypassPermissions" => "disableBypassPermissionsMode",
            _ => "",
        };
        if !ok {
            out.push(("perm", p, old.into()));
        } else if !key.is_empty() && any(&|s| s[key] == "disable" || s["permissions"][key] == "disable") {
            out.push(("perm", p, "Spento nelle impostazioni di Claude Code".into()));
        }
    }
    // un limite per singolo modello può alzare quello generale: in quel caso non si nasconde niente
    let per_model = any(&|s| s["modelSettings"].as_object().is_some_and(|o| o.values().any(|m| !m["maxEffortLevel"].is_null())));
    let cap = f.settings.iter().filter_map(|s| s["maxEffortLevel"].as_str()).filter_map(|m| EFFORTS.iter().position(|e| *e == m)).min().filter(|_| !per_model);
    for (i, e) in EFFORTS.iter().enumerate() {
        if !f.cli.efforts.is_empty() && !f.cli.efforts.iter().any(|x| x == e) {
            out.push(("effort", e, old.into()));
        } else if cap.is_some_and(|c| i > c) {
            out.push(("effort", e, "Oltre il limite di sforzo delle impostazioni".into()));
        }
    }

    // chiave API o altro fornitore: piano e crediti di claude.ai non contano
    let other = f.env_key
        || any(&|s| s["apiKeyHelper"].is_string())
        || ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_FOUNDRY"].iter().any(|k| env_on(k));
    let who = if other { &Value::Null } else { &f.state["oauthAccount"] };
    let pro = who["organizationType"] == "claude_pro";
    let no_credit = who["hasExtraUsageEnabled"] == false;

    // un elenco nelle gestite vale da solo: utente e progetto non lo allargano
    let lists: Vec<&Value> = if f.managed["availableModels"].is_array() { vec![f.managed] } else { f.settings.iter().collect() };
    let allowed: Vec<&str> = lists.iter().filter_map(|s| s["availableModels"].as_array()).flatten().filter_map(Value::as_str).collect();
    let denied = |m: &str| f.managed["deniedModels"].as_array().is_some_and(|l| l.iter().any(|x| x == m));
    for m in MODELS {
        let fits = |a: &&str| *a == m || a.contains(&format!("-{m}-")) || m == "opus" && matches!(*a, "best" | "opusplan");
        if denied(m) || !allowed.is_empty() && !allowed.iter().any(|a| fits(a)) {
            out.push(("model", m, "Non è tra i modelli permessi dalle impostazioni".into()));
        } else if m == "fable" && pro && no_credit {
            out.push(("model", m, "Non è incluso nel piano Pro: servono i crediti di utilizzo".into()));
        }
    }

    let fast = if env_on("CLAUDE_CODE_DISABLE_FAST_MODE") {
        Some("Spenta nelle impostazioni di Claude Code")
    } else if no_credit {
        Some("Servono i crediti di utilizzo, che sul tuo account sono spenti")
    } else if !other && f.state["penguinModeOrgEnabled"] == false {
        Some("Non è attiva per il tuo account")
    } else if f.opus_fast == Some(false) {
        Some("L'Opus in uso non ha la modalità veloce")
    } else {
        None
    };
    if let Some(w) = fast {
        out.push(("speed", "fast", w.into()));
    }

    if !f.cli.version.is_empty() && !at_least(&f.cli.version, WORKFLOWS_MIN) {
        out.push(("ultracode", "on", old.into()));
    } else if workflows_blocked(f.settings, f.managed) {
        out.push(("ultracode", "on", "I workflow sono spenti nelle impostazioni di Claude Code".into()));
    }

    if let Some(w) = schermo_blocked(f.settings, f.managed, f.managed_mcp) {
        out.push(("screen", "on", w.into()));
    }

    // solo i modelli: sforzo e permessi possono cambiarli un progetto o l'utente prima del primo messaggio.
    // Chiesto due volte di fila senza ottenerlo: torna con un'altra versione di Claude Code, o dopo una settimana
    for (key, v) in f.faults.as_object().into_iter().flatten() {
        let Some((kind, value)) = key.split_once(':') else { continue };
        let fresh = v["at"].as_f64().is_some_and(|t| f.now.saturating_sub(t as u64) < WEEK / 1000);
        let same = !f.cli.version.is_empty() && v["version"].as_str() == Some(f.cli.version.as_str());
        if v["n"].as_u64().unwrap_or(0) >= 2 && fresh && same && kind == "model" && !out.iter().any(|(k, x, _)| *k == kind && *x == value) {
            out.push((kind, value, format!("Non funziona con Claude Code {}", f.cli.version)));
        }
    }
    out.into_iter().map(|(kind, value, why)| json!({ "kind": kind, "value": value, "why": why })).collect()
}

/// Aggiorna le pagine vecchie in un thread; se ne arriva una nuova la pagina rilegge le modalità.
fn refresh_mode_docs(app: tauri::AppHandle) {
    static TRIED: Mutex<u64> = Mutex::new(0);
    let dir = docs_dir();
    // con un'altra versione di Claude Code gli alias possono indicare modelli nuovi: le pagine si riprendono subito
    let (mark, version) = (dir.join("modes-version.txt"), cli().version);
    let other = !version.is_empty() && read_text_file(&mark).unwrap_or_default().trim() != version;
    let old: Vec<&str> = MODE_DOCS.into_iter().filter(|k| other || doc_stale(&dir.join(format!("{k}.md")))).collect();
    let now = ms(SystemTime::now());
    {
        let mut t = TRIED.lock().unwrap();
        if old.is_empty() || now.saturating_sub(*t) < 3_600_000 {
            return; // senza rete si riprova dopo un'ora
        }
        *t = now;
    }
    std::thread::spawn(move || {
        let got = old.iter().filter(|k| fetch_doc(&dir.join(format!("{k}.md")), k)).count();
        if other && got == old.len() {
            let _ = fs::write(&mark, &version);
        }
        if got > 0 {
            let _ = app.emit("modes", ());
        }
    });
}
/// Modalità da non mostrare per l'account scelto e questo progetto: [{kind, value, why}].
#[tauri::command(async)]
fn modes(app: tauri::AppHandle, path: Option<String>) -> Vec<Value> {
    refresh_mode_docs(app);
    let mut files = vec![claude_dir().join("settings.json")];
    if let Some(p) = path.filter(|p| !p.is_empty()) {
        let pc = Path::new(&p).join(".claude");
        files.extend([pc.join("settings.json"), pc.join("settings.local.json")]);
    }
    let managed = managed();
    let settings: Vec<Value> = files.iter().filter_map(|f| read_json(f)).chain([managed.clone()]).collect();
    let doc = |k: &str| read_text_file(&docs_dir().join(format!("{k}.md"))).unwrap_or_default();
    let snap = snapshot_now();
    let cli = cli();
    // `opus` fissato a mano su un'altra versione: le pagine non dicono quale
    let pin = "ANTHROPIC_DEFAULT_OPUS_MODEL";
    let pinned = std::env::var_os(pin).is_some_and(|v| !v.is_empty()) || settings.iter().any(|s| env_set(s, pin));
    hidden_modes(&ModeFacts {
        cli: &cli,
        settings: &settings,
        managed: &managed,
        managed_mcp: managed_mcp(),
        state: &read_json(&claude_json()).unwrap_or(Value::Null),
        opus_fast: if pinned { None } else { opus_has_fast(&doc(MODE_DOCS[0]), &doc(MODE_DOCS[1]), &cli.version) },
        env_key: ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN"].iter().any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty())),
        faults: &snap["faults"],
        now: ms(SystemTime::now()) / 1000,
    })
}

// ---------- finestra ----------
/// "#rrggbb" -> COLORREF (0x00bbggrr) e se è un colore chiaro.
fn colorref(s: &str) -> Option<(u32, bool)> {
    let n = u32::from_str_radix(&hex_color(s)?[1..], 16).ok()?;
    let (r, g, b) = (n >> 16, n >> 8 & 255, n & 255);
    Some((b << 16 | g << 8 | r, r * 299 + g * 587 + b * 114 > 128_000))
}
/// Barra del titolo nel colore della linea. Resta quella di Windows, con i suoi pulsanti e i layout di ancoraggio.
#[tauri::command]
fn paint_caption(window: tauri::WebviewWindow, color: String, text: String) -> Result<(), String> {
    let (back, _) = colorref(&color).ok_or("colore non valido")?;
    let (fore, light) = colorref(&text).ok_or("colore non valido")?;
    #[cfg(windows)]
    win::caption(window.hwnd().map_err(|e| e.to_string())?.0, back, fore, light);
    #[cfg(not(windows))]
    let _ = (window, back, fore, light);
    Ok(())
}
/// La finestra nasce nascosta: la pagina la mostra quando ha disegnato la prima schermata. CLAUDE_LAUNCHER_HIDDEN: solo per le prove.
#[tauri::command]
fn ready(window: tauri::WebviewWindow) {
    if !window.is_visible().unwrap_or(false) && std::env::var_os("CLAUDE_LAUNCHER_HIDDEN").is_none() {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Claude Code dà alle sue shell variabili pensate per sé: niente colori, git che non chiede niente, moduli di PowerShell 7.
/// Un launcher aperto da lì (per esempio dopo un aggiornamento) le passerebbe a ogni terminale e a VS Code.
/// Elenco misurato con la 2.1.354; in fondo quelle che avvia-claude.ps1 dà alla sessione.
fn drop_session_env() {
    if std::env::var_os("CLAUDECODE").is_none() {
        return;
    }
    for k in [
        "CLAUDECODE", "CLAUDE_PID", "CLAUDE_EFFORT", "AI_AGENT", "NO_COLOR", "GIT_EDITOR", "GIT_ASKPASS", "GIT_TERMINAL_PROMPT", "GCM_INTERACTIVE",
        "PSModulePath", "PSExecutionPolicyPreference", "NoDefaultCurrentDirectoryInExePath", "PYTHONIOENCODING", "COREPACK_ENABLE_AUTO_PIN",
        "CLAUDE_LAUNCHER_ASK", "CLAUDE_LAUNCHER_START", "CLAUDE_LAUNCHER_ULTRACODE", "FLA_CACHE", "FLA_FLOWS", "FREELLM_STATE",
    ] {
        std::env::remove_var(k);
    }
    for (k, _) in std::env::vars_os() {
        let name = k.to_string_lossy();
        if name.starts_with("CLAUDE_CODE_") {
            // quelle salvate in Windows sono dell'utente, non della sessione
            match win::saved_env(&name) {
                Some(v) => std::env::set_var(&k, v),
                None => std::env::remove_var(&k),
            }
        }
    }
}

/// `cur` è la cartella di un account del launcher? Allora l'ha lasciata una sua sessione e non è quella predefinita.
fn is_account_dir(cur: &str, settings: &Value) -> bool {
    let key = |d: &str| norm(&std::path::absolute(d).unwrap_or_else(|_| PathBuf::from(d)).to_string_lossy());
    settings["accounts"].as_array().into_iter().flatten().filter_map(|a| a["dir"].as_str()).map(str::trim).any(|d| !d.is_empty() && key(d) == key(cur))
}
/// Riaperto da una sessione (o dalla shell sotto) di un altro account, il launcher ne eredita CLAUDE_CONFIG_DIR e lo prenderebbe
/// per il predefinito: «Esci» scollegherebbe l'account sbagliato. Torna il valore salvato in Windows, se c'è.
fn drop_account_env() {
    const K: &str = "CLAUDE_CONFIG_DIR";
    let Some(cur) = std::env::var_os(K).filter(|v| !v.is_empty()) else { return };
    if is_account_dir(&cur.to_string_lossy(), &load_db_raw()["settings"]) {
        match win::saved_env(K) {
            Some(v) => std::env::set_var(K, v),
            None => std::env::remove_var(K),
        }
    }
}

/// Crea la finestra e avvia il resto, quando update.rs ha deciso che non c'è niente da installare: il setup chiude il processo.
fn open_main(app: &tauri::AppHandle) {
    let built = app.config().app.windows.first().ok_or(tauri::Error::WindowNotFound).and_then(|c| tauri::WebviewWindowBuilder::from_config(app, c)?.build());
    let Ok(w) = built else {
        app.exit(1); // senza finestra resterebbe un processo invisibile, e il launcher non si aprirebbe più
        return;
    };
    if matches!(w.theme(), Ok(tauri::Theme::Light)) {
        let _ = w.set_background_color(Some(tauri::window::Color(0xfb, 0xfc, 0xfd, 0xff)));
    }
    // se la pagina non parte, la finestra si vede lo stesso
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        ready(w);
    });
    let (handle, handle2) = (app.clone(), app.clone());
    std::thread::spawn(move || watch_sessions(handle));
    std::thread::spawn(orologio::watch);
    // cerca subito claude.exe (lancia --version): i comandi di account lo trovano pronto
    std::thread::spawn(move || {
        let _ = claude_exe();
        refresh_extras();
        let _ = handle2.emit("bar", ());
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // lo chiama il disinstallatore, prima di togliere i file: nelle impostazioni di Claude Code torna la barra di prima
    if std::env::args().nth(1).as_deref() == Some("--togli-barra") {
        let _ = barra::take_all();
        schermo_end(&bin_dir());
        return;
    }
    drop_session_env();
    let Some(only) = win::Only::claim(&format!("Local\\ClaudeLauncher-{:016x}", fnv1a_64(&norm(&here().to_string_lossy())))) else { return };
    drop_account_env();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            // aperto una seconda volta: viene davanti questa finestra (durante un aggiornamento non c'è ancora)
            let front = app.handle().clone();
            std::thread::spawn(move || {
                while only.called() {
                    if let Some(w) = front.get_webview_window("main").filter(|_| std::env::var_os("CLAUDE_LAUNCHER_HIDDEN").is_none()) {
                        let _ = w.show();
                        let _ = w.unminimize();
                        let _ = w.set_focus();
                    }
                }
            });
            update::start(app.handle(), open_main);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            sync_db, save_db, load_prefs, save_prefs, warnings, shells, paths, new_project, summaries, project_info, list_sessions, search_sessions,
            startup_info, skills, launch, open_code, open_dir, wiki_docs, modes,
            set_account, account_create, account_status, account_login, account_logout, claude_info, install_claude,
            open_sessions, focus_session, plan_limits, extras, set_fla, barra::set_bar, barra::bar_forget, barra::bar_news, paint_caption, ready,
            prepara::prepara_state, prepara::prepara_start, prepara::prepara_stop, prepara::prepara_winget,
            prepara::open_page, prepara::freellm_state, prepara::freellm_open, prepara::freellm_test,
            update::update_state, update::update_check, update::update_now, update::update_ok, update::update_page
        ])
        .run(tauri::generate_context!())
        .expect("errore all'avvio di Claude Launcher");
}


// ---------- test ----------
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_names() {
        assert_eq!(slug("Scuola 2"), "scuola-2");
        assert_eq!(slug("  Lavoro / Personale!! "), "lavoro-personale");
        assert_eq!(slug("àèì"), "");
        let long = format!("{}-{}", "a".repeat(31), "b".repeat(8));
        let s = slug(&long);
        assert!(s.len() <= 32 && !s.ends_with('-'), "{s}");
        assert_eq!(s, "a".repeat(31));
    }

    #[test]
    fn session_env_is_dropped() {
        let on = |k: &str| std::env::var_os(k).is_some();
        // aperto dal desktop: NO_COLOR l'ha scelto l'utente
        std::env::remove_var("CLAUDECODE");
        std::env::set_var("NO_COLOR", "1");
        drop_session_env();
        assert!(on("NO_COLOR"));
        // aperto da una sessione di Claude Code
        for k in ["CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "GIT_EDITOR", "CLAUDE_LAUNCHER_ASK", "PROVA_RESTA"] {
            std::env::set_var(k, "1");
        }
        drop_session_env();
        for k in ["NO_COLOR", "CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "GIT_EDITOR", "CLAUDE_LAUNCHER_ASK"] {
            assert!(!on(k), "{k}");
        }
        assert!(on("PROVA_RESTA") && on("PATH"));
        // le CLAUDE_CODE_* che non vengono da una sessione restano ai comandi della CLI
        std::env::set_var("CLAUDE_CODE_USE_BEDROCK", "1");
        let mut c = Command::new("x");
        cli_env(&mut c, &None);
        assert!(!c.get_envs().any(|(k, _)| k == "CLAUDE_CODE_USE_BEDROCK"));
        std::env::remove_var("CLAUDE_CODE_USE_BEDROCK");
    }

    #[test]
    fn account_dir_is_not_the_default() {
        let st = json!({ "accounts": [{ "id": "vuoto", "dir": " " }, { "id": "rotto" }, { "id": "scuola", "dir": "C:\\Users\\x\\.claude-scuola" }] });
        for d in ["C:\\Users\\x\\.claude-scuola", "c:\\users\\X\\.CLAUDE-scuola\\", "C:/Users/x/.claude-scuola"] {
            assert!(is_account_dir(d, &st), "{d}");
        }
        // scelta dall'utente: resta
        for (d, s) in [("C:\\Users\\x\\.claude-lavoro", &st), ("C:\\Users\\x\\.claude", &st), ("C:\\Users\\x\\.claude-scuola", &json!({})), ("C:\\Users\\x\\.claude-scuola", &json!({ "accounts": [] }))] {
            assert!(!is_account_dir(d, s), "{d}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn saved_env_reads_windows() {
        assert_eq!(win::saved_env("CLAUDE_LAUNCHER_NON_ESISTE"), None);
        // salvata per tutto il PC, con %SystemRoot% dentro
        let c = win::saved_env("ComSpec").unwrap().to_lowercase();
        assert!(c.ends_with("cmd.exe") && !c.contains('%'), "{c}");
    }

    #[test]
    fn claude_md_is_copied_with_imports() {
        let root = std::env::temp_dir().join(format!("claude-launcher-md-{}", std::process::id()));
        let (from, to) = (root.join("a").join("da"), root.join("b").join("in"));
        fs::create_dir_all(from.join("sub")).unwrap();
        fs::create_dir_all(&to).unwrap();
        fs::write(from.join("CLAUDE.md"), "@A.md\n@../fuori.md\n@manca.md\n").unwrap();
        fs::write(from.join("A.md"), "@sub/B.md\n").unwrap();
        fs::write(from.join("sub").join("B.md"), "b").unwrap();
        fs::write(from.join("altro.md"), "non importato").unwrap();
        fs::write(root.join("a").join("fuori.md"), "x").unwrap();
        copy_claude_md(&from, &to);
        let got = ["CLAUDE.md", "A.md", "sub/B.md", "altro.md", "manca.md"].map(|f| to.join(f).is_file());
        let outside = root.join("b").join("fuori.md").exists();
        let _ = fs::remove_dir_all(&root);
        assert_eq!(got, [true, true, true, false, false]);
        assert!(!outside);
    }

    #[test]
    fn sanitize_drops_auth_keys_only() {
        let v = json!({ "model": "opus", "apiKeyHelper": "x.cmd", "env": { "ANTHROPIC_API_KEY": "k", "CLAUDE_CONFIG_DIR": "d", "OTHER": "1" } });
        let s = sanitize_settings(v);
        assert_eq!(s, json!({ "model": "opus", "env": { "OTHER": "1" } }));
        let s = sanitize_settings(json!({ "model": "opus" }));
        assert!(s.get("env").is_none());
        // Bedrock, Vertex, Foundry, AWS
        let v = json!({ "awsAuthRefresh": "a", "awsCredentialExport": "b", "env": {
            "AWS_BEARER_TOKEN_BEDROCK": "1", "ANTHROPIC_FOUNDRY_API_KEY": "2", "AWS_ACCESS_KEY_ID": "3", "AWS_SECRET_ACCESS_KEY": "4",
            "AWS_SESSION_TOKEN": "5", "CLAUDE_CODE_USE_BEDROCK": "1", "CLAUDE_CODE_USE_VERTEX": "1", "CLAUDE_CODE_USE_FOUNDRY": "1", "AWS_REGION": "eu" } });
        assert_eq!(sanitize_settings(v), json!({ "env": { "AWS_REGION": "eu" } }));
    }

    #[test]
    fn dir_args() {
        assert_eq!(dir_arg("D:\\"), "D:\\.");
        assert_eq!(dir_arg("D:"), "D:\\.");
        assert_eq!(dir_arg("C:\\Users\\x\\I miei\\"), "C:\\Users\\x\\I miei");
        assert_eq!(dir_arg("C:\\Users\\x\\I miei"), "C:\\Users\\x\\I miei");
        assert_eq!(dir_arg("\\\\srv\\share\\"), "\\\\srv\\share");
    }

    #[test]
    fn account_dirs() {
        let st = json!({ "accounts": [{ "id": "scuola", "name": "Scuola", "dir": "C:\\Users\\x\\.claude-scuola" }] });
        assert_eq!(account_dir(&st, "scuola"), Some(PathBuf::from("C:\\Users\\x\\.claude-scuola")));
        assert_eq!(account_dir(&st, ""), None);
        assert_eq!(account_dir(&st, "altro"), None);
        assert_eq!(account_dir(&json!({}), "scuola"), None);
    }

    #[test]
    fn test_project_ultracode() {
        let dir = std::env::temp_dir().join(format!("cl-ultra-{}", std::process::id()));
        fs::create_dir_all(dir.join(".claude")).unwrap();
        assert_eq!(with_project_settings(None, &dir), json!({}));
        fs::write(dir.join(".claude/settings.json"), r#"{"ultracode": true}"#).unwrap();
        let v = with_project_settings(Some(json!({"language": "it"})), &dir);
        assert_eq!(v, json!({"language": "it", "ultracode": true}));
        assert_eq!(settings_json(&LaunchOpts::default(), &v), json!({"ultracode": false}));
        fs::write(dir.join(".claude/settings.local.json"), r#"{"ultracode": false, "enableWorkflows": false}"#).unwrap();
        // acceso nell'account ma spento dal progetto: va richiesto
        let v = with_project_settings(Some(json!({"enableWorkflows": true})), &dir);
        assert_eq!(v, json!({"ultracode": false, "enableWorkflows": false}));
        assert_eq!(settings_json(&LaunchOpts { ultracode: true, ..Default::default() }, &v), json!({"ultracode": true, "enableWorkflows": true}));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_settings_json() {
        let opts = LaunchOpts { speed: "standard".into(), ..Default::default() };
        let user = json!({});
        let v = settings_json(&opts, &user);
        assert_eq!(v, json!({}));
    
        let opts = LaunchOpts { speed: "fast".into(), ..Default::default() };
        let v = settings_json(&opts, &json!({}));
        assert_eq!(v, json!({"fastMode": true}));
    
        let opts = LaunchOpts { speed: "standard".into(), ..Default::default() };
        let v = settings_json(&opts, &json!({"fastMode": true}));
        assert_eq!(v, json!({"fastMode": false}));

        let opts = LaunchOpts { effort: "medium".into(), ultracode: true, ..Default::default() };
        assert_eq!(settings_json(&opts, &json!({})), json!({"ultracode": true, "enableWorkflows": true}));
        assert_eq!(settings_json(&opts, &json!({"enableWorkflows": false})), json!({"ultracode": true, "enableWorkflows": true}));
        assert_eq!(settings_json(&opts, &json!({"enableWorkflows": true})), json!({"ultracode": true}));
        assert_eq!(claude_args(&opts, None, None), vec!["--effort", "medium"]);
        let opts = LaunchOpts::default();
        assert_eq!(settings_json(&opts, &json!({"ultracode": true})), json!({"ultracode": false}));
        assert_eq!(settings_json(&opts, &json!({"ultracode": false})), json!({}));
        assert_eq!(settings_json(&opts, &json!({"enableWorkflows": false})), json!({}));
    
        let opts = LaunchOpts { language: Some("it".into()), ..Default::default() };
        let v = settings_json(&opts, &json!({"language": "it"}));
        assert_eq!(v, json!({}));
        let v = settings_json(&opts, &json!({"language": "en"}));
        assert_eq!(v, json!({"language": "it"}));
    
        let off = LaunchOff {
            claudemd: vec!["/tmp/CLAUDE.md".into()],
            memory: true,
            hooks: true,
            plugins: vec!["p1".into()],
            skills: vec!["s1".into()],
            mcp: vec!["m1".into()],
        };
        let opts = LaunchOpts { off, ..Default::default() };
        let v = settings_json(&opts, &json!({}));
        assert_eq!(v, json!({
            "enabledPlugins": {"p1": false},
            "skillOverrides": {"s1": "off"},
            "claudeMdExcludes": ["/tmp/CLAUDE.md"],
            "autoMemoryEnabled": false,
            "deniedMcpServers": [{"serverName": "m1"}],
            "disableAllHooks": true
        }));
    }
    
    #[test]
    fn soglia_di_compattazione() {
        let no = |_: &str| None;
        assert_eq!(with_compact(json!({"env": {"A": "1"}}), &[], &no), json!({"env": {"A": "1", "CLAUDE_CODE_AUTO_COMPACT_WINDOW": "300000"}}));
        assert_eq!(with_compact(json!({}), &[json!({"env": {"B": "1"}})], &no)["env"]["CLAUDE_CODE_AUTO_COMPACT_WINDOW"], "300000");
        // una soglia già scelta resta quella
        for s in [json!({"autoCompactWindow": 200000}), json!({"env": {"CLAUDE_CODE_AUTO_COMPACT_WINDOW": "200k"}}), json!({"env": {"CLAUDE_AUTOCOMPACT_PCT_OVERRIDE": "65"}})] {
            assert_eq!(with_compact(json!({}), &[json!({}), s], &no), json!({}));
        }
        let sys = |name: &'static str| move |k: &str| (k == name).then(|| "150000".to_string());
        assert_eq!(with_compact(json!({}), &[], &sys("CLAUDE_AUTOCOMPACT_PCT_OVERRIDE")), json!({}));
        assert_eq!(with_compact(json!({}), &[], &sys("CLAUDE_CODE_AUTO_COMPACT_WINDOW"))["env"]["CLAUDE_CODE_AUTO_COMPACT_WINDOW"], "150000");
    }

    #[test]
    fn ultracode_con_fla() {
        let opts = LaunchOpts { ultracode: true, speed: "fast".into(), ..Default::default() };
        assert_eq!(fla_ultra_settings(&opts, &json!({})), json!({"fastMode": true, "enableWorkflows": false}));
        assert_eq!(fla_ultra_settings(&opts, &json!({"ultracode": true}))["ultracode"], false);
        assert!(!FLA_ULTRA.contains(['"', ';', '$', '`', '\n']));
    }

    #[test]
    fn test_claude_args() {
        let opts = LaunchOpts { session: Some("abc".into()), perm: "default".into(), ..Default::default() };
        let a = claude_args(&opts, None, None);
        assert_eq!(a, vec!["--permission-mode", "default", "--resume", "abc"]);
        assert!(claude_args(&LaunchOpts::default(), None, None).is_empty());
    
        let opts = LaunchOpts { session: Some("abc".into()), perm: "plan".into(), ..Default::default() };
        let a = claude_args(&opts, None, None);
        assert_eq!(a, vec!["--permission-mode", "plan", "--resume", "abc"]);
    
        // id scelto dal launcher: solo per una sessione nuova o una copia, mai riprendendo l'originale
        let id = "1a2b3c4d-0000-4000-8000-000000000000";
        let new = LaunchOpts { new_id: Some(id.into()), ..Default::default() };
        assert_eq!(claude_args(&new, None, None), vec!["--session-id", id]);
        let fork = LaunchOpts { session: Some("abc".into()), fork: true, ..new.clone() };
        assert_eq!(claude_args(&fork, None, None), vec!["--resume", "abc", "--fork-session", "--session-id", id]);
        assert_eq!(claude_args(&LaunchOpts { fork: false, ..fork }, None, None), vec!["--resume", "abc"]);
        assert!(claude_args(&LaunchOpts { new_id: Some("x --flag".into()), ..Default::default() }, None, None).is_empty());

        let a = claude_args(&opts, Some(Path::new("/tmp/s.json")), None);
        assert_eq!(a, vec!["--permission-mode", "plan", "--resume", "abc", "--settings", "/tmp/s.json"]);
    }
    
    #[test]
    fn test_scan_lines() {
        let text = r#"{ "type":"assistant", "message":{ "model":"m1", "usage":{ "input_tokens":10, "cache_read_input_tokens":20, "cache_creation_input_tokens":30 } } }
    { "type":"assistant", "isSidechain":true, "message":{ "model":"m_bad", "usage":{ "input_tokens":999 } } }
    { "type":"assistant", "message":{ "model":"m2", "usage":{ "input_tokens":5, "cache_read_input_tokens":5, "cache_creation_input_tokens":0 } } }
    { "type":"custom-title", "customTitle":"Titolo Custom" }
    { "type":"ai-title", "aiTitle":"Titolo AI" }
    { "type":"user", "message":{ "content":"Ciao mondo" } }
    not-json
    "#;
        let mut s = Scan::default();
        scan_lines(text, &mut s, true);
        assert_eq!(s.ctx, Some(10)); // ultima assistant non sidechain
        assert_eq!(s.model, Some("m2".to_string()));
        assert_eq!(s.custom, Some("Titolo Custom".to_string()));
        assert_eq!(s.ai, Some("Titolo AI".to_string()));
        assert_eq!(s.first, Some("Ciao mondo".to_string()));
        assert_eq!(s.start_ctx, Some(60)); // prima assistant (10+20+30)
    
        let t2 = r#"{"type":"user","message":{"content":"<system>"}}
    "#;
        let mut s2 = Scan::default();
        scan_lines(t2, &mut s2, true);
        assert!(s2.first.is_none());
    }
    
    #[test]
    fn test_snippet() {
        let text = "Questo e un testo molto lungo che contiene la parola hello da qualche parte nel mezzo, e poi continua ancora per molte altre parole inutili fino alla fine del testo.";
        let snip = snippet(text, "hello").unwrap();
        assert!(snip.contains("hello"));
        assert!(snip.contains("..."));
    }
    
    #[test]
    fn test_parse_frontmatter() {
        let t = "---\nname: mio\ndescription: desc\n---\n";
        assert_eq!(parse_frontmatter(t), (Some("mio".into()), Some("desc".into())));
    
        let t = "---\ndescription: >\n  riga 1\n  riga 2\n---\n";
        assert_eq!(parse_frontmatter(t).1, Some("riga 1 riga 2".into()));
    
        let t = "---\ndescription: |\n  riga 1\n  riga 2\n---\n";
        assert_eq!(parse_frontmatter(t).1, Some("riga 1 riga 2".into()));
    
        let t = "---\ndescription: \"desc con virgolette\"\n---\n";
        assert_eq!(parse_frontmatter(t).1, Some("desc con virgolette".into()));
    
        let t = "---\ndescription: desc\n---\n";
        assert_eq!(parse_frontmatter(t).0, None);
    
        let t = "testo senza ---\n";
        assert_eq!(parse_frontmatter(t), (None, None));
    }
    
    #[test]
    fn test_md_imports_est_tokens() {
        assert_eq!(est_tokens(0), 0);
        assert_eq!(est_tokens(5), 2);
        assert_eq!(est_tokens(10), 4);
    
        let dir = std::env::temp_dir().join(format!("claude-launcher-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let a = dir.join("a.md");
        let b = dir.join("b.md");
        let content_b = "x".repeat(10);
        let _ = fs::write(&b, &content_b);
        let content_a = "@b.md\n```\n@x.md\n```\na@b.it\n".to_string();
        let _ = fs::write(&a, &content_a);
        
        let mut seen = vec![];
        let res = md_imports(&a, &content_a, 0, &mut seen);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].0, b);
        assert_eq!(res[0].1, est_tokens(content_b.chars().count()));
    
        // ciclo a->b->a
        let _ = fs::write(&b, "@a.md");
        let mut seen2 = vec![];
        let res2 = md_imports(&a, &content_a, 0, &mut seen2);
        assert!(res2.len() <= 2); // non va in loop infinito
    
        let _ = fs::remove_dir_all(&dir);
    }
    
    #[test]
    fn test_parse_status() {
        let out = "## main...origin/main [ahead 2, behind 1]\n M src/a.rs\n?? nuovo.txt\n";
        let v = parse_status(out);
        assert_eq!(v["branch"], "main");
        assert_eq!(v["upstream"], "origin/main");
        assert_eq!(v["ahead"], 2);
        assert_eq!(v["behind"], 1);
        assert_eq!(v["files"].as_array().unwrap().len(), 2);
        assert_eq!(v["total"], 2);
    
        let out2 = "## No commits yet on main\n";
        let v2 = parse_status(out2);
        assert_eq!(v2["branch"], "main");
        assert_eq!(parse_status("## No commits yet on main...origin/main [gone]\n")["branch"], "main");
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cl-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn project_fast_and_language() {
        let dir = tmp("fast");
        fs::create_dir_all(dir.join(".claude")).unwrap();
        fs::write(dir.join(".claude/settings.json"), r#"{"fastMode": true, "language": "english"}"#).unwrap();
        let v = with_project_settings(Some(json!({"language": "italian"})), &dir);
        let opts = LaunchOpts { language: Some("italian".into()), ..Default::default() };
        assert_eq!(settings_json(&opts, &v), json!({"fastMode": false, "language": "italian"}));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn imports_drive_backslash_duplicates() {
        assert_eq!(find_imports("vedi @C:/x/y.md, e @a.md: poi"), vec!["C:/x/y.md", "a.md"]);
        let dir = tmp("imp");
        fs::write(dir.join("b.md"), "x").unwrap();
        fs::create_dir_all(dir.join("s")).unwrap();
        fs::write(dir.join("s/c.md"), "x").unwrap();
        let main = dir.join("a.md");
        // stesso file due volte: conta una volta; con '\\' Claude Code non lo carica
        let t = "@b.md @./b.md\n@s\\c.md";
        assert_eq!(md_imports(&main, t, 0, &mut vec![]).len(), 1);
        // al massimo quattro passaggi
        for i in 1..=6 {
            fs::write(dir.join(format!("n{i}.md")), format!("@n{}.md", i + 1)).unwrap();
        }
        assert_eq!(md_imports(&main, "@n1.md", 0, &mut vec![]).len(), 4);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn store_missing_corrupt_unreadable() {
        let dir = tmp("store");
        let f = dir.join("projects.json");
        assert_eq!(read_store(&f), Ok(json!({})));
        fs::write(&f, "\u{feff}{\"a\":1}").unwrap();
        assert_eq!(read_store(&f), Ok(json!({"a": 1})));
        fs::write(&f, "{\"settings\": {\"accounts\": [").unwrap();
        assert_eq!(read_store(&f), Ok(json!({})));
        let bad: Vec<_> = fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".bad-")).collect();
        assert_eq!(bad.len(), 1);
        assert_eq!(fs::read_to_string(bad[0].path()).unwrap(), "{\"settings\": {\"accounts\": [");
        assert!(warnings().iter().any(|w| w.contains("projects.json")));
        // una cartella al posto del file: errore, non {}
        assert!(read_store(&dir).is_err());
        write_atomic(&f, b"{}").unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "{}");
        assert!(!dir.join("projects.json.tmp").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn gone_only_if_drive_is_there() {
        let dir = tmp("gone");
        assert!(!is_gone(&dir.to_string_lossy()));
        assert!(is_gone(&dir.join("manca").to_string_lossy()));
        let free = ('D'..='Z').rev().find(|l| !Path::new(&format!("{l}:\\")).exists()).unwrap();
        assert!(!is_gone(&format!("{free}:\\progetto")));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn project_names() {
        for bad in ["", "  ", ".", "..", "...", ".git", "..\\..", "<>"] {
            assert!(project_name(bad).is_err(), "{bad}");
        }
        assert_eq!(project_name(" Sito: nuovo. ").unwrap(), "Sito nuovo");
    }

    #[test]
    fn invalid_utf8_does_not_stop_reading() {
        let dir = tmp("utf8");
        let f = dir.join("a.jsonl");
        fs::write(&f, b"uno\r\n\xff\xfe\ndue\n").unwrap();
        let v: Vec<String> = lossy_lines(fs::File::open(&f).unwrap()).collect();
        assert_eq!((v.len(), v[0].as_str(), v[2].as_str()), (3, "uno", "due"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn wt_command_line() {
        let none = Tab::default();
        assert_eq!(wt_line(true, &none, "C:\\a;b", "-File \"x\" \"uno; due\"", None), "-p Claude -d \"C:\\a\\;b\" powershell -File \"x\" \"uno\\; due\"");
        assert_eq!(wt_line(false, &none, "C:\\a", "-File x", Some("cmd.exe")), "-d \"C:\\a\" powershell -File x ; split-pane -H -s 0.3 -d \"C:\\a\" cmd.exe ; move-focus up");
        // finestra con nome, titolo ripulito e colore; un colore sbagliato si salta
        let tab = Tab { window: Some("cl-1a2b3c4d-mjh1k2x3".into()), title: "R&D; \"x\"\\", color: "#ce2434" };
        assert_eq!(wt_line(true, &tab, "C:\\a", "-File x", None), "-w cl-1a2b3c4d-mjh1k2x3 new-tab -p Claude --title \"R&D\\; x\" --tabColor \"#ce2434\" -d \"C:\\a\" powershell -File x");
        assert_eq!(wt_line(false, &Tab { color: "rosso; calc", ..Default::default() }, "C:\\a", "-File x", None), "-d \"C:\\a\" powershell -File x");
        assert!(is_window("cl-1a2b3c4d-mjh1k2x3") && !is_window("cl-") && !is_window("cl-a new-tab") && !is_window("altro") && !is_window("cl-a;b"));
        assert_eq!(shell_cmd(""), Ok(None));
        assert!(shell_cmd("altro").is_err());
    }

    #[test]
    fn one_install_per_plugin() {
        let v = json!([{ "scope": "project", "projectPath": "C:/x", "installPath": "p" }, { "scope": "user", "installPath": "u" }]);
        assert_eq!(plugin_dir(&v, "C:\\X\\"), Some("p".into()));
        assert_eq!(plugin_dir(&v, "C:\\altro"), Some("u".into()));
        assert_eq!(plugin_dir(&v, ""), Some("u".into()));
        assert_eq!(plugin_dir(&json!([]), ""), None);
    }

    #[test]
    fn git_root_and_rules() {
        let dir = tmp("root");
        let main = dir.join("main");
        fs::create_dir_all(main.join(".git/worktrees/w")).unwrap();
        fs::create_dir_all(main.join("sub/x")).unwrap();
        assert_eq!(git_root(&main.join("sub/x")), Some(main.clone()));
        let w = dir.join("w");
        fs::create_dir_all(&w).unwrap();
        fs::write(w.join(".git"), format!("gitdir: {}\n", main.join(".git/worktrees/w").to_string_lossy().replace('\\', "/"))).unwrap();
        assert_eq!(git_root(&w), Some(main));
        fs::remove_dir_all(&dir).unwrap();
        assert!(rule_has_paths("---\npaths:\n  - src/**\n---\ntesto"));
        assert!(!rule_has_paths("---\nname: x\n---\npaths: no"));
    }

    #[test]
    fn old_launch_files_removed() {
        let dir = tmp("old");
        fs::write(dir.join("launch-a.json"), "{}").unwrap();
        fs::write(dir.join("altro.json"), "{}").unwrap();
        clean_old(&dir, 0);
        assert!(dir.join("launch-a.json").exists());
        clean_old(&dir, u64::MAX);
        assert!(!dir.join("launch-a.json").exists() && dir.join("altro.json").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn live_sessions_from_files() {
        let id = "1a2b3c4d-0000-4000-8000-000000000000";
        let v = json!({ "pid": 7, "sessionId": id, "cwd": "C:\\x", "startedAt": 100, "procStart": "42", "kind": "interactive", "name": " Prova  a ", "status": "busy", "statusUpdatedAt": 900, "promptedAt": 800 });
        let born = |p: u32| (p == 7).then_some(42u64);
        let s = live_session(&v, &born).unwrap();
        assert_eq!((s.title.as_str(), s.status, s.since, s.started, s.prompted), ("Prova a", "busy", 900, 100, true));
        // processo morto, pid riusato, sessione senza finestra, id che non è un id
        assert!(live_session(&v, &|_| None).is_none());
        assert!(live_session(&v, &|_| Some(43)).is_none());
        for (k, x) in [("kind", json!("background")), ("sessionId", json!("..\\x")), ("cwd", Value::Null), ("pid", json!("7"))] {
            let mut w = v.clone();
            w[k] = x;
            assert!(live_session(&w, &born).is_none(), "{k}");
        }
        // attesa detta in due modi; stato nuovo = solo "aperta"; campi mancanti tollerati
        let with = |k: &str, x: &str| { let mut w = v.clone(); w[k] = json!(x); live_session(&w, &born).unwrap().status };
        assert_eq!((with("status", "waiting"), with("waitingFor", "permission"), with("status", "boh")), ("waiting", "waiting", "open"));
        let min = live_session(&json!({ "pid": 7, "sessionId": id, "cwd": "C:\\x" }), &born).unwrap();
        assert_eq!((min.title.as_str(), min.status, min.prompted), ("Sessione nuova", "open", false));

        let dir = tmp("live");
        fs::write(dir.join("7.json"), v.to_string()).unwrap();
        fs::write(dir.join("8.json"), "{ rotto").unwrap();
        fs::write(dir.join("7.abc.key"), "x").unwrap();
        assert_eq!(live_in(&[dir.clone(), dir.join("manca")], &born).len(), 1);
        fs::remove_dir_all(&dir).unwrap();
        #[cfg(windows)]
        assert!(win::born(std::process::id()).is_some() && win::born(0xffff_fff0).is_none());
    }

    #[test]
    fn notify_only_after_real_work() {
        let s = |status: &'static str, since: u64| LiveSession { id: "a".into(), pid: 1, cwd: "x".into(), title: "t".into(), status, since, started: 0, prompted: true, origin: None };
        let n = |b: LiveSession, a: LiveSession| finished(&[b], &[a]).first().map(|x| x.1);
        assert_eq!(n(s("busy", 1000), s("idle", 20_000)), Some(false));
        assert_eq!(n(s("busy", 1000), s("waiting", 20_000)), Some(true));
        assert_eq!(n(s("busy", 1000), s("idle", 5000)), None);
        assert_eq!(n(s("idle", 1000), s("waiting", 90_000)), None);
        assert_eq!(n(s("busy", 1000), s("open", 90_000)), None);
        // un'altra sessione nello stesso processo (dopo /clear) non è "finita"
        assert!(finished(&[s("busy", 0)], &[LiveSession { id: "b".into(), ..s("idle", 90_000) }]).is_empty());
    }

    #[test]
    fn limits_of_the_right_account() {
        let dir = tmp("limits");
        let win = |p: f64, r: u64| json!({ "used_percentage": p, "resets_at": r });
        fs::write(dir.join("usage.json"), json!({ "rl_at": 90.5, "rate_limits": { "five_hour": win(60.4, 200), "seven_day": win(47.0, 99) } }).to_string()).unwrap();
        fs::write(dir.join("usage-ab12.json"), json!({ "dir": "c:\\users\\x\\.claude-lavoro", "rl_at": 80, "rate_limits": { "five_hour": win(5.0, 300) } }).to_string()).unwrap();
        let read = |account: &str, default, who: Option<&str>| limits_from(&snapshot(&dir, account, default, who), 100, 0);
        assert_eq!(read("", true, None), json!({ "fiveHour": { "pct": 60.4, "reset": 200 }, "sevenDay": null, "at": 90 })); // la settimana è scaduta
        let l = read("C:\\Users\\x\\.claude-lavoro", false, None);
        assert_eq!((l["fiveHour"]["pct"].as_f64(), l["at"].as_u64()), (Some(5.0), Some(80)));
        assert_eq!(read("C:\\altro", false, None)["at"], Value::Null);
        // la cartella scritta con '/' è la stessa
        let home = Path::new("C:\\Users\\x");
        let (me, default) = snapshot_owner(Path::new("C:/Users/x/.claude-lavoro/"), home);
        assert!(!default && read(&me, default, None)["at"] == json!(80));
        assert!(snapshot_owner(Path::new("C:/Users/x/.claude"), home).1);
        // quote di un altro accesso nella stessa cartella: non valgono. Senza impronta (file di prima) sì
        fs::write(dir.join("usage.json"), json!({ "who": "a", "rl_at": 90, "rate_limits": { "five_hour": win(60.4, 200) } }).to_string()).unwrap();
        assert_eq!((read("", true, Some("a"))["at"].clone(), read("", true, Some("b"))["at"].clone(), read("", true, None)["at"].clone()), (json!(90), Value::Null, json!(90)));
        fs::write(dir.join(".claude.json"), r#"{"oauthAccount":{"accountUuid":"u","organizationUuid":"o"}}"#).unwrap();
        assert_eq!(who_in(&dir), Some(format!("{:016x}", fnv1a_64("u/o"))));
        fs::write(dir.join(".claude.json"), "{}").unwrap();
        assert_eq!(who_in(&dir).as_deref(), Some(""));
        assert_eq!(who_in(&dir.join("no")), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn help_choices() {
        let h = "  --effort <level>   Effort level for the current session\n      (low, medium, high,\n   xhigh, max)\n  --permission-mode <mode>  Permission mode to use for the session\n (choices: \"acceptEdits\", \"auto\",\n \"manual\", \"plan\")\n";
        let (p, e) = parse_help(h);
        assert_eq!(p, ["acceptEdits", "auto", "manual", "plan"]);
        assert_eq!(e, ["low", "medium", "high", "xhigh", "max"]);
        // testo diverso dal previsto: elenco vuoto, cioè niente da nascondere
        assert_eq!(parse_help("--effort <level> How hard to think (see docs)"), (vec![], vec![]));
    }

    #[test]
    fn fast_from_docs() {
        let models = "| Version | Change |\n| v2.1.354 | `opus` resolves to Opus 5.6 and `sonnet` to Sonnet 5.6. In Claude apps |\n| v2.1.332 | `opus` and `default` on Foundry resolve to Opus 5.5 |\n| v2.1.280 | `opus` resolves to Opus 5.5 on the Anthropic API, Claude Platform on AWS |\n| v2.1.207 | `opus` resolves to Opus 4.8 on Claude Platform on AWS |\n| v2.1.154 | `opus` resolves to Opus 4.8 on the Anthropic API |\n";
        let opus = |v: &str| opus_of(models, v);
        assert_eq!((opus("2.1.360").as_deref(), opus("2.1.354").as_deref()), (Some("Opus 5.6"), Some("Opus 5.6")));
        assert_eq!((opus("2.1.353").as_deref(), opus("2.1.210").as_deref()), (Some("Opus 5.5"), Some("Opus 4.8")));
        assert_eq!((opus("2.1.100"), opus("")), (None, None));
        let f = |s: &str| opus_has_fast(&format!("x\nOn the Anthropic API, fast mode is supported on {s}. It isn't there for [Opus 5.6](#x). Altro\n"), models, "2.1.354");
        assert_eq!(opus_has_fast("fast mode is supported on Fable 5.2, Opus 5.5, and Opus 5. x", models, "2.1.353"), Some(true));
        assert_eq!(f("Fable 5.2, Opus 5.5, and Opus 5"), Some(false));
        assert_eq!(f("Fable 5.2, Opus 5.6, and Opus 5.5"), Some(true));
        assert_eq!(f("Fable 5.2 and Opus 5.6"), None); // elenco scritto in un altro modo: nel dubbio non dice niente
        assert_eq!(f("every model"), None);
        assert_eq!(opus_has_fast("", models, "2.1.354"), None);
        assert_eq!(opus_has_fast("fast mode is supported on Opus 5.", "", "2.1.354"), None);
    }

    #[test]
    fn modes_hide_and_come_back() {
        let cli = Cli { version: "2.1.354".into(), perms: ["acceptEdits", "auto", "bypassPermissions", "manual", "plan"].map(String::from).to_vec(), efforts: EFFORTS.map(String::from).to_vec() };
        let run = |cli: &Cli, settings: &[Value], state: Value, opus_fast: Option<bool>, faults: Value| -> Vec<String> {
            hidden_modes(&ModeFacts { cli, settings, managed: &Value::Null, managed_mcp: false, state: &state, opus_fast, env_key: false, faults: &faults, now: 1_000_000 }).iter().map(|m| format!("{}:{}", m["kind"].as_str().unwrap(), m["value"].as_str().unwrap())).collect()
        };
        let acc = |kind: &str, extra: bool| json!({ "penguinModeOrgEnabled": extra, "oauthAccount": { "organizationType": kind, "hasExtraUsageEnabled": extra } });
        // Pro senza crediti; con i crediti torna Fable, Fast solo se l'Opus in uso ce l'ha
        assert_eq!(run(&cli, &[], acc("claude_pro", false), Some(false), Value::Null), ["model:fable", "speed:fast"]);
        assert_eq!(run(&cli, &[], acc("claude_pro", true), Some(false), Value::Null), ["speed:fast"]);
        assert!(run(&cli, &[], acc("claude_pro", true), Some(true), Value::Null).is_empty());
        // ultracode resta anche se l'utente ha spento i workflow: lo impediscono solo disableWorkflows, la variabile e le gestite
        assert!(run(&cli, &[json!({ "enableWorkflows": false })], acc("claude_pro", true), None, Value::Null).is_empty());
        assert_eq!(run(&cli, &[json!({ "env": { "CLAUDE_CODE_DISABLE_WORKFLOWS": "1" } })], Value::Null, None, Value::Null), ["ultracode:on"]);
        let no = json!({ "enableWorkflows": false });
        let company = ModeFacts { cli: &cli, settings: &[], managed: &no, managed_mcp: false, state: &Value::Null, opus_fast: None, env_key: false, faults: &Value::Null, now: 0 };
        assert_eq!(hidden_modes(&company).len(), 1);
        // elenco dell'azienda: l'utente non lo allarga; una famiglia bloccata sparisce, una sola versione no
        let rules = json!({ "availableModels": ["sonnet", "haiku", "fable"], "deniedModels": ["haiku", "claude-sonnet-5-5"] });
        let mine = [json!({ "availableModels": ["opus"] }), rules.clone()];
        let company = ModeFacts { settings: &mine, managed: &rules, ..company };
        assert_eq!(hidden_modes(&company).iter().map(|m| m["value"].as_str().unwrap().to_string()).collect::<Vec<_>>(), ["opus", "haiku"]);
        let v = |v: &str| Cli { version: v.into(), ..cli.clone() };
        assert_eq!(run(&v("2.1.153"), &[], Value::Null, None, Value::Null), ["ultracode:on"]);
        assert!(run(&v("2.1.154"), &[], Value::Null, None, Value::Null).is_empty());
        assert_eq!(run(&cli, &[], acc("claude_max", false), None, Value::Null), ["speed:fast"]);
        // niente dati, o una chiave API: resta tutto
        assert!(run(&Cli::default(), &[], Value::Null, None, Value::Null).is_empty());
        assert!(run(&cli, &[json!({ "apiKeyHelper": "x" })], acc("claude_pro", false), None, Value::Null).is_empty());
        // versione che non conosce un valore, impostazioni che spengono
        let old = Cli { perms: vec!["default".into(), "plan".into()], efforts: vec!["low".into(), "medium".into(), "high".into()], ..cli.clone() };
        assert_eq!(run(&old, &[], Value::Null, None, Value::Null), ["perm:acceptEdits", "perm:auto", "perm:bypassPermissions", "effort:xhigh", "effort:max"]);
        let s = [json!({ "permissions": { "disableBypassPermissionsMode": "disable" }, "disableAutoMode": "disable", "maxEffortLevel": "high", "disableWorkflows": true, "availableModels": ["sonnet", "claude-haiku-5-5"] })];
        assert_eq!(run(&cli, &s, Value::Null, None, Value::Null), ["perm:auto", "perm:bypassPermissions", "effort:xhigh", "effort:max", "model:fable", "model:opus", "ultracode:on"]);
        // difetto visto due volte: nascosto finché non cambia versione o passa una settimana
        let fault = |n: u32, version: &str, at: u64| json!({ "model:haiku": { "n": n, "version": version, "at": at }, "perm:auto": { "n": n, "version": version, "at": at } });
        assert_eq!(run(&cli, &[], Value::Null, None, fault(2, "2.1.354", 999_000)), ["model:haiku"]);
        let key = ModeFacts { cli: &cli, settings: &[], managed: &Value::Null, managed_mcp: false, state: &acc("claude_pro", false), opus_fast: None, env_key: true, faults: &Value::Null, now: 0 };
        assert!(hidden_modes(&key).is_empty());
        for f in [fault(1, "2.1.354", 999_000), fault(2, "2.1.353", 999_000), fault(5, "2.1.354", 1000)] {
            assert!(run(&cli, &[], Value::Null, None, f).is_empty());
        }
    }

    #[cfg(windows)]
    #[test]
    fn one_launcher_at_a_time() {
        let name = format!("Local\\cl-test-{}", std::process::id());
        let first = win::Only::claim(&name).unwrap();
        assert!(win::Only::claim(&name).is_none());
        assert!(first.called());
        assert!(win::Only::claim(&format!("{name}-altro")).is_some());
    }

    #[test]
    fn hook_args_shown() {
        let h = parse_hooks_value(&json!({ "Stop": [{ "hooks": [{ "type": "command", "command": "node.exe", "args": ["C:/x y/hook.js"] }] }] }));
        assert_eq!(h[0]["command"], "node.exe C:/x y/hook.js");
    }

    #[test]
    fn source_folder_from_the_exe() {
        let dir = tmp("src");
        let t = dir.join("terminale");
        for d in ["release", "app/src-tauri/target/release"] {
            fs::create_dir_all(t.join(d)).unwrap();
        }
        let exe = t.join("release/Claude-Launcher.exe");
        assert_eq!(source_dir(&exe), None);
        fs::write(t.join("avvia-claude.ps1"), "").unwrap();
        assert_eq!(source_dir(&exe), Some(t.clone()));
        assert_eq!(source_dir(&t.join("app/src-tauri/target/release/claude-launcher.exe")), Some(t.clone()));
        // installato altrove, anche se accanto c'è la copia dello script
        fs::write(dir.join("avvia-claude.ps1"), "").unwrap();
        assert_eq!(source_dir(&dir.join("Claude Launcher/claude-launcher.exe")), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn caption_colors() {
        assert_eq!(colorref("#ce2434"), Some((0x3424ce, false)));
        assert_eq!(colorref("#ffffff").map(|c| c.1), Some(true));
        assert!(colorref("ce2434").is_none() && colorref("#ce24zz").is_none() && colorref("#é2434").is_none());
    }

    #[test]
    fn avviso_solo_se_la_sessione_non_e_davanti() {
        let s = |pid: u32, title: &str| LiveSession { id: "a".into(), pid, cwd: "C:\\P\\alfa".into(), title: title.into(), status: "idle", since: 0, started: 0, prompted: true, origin: None };
        let (a, b) = (s(1, "Prima sessione"), s(2, "Seconda sessione"));
        assert!(in_front("alfa", &a, "alfa", &[a.clone()]));
        // due sessioni dello stesso progetto: le finestre si chiamano uguale, nel dubbio si avvisa
        assert!(!in_front("alfa", &a, "alfa", &[a.clone(), b.clone()]));
        assert!(!in_front("beta", &a, "alfa", &[a.clone()]));
        // aperta in un altro terminale: il titolo lo scrive Claude Code
        assert!(in_front("\u{2733} Prima sessione", &a, "alfa", &[a.clone(), b]));
        assert!(!in_front("", &a, "", &[a.clone()]));
    }
    #[test]
    fn la_finestra_segue_la_sessione_di_partenza() {
        let (a, b) = ("1a2b3c4d-0000-4000-8000-000000000001", "1a2b3c4d-0000-4000-8000-000000000002");
        assert_eq!(origin_of(&format!("\"C:\\x y\\claude.exe\" --model opus --session-id {a}")).as_deref(), Some(a));
        assert_eq!(origin_of(&format!("claude --resume {a} --settings \"C:\\a b.json\"")).as_deref(), Some(a));
        // una copia: la finestra ha il nome della sessione nuova
        assert_eq!(origin_of(&format!("claude --resume {a} --fork-session --session-id {b}")).as_deref(), Some(b));
        assert_eq!(origin_of("claude --resume"), None);
        assert_eq!(origin_of("claude --resume ultima"), None);
        #[cfg(windows)]
        assert!(win::command_line(std::process::id()).is_some_and(|l| l.contains("claude_launcher") || l.contains("deps")));
        assert_eq!(win::command_line(0), None);
    }

    #[test]
    fn barra_sempre_la_nostra() {
        let dir = tmp("barra è qui");
        let exe = dir.join("bin").join(STATO_EXE);
        let v = with_indicator(json!({ "ultracode": true }), &exe);
        assert!(v["statusLine"]["command"].as_str().unwrap().contains("claude-stato"));
        assert_eq!(v["ultracode"], json!(true));
        assert!(v["hooks"].is_null());
        assert_eq!(with_indicator(json!({ "disableAllHooks": true }), &exe), json!({ "disableAllHooks": true }));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn perche_la_barra_non_c_e() {
        let (no, off) = (json!({ "disableAllHooks": false }), json!({ "disableAllHooks": true }));
        let st = |on, ready, s: &[Value], m: Value, v: &str| bar_state(on, ready, s, &m, v);
        assert_eq!(st(true, true, &[], Value::Null, "2.1.354"), "on");
        assert_eq!(st(false, false, &[], Value::Null, "2.1.354"), "off");
        assert_eq!(st(true, false, &[], Value::Null, "2.1.354"), "blocked");
        assert_eq!(st(true, true, &[off.clone()], Value::Null, "2.1.354"), "hooks");
        assert_eq!(st(true, true, &[off, no], Value::Null, "2.1.354"), "on"); // il progetto vince sull'account
        assert_eq!(st(true, true, &[], json!({ "allowManagedHooksOnly": true }), "2.1.354"), "hooks");
        assert_eq!(st(true, true, &[], Value::Null, "2.1.79"), "old");
        assert_eq!(st(true, true, &[], Value::Null, ""), "on");
    }

    #[test]
    fn limiti_con_orologio_sbagliato() {
        let snap = json!({ "rate_limits": { "five_hour": { "used_percentage": 40, "resets_at": 10_000 } }, "rl_at": 5 });
        let five = |now, ahead| limits_from(&snap, now, ahead)["fiveHour"].clone();
        assert_eq!((five(9_000, 0), five(12_000, 0)), (json!({ "pct": 40.0, "reset": 10_000 }), Value::Null));
        // avanti di un'ora: vale ancora, e la fine è sull'orologio dell'utente
        assert_eq!((five(12_000, 3_600), five(13_600, 3_600)), (json!({ "pct": 40.0, "reset": 13_600 }), Value::Null));
        // indietro di un'ora: non resta oltre la fine
        assert_eq!((five(6_000, -3_600), five(6_400, -3_600)), (json!({ "pct": 40.0, "reset": 6_400 }), Value::Null));
    }

    #[test]
    fn claude_da_npm() {
        let d = tmp("npm à b");
        let npm = "@ECHO off\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n\"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\"   %*\r\n";
        let root = d.join("node_modules").join("@anthropic-ai").join("claude-code");
        assert_eq!(npm_root_in(npm, &d), Some(root.clone()));
        // npm di prima (cli.js) e pnpm
        assert_eq!(npm_root_in("\"%_prog%\"  \"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\cli.js\" %*", &d), Some(root.clone()));
        assert_eq!(npm_root_in("@\"%~dp0\\global\\5\\..\\5\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\" %*", &d), Some(d.join("global\\5\\node_modules\\@anthropic-ai\\claude-code")));
        assert_eq!(npm_root_in("\"%~dp0\\altro.exe\" %*", &d), None);
        let yarn = d.join("y").join("node_modules");
        fs::create_dir_all(yarn.join(".bin")).unwrap();
        fs::write(yarn.join(".bin").join("claude.cmd"), "@\"%~dp0\\..\\@anthropic-ai\\claude-code\\bin\\claude.exe\"   %*").unwrap();
        assert_eq!(npm_root_in("@\"%~dp0\\..\\y\\node_modules\\.bin\\claude.cmd\"   %*", &d.join("bin")), Some(yarn.join("@anthropic-ai").join("claude-code")));
        let put = |p: PathBuf, b: &[u8]| {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, b).unwrap();
            p
        };
        assert_eq!(npm_exe(&root), None);
        // segnaposto di testo: non parte
        let bin = put(root.join("bin").join("claude.exe"), b"echo \"Error\"");
        assert_eq!(npm_exe(&root), None);
        let near = put(root.with_file_name("claude-code-win32-x64").join("claude.exe"), b"MZ..");
        assert_eq!(npm_exe(&root).map(|p| norm(&p.to_string_lossy())), Some(norm(&fs::canonicalize(&near).unwrap().to_string_lossy().replace(r"\\?\", ""))));
        let inner = put(root.join("node_modules").join("@anthropic-ai").join("claude-code-win32-x64").join("claude.exe"), b"MZ..");
        assert_eq!(npm_exe(&root), Some(inner));
        fs::write(&bin, b"MZ..").unwrap();
        assert_eq!(npm_exe(&root), Some(bin));
    }

    #[test]
    fn apri_crea_solo_la_cartella_di_partenza() {
        let base = base_from(&Value::Null);
        let gone = tmp("sparita").join("x");
        assert!(ready_dir(&gone, &Value::Null).is_err() && !gone.exists());
        assert!(ready_dir(&gone, &json!({ "workspace": gone })).is_err() && !gone.exists());
        assert!(ready_dir(gone.parent().unwrap(), &Value::Null).is_ok());
        assert!(base.is_absolute());
    }

    #[test]
    fn cartella_delle_trascrizioni_come_claude_code() {
        // nomi letti da claude.exe 2.1.354
        assert_eq!(dir_name("C:\\w\\è🚀x"), "C--w----x");
        assert_eq!(dir_name("C:\\a_b"), "C--a-b");
        let long = format!("C:\\Users\\Public\\cl-prova\\{}\\{}", "a".repeat(90), "b".repeat(90));
        let n = dir_name(&long);
        assert!(n.ends_with("-fkw6mm"), "{n}");
    }

    #[test]
    fn comandi_in_sottocartelle() {
        let dir = tmp("comandi");
        fs::create_dir_all(dir.join(".claude/commands/sub")).unwrap();
        fs::write(dir.join(".claude/commands/uno.md"), "x").unwrap();
        fs::write(dir.join(".claude/commands/sub/due.md"), "x").unwrap();
        let v = skills(Some(dir.to_string_lossy().to_string()));
        let has = |n: &str| v.iter().any(|s| s["name"] == n);
        assert!(has("uno") && has("sub:due") && !has("due"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn claude_exe_piu_nuovo() {
        let named = |p: &str| named_version(Path::new(p));
        assert_eq!(named("C:\\x\\claude-code\\2.1.358\\abc\\claude.exe"), Some([2, 1, 358]));
        assert_eq!(named("D:\\node\\22.13.0\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe"), None);
        let v = |l: &[(&str, Option<[u32; 3]>)]| newest(l.iter().map(|(p, n)| (PathBuf::from(p), *n)).collect()).unwrap();
        assert_eq!(v(&[("app", Some([2, 1, 70])), ("nativo", Some([2, 1, 354]))]), PathBuf::from("nativo"));
        assert_eq!(v(&[("app", Some([2, 1, 354])), ("nativo", Some([2, 1, 354]))]), PathBuf::from("app"));
        assert_eq!(v(&[("muto", None), ("nativo", Some([1, 0, 0]))]), PathBuf::from("nativo"));
        assert_eq!(v(&[("a", None), ("b", None)]), PathBuf::from("a"));
        assert_eq!((version_of("2.1.354"), version_of("2.1"), version_of("claude-code")), (Some([2, 1, 354]), None, None));
    }

    #[test]
    fn fla_collegato_a_mano_non_parte_due_volte() {
        let dir = tmp("fla mio").join("fla");
        fs::create_dir_all(dir.join("riga")).unwrap();
        fs::write(dir.join("hook.js"), "").unwrap();
        let hook = |c: &str, a: Value| json!({ "hooks": { "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": c, "args": a }] }] } });
        let js = dir.join("hook.js").display().to_string();
        assert_eq!(fla_wired(&[]), (false, false));
        assert_eq!(fla_wired(&[hook("C:/Program Files/nodejs/node.exe", json!([js]))]), (true, false));
        assert_eq!(fla_wired(&[hook(&format!("node \"{js}\""), Value::Null)]), (true, false));
        assert_eq!(fla_wired(&[hook("node", json!(["C:/non c'è/fla/hook.js"]))]), (false, false));
        let dirs = format!("C:\\altro;{}", dir.join("riga").display());
        assert_eq!(fla_wired(&[json!({ "env": { "CLAUDE_CODE_PLUGIN_DIRS": dirs } })]), (false, true));
        assert_eq!(fla_wired(&[json!({ "env": { "CLAUDE_CODE_PLUGIN_DIRS": "C:/non c'è/fla/riga" } })]), (false, false));
    }

    #[test]
    fn versione_minima() {
        assert!(at_least("2.1.354", [2, 1, 287]) && at_least("2.2.0", [2, 1, 287]) && at_least("2.1.287", [2, 1, 287]));
        assert!(!at_least("2.1.286", [2, 1, 287]) && !at_least("", [2, 1, 287]) && !at_least("2.1", [2, 1, 287]));
    }

    #[test]
    fn file_inclusi_scritti_e_aggiornati() {
        let f = tmp("inclusi").join("a").join("b.exe");
        place(&f, b"uno").unwrap();
        place(&f, b"due").unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"due");
        assert_eq!(fs::read_dir(f.parent().unwrap()).unwrap().count(), 1);
        assert!(STATO.starts_with(b"MZ"));
        assert!(FLA.iter().all(|(n, b)| !b.is_empty() && !n.contains("jobs")));
    }

    #[test]
    fn controllo_del_pc() {
        let opts = LaunchOpts { model: "opus".into(), screen: true, prompt: Some("ciao".into()), ..Default::default() };
        assert_eq!(settings_json(&opts, &json!({})), json!({ "permissions": { "allow": ["mcp__schermo"] } }));
        assert_eq!(settings_json(&LaunchOpts::default(), &json!({})), json!({}));
        // prende tutti i valori fino all'opzione dopo: non può essere l'ultima
        let a = claude_args(&opts, Some(Path::new("s.json")), Some(Path::new("m.json")));
        assert_eq!(a, ["--mcp-config", "m.json", "--model", "opus", "--settings", "s.json"]);
        let v = schermo_config(Path::new("C:\\x y\\claude-schermo-1.exe"));
        assert_eq!(v["mcpServers"]["schermo"]["command"], "C:\\x y\\claude-schermo-1.exe");
        assert!(SCHERMO.starts_with(b"MZ"));

        let no = |s: &[Value], m: Value, f: bool| schermo_blocked(s, &m, f).is_some();
        assert!(!no(&[], Value::Null, false));
        assert!(no(&[], Value::Null, true));
        assert!(no(&[], json!({ "disableSideloadFlags": true }), false));
        assert!(no(&[json!({ "deniedMcpServers": [{ "serverName": "schermo" }] })], Value::Null, false));
        assert!(!no(&[json!({ "deniedMcpServers": [{ "serverName": "altro" }] })], Value::Null, false));
        let mine = json!({ "allowedMcpServers": [{ "serverName": "schermo" }] });
        let theirs = json!({ "allowedMcpServers": [{ "serverName": "altro" }] });
        assert!(no(&[], theirs.clone(), false));
        assert!(!no(&[mine.clone()], theirs.clone(), false));
        assert!(no(&[mine.clone()], json!({ "allowedMcpServers": [], "allowManagedMcpServersOnly": true }), false));
        assert!(no(&[mine], json!({ "allowedMcpServers": [{ "serverCommand": ["npx"] }] }), false));
    }

    #[test]
    fn schermo_spento_da_mcp() {
        let s = json!({ "projects": { "C:/x/Uno": { "disabledMcpServers": ["altro", "schermo"] }, "C:/x/Due": { "disabledMcpServers": ["altro"] }, "C:/x/Tre": {} } });
        assert!(schermo_disabled(&s, "c:\\x\\uno\\"));
        assert!(!schermo_disabled(&s, "C:\\x\\Due") && !schermo_disabled(&s, "C:\\x\\Tre") && !schermo_disabled(&Value::Null, "C:\\x"));
    }
    #[test]
    fn regole_dell_amministratore() {
        let d = std::env::temp_dir().join(format!("regole-{}", std::process::id()));
        fs::create_dir_all(d.join("managed-settings.d")).unwrap();
        assert_eq!(managed_files(&d), Value::Null);
        fs::write(d.join("managed-settings.json"), r#"{"a":1,"l":["x"],"env":{"K":"1"}}"#).unwrap();
        for (f, t) in [("20.json", r#"{"a":3}"#), ("10.json", r#"{"a":2,"l":["x","y"],"env":{"J":"2"},"disableSideloadFlags":true}"#), (".no.json", r#"{"a":9}"#), ("no.txt", r#"{"a":9}"#)] {
            fs::write(d.join("managed-settings.d").join(f), t).unwrap();
        }
        let files = managed_files(&d);
        fs::remove_dir_all(&d).unwrap();
        assert_eq!(files, json!({ "a": 3, "l": ["x", "y"], "env": { "K": "1", "J": "2" }, "disableSideloadFlags": true }));
        assert!(no_plugins(&files));
        // vince la prima che dice qualcosa: una fonte con sole chiavi di servizio non conta
        let (pc, user) = (json!({ "a": 1 }), json!({ "a": 2, "b": 2 }));
        assert_eq!(policy(vec![pc.clone(), files.clone(), user.clone()]), pc);
        assert_eq!(policy(vec![json!({ "wslInheritsWindowsSettings": true }), Value::Null, user.clone()]), user);
        assert_eq!(policy(vec![Value::Null, json!({}), Value::Null]), Value::Null);
        assert_eq!(policy(vec![json!({ "a": 1, "managedSourcesBehavior": "merge" }), Value::Null, user])["b"], 2);
    }
    #[test]
    fn disinstallando_il_server_si_chiude() {
        let d = std::env::temp_dir().join(format!("fine schermo-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let exe = d.join("claude-schermo-1.exe");
        fs::write(&exe, SCHERMO).unwrap();
        let mut c = hidden_cmd(&exe.to_string_lossy()).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        // di un'altra cartella: non si tocca
        schermo_end(&d.join("altra"));
        assert!(c.try_wait().unwrap().is_none() && exe.is_file());
        schermo_end(&d);
        assert!(!exe.exists(), "l'exe è rimasto");
        assert!(c.wait().is_ok());
        let _ = fs::remove_dir_all(&d);
    }
    #[test]
    fn schermo_vecchi_si_tolgono() {
        let d = std::env::temp_dir().join(format!("schermo-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        for f in ["claude-schermo-1.exe", "claude-schermo-2.exe", "claude-stato.exe"] {
            fs::write(d.join(f), "x").unwrap();
        }
        schermo_clean(&d, &d.join("claude-schermo-2.exe"));
        assert!(!d.join("claude-schermo-1.exe").exists() && d.join("claude-schermo-2.exe").exists() && d.join("claude-stato.exe").exists());
        fs::remove_dir_all(&d).unwrap();
    }
}
