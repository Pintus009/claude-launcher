//! Barra di stato di Claude Code (`statusLine`), inclusa nel launcher: nessun Node, nessuna rete, nessun modello, zero token.
//!   claude-stato          legge da stdin il JSON di Claude Code e scrive una riga
//!   claude-stato hook     hook UserPromptSubmit: salva la modalità dei permessi, che la barra non riceve
//!   claude-stato --prova  dice solo che parte (lo usa il launcher)
//! Non deve mai rompere Claude Code: qualunque cosa succeda esce una riga e il codice è 0.
use serde_json::{json, Map, Value};
use std::ffi::OsStr;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const FLA_STALE: f64 = 60.0; // secondi tra due letture di FreeLLMAPI
const TAIL: u64 = 4 * 1024 * 1024; // quanto leggere al massimo della trascrizione in una volta
const WARN_AT: f64 = 70.0;
const CRIT_AT: f64 = 90.0;
const ALERTS: [f64; 3] = [80.0, 90.0, 95.0];
const WINDOWS: [(&str, &str); 2] = [("five_hour", "5h"), ("seven_day", "sett")];

// ---------- ambiente ----------
fn env(k: &str) -> Option<String> {
    std::env::var(k).ok()
}
/// Numero da una variabile; 0 se manca o non è un numero.
fn env_num(k: &str) -> f64 {
    env(k).and_then(|v| v.trim().parse::<f64>().ok()).filter(|n| n.is_finite()).unwrap_or(0.0)
}
fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
}
/// Cartella dell'exe: <dati>/bin.
fn bin() -> PathBuf {
    std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_default()
}
/// In comune con fla (modalità, quota, stato di FreeLLMAPI) e con il launcher (quota).
fn cache() -> PathBuf {
    std::env::var_os("STATUS_CACHE").map(PathBuf::from).unwrap_or_else(|| bin().join("..").join("statusline").join("cache"))
}
fn tmp() -> PathBuf {
    std::env::var_os("STATUS_TMP").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("claude-launcher"))
}
fn full(p: &Path) -> String {
    let s = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_lowercase();
    if s.len() > 3 { s.trim_end_matches('\\').to_string() } else { s }
}
/// Cartella dell'account (CLAUDE_CONFIG_DIR): il launcher la ritrova in `dir` dentro usage*.json.
fn account() -> String {
    full(&std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home().join(".claude")))
}
/// Quote e avvisi separati per account: il predefinito non ha suffisso.
fn suffix(dir: &str) -> String {
    if dir == full(&home().join(".claude")) { String::new() } else { format!("-{}", &sha1_smol::Sha1::from(dir).digest().to_string()[..8]) }
}

