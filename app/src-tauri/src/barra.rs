//! La barra di stato (claude-stato.exe) anche nelle sessioni aperte a mano: la voce `statusLine` nel settings.json di ogni account.
//! Prima di scrivere si fa una copia del file e si ricorda la barra che c'era: spegnendola, togliendo l'account o disinstallando torna quella.
use super::*;
use serde_json::Map;

/// Le barre di prima: { "<cartella>": { "dir", "prev": statusLine o null } }.
fn registry() -> PathBuf {
    here().join("barra-prima.json")
}
/// Una modifica alla volta: le chiedono l'apertura, l'avvio di una sessione e le Impostazioni.
static LOCK: Mutex<()> = Mutex::new(());
/// Per l'interfaccia, da dire una volta: barra appena messa, o perché non si può.
static NEWS: Mutex<Option<Value>> = Mutex::new(None);
static ERROR: Mutex<Option<String>> = Mutex::new(None);

/// Preferenza «Barra di stato»: accesa finché l'utente non la spegne. None = il file c'è ma non si legge: allora non si tocca niente.
pub(crate) fn on() -> Option<bool> {
    pref(&prefs_file())
}
fn pref(file: &Path) -> Option<bool> {
    match fs::read(file) {
        Err(e) if e.kind() == ErrorKind::NotFound => Some(true),
        Err(_) => None,
        Ok(b) => serde_json::from_str::<Value>(std::str::from_utf8(&b).ok()?.trim_start_matches('\u{feff}')).ok().map(|p| p["ui"]["bar"] != json!(false)),
    }
}
/// Comando che parte sia in Git Bash sia in PowerShell. Tra virgolette PowerShell lo stamperebbe invece di eseguirlo, quindi niente
/// spazi né segni speciali: se stanno nel nome utente si parte da ~. None = nessuna delle due forme va bene.
fn command(exe: &Path, home: &Path, bash_home: Option<&str>) -> Option<String> {
    let plain = |s: &str| s.chars().all(|c| c.is_alphanumeric() || "/._-:".contains(c));
    let full = exe.to_string_lossy().replace('\\', "/");
    if plain(&full) {
        return Some(full);
    }
    let same = bash_home.is_none_or(|h| h.is_empty() || norm(&h.replace('/', "\\")) == norm(&home.to_string_lossy()));
    let rest = exe.strip_prefix(home).ok()?.to_string_lossy().replace('\\', "/");
    (same && plain(&rest)).then(|| format!("~/{rest}"))
}
/// Il comando per --settings: il nome nel PATH di avvia-claude.ps1 se il percorso non si può scrivere.
pub(crate) fn command_or_name(exe: &Path) -> String {
    command(exe, &home(), std::env::var("HOME").ok().as_deref()).unwrap_or_else(|| STATO_EXE.trim_end_matches(".exe").into())
}
fn is_ours(command: &str) -> bool {
    command.to_ascii_lowercase().contains(STATO_EXE.trim_end_matches(".exe"))
}
/// La nostra barra, e il file c'è: può essere quella di un'altra copia del launcher.
pub(crate) fn alive(command: &str) -> bool {
    path_in(command, STATO_EXE).is_some_and(|p| p.is_absolute() && p.is_file())
}
fn key(dir: &Path) -> String {
    norm(&std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf()).to_string_lossy())
}

