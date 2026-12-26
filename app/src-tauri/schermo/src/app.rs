// Di chi è una finestra, che cosa ci si può fare, quali app ci sono. Il livello si ricalcola a ogni azione dall'exe vero:
// quello mostrato nella richiesta di permesso è solo un'indicazione.
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
use windows::Win32::Storage::Packaging::Appx::{GetApplicationUserModelId, GetPackageFamilyName};
use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::UI::Shell::{BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, SHGetKnownFolderItem, KF_FLAG_DEFAULT, SIGDN_NORMALDISPLAY};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Livello {
    /// Nemmeno con il permesso.
    Mai,
    /// Si vede negli screenshot.
    Guarda,
    /// Anche clic sinistro e scorrimento.
    Clic,
    Tutto,
}

/// Gli stessi gruppi del computer use di Anthropic: browser e trading solo da guardare, terminali ed editor di codice solo clic.
const BROWSER: &[&str] = &[
    "chrome", "msedge", "firefox", "brave", "opera", "opera_gx", "vivaldi", "arc", "zen", "librewolf", "waterfox", "floorp", "thorium", "chromium", "iexplore", "duckduckgo", "tor", "comet", "dia",
    "palemoon", "seamonkey", "maxthon", "yandex", "browser", "mullvadbrowser", "ungoogled-chromium", "sidekick", "helium", "avastbrowser", "avgbrowser", "ccleanerbrowser", "epic", "slimjet", "whale", "360chrome", "qqbrowser",
];
const TRADING: &[&str] = &["terminal", "terminal64", "metaeditor64", "tws", "ibgateway", "thinkorswim", "tradingview", "ninjatrader", "ctrader", "etoro", "binance", "ledger live", "exodus", "electrum", "trezor suite", "tradestation", "webull"];
const TERMINALI: &[&str] = &[
    "windowsterminal", "openconsole", "conhost", "cmd", "powershell", "pwsh", "powershell_ise", "wsl", "wslhost", "bash", "mintty", "git-bash", "git-cmd", "ubuntu", "debian", "alacritty", "wezterm-gui", "wezterm", "hyper", "tabby", "warp",
    "putty", "kitty", "mobaxterm", "securecrt", "xshell", "conemu", "conemu64", "cmder", "rio", "ghostty", "termius", "contour", "fluentterminal.app",
    // editor di codice: hanno un terminale dentro
    "code", "code - insiders", "vscodium", "codium", "cursor", "windsurf", "zed", "devenv", "blend", "rider64", "idea64", "pycharm64", "webstorm64", "phpstorm64", "clion64", "goland64", "rubymine64", "rustrover64", "datagrip64", "dataspell64",
    "node", "deno", "bun", "py", "pyw", "idle", "irb", "ssh", "telnet", "studio64", "fleet", "sublime_text", "eclipse", "netbeans64", "nvim-qt", "gvim", "emacs", "runemacs", "atom", "positron", "rstudio", "spyder", "thonny", "kiro", "trae", "antigravity", "qtcreator", "matlab", "unity", "unrealeditor",
    // Claude che si preme i pulsanti da solo
    "claude", "codex", "chatgpt",
];
const MAI: &[&str] = &[
    "claude-launcher", "credentialuibroker", "consent", "lockapp", "logonui", "sechealthui", "securityhealthsystray", "securityhealthhost", "useraccountcontrolsettings", "netplwiz",
    // tastiere a schermo: cliccandole si scriverebbe in qualsiasi finestra
    "textinputhost", "osk", "tabtip",
    "1password", "keepass", "keepassxc", "bitwarden", "dashlane", "enpass", "nordpass", "protonpass", "proton pass", "lastpass", "keeper", "keeperpasswordmanager", "authy desktop",
];
const FILE: &[&str] = &["explorer", "totalcmd", "totalcmd64", "doublecmd", "freecommander", "files", "dopus", "xyplorer", "onecommander", "7zfm", "winrar", "winscp", "filezilla"];
const SISTEMA: &[&str] = &["systemsettings", "control", "regedit", "mmc", "taskmgr", "msconfig", "services", "devmgmt", "msinfo32", "dllhost", "rundll32", "gpedit", "perfmon", "resmon", "powertoys.settings"];

