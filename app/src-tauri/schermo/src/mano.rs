// Mouse e tastiera. Ogni gesto chiede a `Freno` se può andare avanti: prima di ogni clic e di ogni carattere.
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::Duration;
use windows::Win32::Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Preso mentre mandiamo un nostro Esc: così quello dell'utente non si confonde e non si perde.
static ESC: Mutex<()> = Mutex::new(());
fn esc_now() -> bool {
    // SAFETY: nessun puntatore.
    unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000 != 0 }
}
/// L'utente sta premendo Esc?
pub fn esc_down() -> bool {
    let _g = ESC.lock().unwrap_or_else(|e| e.into_inner());
    esc_now()
}
/// Il nostro Esc. Se l'utente lo sta già premendo vale il suo: ferma tutto.
fn escape(always: bool) -> Result<(), String> {
    let _g = ESC.lock().unwrap_or_else(|e| e.into_inner());
    if esc_now() {
        crate::STOP.store(true, SeqCst);
        if !always {
            return Err(crate::STOPPED.into());
        }
    }
    let r = send(&[press(VK_ESCAPE.0, false), press(VK_ESCAPE.0, true)]);
    // finché Windows non l'ha elaborato risulta premuto. Se dopo 100 ms lo è ancora, è l'utente
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(10));
        if !esc_now() {
            break;
        }
    }
    r
}
/// Tasto sinistro tenuto premuto da noi.
static HELD: AtomicBool = AtomicBool::new(false);

pub trait Freno {
    /// Errore se l'utente ha fermato tutto o la chiamata è stata annullata.
    fn go(&self) -> Result<(), String>;
    /// Si può cliccare qui?
    fn point(&self, p: POINT) -> Result<(), String>;
    /// Si può scrivere nella finestra in primo piano?
    fn keys(&self) -> Result<(), String>;
}

/// Aspetta a pezzi, per fermarsi subito.
pub fn pause(f: &dyn Freno, ms: u64) -> Result<(), String> {
    let end = crate::now() + ms;
    loop {
        f.go()?;
        let left = end.saturating_sub(crate::now());
        if left == 0 {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(left.min(15)));
    }
}

fn send(i: &[INPUT]) -> Result<(), String> {
    // SAFETY: elenco di strutture complete, con la loro misura.
    let n = unsafe { SendInput(i, size_of::<INPUT>() as i32) };
    if n as usize == i.len() { Ok(()) } else { Err("Windows refused the input (a protected window may be in front)".into()) }
}
fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}
fn key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

/// Coordinate assolute di SendInput (0-65535 su tutti gli schermi insieme) per il centro di un pixel.
pub fn absolute(p: i32, start: i32, len: i32) -> i32 {
    (((p - start) as i64 * 65536 + 32768) / len.max(1) as i64) as i32
}
fn cursor() -> POINT {
    let mut p = POINT::default();
    // SAFETY: variabile locale.
    let _ = unsafe { GetCursorPos(&mut p) };
    p
}
fn near(a: POINT, b: POINT) -> bool {
    (a.x - b.x).abs() <= 2 && (a.y - b.y).abs() <= 2
}
fn jump(p: POINT) -> Result<(), String> {
    // SAFETY: nessun puntatore.
    let (x, y, w, h) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) };
    send(&[mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, absolute(p.x, x, w), absolute(p.y, y, h), 0)])
}
const MOVED: &str = "the user moved the mouse, so the action was stopped. Take a new screenshot before trying again";

