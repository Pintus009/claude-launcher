// Aggiornamenti: una volta al giorno chiede a GitHub se c'è una versione nuova, scarica il setup firmato e lo installa all'apertura.
// Tutto qui, senza la pagina: anche una versione con la pagina rotta deve poter ricevere quella corretta. Non usa mai il modello.
use super::*;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use tauri::{AppHandle, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_updater::{Update, Updater, UpdaterExt};

const HOUR: u64 = 3600 * 1000;
const DAY: u64 = 24 * HOUR;
/// Senza un controllo riuscito da così tanto, in Impostazioni compare l'avviso.
const LATE: u64 = 14 * DAY;
/// Installazioni non riuscite della stessa versione, poi ci pensa l'utente.
const MAX_ATTEMPTS: u32 = 2;
const PAGE: &str = "https://github.com/Pintus009/claude-launcher/releases/latest";
const SPLASH: &str = "aggiorno";

// ---------- stato ----------
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
struct Attempt {
    version: String,
    count: u32,
    at: u64,
    told: bool,
}
/// <dati>/aggiornamenti.json. Date in ms.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
struct State {
    /// primo avvio di un launcher che si aggiorna da solo
    first: u64,
    /// ultimo controllo riuscito
    checked: u64,
    /// ultimo controllo o scaricamento provato, e com'è andato
    tried: u64,
    error: Option<String>,
    /// versione avviata l'ultima volta, e ultima versione di cui la pagina si è vista davvero
    started: String,
    opened: String,
    attempt: Option<Attempt>,
}
fn state_file() -> PathBuf {
    here().join("aggiornamenti.json")
}
fn load() -> State {
    read_json(&state_file()).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}
fn edit(f: impl FnOnce(&mut State)) -> Result<State, String> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = load();
    f(&mut s);
    write_atomic(&state_file(), serde_json::to_string_pretty(&s).map_err(|e| e.to_string())?.as_bytes())?;
    Ok(s)
}
fn now() -> u64 {
    ms(SystemTime::now())
}
/// Tempo passato da `t`. Una data futura (orologio spostato) vale come lontanissima, altrimenti fermerebbe i controlli.
fn since(now: u64, t: u64) -> u64 {
    now.checked_sub(t).unwrap_or(u64::MAX)
}
/// Va controllato adesso? Dopo un errore si riprova dopo un'ora. `broken`: questa versione non si è mai vista aprire, la correzione è urgente.
fn due(s: &State, now: u64, broken: bool) -> bool {
    if s.error.is_some() {
        return since(now, s.tried) >= HOUR;
    }
    broken || since(now, s.checked) >= DAY
}
/// Si può installare da sola? Al massimo due volte, a un'ora di distanza: un setup bloccato chiuderebbe il launcher a ogni apertura.
fn may_install(s: &State, version: &str, now: u64) -> bool {
    match &s.attempt {
        Some(a) if a.version == version => a.count < MAX_ATTEMPTS && since(now, a.at) >= HOUR,
        _ => true,
    }
}
/// Si aggiorna solo la copia messa dal setup: accanto c'è il suo disinstallatore. Mai quella dentro i sorgenti.
fn installed(exe: &Path, dev: bool) -> bool {
    !dev && exe.with_file_name("uninstall.exe").is_file()
}
fn enabled() -> bool {
    std::env::current_exe().is_ok_and(|e| installed(&e, dev_dir().is_some()))
}

// ---------- setup già scaricato ----------
fn cache_dir() -> PathBuf {
    here().join("aggiornamento")
}
struct Cached {
    version: String,
    raw: Value,
    setup: Vec<u8>,
}
fn cached_in(dir: &Path) -> Option<Cached> {
    let raw = read_json(&dir.join("latest.json"))?;
    let version = raw["version"].as_str()?.trim_start_matches('v').to_string();
    Some(Cached { version, raw, setup: fs::read(dir.join("setup.exe")).ok()? })
}
fn keep_in(dir: &Path, raw: &Value, setup: &[u8]) -> Result<(), String> {
    // il JSON per ultimo: senza, il setup non conta
    let _ = fs::remove_file(dir.join("latest.json"));
    place(&dir.join("setup.exe"), setup)?;
    place(&dir.join("latest.json"), raw.to_string().as_bytes())
}
/// Toglie il setup scaricato; la copia dei dati resta.
fn clear_in(dir: &Path) {
    for f in ["latest.json", "setup.exe"] {
        let _ = fs::remove_file(dir.join(f));
    }
}
/// Copia dei dati prima di installare: solo l'ultima.
fn backup(from: &Path, dir: &Path) {
    let to = dir.join("dati");
    let _ = fs::create_dir_all(&to);
    for f in ["projects.json", "launcher-ui.json"] {
        let _ = fs::copy(from.join(f), to.join(f));
    }
}
/// Il plugin lascia in %TEMP% una cartella con il setup a ogni aggiornamento.
fn leftover(name: &str) -> bool {
    name.starts_with("Claude Launcher-") && name.contains("-updater-")
}
fn clean_temp(dir: &Path) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if leftover(&e.file_name().to_string_lossy()) && e.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