/// Programmi che ne fanno girare altri: il permesso vale per quel processo, non per tutto ciò che aprono.
const OSPITI: &[&str] = &["java", "javaw", "wscript", "mshta", "rundll32", "dllhost", "mmc", "electron", "node"];
fn ospite(s: &str) -> bool {
    OSPITI.contains(&s) || s.starts_with("python") || s.starts_with("autohotkey")
}
/// Terminali, editor di codice e interpreti: ciò che si scrive diventa un comando.
fn comandi(s: &str) -> bool {
    TERMINALI.contains(&s) || s.starts_with("python") || s.starts_with("ubuntu")
}

fn stem(file: &str) -> String {
    let f = file.to_lowercase();
    f.strip_suffix(".exe").unwrap_or(&f).to_string()
}
/// `file`: nome dell'exe, con o senza estensione.
pub fn livello(file: &str) -> Livello {
    let s = stem(file);
    let s = s.as_str();
    if MAI.contains(&s) || s.starts_with("claude-schermo") || s.starts_with("claude-launcher") {
        Livello::Mai
    } else if BROWSER.contains(&s) || TRADING.contains(&s) {
        Livello::Guarda
    } else if comandi(s) {
        Livello::Clic
    } else {
        Livello::Tutto
    }
}
/// Che cosa si rischia in più, da dire nella richiesta.
fn rischio(file: &str) -> Option<&'static str> {
    let s = stem(file);
    let s = s.as_str();
    if FILE.contains(&s) {
        Some("Attenzione: da qui si può aprire, modificare o eliminare qualsiasi file.")
    } else if SISTEMA.contains(&s) {
        Some("Attenzione: da qui si possono cambiare le impostazioni di Windows.")
    } else if comandi(s) {
        Some("Attenzione: qui si possono eseguire comandi sul PC.")
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    /// Chiave del permesso: "pkg:<identificativo dell'app>" per lo Store (un pacchetto può avere più app), altrimenti "exe:<percorso>".
    /// Per i programmi che ne ospitano altri c'è in più il processo: "exe:<percorso>#<pid>.<avvio>".
    pub id: String,
    /// Percorso dell'exe, o identificativo dell'app dello Store non ancora aperta.
    pub path: String,
    /// Nome del file, senza cartella.
    pub file: String,
    pub admin: bool,
    /// Nome nel menu Start; None: si legge dal file.
    pub label: Option<String>,
    /// Finestra di console: chi ci gira dentro cambia, ma ci si scrivono comandi.
    pub console: bool,
}
impl App {
    pub fn name(&self) -> String {
        self.label.clone().unwrap_or_else(|| describe(&self.path))
    }
    pub fn livello(&self) -> Livello {
        let l = if self.admin { Livello::Mai } else { livello(&self.file) };
        if self.console && l > Livello::Clic { Livello::Clic } else { l }
    }
    pub fn rischio(&self) -> Option<&'static str> {
        rischio(if self.console { "cmd" } else { &self.file })
    }
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: handle aperto da noi, chiuso una volta sola.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn pid_of(h: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: Windows controlla l'handle; pid è una variabile locale.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}
fn of_pid(pid: u32) -> Option<App> {
    // SAFETY: handle controllati e chiusi da Handle, buffer lunghi quanto dichiarato.
    unsafe {
        let p = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut b = vec![0u16; 2048];
        let mut n = b.len() as u32;
        QueryFullProcessImageNameW(p.0, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).ok()?;
        let path = String::from_utf16_lossy(&b[..n as usize]);
        let file = path.rsplit('\\').next().unwrap_or_default().to_string();
        // il token di un processo più alto non si può leggere: nel dubbio è amministratore
        let mut t = HANDLE::default();
        let admin = match OpenProcessToken(p.0, TOKEN_QUERY, &mut t) {
            Ok(()) => {
                let t = Handle(t);
                let (mut e, mut n) = (TOKEN_ELEVATION::default(), 0);
                GetTokenInformation(t.0, TokenElevation, Some((&mut e as *mut TOKEN_ELEVATION).cast()), size_of::<TOKEN_ELEVATION>() as u32, &mut n).is_err() || e.TokenIsElevated != 0
            }
            Err(_) => true,
        };
        let (mut f, mut m) = (vec![0u16; 256], vec![0u16; 256]);
        let (mut nf, mut nm) = (f.len() as u32, m.len() as u32);
        let text = |b: &[u16], n: u32| String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)]);
        let id = if GetApplicationUserModelId(p.0, &mut nm, Some(PWSTR(m.as_mut_ptr()))).is_ok() {
            pkg_id(&text(&m, nm))
        } else if GetPackageFamilyName(p.0, &mut nf, Some(PWSTR(f.as_mut_ptr()))).is_ok() {
            pkg_id(&format!("{}|{file}", text(&f, nf)))
        } else if ospite(&stem(&file)) {
            let mut t = [FILETIME::default(); 4];
            let [a, b, c, d] = &mut t;
            GetProcessTimes(p.0, a, b, c, d).ok()?;
            format!("exe:{}#{pid}.{:x}{:08x}", path.to_lowercase(), a.dwHighDateTime, a.dwLowDateTime)
        } else {
            format!("exe:{}", path.to_lowercase())
        };
        Some(App { id, path, file, admin, label: None, console: false })
    }
}
/// `aumid`: identificativo dell'app, uguale per quella installata e per il processo aperto.
fn pkg_id(aumid: &str) -> String {
    format!("pkg:{}", aumid.to_lowercase())
}
pub fn class(h: HWND) -> String {
    let mut c = [0u16; 128];
    // SAFETY: buffer lungo quanto dichiarato.
    let n = unsafe { GetClassNameW(h, &mut c) }.max(0) as usize;
    String::from_utf16_lossy(&c[..n])
}
fn title(h: HWND) -> String {
    let mut t = [0u16; 256];
    // SAFETY: buffer lungo quanto dichiarato. Per le finestre degli altri Windows non manda messaggi: non resta in attesa.
    let n = unsafe { GetWindowTextW(h, &mut t) }.max(0) as usize;
    String::from_utf16_lossy(&t[..n])
}
/// Esplora file disegna anche le anteprime delle altre app (barra delle applicazioni, Visualizzazione attività): quelle non sono sue.
fn explorer_own(h: HWND, class: &str) -> bool {
    match class {
        "CabinetWClass" | "ExploreWClass" | "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow" | "TopLevelWindowForOverflowXamlIsland" | "#32768" | "#32770" | "tooltips_class32"
        | "OperationStatusWindow" => true,
        // menu del tasto destro di Windows 11: solo quelli di una cartella o del desktop
        "Microsoft.UI.Content.PopupWindowSiteBridge" | "Xaml_WindowedPopupClass" => {
            // SAFETY: sola lettura.
            let o = unsafe { GetWindow(h, GW_OWNER) }.unwrap_or_default();
            // SAFETY: come sopra.
            !o.is_invalid() && matches!(self::class(unsafe { GetAncestor(o, GA_ROOT) }).as_str(), "CabinetWClass" | "Progman" | "WorkerW")
        }
        _ => false,
    }
}
/// Finestre con dentro le altre app dal vivo. Mentre ci sono Windows può anche mostrare una finestra senza cambiarne l'ordine.
pub fn preview(w: &Win) -> bool {
    let c = w.class.to_lowercase();
    ["tasklistthumbnail", "multitaskingview", "taskswitcher", "xamlexplorerhostisland"].iter().any(|x| c.contains(x))
}
/// Desktop e barra delle applicazioni: sono sempre aperti, non sono una finestra da portare davanti.
pub fn shell(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}
/// La finestra davanti è di un programma avviato come amministratore? Lì Windows non lascia leggere Esc.
pub fn front_admin() -> bool {
    static LAST: std::sync::Mutex<(isize, bool)> = std::sync::Mutex::new((0, false));
    // SAFETY: nessun puntatore.
    let h = unsafe { GetForegroundWindow() };
    if h.is_invalid() {
        return false;
    }
    let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if l.0 != h.0 as isize {
        *l = (h.0 as isize, of_pid(pid_of(h)).is_none_or(|a| a.admin));
    }
    l.1
}