pub fn go_to(f: &dyn Freno, p: POINT) -> Result<(), String> {
    f.go()?;
    f.point(p)?;
    jump(p)?;
    pause(f, 45)?;
    if !near(cursor(), p) {
        return Err(MOVED.into());
    }
    // passandoci sopra può essere comparso qualcosa
    f.point(p)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tasto {
    Sinistro,
    Destro,
    Centrale,
}
fn flags(b: Tasto) -> (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS) {
    // SendInput parla dei tasti fisici: se l'utente li ha scambiati, il principale è il destro
    // SAFETY: nessun puntatore.
    let swap = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    match b {
        Tasto::Centrale => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        b if (b == Tasto::Destro) != swap => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
    }
}
pub fn click(f: &dyn Freno, p: POINT, b: Tasto, times: u32) -> Result<(), String> {
    go_to(f, p)?;
    let (down, up) = flags(b);
    for i in 0..times {
        if i > 0 {
            pause(f, 60)?;
            if !near(cursor(), p) {
                return Err(MOVED.into());
            }
        }
        f.go()?;
        f.point(p)?;
        // insieme: il tasto non resta mai premuto a metà
        send(&[mouse(down, 0, 0, 0), mouse(up, 0, 0, 0)])?;
    }
    Ok(())
}
pub fn drag(f: &dyn Freno, a: POINT, b: POINT) -> Result<(), String> {
    f.point(b)?;
    go_to(f, a)?;
    let (down, up) = flags(Tasto::Sinistro);
    HELD.store(true, SeqCst);
    send(&[mouse(down, 0, 0, 0)])?;
    let run = || -> Result<(), String> {
        pause(f, 80)?;
        const N: i32 = 24;
        for i in 1..=N {
            let p = POINT { x: a.x + (b.x - a.x) * i / N, y: a.y + (b.y - a.y) * i / N };
            jump(p)?;
            pause(f, 12)?;
            if !near(cursor(), p) {
                return Err(MOVED.into());
            }
        }
        pause(f, 120)?;
        f.point(b)
    };
    let r = run();
    if r.is_err() {
        // Esc annulla il trascinamento: lasciando e basta, l'oggetto cadrebbe dove capita
        let _ = escape(true);
        std::thread::sleep(Duration::from_millis(30));
    }
    let u = send(&[mouse(up, 0, 0, 0)]);
    if u.is_ok() {
        HELD.store(false, SeqCst);
    }
    r.and(u)
}
/// Rilascia il tasto se è rimasto premuto (Windows può rifiutare il rilascio, per esempio sulla richiesta di amministratore).
pub fn release() {
    if HELD.swap(false, SeqCst) {
        let _ = escape(true);
        std::thread::sleep(Duration::from_millis(30));
        let _ = send(&[mouse(flags(Tasto::Sinistro).1, 0, 0, 0)]);
    }
}
/// Uscendo: un trascinamento in corso si annulla da solo appena vede CANCEL; altrimenti ci si pensa qui.
pub fn leave() {
    for _ in 0..25 {
        if !HELD.load(SeqCst) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    release();
}
pub fn scroll(f: &dyn Freno, p: POINT, dir: &str, n: i32) -> Result<(), String> {
    let (flag, sign) = match dir {
        "up" => (MOUSEEVENTF_WHEEL, 1),
        "down" => (MOUSEEVENTF_WHEEL, -1),
        "right" => (MOUSEEVENTF_HWHEEL, 1),
        "left" => (MOUSEEVENTF_HWHEEL, -1),
        _ => return Err("scroll_direction must be up, down, left or right".into()),
    };
    go_to(f, p)?;
    let mut to = 2u32;
    // SAFETY: Windows scrive un numero nella variabile locale.
    let _ = unsafe { SystemParametersInfoW(SPI_GETMOUSEWHEELROUTING, 0, Some((&mut to as *mut u32).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    for _ in 0..n.clamp(1, 30) {
        // la rotella va dov'è il puntatore, non dov'era
        if !near(cursor(), p) {
            return Err(MOVED.into());
        }
        f.point(p)?;
        if to == 0 {
            f.keys()?; // impostato in Windows: va alla finestra davanti
        }
        send(&[mouse(flag, 0, 0, 120 * sign)])?;
        pause(f, 25)?;
    }
    Ok(())
}

// ---------- tastiera ----------
fn extended(vk: u16) -> bool {
    matches!(VIRTUAL_KEY(vk), VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_INSERT | VK_DELETE | VK_APPS | VK_RCONTROL | VK_RMENU | VK_DIVIDE | VK_NUMLOCK)
}
fn press(vk: u16, up: bool) -> INPUT {
    // SAFETY: nessun puntatore.
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    let mut fl = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    if extended(vk) {
        fl |= KEYEVENTF_EXTENDEDKEY;
    }
    key(vk, scan, fl)
}
/// Aspetta che l'app abbia letto i tasti. Se arrivano più in fretta di così il Blocco note di Windows 11 ne perde e ne scambia:
/// li interpreta con lo stato della tastiera di quando li legge, non di quando sono stati premuti.
fn settle() -> Result<(), String> {
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // due volte: il primo messaggio può passare davanti ai tasti ancora in coda, il secondo arriva dopo che li ha presi
    for _ in 0..2 {
        std::thread::sleep(Duration::from_millis(4));
        // SAFETY: g vive per tutta la chiamata; WM_NULL non fa niente e non porta puntatori.
        let late = unsafe {
            let h = match GetGUIThreadInfo(0, &mut g) {
                Ok(()) if !g.hwndFocus.is_invalid() => g.hwndFocus,
                _ => GetForegroundWindow(),
            };
            !h.is_invalid() && SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 3000, None).0 == 0 && IsHungAppWindow(h).as_bool()
        };
        if late {
            return Err("the app is not responding: tell the user".into());
        }
    }
    Ok(())
}
/// Premuto e rilasciato, un passo alla volta: insieme, con il PC carico, qualche tasto si perde ancora.
fn stroke(down: INPUT, up: INPUT) -> Result<(), String> {
    send(&[down])?;
    let r = settle();
    send(&[up])?;
    r?;
    settle()
}
fn tap(vk: u16, mods: &[u16]) -> Result<(), String> {
    if vk == VK_ESCAPE.0 && mods.is_empty() {
        return escape(false);
    }
    if mods.is_empty() {
        return stroke(press(vk, false), press(vk, true));
    }
    // tutto insieme: i modificatori non restano premuti
    let v: Vec<INPUT> = mods.iter().map(|m| press(*m, false)).chain([press(vk, false), press(vk, true)]).chain(mods.iter().rev().map(|m| press(*m, true))).collect();
    send(&v)?;
    settle()
}
/// "ctrl+shift+s" -> modificatori e tasto. `char_vk` dice il tasto di un carattere sulla tastiera in uso.
pub fn parse(s: &str, char_vk: &dyn Fn(char) -> Option<(u16, Vec<u16>)>) -> Result<(Vec<u16>, u16), String> {
    let t = s.trim();
    let bad = || format!("unknown key: {s}");
    let (head, last) = if t == "+" {
        ("", "+")
    } else if let Some(h) = t.strip_suffix("++") {
        (h, "+")
    } else {
        t.rsplit_once('+').unwrap_or(("", t))
    };
    let mut mods: Vec<u16> = vec![];
    for m in head.split('+').filter(|_| !head.is_empty()) {
        let vk = match m.trim().to_lowercase().as_str() {
            "ctrl" | "control" => VK_CONTROL.0,
            "shift" => VK_SHIFT.0,
            "alt" => VK_MENU.0,
            "win" | "super" | "meta" | "cmd" | "windows" => VK_LWIN.0,
            _ => return Err(bad()),
        };
        if !mods.contains(&vk) {
            mods.push(vk);
        }
    }
    let l = last.trim().to_lowercase().replace(['_', ' ', '-'], if last.trim().chars().count() == 1 { "-" } else { "" });
    let vk = match if last.trim().chars().count() == 1 { last.trim() } else { l.as_str() } {
        "enter" | "return" | "kpenter" => VK_RETURN.0,
        "tab" => VK_TAB.0,
        "esc" | "escape" => VK_ESCAPE.0,
        "space" => VK_SPACE.0,
        "backspace" => VK_BACK.0,
        "delete" | "del" => VK_DELETE.0,
        "insert" | "ins" => VK_INSERT.0,
        "home" => VK_HOME.0,
        "end" => VK_END.0,
        "pageup" | "pgup" | "prior" => VK_PRIOR.0,
        "pagedown" | "pgdn" | "next" => VK_NEXT.0,
        "left" | "arrowleft" => VK_LEFT.0,
        "right" | "arrowright" => VK_RIGHT.0,
        "up" | "arrowup" => VK_UP.0,
        "down" | "arrowdown" => VK_DOWN.0,
        "menu" | "apps" | "contextmenu" => VK_APPS.0,
        "win" | "super" | "meta" | "cmd" | "windows" => VK_LWIN.0,
        "printscreen" | "print" | "prtsc" | "snapshot" => VK_SNAPSHOT.0,
        x if x.len() > 1 && x.starts_with('f') && x[1..].parse::<u16>().is_ok_and(|n| (1..=24).contains(&n)) => VK_F1.0 + x[1..].parse::<u16>().unwrap() - 1,
        x if x.chars().count() == 1 => {
            let c = x.chars().next().unwrap().to_lowercase().next().unwrap();
            let (vk, need) = char_vk(c).ok_or_else(bad)?;
            for m in need {
                if !mods.contains(&m) {
                    mods.push(m);
                }
            }
            vk
        }
        _ => return Err(bad()),
    };
    Ok((mods, vk))
}
/// Combinazioni che escono dall'app in primo piano: aprirebbero o porterebbero davanti qualcosa senza permesso.
pub fn blocked(mods: &[u16], vk: u16) -> bool {
    let (c, a) = (mods.contains(&VK_CONTROL.0), mods.contains(&VK_MENU.0));
    let win = |k: u16| k == VK_LWIN.0 || k == VK_RWIN.0;
    win(vk) || mods.iter().any(|m| win(*m)) || vk == VK_SNAPSHOT.0 || vk == VK_ESCAPE.0 && !mods.is_empty() || (vk == VK_TAB.0 || vk == VK_SPACE.0) && a || vk == VK_DELETE.0 && c && a
}
fn char_vk(c: char) -> Option<(u16, Vec<u16>)> {
    let mut b = [0u16; 2];
    let u = c.encode_utf16(&mut b);
    if u.len() != 1 {
        return None;
    }
    // SAFETY: nessun puntatore.
    let r = unsafe { VkKeyScanExW(u[0], GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None))) };
    if r == -1 {
        return None;
    }
    let (vk, st) = ((r & 0xff) as u16, (r >> 8) & 0xff);
    let m = [(1, VK_SHIFT.0), (2, VK_CONTROL.0), (4, VK_MENU.0)].iter().filter(|(b, _)| st & b != 0).map(|x| x.1).collect();
    Some((vk, m))
}
/// Un altro programma ha preso questa combinazione per sé, in tutto Windows? Per saperlo si prova a prenderla per un attimo.
fn taken(mods: &[u16], vk: u16) -> bool {
    let function = (VK_F1.0..=VK_F24.0).contains(&vk) && vk != VK_F12.0;
    if mods.is_empty() && !function {
        return false;
    }
    let m = [(VK_MENU.0, MOD_ALT), (VK_CONTROL.0, MOD_CONTROL), (VK_SHIFT.0, MOD_SHIFT)].iter().filter(|x| mods.contains(&x.0)).fold(MOD_NOREPEAT, |a, x| a | x.1);
    const ID: i32 = 0x5C4E;
    // SAFETY: nessun puntatore; la combinazione si lascia subito.
    unsafe {
        match RegisterHotKey(None, ID, m, vk as u32) {
            Ok(()) => {
                let _ = UnregisterHotKey(None, ID);
                false
            }
            Err(e) => e.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult(),
        }
    }
}
pub fn combo(f: &dyn Freno, s: &str, times: u32) -> Result<(), String> {
    f.go()?;
    f.keys()?;
    let (mods, vk) = parse(s, &char_vk)?;
    if blocked(&mods, vk) {
        return Err(format!("{s} is blocked because it leaves the current app. Use open_application to switch apps"));
    }
    for i in 0..times.clamp(1, 50) {
        if i > 0 {
            pause(f, 30)?;
        }
        f.go()?;
        f.keys()?;
        if taken(&mods, vk) {
            return Err(format!("{s} is a global shortcut of another program, so it was not pressed. Use the app's menus instead"));
        }
        tap(vk, &mods)?;
    }
    Ok(())
}
/// Scrive il testo; se si ferma dice quanti caratteri ha già scritto.
pub fn write(f: &dyn Freno, text: &str) -> Result<(), String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if let Some(c) = text.chars().find(|c| c.is_control() && !matches!(c, '\n' | '\t')) {
        return Err(format!("text contains a control character (U+{:04X}): use the key action", c as u32));
    }
    for (i, c) in text.chars().enumerate() {
        let r = f.go().and_then(|_| f.keys()).and_then(|_| match c {
            '\n' => tap(VK_RETURN.0, &[]),
            '\t' => tap(VK_TAB.0, &[]),
            c => {
                let mut b = [0u16; 2];
                for u in c.encode_utf16(&mut b).iter() {
                    stroke(key(0, *u, KEYEVENTF_UNICODE), key(0, *u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP))?;
                }
                Ok(())
            }
        });
        r.map_err(|e| format!("{e} ({i} characters were already typed)"))?;
        std::thread::sleep(Duration::from_millis(if matches!(c, '\n' | '\t') { 25 } else { 10 }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn it(c: char) -> Option<(u16, Vec<u16>)> {
        match c {
            'a'..='z' | '0'..='9' => Some((c.to_ascii_uppercase() as u16, vec![])),
            '+' => Some((0xBB, vec![])),
            '@' => Some((0xC0, vec![VK_CONTROL.0, VK_MENU.0])),
            _ => None,
        }
    }
    #[test]
    fn tasti() {
        let p = |s: &str| parse(s, &it);
        assert_eq!(p("ctrl+S"), Ok((vec![VK_CONTROL.0], b'S' as u16)));
        assert_eq!(p("Ctrl + Shift + F5"), Ok((vec![VK_CONTROL.0, VK_SHIFT.0], VK_F5.0)));
        assert_eq!(p("Page_Down"), Ok((vec![], VK_NEXT.0)));
        assert_eq!(p("Return"), Ok((vec![], VK_RETURN.0)));
        assert_eq!(p("+"), Ok((vec![], 0xBB)));
        assert_eq!(p("ctrl++"), Ok((vec![VK_CONTROL.0], 0xBB)));
        assert_eq!(p("f24"), Ok((vec![], VK_F24.0)));
        assert_eq!(p("f"), Ok((vec![], b'F' as u16)));
        assert_eq!(p("@").unwrap().0, vec![VK_CONTROL.0, VK_MENU.0]);
        for s in ["", "f25", "f0", "foo", "foo+a", "ctrl+", "ctrl+a+b", "€"] {
            assert!(p(s).is_err(), "{s}");
        }
    }
    #[test]
    fn tasti_bloccati() {
        for s in ["win", "super+r", "win+shift+s", "ctrl+esc", "ctrl+shift+esc", "alt+tab", "alt+shift+tab", "ctrl+alt+tab", "alt+esc", "shift+esc", "alt+space", "printscreen", "alt+print", "ctrl+alt+del"] {
            let (m, k) = parse(s, &it).unwrap();
            assert!(blocked(&m, k), "{s}");
        }
        for s in ["esc", "ctrl+space", "tab", "ctrl+tab", "alt+f4", "ctrl+c", "enter", "delete", "alt+enter"] {
            let (m, k) = parse(s, &it).unwrap();
            assert!(!blocked(&m, k), "{s}");
        }
    }
    #[test]
    fn scorciatoie_degli_altri() {
        let (m, k) = (vec![VK_CONTROL.0, VK_MENU.0, VK_SHIFT.0], VK_F23.0);
        assert!(!taken(&m, k) && !taken(&[], b'A' as u16));
        // SAFETY: prova; la combinazione finisce con questo thread.
        unsafe { RegisterHotKey(None, 1, MOD_CONTROL | MOD_ALT | MOD_SHIFT, k as u32) }.unwrap();
        assert!(taken(&m, k));
        // SAFETY: come sopra.
        unsafe { UnregisterHotKey(None, 1) }.unwrap();
        assert!(!taken(&m, k));
    }
    #[test]
    fn posizione_esatta() {
        // come la calcola Windows: assoluta * larghezza / 65536
        for (start, len) in [(0, 1920), (-2560, 4480), (0, 1366), (-1080, 7680), (0, 3840)] {
            for p in start..start + len {
                let a = absolute(p, start, len) as i64;
                assert_eq!(start + (a * len as i64 / 65536) as i32, p, "{start} {len}");
            }
        }
    }
    struct Prova {
        go: bool,
        ok: bool,
        n: Cell<u32>,
    }
    impl Freno for Prova {
        fn go(&self) -> Result<(), String> {
            if self.go { Ok(()) } else { Err("fermo".into()) }
        }
        fn point(&self, _: POINT) -> Result<(), String> {
            self.n.set(self.n.get() + 1);
            if self.ok { Ok(()) } else { Err("negato".into()) }
        }
        fn keys(&self) -> Result<(), String> {
            self.point(POINT::default())
        }
    }
    /// Senza permesso, o fermati dall'utente, non parte neanche un evento: il cursore vero resta dov'è.
    #[test]
    fn senza_permesso_niente() {
        let (a, b) = (POINT { x: 1, y: 1 }, POINT { x: 9, y: 9 });
        for f in [Prova { go: true, ok: false, n: Cell::new(0) }, Prova { go: false, ok: false, n: Cell::new(0) }] {
            let e = if f.go { "negato" } else { "fermo" };
            assert_eq!(click(&f, a, Tasto::Sinistro, 2), Err(e.into()));
            assert!(drag(&f, a, b).is_err());
            assert_eq!(scroll(&f, a, "down", 3), Err(e.into()));
            assert_eq!(combo(&f, "ctrl+s", 1), Err(e.into()));
            assert_eq!(write(&f, "ciao"), Err(format!("{e} (0 characters were already typed)")));
        }
        let f = Prova { go: true, ok: true, n: Cell::new(0) };
        assert!(write(&f, "a\u{1b}[31m").unwrap_err().contains("001B"));
        assert!(combo(&f, "win+r", 1).unwrap_err().contains("blocked"));
        assert!(scroll(&f, a, "boh", 1).is_err());
        assert!(pause(&f, 30).is_ok());
    }
}