// ---------- rete e installazione ----------
/// Un controllo o uno scaricamento alla volta.
static BUSY: Mutex<()> = Mutex::new(());
fn busy() -> std::sync::MutexGuard<'static, ()> {
    BUSY.lock().unwrap_or_else(|e| e.into_inner())
}
fn updater(app: &AppHandle, timeout: Duration) -> Result<Updater, String> {
    // il setup deve andare nella cartella di questo exe, non in quella ricordata dal registro. /D= va per ultimo e senza virgolette
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut dir = std::ffi::OsString::from("/D=");
    dir.push(exe.parent().ok_or("percorso non valido")?);
    app.updater_builder().timeout(timeout).installer_arg(dir).build().map_err(|e| e.to_string())
}
fn look(app: &AppHandle, timeout: Duration) -> Result<Option<Update>, String> {
    let r = updater(app, timeout).and_then(|u| tauri::async_runtime::block_on(u.check()).map_err(|e| e.to_string()));
    let _ = edit(|s| {
        s.tried = now();
        s.error = r.as_ref().err().cloned();
        if r.is_ok() {
            s.checked = s.tried;
        }
    });
    r
}
/// Il setup di questa versione: quello già scaricato, se la firma torna, o uno nuovo.
fn fetch(u: &Update) -> Result<Vec<u8>, String> {
    if let Some(c) = cached_in(&cache_dir()) {
        if u.verify(&c.setup).is_ok() {
            return Ok(c.setup);
        }
        clear_in(&cache_dir());
    }
    let mut u = u.clone();
    u.timeout = Some(Duration::from_secs(600)); // quello di updater() vale solo per il controllo
    let r = tauri::async_runtime::block_on(u.download(|_, _| {}, || {})).map_err(|e| e.to_string());
    if let Err(e) = &r {
        let _ = edit(|s| {
            s.tried = now();
            s.error = Some(e.clone());
        });
    }
    let b = r?;
    keep_in(&cache_dir(), &u.raw_json, &b)?;
    Ok(b)
}
/// Lancia il setup, che riapre il launcher. Se riesce non ritorna: il plugin chiude il processo.
fn install(u: &Update, setup: &[u8]) -> Result<(), String> {
    // prima si segna il tentativo: senza, un setup che fallisce si ripeterebbe a ogni apertura
    edit(|s| {
        let before = s.attempt.take().filter(|a| a.version == u.version).map_or(0, |a| a.count);
        s.attempt = Some(Attempt { version: u.version.clone(), count: before + 1, at: now(), told: false });
    })?;
    let _db = DB_LOCK.lock().unwrap_or_else(|e| e.into_inner()); // nessun salvataggio a metà
    backup(&here(), &cache_dir());
    u.install(setup).map_err(|e| e.to_string())
}