/// App a cui appartiene la finestra principale di `h`. None: non si riesce a sapere, quindi non è consentita.
pub fn of_window(h: HWND) -> Option<App> {
    // SAFETY: solo letture su handle che Windows controlla.
    let root = unsafe { GetAncestor(h, GA_ROOT) };
    let root = if root.is_invalid() { h } else { root };
    let pid = pid_of(root);
    if pid == 0 {
        return None;
    }
    let mut a = of_pid(pid)?;
    let s = stem(&a.file);
    if s != "applicationframehost" {
        let c = class(root);
        if s == "explorer" && !explorer_own(root, &c) {
            return None;
        }
        a.console = c == "ConsoleWindowClass";
        if a.id.contains('#') {
            a.label = Some(format!("{} ({})", describe(&a.path), clean(&title(root), 40)));
        }
        return Some(a);
    }
    // la cornice delle app dello Store è di un processo comune: l'app vera è nella finestra interna
    struct Find(u32, u32);
    unsafe extern "system" fn each(c: HWND, p: LPARAM) -> BOOL {
        // SAFETY: p punta al Find qui sotto, vivo per tutta EnumChildWindows.
        let f = unsafe { &mut *(p.0 as *mut Find) };
        let pid = pid_of(c);
        if pid != 0 && pid != f.0 {
            f.1 = pid;
        }
        (f.1 == 0).into()
    }
    let mut f = Find(pid, 0);
    // SAFETY: each non esce mai con un panico e usa solo il suo Find.
    let _ = unsafe { EnumChildWindows(Some(root), Some(each), LPARAM(&mut f as *mut Find as isize)) };
    (f.1 != 0).then(|| of_pid(f.1)).flatten()
}
/// Come at_point, ma attraverso le anteprime della barra: serve solo a portare via il puntatore, che altrimenti le terrebbe aperte.
pub fn under_preview(p: POINT) -> Option<App> {
    let v = windows();
    if !v.iter().any(preview) {
        return at_point(p);
    }
    v.iter().find(|w| !preview(w) && p.x >= w.rect.left && p.x < w.rect.right && p.y >= w.rect.top && p.y < w.rect.bottom).and_then(|w| of_window(w.h))
}
pub fn at_point(p: POINT) -> Option<App> {
    // SAFETY: nessun puntatore.
    let h = unsafe { WindowFromPoint(p) };
    if h.is_invalid() { None } else { of_window(h) }
}
pub fn in_front() -> Option<App> {
    // SAFETY: nessun puntatore.
    let h = unsafe { GetForegroundWindow() };
    if h.is_invalid() { None } else { of_window(h) }
}