/// Di chi sono le quote: impronta dell'accesso salvato da Claude Code (.claude.json), mai l'accesso stesso. Uscendo ed entrando con
/// un altro account la cartella resta quella. "" = nessun accesso; None = non si legge, e allora non si decide niente.
/// La stessa impronta la calcola il launcher (who_in in lib.rs).
fn who() -> Option<String> {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(home);
    let a = &read_json(&dir.join(".claude.json"))?["oauthAccount"];
    let Some(id) = a["accountUuid"].as_str() else { return Some(String::new()) };
    Some(format!("{:016x}", fnv1a_64(&format!("{id}/{}", a["organizationUuid"].as_str().unwrap_or("")))))
}
fn fnv1a_64(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

// ---------- file ----------
fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(p).ok()?).ok().filter(|v: &Value| !v.is_null())
}
/// Scrittura atomica: chi legge non vede mai un file a metà. Se non riesce, si riprova al prossimo giro.
fn write_json(p: &Path, v: &Value) -> bool {
    let Some(dir) = p.parent() else { return false };
    let _ = fs::create_dir_all(dir);
    let t = dir.join(format!("{}.{}.tmp", p.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    let ok = fs::write(&t, v.to_string()).and_then(|_| fs::rename(&t, p)).is_ok();
    if !ok {
        let _ = fs::remove_file(&t);
    }
    ok
}
fn mtime(p: &Path) -> Option<f64> {
    fs::metadata(p).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs_f64())
}

// ---------- numeri e date ----------
/// I numeri interi si scrivono senza virgola, come sempre in usage.json.
fn n(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 9e15 { json!(v as i64) } else { json!(v) }
}
fn opt(v: Option<f64>) -> Value {
    v.map(n).unwrap_or(Value::Null)
}
fn round(v: f64) -> i64 {
    (v + 0.5).floor() as i64
}
/// "2026-12-24T10:00:00.5Z" o con fuso "+01:00" -> secondi.
fn parse_iso(s: &str) -> Option<f64> {
    let part = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, m, d, h, mi, sec) = (part(0, 4)?, part(5, 7)?, part(8, 10)?, part(11, 13)?, part(14, 16)?, part(17, 19)?);
    let rest = s.get(19..)?;
    let digits = rest.strip_prefix('.').map(|r| r.bytes().take_while(u8::is_ascii_digit).count() + 1).unwrap_or(0);
    let frac = if digits > 1 { format!("0{}", &rest[..digits]).parse::<f64>().ok()? } else { 0.0 };
    let zone = &rest[digits..];
    let shift = match zone.as_bytes().first() {
        Some(c @ (b'+' | b'-')) => {
            let t = zone.get(1..3)?.parse::<i64>().ok()? * 3600 + zone.get(zone.len().checked_sub(2)?..)?.parse::<i64>().ok()? * 60;
            if *c == b'+' { t } else { -t }
        }
        _ => 0,
    };
    // giorni dal 1970 (calendario gregoriano)
    let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let (era, yoe) = (yy.div_euclid(400), yy.rem_euclid(400));
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * mm + 2) / 5 + d - 1 - 719468;
    Some((days * 86400 + h * 3600 + mi * 60 + sec - shift) as f64 + frac)
}
fn parse_reset(v: &Value) -> Option<f64> {
    match v {
        Value::Number(x) => x.as_f64().map(|x| if x > 1e11 { x / 1000.0 } else { x }),
        Value::String(s) => parse_iso(s),
        _ => None,
    }
}
/// 42m, 4h26, 2g11h
fn left(s: f64) -> String {
    let m = (s / 60.0).floor().max(0.0) as i64;
    match m {
        0..=59 => format!("{m}m"),
        60..=1439 => format!("{}h{:02}", m / 60, m % 60),
        _ => format!("{}g{}h", m / 1440, m % 1440 / 60),
    }
}

// ---------- colori ----------
type Color = (u8, u8, u8, u8); // truecolor, poi il ripiego a 16 colori
/// Arancio di Claude: il salmone di prima si confondeva con CRIT.
const ACCENT: Color = (0xe8, 0x8a, 0x5f, 33);
const OK: Color = (0x6c, 0xcb, 0x5f, 32);
const WARN: Color = (0xfc, 0xe1, 0x00, 33);
const CRIT: Color = (0xff, 0x99, 0xa4, 31);
const DIM: Color = (0x96, 0x96, 0x96, 90);
const TEXT: Color = (0xff, 0xff, 0xff, 37);
fn level(p: f64) -> Color {
    if p >= CRIT_AT { CRIT } else if p >= WARN_AT { WARN } else { OK }
}
/// Sforzo e permessi con i nomi del launcher (EFFORTS e PERMS in lib/options.ts); uno sconosciuto resta com'è.
fn name(v: &str) -> &str {
    match v {
        "low" => "basso",
        "medium" => "medio",
        "high" => "alto",
        "xhigh" => "molto alto",
        "max" => "massimo",
        "default" => "chiedi sempre",
        "acceptEdits" => "accetta modifiche",
        "auto" => "automatico",
        "plan" => "pianifica",
        "bypassPermissions" => "bypass",
        _ => v,
    }
}
struct Paint(bool);
impl Paint {
    fn new() -> Paint {
        // le console di Windows 10 e 11 hanno tutti i colori, anche quando nessuna variabile lo dice: la barra è uguale ovunque
        Paint(cfg!(windows) || matches!(env("COLORTERM").as_deref(), Some("truecolor" | "24bit")))
    }
    fn on(&self, (r, g, b, basic): Color, text: &str) -> String {
        if self.0 { format!("\x1b[38;2;{r};{g};{b}m{text}\x1b[0m") } else { format!("\x1b[{basic}m{text}\x1b[0m") }
    }
}
/// Caratteri visibili, senza le sequenze di colore.
fn width(s: &str) -> usize {
    let (mut w, mut esc) = (0, false);
    for c in s.chars() {
        match (esc, c) {
            (false, '\x1b') => esc = true,
            (true, 'm') => esc = false,
            (true, _) => {}
            _ => w += 1,
        }
    }
    w
}