// ---------- apertura ----------
/// Chi decide per primo: la finestra si apre oppure si installa, mai tutti e due.
static GATE: AtomicU8 = AtomicU8::new(DECIDING);
const DECIDING: u8 = 0;
const OPEN: u8 = 1;
const INSTALLING: u8 = 2;
fn claim(to: u8) -> bool {
    GATE.compare_exchange(DECIDING, to, Ordering::SeqCst, Ordering::SeqCst).is_ok()
}
fn version(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}
/// Annota l'avvio. true: questa versione era già partita senza che la pagina si vedesse.
fn begin(s: &mut State, me: &str, now: u64) -> bool {
    let broken = s.started == me && s.opened != me;
    s.started = me.to_string();
    if s.first == 0 || s.first > now {
        s.first = now;
    }
    if s.attempt.as_ref().is_some_and(|a| a.version == me) {
        s.attempt = None; // riuscito
    }
    broken
}
fn opening(app: &AppHandle) -> Result<(), String> {
    if !enabled() {
        return Ok(());
    }
    let _b = busy();
    let me = version(app);
    let (mut broken, mut failed) = (false, None);
    let s = edit(|s| {
        broken = begin(s, &me, now());
        if let Some(a) = s.attempt.as_mut().filter(|a| !a.told) {
            a.told = true;
            failed = Some(a.version.clone());
        }
    })?;
    if let Some(v) = failed {
        WARN.lock().unwrap().push(format!("L'aggiornamento alla {v} non è riuscito: resta la {me}. I dettagli sono in Impostazioni"));
    }
    let ready = cached_in(&cache_dir()).filter(|c| {
        if c.version == me {
            clear_in(&cache_dir());
        }
        c.version != me && may_install(&s, &c.version, now())
    });
    if ready.is_none() && !due(&s, now(), broken) {
        return Ok(());
    }
    let found = match (look(app, Duration::from_secs(4)), ready) {
        (Ok(f), _) => f,
        // senza rete basta quello già scaricato
        (Err(_), Some(c)) => updater(app, Duration::from_secs(4))?.restore_update(c.raw).map_err(|e| e.to_string())?,
        (Err(e), None) => return Err(e),
    };
    let Some(u) = found else {
        clear_in(&cache_dir());
        return Ok(());
    };
    if !may_install(&s, &u.version, now()) {
        return Ok(());
    }
    if GATE.load(Ordering::SeqCst) == DECIDING {
        splash(app);
    }
    let setup = fetch(&u)?;
    if !claim(INSTALLING) {
        let _ = app.emit("update", ()); // troppo lento, il launcher è già aperto: tocca alla prossima apertura
        return Ok(());
    }
    let r = install(&u, &setup);
    GATE.store(DECIDING, Ordering::SeqCst);
    r
}
/// «Aggiornamento in corso», finché non parte il setup. Il setup lavora senza finestra (installMode quiet): con passive, se si interrompe,
/// la sua finestra resta aperta e il launcher non si riapre finché non la si chiude.
fn splash(app: &AppHandle) {
    let shown = std::env::var_os("CLAUDE_LAUNCHER_HIDDEN").is_none();
    let _ = WebviewWindowBuilder::new(app, SPLASH, WebviewUrl::App("aggiorno.html".into()))
        .title("Claude Launcher")
        .inner_size(380.0, 132.0)
        .resizable(false)
        .maximizable(false)
        .decorations(false)
        .center()
        .visible(false)
        // come la finestra principale: due finestre con opzioni WebView2 diverse non convivono, e la seconda non si aprirebbe
        .scroll_bar_style(tauri::webview::ScrollBarStyle::FluentOverlay)
        .on_page_load(move |w, p| {
            if shown && matches!(p.event(), tauri::webview::PageLoadEvent::Finished) {
                let _ = w.show();
            }
        })
        .build();
}
/// Decide se aggiornare prima di aprire la finestra con `open`. La finestra si apre comunque: dopo 20 secondi, o se qualcosa va storto.
pub fn start(app: &AppHandle, open: fn(&AppHandle)) {
    let go = move |app: &AppHandle| {
        if claim(OPEN) {
            open(app);
            if let Some(w) = app.get_webview_window(SPLASH) {
                let _ = w.destroy();
            }
        }
    };
    let late = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        go(&late);
    });
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| opening(&app)));
        go(&app);
        if enabled() {
            daily(&app);
        }
    });
}
/// Launcher aperto per giorni: ogni mezz'ora guarda se è passato un giorno. Un'attesa di 24 ore si fermerebbe con il PC sospeso.
fn daily(app: &AppHandle) {
    std::thread::sleep(Duration::from_secs(60)); // il setup che ci ha riaperti adesso ha finito
    loop {
        clean_temp(&std::env::temp_dir());
        if due(&load(), now(), false) {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check_and_fetch(app)));
            let _ = app.emit("update", ());
        }
        std::thread::sleep(Duration::from_secs(1800));
    }
}
fn check_and_fetch(app: &AppHandle) -> Result<(), String> {
    let _b = busy();
    match look(app, Duration::from_secs(20))? {
        Some(u) => fetch(&u).map(|_| ()),
        None => {
            clear_in(&cache_dir());
            Ok(())
        }
    }
}