/// Nome dell'app come lo scrive il suo autore, dal file; altrimenti il nome del file.
pub fn describe(path: &str) -> String {
    let file = path.rsplit('\\').next().unwrap_or(path);
    let plain = file.strip_suffix(".exe").or(file.strip_suffix(".EXE")).unwrap_or(file).to_string();
    if stem(file) == "explorer" {
        return "Esplora file, desktop e barra delle applicazioni".into();
    }
    version_name(path).map(|s| clean(&s, 60)).filter(|s| !s.is_empty()).unwrap_or(plain)
}
fn version_name(path: &str) -> Option<String> {
    let w = wide(path);
    // SAFETY: buffer lungo quanto chiesto da Windows; i puntatori resi da VerQueryValueW stanno dentro b, che vive fino alla fine.
    unsafe {
        let n = GetFileVersionInfoSizeW(PCWSTR(w.as_ptr()), None);
        if n == 0 {
            return None;
        }
        let mut b = vec![0u8; n as usize];
        GetFileVersionInfoW(PCWSTR(w.as_ptr()), None, n, b.as_mut_ptr().cast()).ok()?;
        let ask = |k: &str| {
            let (k, mut p, mut n) = (wide(k), std::ptr::null_mut::<c_void>(), 0u32);
            (VerQueryValueW(b.as_ptr().cast(), PCWSTR(k.as_ptr()), &mut p, &mut n).as_bool() && !p.is_null() && n > 0).then_some((p, n as usize))
        };
        ask("\\").filter(|(_, n)| *n >= size_of::<VS_FIXEDFILEINFO>())?;
        let (p, n) = ask("\\VarFileInfo\\Translation").filter(|(_, n)| *n >= 4)?;
        let _ = n;
        let (lang, code) = (p.cast::<u16>().read_unaligned(), p.cast::<u16>().add(1).read_unaligned());
        let (p, n) = ask(&format!("\\StringFileInfo\\{lang:04x}{code:04x}\\FileDescription"))?;
        let t: Vec<u16> = (0..n).map(|i| p.cast::<u16>().add(i).read_unaligned()).take_while(|c| *c != 0).collect();
        Some(String::from_utf16_lossy(&t))
    }
}
/// Testo che viene da fuori, per una riga di una nostra finestra: niente a capo, caratteri invisibili o che invertono la scrittura.
pub fn clean(s: &str, max: usize) -> String {
    let t: String = s
        .chars()
        .map(|c| if c.is_whitespace() || c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{61c}' | '\u{ad}' | '\u{2800}' | '\u{3164}' | '\u{115f}' | '\u{1160}' | '\u{ffa0}' | '\u{180e}'))
        .collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= max { t } else { t.chars().take(max - 1).chain(['…']).collect() }
}

/// Finestra visibile, dall'alto verso il basso.
#[derive(Clone)]
pub struct Win {
    pub h: HWND,
    pub rect: RECT,
    pub style: WINDOW_EX_STYLE,
    pub class: String,
    pub title: String,
}
/// Tutte le finestre principali visibili. FindWindowEx, non EnumWindows: quello salta il menu Start, le notifiche e altre parti di Windows.
pub fn windows() -> Vec<Win> {
    let mut out: Vec<Win> = vec![];
    let mut last: Option<HWND> = None;
    let mut again = 0;
    let mine = std::process::id();
    // SAFETY: letture su handle che Windows controlla, buffer lunghi quanto dichiarato. Il limite ferma un giro senza fine se l'elenco cambia.
    unsafe {
        for _ in 0..5000 {
            let h = FindWindowExW(None, last, PCWSTR::null(), PCWSTR::null()).unwrap_or_default();
            if h.is_invalid() {
                // l'ultima vista si è chiusa intanto: non è la fine dell'elenco, si ricomincia
                if again < 5 && last.is_some_and(|l| !IsWindow(Some(l)).as_bool()) {
                    again += 1;
                    last = None;
                    out.clear();
                    continue;
                }
                break;
            }
            last = Some(h);
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || pid_of(h) == mine || out.iter().any(|w| w.h == h) {
                continue;
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
            if cloaked != 0 {
                continue;
            }
            let mut r = RECT::default();
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut r as *mut RECT).cast(), size_of::<RECT>() as u32).is_err() && GetWindowRect(h, &mut r).is_err() {
                continue;
            }
            if r.right <= r.left || r.bottom <= r.top {
                continue;
            }
            out.push(Win { h, rect: r, style: WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32), class: class(h), title: title(h) });
        }
    }
    out
}

