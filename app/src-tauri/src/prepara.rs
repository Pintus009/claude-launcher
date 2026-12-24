// «Prepara questo PC»: che cosa c'è, che cosa manca, installazione un componente per volta, configurazione personale.
// Si fida solo delle prove: un componente c'è se il suo programma risponde, non se winget dice di averlo installato.
use super::*;
use std::collections::HashSet;

include!(concat!(env!("OUT_DIR"), "/configurazione.rs")); // CONFIG: file di configurazione/, vuoto nel setup pubblico

enum How {
    /// Id del pacchetto e argomenti in più.
    Winget(&'static str, &'static [&'static str]),
    Claude,
    Npm(&'static str),
    Phosphor,
    SkillSpector,
    Config,
}
struct Comp {
    id: &'static str,
    needs: &'static [&'static str],
    how: How,
}
const fn c(id: &'static str, needs: &'static [&'static str], how: How) -> Comp {
    Comp { id, needs, how }
}
const USER: &[&str] = &["--scope", "user"];
/// In quest'ordine si installano: chi serve ad altri viene prima. I testi sono in PreparePage.tsx.
const COMPS: [Comp; 17] = [
    c("claude", &[], How::Claude),
    c("terminal", &[], How::Winget("Microsoft.WindowsTerminal", &[])),
    c("git", &[], How::Winget("Git.Git", USER)),
    c("node", &[], How::Winget("OpenJS.NodeJS.LTS", &[])),
    // il lanciatore py solo per l'utente: per tutti chiederebbe il permesso di amministratore
    c("python", &[], How::Winget("Python.Python.3.13", &["--scope", "user", "--custom", "InstallLauncherAllUsers=0 Include_launcher=1"])),
    c("freellmapi", &[], How::Winget("TashfeenAhmed.FreeLLMAPI", &[])),
    c("openpencil", &[], How::Winget("OpenPencil.OpenPencil", USER)),
    c("openpencil-cli", &["node"], How::Npm("@open-pencil/cli")),
    c("phosphor", &[], How::Phosphor),
    c("vscode", &[], How::Winget("Microsoft.VisualStudioCode", USER)),
    c("gh", &[], How::Winget("GitHub.cli", &[])),
    c("uv", &[], How::Winget("astral-sh.uv", &[])),
    c("rtk", &[], How::Winget("rtk-ai.rtk", &[])),
    c("skillspector", &["uv", "git"], How::SkillSpector),
    c("buildtools", &[], How::Winget("Microsoft.VisualStudio.2022.BuildTools", &["--override", "--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"])),
    c("rust", &["buildtools"], How::Winget("Rustlang.Rustup", &[])),
    c("config", &["claude", "node", "python", "rtk", "freellmapi"], How::Config),
];
fn comp(id: &str) -> Option<&'static Comp> {
    COMPS.iter().find(|c| c.id == id)
}

// ---------- che cosa c'è ----------
fn env_dir(name: &str) -> PathBuf {
    PathBuf::from(std::env::var(name).unwrap_or_default())
}
/// Prima riga di un comando riuscito.
fn line(prog: &str, args: &[&str]) -> Option<String> {
    let o = hidden_cmd(prog).args(args).stdin(Stdio::null()).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&o.stdout).lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().to_string())
}
/// Il numero di versione dentro «git version 2.56.1.windows.1», «v24.14.1», «Python 3.13.17».
fn number(s: &str) -> String {
    let s = s.split_whitespace().map(|w| w.trim_start_matches('v')).find(|w| w.starts_with(|c: char| c.is_ascii_digit()) && w.contains('.')).unwrap_or_default();
    s.split('.').take_while(|p| p.starts_with(|c: char| c.is_ascii_digit())).take(3).collect::<Vec<_>>().join(".").trim_end_matches([',', ')']).to_string()
}
fn phosphor_dir() -> PathBuf {
    home().join(".local").join("share").join("phosphor-icons")
}
fn freellm_exe() -> PathBuf {
    env_dir("LOCALAPPDATA").join("Programs").join("freellmapi-desktop").join("FreeLLMAPI.exe")
}
fn openpencil_exe() -> Option<PathBuf> {
    let la = env_dir("LOCALAPPDATA");
    [la.join("OpenPencil"), la.join("Programs").join("OpenPencil"), env_dir("ProgramFiles").join("OpenPencil")].into_iter().map(|d| d.join("OpenPencil.exe")).find(|p| p.is_file())
}
/// Some(versione) se c'è; la versione può essere vuota.
fn probe(id: &str) -> Option<String> {
    let ver = |prog: &str| line(prog, &["--version"]).map(|s| number(&s));
    let there = |p: PathBuf| p.is_file().then(String::new);
    match id {
        "claude" => claude_info_now()["version"].as_str().map(number),
        // wt --version apre una finestra; il suo collegamento in WindowsApps non si lascia leggere, si vede solo che c'è
        "terminal" => env_dir("LOCALAPPDATA").join("Microsoft").join("WindowsApps").join("wt.exe").symlink_metadata().is_ok().then(String::new).or_else(|| in_path("wt.exe").map(|_| String::new())),
        "git" => ver("git"),
        // la versione che serve a fla: node:sqlite c'è dalla 22.13
        "node" => line("node", &["-e", "require('node:sqlite');console.log(process.version)"]).map(|s| number(&s)),
        "python" => line("py", &["-3", "-c", "import sys;assert sys.version_info>=(3,9);print(sys.version)"]).map(|s| number(&s)),
        "freellmapi" => there(freellm_exe()),
        "openpencil" => openpencil_exe().map(|_| String::new()),
        "openpencil-cli" => ver("openpencil.cmd"),
        "phosphor" => phosphor_dir().join("SVGs Flat").join("regular").is_dir().then(String::new),
        "vscode" => in_path("code.cmd").map(|_| String::new()),
        "gh" | "uv" | "rtk" | "skillspector" => ver(id),
        "buildtools" => {
            let w = env_dir("ProgramFiles(x86)").join("Microsoft Visual Studio").join("Installer").join("vswhere.exe");
            line(&w.to_string_lossy(), &["-products", "*", "-latest", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-property", "installationVersion"]).filter(|s| !s.is_empty()).map(|s| number(&s))
        }
        "rust" => ver("rustc"),
        "config" => read_text_file(&config_mark()).is_some_and(|t| t.trim() == config_hash()).then(String::new),
        _ => None,
    }
}
/// PATH di adesso, più ciò che i setup hanno appena scritto nel registro: questo processo è nato prima.
fn refresh_path() {
    let (user, machine) = win::saved_path();
    let extra = [env_dir("APPDATA").join("npm"), home().join(".local").join("bin"), home().join(".cargo").join("bin"), env_dir("LOCALAPPDATA").join("Microsoft").join("WinGet").join("Links")];
    let now = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", join_path(&[&now, &machine, &user, &extra.map(|p| p.to_string_lossy().to_string()).join(";")]));
}
/// Unisce più PATH senza doppioni, nell'ordine.
fn join_path(parts: &[&str]) -> String {
    let mut seen = HashSet::new();
    let all = parts.iter().flat_map(|p| p.split(';')).map(str::trim).filter(|d| !d.is_empty());
    all.filter(|d| seen.insert(d.trim_end_matches('\\').to_lowercase())).collect::<Vec<_>>().join(";")
}
/// winget, o quello finto delle prove.
fn winget() -> String {
    std::env::var("CLAUDE_LAUNCHER_WINGET").unwrap_or_else(|_| "winget".into())
}

// ---------- la coda ----------
#[derive(Clone, PartialEq, Debug)]
enum Out {
    Done,
    Reboot,
    Error(String),
}
#[derive(Default)]
struct Job {
    queue: Vec<&'static str>,
    /// L'ultima installazione chiesta, per dire quanti sono fatti.
    batch: Vec<&'static str>,
    now: Option<&'static str>,
    stop: bool,
    out: HashMap<&'static str, Out>,
    /// Cose da sapere anche se è andata bene (file lasciati com'erano).
    notes: HashMap<&'static str, String>,
    /// Ultima prova di ogni componente.
    seen: HashMap<&'static str, Option<String>>,
}
static JOB: std::sync::LazyLock<Mutex<Job>> = std::sync::LazyLock::new(Default::default);

/// Aggiunge ciò che serve ai componenti scelti e mette tutto in ordine. Quello che c'è già non si tocca.
fn plan(ids: &[String], there: &dyn Fn(&str) -> bool) -> Vec<&'static str> {
    fn add(c: &'static Comp, want: &mut HashSet<&'static str>, there: &dyn Fn(&str) -> bool) {
        if !there(c.id) && want.insert(c.id) {
            c.needs.iter().filter_map(|n| comp(n)).for_each(|n| add(n, want, there));
        }
    }
    let mut want = HashSet::new();
    ids.iter().filter_map(|i| comp(i)).for_each(|c| add(c, &mut want, there));
    COMPS.iter().map(|c| c.id).filter(|i| want.contains(i)).collect()
}
/// Esito di winget in parole. I codici sono in returnCodes.md di winget-cli.
fn winget_out(code: Option<i32>) -> Out {
    let Some(code) = code else { return Out::Error("L'installazione è stata interrotta.".into()) };
    Out::Error(match code as u32 {
        0 | 0x8A15_0061 | 0x8A15_002B | 0x8A15_010D => return Out::Done, // fatto, o c'era già
        0x8A15_0109 | 0x8A15_010B => return Out::Reboot,
        0x8A15_010A => "Riavvia il PC e riprova: Windows ha un'altra installazione da finire.".into(),
        0x8A15_010C | 0x8007_04C7 | 1223 => "Installazione annullata, oppure permesso di Windows non dato.".into(),
        0x8A15_0107 | 0x8A15_0008 | 0x8007_2EE7 | 0x8007_2EFD | 0x8007_2EE2 | 0x8007_2EFE => "Il download non è riuscito. Controlla la connessione a internet e riprova.".into(),
        0x8A15_0101 | 0x8A15_0103 | 0x8A15_0111 => "Il programma è aperto. Chiudilo e riprova.".into(),
        0x8A15_0102 => "Windows sta già installando qualcos'altro. Aspetta che finisca e riprova.".into(),
        0x8A15_0105 => "Spazio su disco insufficiente.".into(),
        0x8A15_010F => "Le regole di questo PC non permettono di installarlo.".into(),
        0x8A15_0014 => "winget non trova il pacchetto. Aggiorna «Programma di installazione app» dal Microsoft Store e riprova.".into(),
        n => format!("Non riuscito (codice 0x{n:08X})."),
    })
}
/// Esegue e aspetta, senza finestre. Err: messaggio per l'utente con l'ultima riga di errore.
fn step(what: &str, cmd: &mut Command) -> Result<(), String> {
    let o = cmd.stdin(Stdio::null()).output().map_err(|e| format!("{what}: {e}"))?;
    if o.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(if o.stderr.is_empty() { &o.stdout } else { &o.stderr }).lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or_default().chars().take(200).collect::<String>();
    Err(format!("{what}: {}", if err.is_empty() { "non riuscito".into() } else { err }))
}
fn phosphor() -> Result<(), String> {
    let to = phosphor_dir();
    // nella stessa cartella di arrivo, così alla fine basta un rename
    let tmp = to.with_file_name(format!("phosphor-icons.tmp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let icons = tmp.join("icone");
    fs::create_dir_all(&icons).map_err(|e| e.to_string())?;
    let zip = tmp.join("icone.zip");
    let sys = env_dir("SystemRoot").join("System32");
    let r = step("Download delle icone", hidden_cmd(&sys.join("curl.exe").to_string_lossy()).args(["-fsSL", "--retry", "2", "--proto", "=https", "-o"]).arg(&zip).arg("https://phosphoricons.com/assets/phosphor-icons.zip"))
        .and_then(|()| step("Apertura delle icone", hidden_cmd(&sys.join("tar.exe").to_string_lossy()).arg("-xf").arg(&zip).arg("-C").arg(&icons)))
        .and_then(|()| if icons.join("SVGs Flat").join("regular").is_dir() { Ok(()) } else { Err("Lo zip delle icone Phosphor è cambiato: mancano le cartelle attese.".into()) })
        .and_then(|()| if to.exists() { Err(format!("{} c'è già ma è incompleta: spostala e riprova.", to.display())) } else { fs::rename(&icons, &to).map_err(|e| e.to_string()) });
    let _ = fs::remove_dir_all(&tmp);
    r
}
fn install(c: &Comp) -> Out {
    let res = |r: Result<(), String>| r.map_or_else(Out::Error, |()| Out::Done);
    match &c.how {
        How::Winget(id, more) => winget_install(id, more),
        How::Claude => {
            let script = "$ProgressPreference='SilentlyContinue'; [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072; irm https://claude.ai/install.ps1 | iex";
            res(step("Claude Code", hidden_cmd("powershell.exe").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script])))
        }
        How::Npm(p) => res(step("npm", hidden_cmd("npm.cmd").args(["install", "-g", p, "--no-fund", "--no-audit"]))),
        How::Phosphor => res(phosphor()),
        How::SkillSpector => res(step("skillspector", hidden_cmd("uv").args(["tool", "install", "--python", "3.13", "skillspector", "--from", "git+https://github.com/NVIDIA/skillspector.git"]))),
        How::Config => match config_apply(&claude_dir(), &CONFIG, now_stamp()) {
            Ok(note) => {
                let more = config_skills();
                JOB.lock().unwrap().notes.insert("config", [note, more].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" "));
                Out::Done
            }
            Err(e) => Out::Error(e),
        },
    }
}
fn winget_install(id: &str, more: &[&str]) -> Out {
    let mut cmd = hidden_cmd(&winget());
    cmd.args(["install", "--id", id, "-e", "--source", "winget", "--silent", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"]).args(more);
    match cmd.stdin(Stdio::null()).output() {
        Ok(o) => winget_out(o.status.code()),
        Err(_) => Out::Error("Su questo PC manca winget, il programma di installazione di Windows.".into()),
    }
}
/// L'ultima parola ce l'ha la prova: un setup può dire di sì e non funzionare, o di no quando il programma c'era.
fn verdict(out: Out, there: bool) -> Out {
    match (out, there) {
        (Out::Reboot, false) => Out::Reboot,
        (_, true) => Out::Done,
        (Out::Done, false) => Out::Error("Installato, ma non risponde ancora. Riavvia il PC e riapri questa pagina.".into()),
        (e, false) => e,
    }
}
fn work(app: tauri::AppHandle) {
    let _wait = update::Waiting::new();
    loop {
        let id = {
            let mut j = JOB.lock().unwrap();
            if j.stop {
                let left = std::mem::take(&mut j.queue);
                j.batch.retain(|b| !left.contains(b));
            }
            if j.queue.is_empty() {
                (j.now, j.stop) = (None, false);
                break;
            }
            let id = j.queue.remove(0);
            j.now = Some(id);
            id
        };
        let _ = app.emit("prepara", ());
        let Some(c) = comp(id) else { continue };
        // chi serve a questo non si è installato: provarci darebbe un errore che non dice il perché
        let missing = c.needs.iter().find(|n| JOB.lock().unwrap().seen.get(*n).is_none_or(Option::is_none)).copied();
        let (out, seen) = if let Some(n) = missing {
            (Out::Error(format!("manca:{n}")), None)
        } else {
            let out = install(c);
            refresh_path();
            let mut seen = probe(id);
            if id == "python" && seen.is_none() && out == Out::Done {
                winget_install("Python.Launcher", &[]); // Python c'è ma senza py, che è il comando usato da fla
                refresh_path();
                seen = probe(id);
            }
            (verdict(out, seen.is_some()), seen)
        };
        let mut j = JOB.lock().unwrap();
        j.seen.insert(c.id, seen);
        j.out.insert(c.id, out);
    }
    let _ = app.emit("prepara", ());
}

fn view(j: &Job, winget: bool) -> Value {
    let items: Vec<Value> = COMPS
        .iter()
        .filter(|c| c.id != "config" || !CONFIG.is_empty())
        .map(|c| {
            let seen = j.seen.get(c.id).cloned().flatten();
            let (state, error) = match j.out.get(c.id) {
                _ if j.now == Some(c.id) => ("now", None),
                _ if j.queue.contains(&c.id) => ("wait", None),
                Some(Out::Error(e)) if seen.is_none() => ("error", Some(e.clone())),
                Some(Out::Reboot) if seen.is_none() => ("reboot", None),
                _ if seen.is_some() => ("there", None),
                _ => ("missing", None),
            };
            json!({ "id": c.id, "needs": c.needs, "state": state, "version": seen, "error": error, "note": j.notes.get(c.id) })
        })
        .collect();
    json!({ "running": j.now.is_some(), "stopping": j.stop, "winget": winget, "batch": j.batch, "items": items })
}
static HAS_WINGET: Mutex<Option<bool>> = Mutex::new(None);
fn has_winget() -> bool {
    *HAS_WINGET.lock().unwrap().get_or_insert_with(|| line(&winget(), &["--version"]).is_some())
}
/// scan: riprova tutti i programmi (circa un secondo); altrimenti dice quello che sa già.
#[tauri::command(async)]
pub fn prepara_state(scan: bool) -> Value {
    if scan && JOB.lock().unwrap().now.is_none() {
        refresh_path();
        *HAS_WINGET.lock().unwrap() = None;
        let found: Vec<_> = std::thread::scope(|s| {
            let t: Vec<_> = COMPS.iter().map(|c| (c.id, s.spawn(|| probe(c.id)))).collect();
            t.into_iter().map(|(id, h)| (id, h.join().unwrap_or(None))).collect()
        });
        let mut j = JOB.lock().unwrap();
        if j.now.is_none() {
            j.seen.extend(found);
        }
    }
    let w = has_winget();
    view(&JOB.lock().unwrap(), w)
}
#[tauri::command(async)]
pub fn prepara_start(app: tauri::AppHandle, ids: Vec<String>) -> Value {
    {
        let mut j = JOB.lock().unwrap();
        if j.now.is_none() {
            let list = plan(&ids, &|i| j.seen.get(i).is_some_and(Option::is_some));
            for i in &list {
                j.out.remove(i);
                j.notes.remove(i);
            }
            if let Some(first) = list.first() {
                j.now = Some(first); // occupato da subito: un secondo clic non avvia una seconda coda
                j.stop = false;
                j.batch = list.clone();
                j.queue = list;
                std::thread::spawn(move || work(app));
            }
        }
    }
    prepara_state(false)
}
/// Finisce il componente in corso e si ferma: un setup interrotto a metà lascia il PC peggio di prima.
#[tauri::command(async)]
pub fn prepara_stop() -> Value {
    {
        let mut j = JOB.lock().unwrap();
        j.stop = j.now.is_some();
    }
    prepara_state(false)
}
/// winget c'è in Windows 10 e 11, ma a volte non è ancora attivo per l'utente: si attiva, altrimenti si apre lo Store.
#[tauri::command(async)]
pub fn prepara_winget() -> Value {
    let _ = step("winget", hidden_cmd("powershell.exe").args(["-NoProfile", "-Command", "Add-AppxPackage -RegisterByFamilyName -MainPackage Microsoft.DesktopAppInstaller_8wekyb3d8bbwe"]));
    refresh_path();
    *HAS_WINGET.lock().unwrap() = None;
    if !has_winget() {
        let _ = Command::new("explorer.exe").arg("ms-windows-store://pdp/?ProductId=9NBLGGH4NNS1").spawn();
    }
    prepara_state(false)
}

// ---------- FreeLLMAPI ----------
/// Pagine che l'interfaccia può aprire nel browser: gli indirizzi stanno qui, non arrivano da fuori.
const PAGES: [(&str, &str); 8] = [
    ("google", "https://aistudio.google.com/apikey"),
    ("groq", "https://console.groq.com/keys"),
    ("agnes", "https://platform.agnes-ai.com"),
    ("openrouter", "https://openrouter.ai/keys"),
    ("nvidia", "https://build.nvidia.com/settings/api-keys"),
    ("typhoon", "https://playground.opentyphoon.ai"),
    ("simplellm", "https://app.simplellm.eu"),
    ("freellmapi", "https://github.com/tashfeenahmed/freellmapi"),
];
#[tauri::command]
pub fn open_page(id: String) -> Result<(), String> {
    let (_, url) = PAGES.iter().find(|(i, _)| *i == id).ok_or("Pagina sconosciuta")?;
    Command::new("explorer.exe").arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}
/// Solo fornitore ed esito dell'ultimo controllo: la chiave non si legge nemmeno.
const KEYS_JS: &str = "process.emitWarning=()=>{};const {DatabaseSync}=require('node:sqlite');const d=new DatabaseSync(process.argv[1],{readOnly:true});const o={};for(const r of d.prepare('SELECT platform p,status s FROM api_keys WHERE enabled=1').all())if(o[r.p]!=='healthy')o[r.p]=r.s||'unknown';console.log(JSON.stringify(o))";
/// keys: fornitore -> esito (healthy se almeno una sua chiave va bene); null se non si può leggere.
#[tauri::command(async)]
pub fn freellm_state() -> Value {
    let db = std::env::var("FREELLM_DB").map(PathBuf::from).unwrap_or_else(|_| env_dir("APPDATA").join("FreeLLMAPI").join("freeapi.db"));
    let keys = db.is_file().then(|| line("node", &["-e", KEYS_JS, &db.to_string_lossy()])).flatten().and_then(|s| serde_json::from_str::<Value>(&s).ok());
    json!({ "installed": freellm_exe().is_file(), "opened": db.is_file(), "keys": keys })
}
#[tauri::command(async)]
pub fn freellm_open() -> Result<(), String> {
    Command::new(freellm_exe()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ()).map_err(|_| "FreeLLMAPI non si apre: installalo di nuovo da «Prepara questo PC».".into())
}
/// Una richiesta vera a un modello gratuito; torna il modello che ha risposto.
#[tauri::command(async)]
pub fn freellm_test() -> Result<String, String> {
    let js = fla_dir().join("freellmapi-ask.js");
    let js = if js.is_file() { js } else { dev_dir().map(|d| d.join("fla").join("freellmapi-ask.js")).filter(|p| p.is_file()).ok_or("Accendi prima fla")? };
    let o = hidden_cmd("node").arg(js).args(["Rispondi solo con la parola: pronto", "--role", "summary"]).stdin(Stdio::null()).output().map_err(|_| "Manca Node.js")?;
    let t = String::from_utf8_lossy(&o.stdout).to_string();
    match t.lines().rev().find_map(|l| l.trim().strip_prefix("[modello: ")?.strip_suffix(']')) {
        Some(m) if o.status.success() => Ok(m.to_string()),
        _ => Err(format!("Nessun modello ha risposto. {}", t.lines().next().unwrap_or_default().trim_start_matches("FREELLM ALL FAILED: ").trim_end_matches(" -> fa Claude"))),
    }
}

// ---------- configurazione personale ----------
fn config_mark() -> PathBuf {
    claude_dir().join(".launcher-config")
}
fn config_hash() -> String {
    let all: Vec<u8> = CONFIG.iter().flat_map(|(n, b)| n.bytes().chain(b.iter().copied())).collect();
    format!("{:016x}", fnv1a_64(&String::from_utf8_lossy(&all)))
}
fn now_stamp() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
/// Mette i percorsi di questo PC al posto dei segnaposto, sempre con '/': vanno bene in JSON, in JS e nei comandi.
fn fill(b: &[u8]) -> Vec<u8> {
    let s = |p: PathBuf| p.to_string_lossy().replace('\\', "/");
    let Ok(t) = std::str::from_utf8(b) else { return b.to_vec() };
    t.replace("@@HOME@@", &s(home())).replace("@@FLA@@", &s(fla_dir())).replace("@@OPENPENCIL@@", &s(openpencil_exe().unwrap_or_else(|| "OpenPencil.exe".into()))).into_bytes()
}
/// Unisce `add` in `cur`: ciò che l'utente ha già vince, gli elenchi si sommano senza doppioni.
fn merge(cur: &mut Value, add: &Value) {
    match (cur, add) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in b {
                match a.get_mut(k) {
                    Some(x) => merge(x, v),
                    None => {
                        a.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            for v in b {
                if !a.contains(v) {
                    a.push(v.clone());
                }
            }
        }
        (a, b) if a.is_null() => *a = b.clone(),
        _ => {}
    }
}
/// Scrive i file che mancano, unisce settings.json (dopo averne fatto una copia) e non tocca quelli diversi: li elenca.
fn config_apply(dir: &Path, files: &[(&str, &[u8])], stamp: u64) -> Result<String, String> {
    let set = dir.join("settings.json");
    let old = fs::read(&set).ok();
    // prima si controlla settings.json: se non si legge ci si ferma senza aver scritto niente
    let mut cur = match &old {
        Some(b) if !String::from_utf8_lossy(b).trim_start_matches('\u{feff}').trim().is_empty() => serde_json::from_str::<Value>(String::from_utf8_lossy(b).trim_start_matches('\u{feff}'))
            .ok()
            .filter(Value::is_object)
            .ok_or("settings.json di Claude Code ha un errore di scrittura: correggilo e riprova. Non è stato cambiato niente.")?,
        _ => json!({}),
    };
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut kept = vec![];
    for (name, b) in files.iter().filter(|(n, _)| *n != "settings.json") {
        let (p, b) = (dir.join(name), fill(b));
        match fs::read(&p) {
            Ok(x) if x == b => {}
            Ok(_) => kept.push(*name),
            Err(_) => {
                p.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&p, &b)).map_err(|e| format!("{name}: {e}"))?;
            }
        }
    }
    if let Some((_, b)) = files.iter().find(|(n, _)| *n == "settings.json") {
        let add: Value = serde_json::from_slice(&fill(b)).map_err(|e| e.to_string())?;
        let before = cur.clone();
        merge(&mut cur, &add);
        if cur != before {
            if let Some(o) = &old {
                let bak = dir.join("backups").join(format!("settings-{stamp}.json"));
                fs::create_dir_all(dir.join("backups")).and_then(|()| fs::write(&bak, o)).map_err(|e| format!("copia di settings.json: {e}"))?;
            }
            write_atomic(&set, serde_json::to_string_pretty(&cur).map_err(|e| e.to_string())?.as_bytes())?;
        }
    }
    let _ = fs::write(dir.join(".launcher-config"), config_hash());
    Ok(if kept.is_empty() { String::new() } else { format!("Lasciati com'erano perché già diversi: {}.", kept.join(", ")) })
}
/// Skill di altri autori: si scaricano dalla loro fonte. Se una non riesce si dice, il resto vale.
fn config_skills() -> String {
    const SKILLS: [(&str, &str); 5] = [
        ("addyosmani/web-quality-skills", "accessibility"),
        ("MengTo/Skills", "audit-ai-design-slop"),
        ("vercel-labs/skills", "find-skills"),
        ("anthropics/skills", "frontend-design"),
        ("NVIDIA/SkillSpector", "skill-inspector"),
    ];
    let bad: Vec<_> = SKILLS
        .iter()
        .filter(|(_, n)| !claude_dir().join("skills").join(n).join("SKILL.md").is_file())
        .filter(|(src, n)| step(n, hidden_cmd("npx.cmd").args(["-y", "skills", "add", src, "--skill", n, "-g", "-a", "claude-code", "-y"])).is_err())
        .map(|(_, n)| *n)
        .collect();
    if bad.is_empty() { String::new() } else { format!("Skill non scaricate: {}.", bad.join(", ")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cl-prep-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn ids(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn catalogo_in_ordine() {
        for (i, c) in COMPS.iter().enumerate() {
            for n in c.needs {
                assert!(COMPS[..i].iter().any(|p| p.id == *n), "{} viene prima di {n}, che gli serve", c.id);
            }
        }
    }
    #[test]
    fn dipendenze_aggiunte_e_presenti_saltate() {
        assert_eq!(plan(&ids(&["skillspector", "inventato"]), &|_| false), ["git", "uv", "skillspector"]);
        assert_eq!(plan(&ids(&["openpencil-cli", "git"]), &|i| i == "node" || i == "git"), ["openpencil-cli"]);
        assert!(plan(&ids(&["config"]), &|_| false).starts_with(&["claude", "node", "python", "freellmapi"]));
    }
    #[test]
    fn versioni() {
        for (s, v) in [("git version 2.56.1.windows.2", "2.56.1"), ("v24.14.1", "24.14.1"), ("2.1.356 (Claude Code)", "2.1.356"), ("3.13.17 (main, Dec  1 2026)", "3.13.17"), ("rustc 1.95.0 (abc 2026-11-01)", "1.95.0"), ("niente", "")] {
            assert_eq!(number(s), v);
        }
    }
    #[test]
    fn codici_di_winget() {
        let w = |c: u32| winget_out(Some(c as i32));
        assert_eq!(w(0), Out::Done);
        assert_eq!(w(0x8A15_0061), Out::Done);
        assert_eq!(w(0x8A15_0109), Out::Reboot);
        assert!(matches!(w(0x8A15_010C), Out::Error(e) if e.contains("annullata")));
        assert!(matches!(w(0x8007_2EE7), Out::Error(e) if e.contains("connessione")));
        assert!(matches!(w(0x1234), Out::Error(e) if e.contains("0x00001234")));
        assert!(matches!(winget_out(None), Out::Error(_)));
    }
    #[test]
    fn decide_la_prova() {
        assert_eq!(verdict(Out::Error("x".into()), true), Out::Done);
        assert!(matches!(verdict(Out::Done, false), Out::Error(_)));
        assert_eq!(verdict(Out::Reboot, false), Out::Reboot);
        assert_eq!(verdict(Out::Error("x".into()), false), Out::Error("x".into()));
    }
    #[test]
    fn path_senza_doppioni() {
        assert_eq!(join_path(&["C:\\A;C:\\B\\", "c:\\a\\;C:\\C", ""]), "C:\\A;C:\\B\\;C:\\C");
    }
    #[test]
    fn unione_tiene_le_scelte_dell_utente() {
        let mut a = json!({ "language": "english", "permissions": { "deny": ["x"] }, "hooks": { "Stop": [1] } });
        merge(&mut a, &json!({ "language": "italian", "permissions": { "deny": ["x", "y"] }, "hooks": { "Stop": [1], "PreToolUse": [2] }, "effortLevel": "medium" }));
        assert_eq!(a, json!({ "language": "english", "permissions": { "deny": ["x", "y"] }, "hooks": { "Stop": [1], "PreToolUse": [2] }, "effortLevel": "medium" }));
    }
    const FILES: [(&str, &[u8]); 3] = [("CLAUDE.md", b"@R.md"), ("hooks/a.js", b"const F='@@FLA@@', H='@@HOME@@'"), ("settings.json", b"{\"language\":\"italian\",\"hooks\":{\"Stop\":[\"@@HOME@@/x\"]}}")];
    #[test]
    fn configurazione_su_un_pc_vuoto() {
        let d = dir("vuoto");
        assert_eq!(config_apply(&d, &FILES, 1).unwrap(), "");
        let js = fs::read_to_string(d.join("hooks/a.js")).unwrap();
        assert!(!js.contains("@@") && !js.contains('\\'), "{js}");
        assert_eq!(read_json(&d.join("settings.json")).unwrap()["language"], "italian");
        assert!(!d.join("backups").exists());
        // una seconda volta non cambia niente e non raddoppia gli hook
        assert_eq!(config_apply(&d, &FILES, 2).unwrap(), "");
        assert_eq!(read_json(&d.join("settings.json")).unwrap()["hooks"]["Stop"].as_array().unwrap().len(), 1);
        assert!(!d.join("backups").exists());
        let _ = fs::remove_dir_all(d);
    }
    #[test]
    fn configurazione_su_un_pc_gia_usato() {
        let d = dir("usato");
        fs::write(d.join("CLAUDE.md"), "mio").unwrap();
        fs::write(d.join("settings.json"), "{\"language\":\"english\"}").unwrap();
        assert!(config_apply(&d, &FILES, 7).unwrap().contains("CLAUDE.md"));
        assert_eq!(fs::read_to_string(d.join("CLAUDE.md")).unwrap(), "mio");
        assert_eq!(read_json(&d.join("settings.json")).unwrap()["language"], "english");
        assert_eq!(fs::read_to_string(d.join("backups/settings-7.json")).unwrap(), "{\"language\":\"english\"}");
        let _ = fs::remove_dir_all(d);
    }
    #[test]
    fn configurazione_con_settings_rotto_non_tocca_niente() {
        let d = dir("rotto");
        fs::write(d.join("settings.json"), "{ rotto").unwrap();
        assert!(config_apply(&d, &FILES, 1).is_err());
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
        let _ = fs::remove_dir_all(d);
    }
}