// ---------- processi staccati ----------
/// Un figlio che eredita la nostra uscita la tiene aperta: Claude Code aspetterebbe lui invece della riga.
#[cfg(windows)]
fn keep_handles_private() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(which: u32) -> *mut std::ffi::c_void;
        fn SetHandleInformation(h: *mut std::ffi::c_void, mask: u32, flags: u32) -> i32;
    }
    for which in [-10i32, -11, -12] {
        // SAFETY: handle del processo; se è nullo o non valido la chiamata fallisce e basta.
        unsafe { SetHandleInformation(GetStdHandle(which as u32), 1, 0) };
    }
}
fn detached<S: AsRef<OsStr>>(cmd: &str, args: &[S], vars: &[(&str, &str)]) {
    let mut c = Command::new(cmd);
    c.args(args).envs(vars.iter().copied()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        keep_handles_private();
        c.creation_flags(0x0800_0000 | 0x0000_0200); // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
    }
    let _ = c.spawn();
}
const TOAST_PS: &str = "[Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]>$null;\
$m=[Windows.UI.Notifications.ToastNotificationManager];\
$t=$m::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02);\
$x=$t.GetElementsByTagName('text');\
$x.Item(0).AppendChild($t.CreateTextNode($env:STATUS_T))>$null;\
$x.Item(1).AppendChild($t.CreateTextNode($env:STATUS_B))>$null;\
$m::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe').Show([Windows.UI.Notifications.ToastNotification]::new($t))";
fn toast(title: &str, body: &str) {
    // Il testo passa via env, mai interpolato nello script. STATUS_TOAST_LOG: solo per i test.
    if let Some(log) = std::env::var_os("STATUS_TOAST_LOG") {
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(log) {
            let _ = writeln!(f, "{title}");
        }
        return;
    }
    detached("powershell", &["-NoProfile", "-NonInteractive", "-Command", TOAST_PS], &[("STATUS_T", title), ("STATUS_B", body)]);
}

// ---------- limiti del piano ----------
#[derive(Clone, Copy)]
struct Win {
    pct: f64,
    reset: Option<f64>,
    age: f64,
}
type Wins = [Option<Win>; 2];