/// App installata, dalla cartella Applicazioni di Windows (la stessa del menu Start).
#[derive(Clone, Debug)]
pub struct Voce {
    pub name: String,
    pub aumid: String,
    pub exe: Option<String>,
}
impl Voce {
    pub fn app(&self) -> Option<App> {
        if let Some(e) = &self.exe {
            return Some(App { id: format!("exe:{}", e.to_lowercase()), path: e.clone(), file: e.rsplit('\\').next().unwrap_or(e).to_string(), admin: false, label: None, console: false });
        }
        let (family, _) = self.aumid.split_once('!')?;
        // l'exe si saprà quando parte: intanto il nome del pacchetto, per il livello da mostrare
        let name = family.split('_').next().unwrap_or(family).rsplit('.').next().unwrap_or(family);
        Some(App { id: pkg_id(&self.aumid), path: self.aumid.clone(), file: name.to_string(), admin: false, label: Some(clean(&self.name, 60)), console: false })
    }
}
impl Voce {
    /// Nomi con cui la si può chiedere: quello del menu Start (nella lingua di Windows), quello del pacchetto senza "Windows", quello dell'exe.
    pub fn names(&self) -> Vec<String> {
        let mut v = vec![self.name.clone()];
        if let Some(e) = &self.exe {
            v.push(stem(e.rsplit('\\').next().unwrap_or(e)));
        } else if let Some((f, _)) = self.aumid.split_once('!') {
            let last = f.split('_').next().unwrap_or(f).rsplit('.').next().unwrap_or(f).to_string();
            v.extend(last.strip_prefix("Windows").filter(|x| !x.is_empty()).map(String::from));
            v.push(last);
        }
        v
    }
}
const AUMID: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
const TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };
pub fn installed() -> Vec<Voce> {
    let mut out = vec![];
    // SAFETY: COM è già pronto in questo thread (main); le stringhe rese da Windows si liberano con CoTaskMemFree.
    unsafe {
        let take = |p: PWSTR| {
            let s = p.to_string().unwrap_or_default();
            windows::Win32::System::Com::CoTaskMemFree(Some(p.0.cast()));
            s
        };
        let Ok(dir) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else { return out };
        let Ok(list) = dir.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return out };
        loop {
            let mut one = [None];
            if list.Next(&mut one, None).is_err() {
                break;
            }
            let Some(i) = one[0].take() else { break };
            use windows::core::Interface;
            let Ok(i2) = i.cast::<IShellItem2>() else { continue };
            let name = i.GetDisplayName(SIGDN_NORMALDISPLAY).map(take).unwrap_or_default();
            let aumid = i2.GetString(&AUMID).map(take).unwrap_or_default();
            let exe = i2.GetString(&TARGET).map(take).ok().filter(|e| e.to_lowercase().ends_with(".exe") && e.contains(":\\"));
            if !name.is_empty() && !aumid.is_empty() {
                out.push(Voce { name, aumid, exe });
            }
        }
    }
    out
}