/// Cambia settings.json con `f` (false = niente da fare). Un file che non si legge non si tocca. Claude Code può scriverlo nello
/// stesso momento: subito prima di sostituirlo si controlla che sia ancora quello letto.
fn change(dir: &Path, f: &dyn Fn(&mut Map<String, Value>) -> Result<bool, String>) -> Result<bool, String> {
    let set = dir.join("settings.json");
    if !dir.is_dir() || fs::symlink_metadata(&set).is_ok_and(|m| m.file_type().is_symlink()) {
        return Ok(false);
    }
    for _ in 0..5 {
        let old = match fs::read(&set) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{}: {e}", set.display())),
        };
        // mai a occhi chiusi: un file in un'altra codifica si riscriverebbe con le lettere accentate perse
        let text = std::str::from_utf8(old.as_deref().unwrap_or_default()).map_err(|_| format!("{} non è in UTF-8: salvalo in UTF-8 e riapri il launcher", set.display()))?;
        let text = text.trim_start_matches('\u{feff}').trim();
        let mut cur = if text.is_empty() { Map::new() } else {
            serde_json::from_str(text).map_err(|_| format!("{} ha un errore di scrittura: correggilo e riapri il launcher", set.display()))?
        };
        if !f(&mut cur)? {
            return Ok(false);
        }
        if let Some(o) = &old {
            let bak = dir.join("backups").join(format!("settings-{}.json", ms(SystemTime::now())));
            fs::create_dir_all(dir.join("backups")).and_then(|()| fs::write(&bak, o)).map_err(|e| format!("copia di settings.json: {e}"))?;
        }
        let new = serde_json::to_string_pretty(&cur).map_err(|e| e.to_string())?;
        if fs::read(&set).ok() == old {
            return write_atomic(&set, new.as_bytes()).map(|()| true).map_err(|e| format!("{}: {e}", set.display()));
        }
    }
    Err(format!("{} cambia di continuo: riprova", set.display()))
}
fn write_registry(reg: &Path, v: &Value) -> Result<(), String> {
    write_atomic(reg, serde_json::to_string_pretty(v).map_err(|e| e.to_string())?.as_bytes())
}
/// Mette la barra in questa cartella. true = scritta adesso.
fn put(reg: &Path, dir: &Path, cmd: &str) -> Result<bool, String> {
    change(dir, &|o| {
        let cur = o.get("statusLine").cloned().unwrap_or(Value::Null);
        let c = cur["command"].as_str().unwrap_or("");
        // prima si ricorda la barra che c'è, poi si cambia. Una nostra che non parte più non è da ricordare
        let mut r = read_store(reg)?;
        let k = key(dir);
        if c == cmd {
            // cartella copiata a mano, o registro perso: si segna, così spegnendo o disinstallando si toglie anche da qui
            if r[&k].is_null() {
                r[&k] = json!({ "dir": dir, "prev": null });
                write_registry(reg, &r)?;
            }
            return Ok(false);
        }
        if is_ours(c) && alive(c) {
            return Ok(false);
        }
        if !is_ours(c) || r[&k].is_null() {
            r[&k] = json!({ "dir": dir, "prev": if is_ours(c) { Value::Null } else { cur } });
            write_registry(reg, &r)?;
        }
        o.insert("statusLine".into(), json!({ "type": "command", "command": cmd, "refreshInterval": 30 }));
        Ok(true)
    })
}
/// La barra dell'utente per questa cartella, anche se adesso c'è la nostra: chi copia le impostazioni in un altro account la vuole.
pub(crate) fn original(dir: &Path, now: &Value) -> Value {
    if !now["command"].as_str().is_some_and(is_ours) {
        return now.clone();
    }
    read_json(&registry()).map_or(Value::Null, |r| r[key(dir)]["prev"].clone())
}
/// Rimette la barra di prima. Se nel frattempo l'utente ne ha scelta un'altra, resta quella.
fn take(reg: &Path, dir: &Path) -> Result<(), String> {
    let (mut r, k) = (read_store(reg)?, key(dir));
    let Some(e) = r.get(&k).cloned() else { return Ok(()) };
    change(dir, &|o| {
        if !o.get("statusLine").and_then(|s| s["command"].as_str()).is_some_and(is_ours) {
            return Ok(false);
        }
        if e["prev"].is_null() {
            o.shift_remove("statusLine");
        } else {
            o.insert("statusLine".into(), e["prev"].clone());
        }
        Ok(true)
    })?;
    r.as_object_mut().map(|o| o.shift_remove(&k));
    write_registry(reg, &r)
}
/// Toglie la barra ovunque l'abbia messa il launcher, anche dagli account che non sono più in elenco. Lo usa anche il disinstallatore.
pub(crate) fn take_all() -> Result<(), String> {
    let _g = LOCK.lock().unwrap();
    let reg = registry();
    let mut err = None;
    for e in read_store(&reg)?.as_object().into_iter().flatten() {
        if let Some(Err(x)) = e.1["dir"].as_str().map(|d| take(&reg, Path::new(d))) {
            err = Some(x);
        }
    }
    err.map_or(Ok(()), Err)
}
fn put_all(dirs: &[PathBuf], exe: &Path) -> Result<bool, String> {
    let _g = LOCK.lock().unwrap();
    let reg = registry();
    let first = !reg.exists();
    let Some(cmd) = command(exe, &home(), std::env::var("HOME").ok().as_deref()) else {
        return Err("il percorso del launcher ha caratteri che un terminale non accetta".into());
    };
    let (mut done, mut err) = (false, None);
    for d in dirs {
        match put(&reg, d, &cmd) {
            Ok(x) => done |= x,
            Err(e) => err = Some(e),
        }
    }
    err.map_or(Ok(first && done), Err)
}
/// Allinea le impostazioni di Claude Code alla preferenza. Nella copia di sviluppo la barra l'ha già collegata chi la sviluppa.
pub(crate) fn sync(on: bool) {
    if is_dev() {
        return;
    }
    let r = if !on { take_all().map(|()| false) } else {
        let Ok(exe) = stato_ready() else { return };
        let db = load_db_raw();
        let mut dirs = vec![default_claude_dir()];
        dirs.extend(db["settings"]["accounts"].as_array().into_iter().flatten().filter_map(|a| a["dir"].as_str()).map(str::trim).filter(|d| !d.is_empty()).map(PathBuf::from));
        put_all(&dirs, &exe)
    };
    let mut last = ERROR.lock().unwrap();
    let e = r.as_ref().err().cloned();
    if r == Ok(true) || e.is_some() && e != *last {
        *NEWS.lock().unwrap() = Some(json!({ "on": on, "set": r == Ok(true), "error": e }));
    }
    *last = e;
}
/// Un account appena creato non è ancora in elenco.
pub(crate) fn put_new(dir: &Path) {
    if on() == Some(true) && !is_dev() {
        if let Ok(exe) = stato_ready() {
            let _ = put_all(&[dir.to_path_buf()], &exe);
        }
    }
}
pub(crate) fn error() -> Option<String> {
    ERROR.lock().unwrap().clone()
}