// ---------- comandi ----------
/// Accesso o installazione di Claude Code in corso: il launcher ne aspetta la fine, non va chiuso.
static WAITING: AtomicUsize = AtomicUsize::new(0);
pub struct Waiting;
impl Waiting {
    pub fn new() -> Waiting {
        WAITING.fetch_add(1, Ordering::SeqCst);
        Waiting
    }
}
impl Drop for Waiting {
    fn drop(&mut self) {
        WAITING.fetch_sub(1, Ordering::SeqCst);
    }
}
/// kind: auto, dev (copia dentro i sorgenti), manual (exe non messo dal setup).
fn state_value(s: &State, me: &str, kind: &str, ready: Option<&str>, now: u64) -> Value {
    let ready = ready.filter(|v| *v != me);
    let blocked = ready.is_some() && s.attempt.as_ref().is_some_and(|a| Some(a.version.as_str()) == ready && a.count >= MAX_ATTEMPTS);
    json!({
        "version": me, "kind": kind, "checked": s.checked, "error": s.error, "ready": ready, "blocked": blocked,
        "late": kind == "auto" && now.saturating_sub(s.checked.max(s.first)) >= LATE,
    })
}
#[tauri::command(async)]
pub fn update_state(app: AppHandle) -> Value {
    let kind = if enabled() { "auto" } else if dev_dir().is_some() { "dev" } else { "manual" };
    let ready = (kind == "auto").then(|| cached_in(&cache_dir())).flatten().map(|c| c.version);
    state_value(&load(), &version(&app), kind, ready.as_deref(), now())
}
/// Controlla adesso e scarica. Un controllo non riuscito è nello stato, non è un errore del comando.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if enabled() {
            let _ = check_and_fetch(&app);
        }
        update_state(app)
    })
    .await
    .map_err(|e| e.to_string())
}
/// «Riavvia e aggiorna»: installa quello già scaricato, anche dopo tentativi non riusciti.
#[tauri::command]
pub async fn update_now(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !enabled() {
            return Err("Questa copia non si aggiorna da sola".into());
        }
        if WAITING.load(Ordering::SeqCst) > 0 {
            return Err("Prima finisci l'accesso o l'installazione di Claude Code nell'altra finestra".into());
        }
        let _b = busy();
        let c = cached_in(&cache_dir()).ok_or("L'aggiornamento non è più qui: controlla di nuovo")?;
        let u = updater(&app, Duration::from_secs(10))?.restore_update(c.raw).map_err(|e| e.to_string())?.ok_or("Hai già questa versione")?;
        if let Err(e) = u.verify(&c.setup) {
            clear_in(&cache_dir());
            return Err(format!("Il file scaricato è rovinato: controlla di nuovo ({e})"));
        }
        install(&u, &c.setup)
    })
    .await
    .map_err(|e| e.to_string())?
}
/// La pagina si vede: questa versione funziona.
#[tauri::command(async)]
pub fn update_ok(app: AppHandle) {
    let me = version(&app);
    if enabled() && load().opened != me {
        let _ = edit(|s| s.opened = me);
    }
}
/// Pagina da cui scaricare il setup a mano, nel browser.
#[tauri::command]
pub fn update_page() -> Result<(), String> {
    Command::new("explorer.exe").arg(PAGE).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: u64 = 1_800_000_000_000;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cl-agg-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn una_volta_al_giorno() {
        let mut s = State::default();
        assert!(due(&s, NOW, false), "mai controllato");
        s.checked = NOW - DAY + 1;
        assert!(!due(&s, NOW, false));
        assert!(due(&s, NOW, true), "versione mai vista aprire: subito");
        s.checked = NOW - DAY;
        assert!(due(&s, NOW, false));
        s.checked = NOW + 400 * DAY;
        assert!(due(&s, NOW, false), "orologio tornato indietro");
    }

    #[test]
    fn dopo_un_errore_aspetta_un_ora() {
        let mut s = State { tried: NOW - HOUR + 1, error: Some("rete".into()), ..Default::default() };
        assert!(!due(&s, NOW, false) && !due(&s, NOW, true));
        s.tried = NOW - HOUR;
        assert!(due(&s, NOW, false));
        s.checked = NOW - HOUR; // controllo riuscito ma scaricamento no
        assert!(due(&s, NOW, false));
        s.tried = NOW + DAY;
        assert!(due(&s, NOW, false));
    }

    #[test]
    fn due_tentativi_per_versione() {
        let mut s = State::default();
        assert!(may_install(&s, "5.4.0", NOW));
        s.attempt = Some(Attempt { version: "5.4.0".into(), count: 1, at: NOW - 1000, told: false });
        assert!(!may_install(&s, "5.4.0", NOW), "appena provato");
        assert!(may_install(&s, "5.4.0", NOW + HOUR));
        assert!(may_install(&s, "5.4.1", NOW), "un'altra versione riparte da capo");
        s.attempt.as_mut().unwrap().count = 2;
        assert!(!may_install(&s, "5.4.0", NOW + 30 * DAY));
    }

    #[test]
    fn versione_non_confermata() {
        let mut s = State::default();
        assert!(!begin(&mut s, "5.3.0", NOW), "primo avvio");
        assert!(begin(&mut s, "5.3.0", NOW), "la pagina non si era vista");
        s.opened = "5.3.0".into();
        assert!(!begin(&mut s, "5.3.0", NOW));
        s.attempt = Some(Attempt { version: "5.4.0".into(), count: 1, ..Default::default() });
        assert!(!begin(&mut s, "5.3.0", NOW));
        assert!(s.attempt.is_some(), "non riuscito: resta");
        assert!(!begin(&mut s, "5.4.0", NOW));
        assert!(s.attempt.is_none() && s.first == NOW);
    }

    #[test]
    fn solo_la_copia_del_setup() {
        let d = dir("setup");
        let exe = d.join("claude-launcher.exe");
        assert!(!installed(&exe, false));
        fs::write(d.join("uninstall.exe"), "x").unwrap();
        assert!(installed(&exe, false));
        assert!(!installed(&exe, true), "mai quella nei sorgenti");
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn setup_in_attesa_e_copia_dei_dati() {
        let d = dir("cache");
        let c = d.join("aggiornamento");
        assert!(cached_in(&c).is_none());
        fs::write(d.join("projects.json"), "{\"a\":1}").unwrap();
        backup(&d, &c);
        keep_in(&c, &json!({ "version": "v5.4.0" }), b"setup").unwrap();
        let k = cached_in(&c).unwrap();
        assert!(k.version == "5.4.0" && k.setup == b"setup");
        fs::remove_file(c.join("setup.exe")).unwrap();
        assert!(cached_in(&c).is_none(), "senza setup non conta");
        clear_in(&c);
        assert_eq!(fs::read_to_string(c.join("dati").join("projects.json")).unwrap(), "{\"a\":1}");
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn resti_in_temp() {
        let d = dir("temp");
        for n in ["Claude Launcher-5.4.0-updater-aB3", "Claude Launcher-note", "Altro-1.0-updater-x"] {
            fs::create_dir_all(d.join(n)).unwrap();
        }
        clean_temp(&d);
        assert!(!d.join("Claude Launcher-5.4.0-updater-aB3").exists());
        assert!(d.join("Claude Launcher-note").exists() && d.join("Altro-1.0-updater-x").exists());
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn stato_per_la_pagina() {
        let mut s = State { first: NOW - 20 * DAY, checked: NOW - 15 * DAY, ..Default::default() };
        let v = state_value(&s, "5.3.0", "auto", Some("5.4.0"), NOW);
        assert!(v["late"] == true && v["ready"] == "5.4.0" && v["blocked"] == false);
        s.attempt = Some(Attempt { version: "5.4.0".into(), count: 2, ..Default::default() });
        assert_eq!(state_value(&s, "5.3.0", "auto", Some("5.4.0"), NOW)["blocked"], true);
        assert_eq!(state_value(&s, "5.4.0", "auto", Some("5.4.0"), NOW)["ready"], Value::Null);
        assert_eq!(state_value(&s, "5.3.0", "manual", None, NOW)["late"], false);
    }
}