fn key(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}
/// Quanto `ask` somiglia ai nomi di un'app: 3 uguale, 2 comincia, 1 contiene.
pub fn score<S: AsRef<str>>(ask: &str, names: &[S]) -> u8 {
    let a = key(ask.strip_suffix(".exe").unwrap_or(ask));
    if a.is_empty() {
        return 0;
    }
    names.iter().map(|n| key(n.as_ref())).map(|n| if n == a { 3 } else if n.starts_with(&a) { 2 } else if a.len() >= 3 && n.contains(&a) { 1 } else { 0 }).max().unwrap_or(0)
}

/// Apre un'app senza argomenti, tramite Esplora file: se fosse figlia nostra, Claude Code la chiuderebbe insieme alla sessione, con il lavoro non salvato.
pub fn start(a: &App) -> Result<(), String> {
    let what = if a.id.contains('#') {
        return Err("this app cannot be started from here: ask the user to open it".into());
    } else if a.id.starts_with("exe:") {
        a.path.clone()
    } else {
        let aumid = if a.path.contains('!') { a.path.clone() } else { installed().into_iter().find(|v| v.app().is_some_and(|x| x.id == a.id)).map(|v| v.aumid).ok_or("this app cannot be started from here: ask the user to open it")? };
        format!("shell:AppsFolder\\{aumid}")
    };
    if what.contains('"') {
        return Err("invalid path".into());
    }
    let win = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    std::process::Command::new(format!("{win}\\explorer.exe")).raw_arg(format!("\"{what}\"")).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn livelli() {
        for (f, l) in [
            ("chrome.exe", Livello::Guarda), ("MSEDGE.EXE", Livello::Guarda), ("terminal64.exe", Livello::Guarda), ("WindowsTerminal.exe", Livello::Clic), ("Code.exe", Livello::Clic),
            ("Code - Insiders.exe", Livello::Clic), ("claude.exe", Livello::Clic), ("python3.13.exe", Livello::Clic), ("notepad.exe", Livello::Tutto), ("explorer.exe", Livello::Tutto), ("Claude-Launcher.exe", Livello::Mai),
            ("pythonw.exe", Livello::Clic), ("ubuntu2204.exe", Livello::Clic), ("node.exe", Livello::Clic), ("TextInputHost.exe", Livello::Mai), ("claude-schermo-0123.exe", Livello::Mai), ("KeePassXC.exe", Livello::Mai), ("CredentialUIBroker.exe", Livello::Mai),
        ] {
            assert_eq!(livello(f), l, "{f}");
        }
        let a = App { id: "exe:x".into(), path: "x".into(), file: "notepad.exe".into(), admin: true, label: None, console: false };
        assert_eq!(a.livello(), Livello::Mai);
        // in una console si scrivono comandi, chiunque ci giri dentro
        let a = App { admin: false, console: true, ..a };
        assert_eq!((a.livello(), a.rischio().is_some_and(|r| r.contains("comandi"))), (Livello::Clic, true));
        assert_eq!(App { file: "chrome.exe".into(), ..a }.livello(), Livello::Guarda);
        assert!(Livello::Mai < Livello::Guarda && Livello::Guarda < Livello::Clic && Livello::Clic < Livello::Tutto);
        // un nome è in un gruppo solo
        let all: Vec<_> = BROWSER.iter().chain(TRADING).chain(TERMINALI).chain(MAI).collect();
        for x in &all {
            assert_eq!(all.iter().filter(|y| y == &x).count(), 1, "{x}");
            assert_eq!(**x, x.to_lowercase());
        }
    }
    #[test]
    fn rischi() {
        assert!(rischio("explorer.exe").unwrap().contains("qualsiasi file"));
        assert!(rischio("regedit.exe").unwrap().contains("Windows"));
        assert!(rischio("pwsh.exe").unwrap().contains("comandi"));
        assert!(rischio("pythonw.exe").unwrap().contains("comandi"));
        assert_eq!(rischio("notepad.exe"), None);
    }
    #[test]
    fn testo_pulito() {
        assert_eq!(clean("a\r\n\r\nProgramma:\tb\u{202e}c\u{200b}", 50), "a Programma: bc");
        assert_eq!(clean("a\u{2800}\u{3164}b", 9), "ab");
        assert_eq!(clean("abcdef", 4), "abc…");
    }
    #[test]
    fn nomi() {
        assert_eq!(score("Notepad", &["Blocco note", "notepad.exe"]), 2);
        assert_eq!(score("blocco note", &["Blocco note"]), 3);
        assert_eq!(score("notepad", &["Blocco note", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"]), 1);
        assert_eq!(score("", &["x"]), 0);
        assert_eq!(score("!!", &["x"]), 0);
        assert_eq!(score("no", &["Blocco note"]), 0);
    }
    #[test]
    fn app_dello_store() {
        let v = Voce { name: "Terminale".into(), aumid: "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into(), exe: None };
        let a = v.app().unwrap();
        assert_eq!((a.id.as_str(), a.livello()), ("pkg:microsoft.windowsterminal_8wekyb3d8bbwe!app", Livello::Clic));
        assert_eq!(a.name(), "Terminale");
        assert_eq!(v.names(), ["Terminale", "Terminal", "WindowsTerminal"]);
        assert!(Voce { name: "x".into(), aumid: "Chrome".into(), exe: None }.app().is_none());
    }
    #[test]
    fn questo_processo() {
        let a = of_pid(std::process::id()).unwrap();
        assert!(a.id.starts_with("exe:") && a.file.starts_with("claude_schermo"), "{a:?}");
        assert!(of_pid(0).is_none());
        let n = describe(&format!("{}\\System32\\notepad.exe", std::env::var("SystemRoot").unwrap()));
        assert!(!n.is_empty());
    }
}