/// Accende o spegne la barra; la preferenza la salva l'interfaccia.
#[tauri::command(async)]
pub fn set_bar(on: bool) -> Value {
    sync(on);
    NEWS.lock().unwrap().take(); // chi ha appena toccato l'interruttore legge già l'esito lì
    extras_for(on)
}
/// Account tolto dal launcher: nella sua cartella torna la barra di prima.
#[tauri::command(async)]
pub fn bar_forget(dir: String) -> Result<(), String> {
    let _g = LOCK.lock().unwrap();
    take(&registry(), Path::new(&dir))
}
/// { on, set, error } da mostrare, una volta sola.
#[tauri::command]
pub fn bar_news() -> Option<Value> {
    NEWS.lock().unwrap().take()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cl-barra-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn read(d: &Path) -> Value {
        read_json(&d.join("settings.json")).unwrap_or(Value::Null)
    }

    #[test]
    fn comando_per_le_due_shell() {
        let exe = |u: &str| PathBuf::from(format!("C:\\Users\\{u}\\AppData\\Roaming\\it.mattia.claude-launcher\\bin\\claude-stato.exe"));
        let c = |u: &str, h: Option<&str>| command(&exe(u), Path::new(&format!("C:\\Users\\{u}")), h);
        assert_eq!(c("Zoè", None).unwrap(), "C:/Users/Zoè/AppData/Roaming/it.mattia.claude-launcher/bin/claude-stato.exe");
        let t = "~/AppData/Roaming/it.mattia.claude-launcher/bin/claude-stato.exe";
        assert_eq!(c("Anna D'Este (casa)", None).unwrap(), t);
        assert_eq!(c("Anna Rossi", Some("C:/Users/Anna Rossi/")), None.or(Some(t.to_string())));
        assert_eq!(c("Anna Rossi", Some("H:\\")), None); // in Git Bash ~ sarebbe un'altra cartella
        assert_eq!(command(Path::new("D:\\i miei\\claude-stato.exe"), Path::new("C:\\Users\\x"), None), None);
    }

    #[test]
    fn sostituita_e_poi_rimessa() {
        let d = tmp("giro");
        let (reg, a) = (d.join("prima.json"), d.join("a"));
        fs::create_dir_all(&a).unwrap();
        let exe = d.join("claude-stato.exe");
        fs::write(&exe, "").unwrap();
        let cmd = exe.to_string_lossy().replace('\\', "/");
        let text = r#"{"model":"opus","statusLine":{"type":"command","command":"bash ~/.claude/statusline.sh"},"hooks":{"Stop":[]}}"#;
        fs::write(a.join("settings.json"), text).unwrap();
        assert_eq!(put(&reg, &a, &cmd), Ok(true));
        assert_eq!(read(&a)["statusLine"]["command"], json!(cmd));
        assert_eq!(read(&a).as_object().unwrap().keys().collect::<Vec<_>>(), ["model", "statusLine", "hooks"]);
        let baks: Vec<_> = fs::read_dir(a.join("backups")).unwrap().flatten().collect();
        assert_eq!(fs::read_to_string(baks[0].path()).unwrap(), text);
        // la seconda apertura non scrive niente
        let at = fs::metadata(a.join("settings.json")).unwrap().modified().unwrap();
        assert_eq!(put(&reg, &a, &cmd), Ok(false));
        assert_eq!(fs::metadata(a.join("settings.json")).unwrap().modified().unwrap(), at);
        assert_eq!(baks.len(), fs::read_dir(a.join("backups")).unwrap().count());
        take(&reg, &a).unwrap();
        assert_eq!(read(&a), serde_json::from_str::<Value>(text).unwrap());
        assert_eq!(read_json(&reg), Some(json!({})));
        // senza una barra di prima la voce sparisce; una scelta dopo dall'utente resta
        fs::write(a.join("settings.json"), "{}").unwrap();
        put(&reg, &a, &cmd).unwrap();
        take(&reg, &a).unwrap();
        assert_eq!(read(&a), json!({}));
        put(&reg, &a, &cmd).unwrap();
        fs::write(a.join("settings.json"), r#"{"statusLine":{"command":"mia"}}"#).unwrap();
        take(&reg, &a).unwrap();
        assert_eq!(read(&a)["statusLine"]["command"], "mia");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn casi_che_perderebbero_qualcosa() {
        let d = tmp("casi");
        let (reg, a) = (d.join("prima.json"), d.join("a"));
        fs::create_dir_all(&a).unwrap();
        let set = a.join("settings.json");
        // ANSI con una lettera accentata
        let ansi = b"{\"permissions\":{\"allow\":[\"Read(C:/Users/Nicol\xf2)\"]}}";
        fs::write(&set, ansi).unwrap();
        assert!(put(&reg, &a, "~/x/claude-stato.exe").unwrap_err().contains("UTF-8"));
        assert_eq!(fs::read(&set).unwrap(), ansi);
        assert!(!a.join("backups").exists());
        // la nostra c'è già ma non è segnata: spegnendo si toglie lo stesso
        fs::write(&set, r#"{"statusLine":{"command":"~/x/claude-stato.exe"}}"#).unwrap();
        assert_eq!(put(&reg, &a, "~/x/claude-stato.exe"), Ok(false));
        take(&reg, &a).unwrap();
        assert_eq!(read(&a), json!({}));
        // preferenza: manca = accesa, illeggibile = non si sa
        let p = d.join("prefs.json");
        assert_eq!(pref(&p), Some(true));
        for (t, want) in [("{}", Some(true)), ("{\"ui\":{\"bar\":false}}", Some(false)), ("{ rotto", None)] {
            fs::write(&p, t).unwrap();
            assert_eq!(pref(&p), want, "{t}");
        }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn non_si_toccano() {
        let d = tmp("fermi");
        let (reg, a) = (d.join("prima.json"), d.join("a b"));
        fs::create_dir_all(&a).unwrap();
        let set = a.join("settings.json");
        // file rovinato
        fs::write(&set, "{ \"model\": \"opus\", }").unwrap();
        assert!(put(&reg, &a, "~/x/claude-stato.exe").is_err());
        assert_eq!(fs::read_to_string(&set).unwrap(), "{ \"model\": \"opus\", }");
        // la barra di un'altra copia del launcher, che c'è
        let other = a.join("claude-stato.exe");
        fs::write(&other, "").unwrap();
        fs::write(&set, json!({ "statusLine": { "command": format!("\"{}\"", other.display()) } }).to_string()).unwrap();
        assert_eq!(put(&reg, &a, "~/x/claude-stato.exe"), Ok(false));
        assert!(!reg.exists());
        // quella copia non c'è più: si sostituisce, e non è una barra da rimettere
        fs::remove_file(&other).unwrap();
        assert_eq!(put(&reg, &a, "~/x/claude-stato.exe"), Ok(true));
        take(&reg, &a).unwrap();
        assert_eq!(read(&a), json!({}));
        // una cartella che non c'è non si crea; un file che manca sì
        assert_eq!(put(&reg, &d.join("no"), "~/x/claude-stato.exe"), Ok(false));
        assert!(!d.join("no").exists());
        fs::remove_file(&set).unwrap();
        assert_eq!(put(&reg, &a, "~/x/claude-stato.exe"), Ok(true));
        fs::remove_dir_all(&d).unwrap();
    }
}