fn official(p: &Value) -> Wins {
    WINDOWS.map(|(key, _)| {
        let w = &p["rate_limits"][key];
        Some(Win { pct: w["used_percentage"].as_f64()?, reset: parse_reset(&w["resets_at"]), age: 0.0 })
    })
}
/// Cosa si sa della sessione. fresh: il server le ha appena risposto (il tempo API cresce solo con una risposta: se è fermo sta
/// rimandando quote vecchie); None se Claude Code non lo passa. same: le sue quote sono dell'accesso di adesso, non di quello di
/// prima. mark: da scrivere dopo aver salvato le quote, perché Claude Code può interrompere la barra a metà.
struct Reading {
    fresh: Option<bool>,
    same: bool,
    mark: Option<(PathBuf, Value)>,
}
fn reading(p: &Value, sid: &str, who: Option<&str>) -> Reading {
    let Some(ms) = p["cost"]["total_api_duration_ms"].as_f64().filter(|_| !sid.is_empty()) else { return Reading { fresh: None, same: true, mark: None } };
    let file = tmp().join(format!("api-{sid}.json"));
    let old = read_json(&file).unwrap_or(Value::Null);
    let fresh = old["ms"].as_f64().is_some_and(|s| ms > s);
    let same = fresh || who.is_none_or(|w| old["who"].as_str().is_none_or(|x| x == w));
    let mark = (old["ms"].as_f64() != Some(ms) || old["who"].is_null() && who.is_some()).then(|| (file, json!({ "ms": n(ms), "who": who })));
    Reading { fresh: Some(fresh), same, mark }
}
/// Di quanti secondi l'orologio di Windows è avanti, misurati dal launcher (orologio.rs): le quote finiscono a un'ora del server.
/// Vale finché l'orologio non viene spostato, cioè finché l'ora di accensione del PC (adesso meno da quanto è acceso) è la stessa.
fn ahead(now: f64, file: &Path) -> f64 {
    let Some(v) = read_json(file) else { return 0.0 };
    // STATUS_UPTIME: solo per i test
    let up = Some(env_num("STATUS_UPTIME")).filter(|t| *t > 0.0).unwrap_or_else(|| unsafe { GetTickCount64() } as f64 / 1000.0);
    v["ahead"].as_f64().filter(|_| v["boot"].as_f64().is_some_and(|b| (now - up - b).abs() < 60.0)).unwrap_or(0.0)
}
#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount64() -> u64;
}
fn object(v: Option<Value>) -> Map<String, Value> {
    match v {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}
/// `now`: l'ora di Windows; `srv`: quella del server.
#[allow(clippy::too_many_arguments)]
fn save_snapshot(p: &Value, wins: &mut Wins, now: f64, srv: f64, r: &Reading, who: Option<&str>, dir: &str, file: &Path) -> (Map<String, Value>, bool) {
    let mut snap = object(read_json(file));
    let fresh = r.fresh;
    // Cambiato l'accesso, le quote di prima sono di un altro: né quelle salvate né quelle che rimanda una sessione ferma
    if let Some(w) = who {
        if snap.get("who").and_then(Value::as_str).is_some_and(|old| old != w) {
            for k in ["rate_limits", "rl_at", "no_limits", "faults"] {
                snap.shift_remove(k);
            }
        }
        snap.insert("who".into(), json!(w));
    }
    if !r.same {
        *wins = [None; 2];
    }
    // Claude ha appena risposto ma le quote non ci sono: le passa solo con Pro, Max e Ultra. Lo dice il launcher.
    if official(p).iter().any(Option::is_some) {
        snap.shift_remove("no_limits");
    } else if fresh == Some(true) {
        snap.insert("no_limits".into(), json!(true));
    }
    let mut limits = object(snap.get("rate_limits").cloned());
    let (mut any, mut read) = (false, false);
    for (i, (key, _)) in WINDOWS.iter().enumerate() {
        let Some(mut w) = wins[i] else { continue };
        let prev = limits.get(*key).cloned().unwrap_or(Value::Null);
        // Una sessione ferma rimanda la finestra di prima: scaduta o più vecchia di quella salvata non conta.
        if let Some(r) = w.reset {
            if r <= srv || (fresh != Some(true) && prev["resets_at"].as_f64().is_some_and(|q| r < q)) {
                wins[i] = None;
                continue;
            }
        }
        // Un reset chiesto dall'utente abbassa l'uso senza cambiare la scadenza: nella stessa finestra vale l'ultima risposta
        // del server, anche più bassa. Se non si sa quanto è recente (fresh None) vale il valore più alto.
        if prev.get("resets_at").is_some_and(|q| q.as_f64() == w.reset) && fresh != Some(true) {
            if let Some(q) = prev["used_percentage"].as_f64() {
                w.pct = if fresh.is_none() { q.max(w.pct) } else { q };
            }
        }
        // una sessione ferma ripete la barra ogni 30 secondi con lo stesso dato: non è una lettura nuova
        read |= fresh != Some(false) || prev.is_null() || prev["resets_at"].as_f64() != w.reset;
        limits.insert(key.to_string(), json!({ "used_percentage": n(w.pct), "resets_at": opt(w.reset) }));
        wins[i] = Some(w);
        any = true;
    }
    if any {
        snap.insert("rate_limits".into(), Value::Object(limits));
        if read || !snap.contains_key("rl_at") {
            snap.insert("rl_at".into(), n(now));
        }
    }
    for (k, v) in [
        ("dir", json!(dir)),
        ("at", n(now)),
        ("session_id", p["session_id"].clone()),
        ("model", p["model"]["display_name"].clone()),
        ("effort", p["effort"]["level"].clone()),
        ("context_pct", p["context_window"]["used_percentage"].clone()),
        ("cost", p["cost"]["total_cost_usd"].clone()),
    ] {
        snap.insert(k.into(), v);
    }
    let saved = write_json(file, &Value::Object(snap.clone()));
    (snap, saved)
}
fn current(snap: &Map<String, Value>, now: f64, srv: f64) -> Wins {
    let at = snap.get("rl_at").and_then(Value::as_f64).unwrap_or(now);
    WINDOWS.map(|(key, _)| {
        let w = snap.get("rate_limits")?.get(key)?;
        let reset = w["resets_at"].as_f64();
        reset.is_none_or(|r| r > srv).then_some(Win { pct: w["used_percentage"].as_f64()?, reset, age: now - at })
    })
}
fn check_alerts(wins: &Wins, srv: f64, file: &Path) {
    let mut state = object(read_json(file));
    let mut changed = false;
    for (i, (key, label)) in WINDOWS.iter().enumerate() {
        let Some(w) = wins[i] else { continue };
        let old = state.get(*key).cloned().unwrap_or(Value::Null);
        let mut sent: Vec<f64> = old["sent"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
        if !old.get("reset").is_some_and(|r| r.as_f64() == w.reset) {
            sent.clear();
            changed = true;
        }
        // Dopo un reset nella stessa finestra gli avvisi ripartono; 10 punti di margine per le letture che oscillano.
        let before = sent.len();
        sent.retain(|t| *t < w.pct + 10.0);
        changed |= sent.len() < before;
        if let Some(top) = ALERTS.into_iter().rfind(|t| w.pct >= *t && !sent.contains(t)) {
            sent = ALERTS.into_iter().filter(|t| *t <= top || sent.contains(t)).collect();
            changed = true;
            let end = w.reset.map(|r| format!(", si azzera tra {}", left(r - srv))).unwrap_or_default();
            let span = if i == 0 { "nelle 5 ore" } else { "nella settimana" };
            toast(&format!("Claude {label}: {top}%"), &format!("Quota usata: {}% {span}{end}.", round(w.pct)));
        }
        state.insert(key.to_string(), json!({ "reset": opt(w.reset), "sent": sent.into_iter().map(n).collect::<Vec<_>>() }));
    }
    if changed {
        write_json(file, &Value::Object(state));
    }
}

// ---------- fla ----------
/// flapoll.py, se fla è installato (dal launcher, o nei sorgenti) e c'è FreeLLMAPI. Senza, la voce FLA non esiste.
fn poller() -> Option<PathBuf> {
    let db = std::env::var_os("FREELLM_DB").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("FreeLLMAPI").join("freeapi.db"));
    if !db.is_file() {
        return None;
    }
    match std::env::var_os("STATUS_FLAPOLL") {
        Some(f) => Some(PathBuf::from(f)).filter(|f| f.is_file()),
        None => [bin().join("fla"), bin().join("..").join("fla")].into_iter().map(|d| d.join("flapoll.py")).find(|f| f.is_file()),
    }
}
fn spawn_poller(script: &Path, now: f64) {
    if std::env::var_os("STATUS_NO_POLL").is_some() {
        return;
    }
    let (dir, lock) = (cache(), cache().join("fla.lock"));
    if mtime(&lock).is_some_and(|t| now - t < FLA_STALE) {
        return;
    }
    if fs::create_dir_all(&dir).and_then(|_| fs::write(&lock, "")).is_err() {
        return;
    }
    // pyw, non py: senza console propria, py.exe ne farebbe aprire una visibile a python.exe
    detached("pyw", &["-3".as_ref(), "-S".as_ref(), "-E".as_ref(), script.as_os_str(), dir.as_os_str()], &[]);
}

// ---------- cose che Claude Code non dice ----------
/// "Ultracode on" / "Ultracode off" all'inizio del testo di un comando.
fn said(text: &str) -> Option<bool> {
    let r = text.strip_prefix("<local-command-stdout>Ultracode ")?;
    let (on, rest) = r.strip_prefix("on").map(|x| (true, x)).or_else(|| r.strip_prefix("off").map(|x| (false, x)))?;
    (!rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')).then_some(on)
}
/// Claude Code non passa lo stato di ultracode: vale la scelta del launcher, poi l'ultimo cambio scritto nella
/// trascrizione dopo l'avvio (/effort ultracode on|off). Legge solo la parte nuova del file.
/// Senza l'ora di avvio (fuori dal launcher) i cambi vecchi non si distinguono: non mostra nulla.
fn ultracode(p: &Value, sid: &str) -> bool {
    let start = env_num("CLAUDE_LAUNCHER_START");
    if start == 0.0 || sid.is_empty() {
        return false;
    }
    // /clear cambia sessione ma non lo stato: la nuova parte dall'ultimo valore di questo avvio
    let shared = tmp().join(format!("ultra-start-{start}.json"));
    let init = read_json(&shared).and_then(|v| v["on"].as_bool()).unwrap_or_else(|| env("CLAUDE_LAUNCHER_ULTRACODE").as_deref() == Some("1"));
    let Some(path) = p["transcript_path"].as_str() else { return init };
    let Ok(mut f) = fs::File::open(path) else { return init };
    let Ok(size) = f.metadata().map(|m| m.len()) else { return init };
    let file = tmp().join(format!("ultra-{sid}.json"));
    let old = read_json(&file).filter(|s| s["start"].as_f64() == Some(start));
    let old = old.and_then(|s| Some((s["on"].as_bool()?, s["pos"].as_u64()?))).filter(|(_, pos)| *pos <= size);
    let (mut on, mut pos) = old.unwrap_or((init, size.saturating_sub(TAIL)));
    if size > pos {
        let mut buf = Vec::new();
        if f.seek(SeekFrom::Start(pos)).is_err() || f.take(TAIL).read_to_end(&mut buf).is_err() {
            return on;
        }
        let end = buf.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1); // solo righe complete
        for line in String::from_utf8_lossy(&buf[..end]).lines() {
            if !line.contains("\"ultra_effort_") && !line.contains("<local-command-stdout>Ultracode o") {
                continue;
            }
            let Ok(d) = serde_json::from_str::<Value>(line) else { continue };
            if d["isSidechain"] == json!(true) || d["timestamp"].as_str().and_then(parse_iso).is_some_and(|t| t < start) {
                continue;
            }
            let text = if d["message"]["content"].is_null() { &d["content"] } else { &d["message"]["content"] };
            if let Some(v) = text.as_str().and_then(said) {
                on = v;
            } else {
                match d["attachment"]["type"].as_str() {
                    Some("ultra_effort_enter") => on = true,
                    Some("ultra_effort_exit") => on = false,
                    _ => {}
                }
            }
        }
        // riga più lunga del blocco: la salta, altrimenti resterebbe fermo lì
        pos += if end > 0 { end as u64 } else if buf.len() as u64 == TAIL { TAIL } else { 0 };
        write_json(&file, &json!({ "start": n(start), "on": on, "pos": pos }));
        if on != init {
            write_json(&shared, &json!({ "on": on }));
        }
    }
    on
}
/// Modello chiesto dal launcher e non ottenuto, contato in `faults`: { "model:fable": { n, at, version } }. Si guarda una volta
/// per avvio, alla prima riga: dopo può averlo cambiato l'utente. Il launcher nasconde la voce dopo due volte di fila
/// (hidden_modes in lib.rs). Sforzo e permessi no: li può decidere un progetto, o l'utente prima del primo messaggio.
fn check_asked(p: &Value, snap: &mut Map<String, Value>, now: f64) -> bool {
    let (start, asked) = (env_num("CLAUDE_LAUNCHER_START"), env("CLAUDE_LAUNCHER_ASK").unwrap_or_default());
    let (Some(version), Some(got)) = (p["version"].as_str(), p["model"]["id"].as_str()) else { return false };
    if start == 0.0 || !["fable", "opus", "sonnet", "haiku"].contains(&asked.as_str()) {
        return false;
    }
    let file = tmp().join(format!("ask-{start}.json"));
    if read_json(&file).is_some() {
        return false;
    }
    write_json(&file, &json!({ "model": got }));
    let mut faults = object(snap.get("faults").cloned());
    let key = format!("model:{asked}");
    if got.contains(&asked) {
        faults.shift_remove(&key);
    } else {
        let old = faults.get(&key).filter(|o| o["version"] == json!(version)).and_then(|o| o["n"].as_i64()).unwrap_or(0);
        faults.insert(key, json!({ "n": old + 1, "at": n(now), "version": version }));
    }
    snap.insert("faults".into(), Value::Object(faults));
    true
}
/// Id di sessione utilizzabile come nome di file.
fn session(p: &Value) -> String {
    p["session_id"].as_str().filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')).unwrap_or("").to_string()
}

// ---------- riga ----------
fn line(raw: &[u8], now: f64) -> String {
    let p = serde_json::from_slice::<Value>(raw).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
    let sid = session(&p);
    let dir = account();
    let (usage, alerts) = (cache().join(format!("usage{}.json", suffix(&dir))), cache().join(format!("alerts{}.json", suffix(&dir))));
    let mut wins = official(&p);
    let who = who();
    let r = reading(&p, &sid, who.as_deref());
    let srv = now - ahead(now, &cache().join("clock.json"));
    let (mut snap, saved) = save_snapshot(&p, &mut wins, now, srv, &r, who.as_deref(), &dir, &usage);
    if let Some((file, mark)) = r.mark.filter(|_| saved) {
        write_json(&file, &mark);
    }
    check_alerts(&wins, srv, &alerts);
    if check_asked(&p, &mut snap, now) {
        write_json(&usage, &Value::Object(snap.clone()));
    }

    // riprendendo una sessione il file può essere di un avvio precedente: vale solo se è di questo. Fuori dal launcher l'ora di
    // avvio si ricava da quanto la sessione è aperta
    let start = Some(env_num("CLAUDE_LAUNCHER_START")).filter(|t| *t > 0.0)
        .or_else(|| p["cost"]["total_duration_ms"].as_f64().map(|t| now - t / 1000.0 - 5.0)).unwrap_or(0.0);
    let saved = cache().join("mode").join(&sid);
    let mode = Some(saved).filter(|f| !sid.is_empty() && mtime(f).is_some_and(|t| t >= start))
        .and_then(|f| fs::read_to_string(f).ok())
        // scritta in una sessione del launcher poi ripresa a mano: dice il suo avvio, e non è questo
        .filter(|s| s.lines().nth(1).is_none_or(|t| t == env("CLAUDE_LAUNCHER_START").unwrap_or_default()))
        .and_then(|s| s.lines().next().map(|m| m.trim().to_string())).filter(|s| !s.is_empty())
        .or_else(|| env("CLAUDE_LAUNCHER_MODE").filter(|s| !s.is_empty()));

    let c = Paint::new();
    let mut head = vec![format!("\x1b[1m{}", c.on(ACCENT, p["model"]["display_name"].as_str().unwrap_or("Claude")))];
    if let Some(e) = p["effort"]["level"].as_str() {
        head.push(c.on(TEXT, name(e)));
    }
    if ultracode(&p, &sid) {
        head.push(c.on(ACCENT, "ultracode"));
    }
    if p["fast_mode"] == json!(true) {
        head.push(c.on(WARN, "fast"));
    }
    if let Some(m) = &mode {
        head.push(c.on(TEXT, name(m)));
    }

    let wins = current(&snap, now, srv);
    let poll = poller();
    let fla = poll.as_ref().and_then(|_| read_json(&cache().join("fla.json")));
    if let Some(script) = &poll {
        if fla.as_ref().is_none_or(|f| now - f["at"].as_f64().unwrap_or(0.0) > FLA_STALE) {
            spawn_poller(script, now);
        }
    }

    // cut: quanti pezzi togliere se la finestra è stretta (costo, poi timer settimanale, poi timer 5h)
    let build = |cut: usize| {
        let mut parts = vec![head.join(&c.on(DIM, " · "))];
        if let Some(x) = p["context_window"]["used_percentage"].as_f64() {
            let full = round(x / 100.0 * 5.0).clamp(0, 5) as usize;
            parts.push(format!("{} {}{} {}", c.on(DIM, "ctx"), c.on(level(x), &"▰".repeat(full)), c.on(DIM, &"▱".repeat(5 - full)), c.on(level(x), &format!("{}%", round(x)))));
        }
        for (i, (_, label)) in WINDOWS.iter().enumerate() {
            let Some(w) = wins[i] else {
                parts.push(c.on(DIM, &format!("{label} –")));
                continue;
            };
            let mut t = c.on(level(w.pct), &format!("{label} {}%", round(w.pct)));
            if let Some(r) = w.reset.filter(|_| cut < 3 - i) {
                t += &c.on(DIM, &format!(" ↻{}", left(r - srv)));
            }
            parts.push(t);
        }
        // una volta sola: le due quote arrivano insieme
        if let Some(w) = wins.iter().flatten().next().filter(|w| w.age > 300.0) {
            *parts.last_mut().unwrap() += &c.on(DIM, &format!(" ({} fa)", left(w.age)));
        }
        if let Some(x) = p["cost"]["total_cost_usd"].as_f64().filter(|_| cut < 1) {
            parts.push(c.on(DIM, &format!("${x:.2}")));
        }
        if let Some(f) = &fla {
            let (a, t) = (f["active"].as_i64().unwrap_or(0), f["total"].as_i64().unwrap_or(0));
            let up = f["up"] == json!(true);
            let color = if !up { DIM } else if t > 0 && a * 2 >= t { OK } else if a > 0 { WARN } else { CRIT };
            parts.push(c.on(color, &if up { format!("FLA {a}/{t}") } else { "FLA spento".into() }));
        }
        parts.join(&c.on(DIM, " │ "))
    };
    let columns = env_num("COLUMNS");
    let max = if columns > 0.0 { columns - 4.0 } else { f64::INFINITY }; // Claude Code tiene 4 colonne per i margini
    (0..=3).map(build).find(|s| width(s) as f64 <= max).unwrap_or_else(|| build(3))
}

fn hook(raw: &[u8]) {
    let Ok(p) = serde_json::from_slice::<Value>(raw) else { return };
    let sid = session(&p);
    if let Some(mode) = p["permission_mode"].as_str().filter(|m| !m.is_empty() && !sid.is_empty()) {
        let dir = cache().join("mode");
        let _ = fs::create_dir_all(&dir).and_then(|_| fs::write(dir.join(sid), match env("CLAUDE_LAUNCHER_START") {
            Some(t) => format!("{mode}\n{t}"),
            None => mode.to_string(),
        }));
    }
}

fn main() {
    std::panic::set_hook(Box::new(|_| {}));
    let arg = std::env::args().nth(1).unwrap_or_default();
    if arg == "--prova" {
        println!("claude-stato {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let out = std::panic::catch_unwind(|| {
        let mut raw = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut raw);
        if arg == "hook" {
            hook(&raw);
            return None;
        }
        // STATUS_NOW: solo per i test
        let now = Some(env_num("STATUS_NOW")).filter(|t| *t > 0.0).unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()));
        Some(line(&raw, now))
    })
    .unwrap_or_else(|_| (arg != "hook").then(|| "Claude Launcher".to_string()));
    if let Some(s) = out {
        let mut o = std::io::stdout().lock();
        let _ = o.write_all(s.as_bytes()).and_then(|_| o.write_all(b"\n")).and_then(|_| o.flush());
    }
}
