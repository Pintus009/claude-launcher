// Le due finestre che vede l'utente: la richiesta di permesso e l'avviso in alto mentre Claude usa il PC.
// La richiesta è una TaskDialog di Windows: segue tema, scala e lettori di schermo da sola.
use crate::app::{self, clean, App, Livello};
use crate::{mano, now, CANCEL, STOP};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering::SeqCst};
use windows::core::{w, HRESULT, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForMonitor;
use windows::Win32::UI::WindowsAndMessaging::*;

const SI: i32 = 101;
const NO: i32 = 102;
/// Senza risposta vale Nega.
const ATTESA: u32 = 5 * 60 * 1000;
/// Consenti si accende dopo un attimo: la finestra può comparire proprio sotto un clic.
const PRUDENZA: u32 = 700;

/// Che cosa scrive la finestra: titolo, testo, avviso in fondo.
pub fn text(name: &str, a: &App, reason: &str, project: &str) -> (String, String, String) {
    let name = clean(name, 60);
    let can = match a.livello() {
        Livello::Guarda => "Potrà solo vedere questa app, non cliccare né scrivere.",
        Livello::Clic => "Potrà vedere questa app, cliccare e scorrere, ma non scrivere.",
        _ => "Potrà vedere questa app, cliccare, scrivere e usare le scorciatoie da tastiera.",
    };
    let mut t = format!("{can} Vale per questa sessione: mentre Claude usa il PC, Esc ferma tutto e toglie il permesso.\n\nProgramma: {}\n", clean(&a.path, 200));
    if !project.is_empty() {
        t.push_str(&format!("Sessione: {}\n", clean(project, 60)));
    }
    // per ultimo e senza virgolette sue: ciò che scrive Claude non può sembrare una delle righe sopra
    let reason = clean(reason, 240).replace(['«', '»'], "\"");
    t.push_str(&format!("Motivo scritto da Claude: «{}»", if reason.is_empty() { "nessuno" } else { &reason }));
    let foot = a.rischio().unwrap_or("Le immagini di quest'app vanno ad Anthropic, come il resto della conversazione.").to_string();
    (format!("Claude può usare {name}?"), t, foot)
}

unsafe extern "system" fn dialog(h: HWND, msg: TASKDIALOG_NOTIFICATIONS, wp: WPARAM, _: LPARAM, _: isize) -> HRESULT {
    // SAFETY: h è la nostra finestra, viva mentre Windows chiama questa funzione.
    unsafe {
        match msg {
            TDN_CREATED => {
                // Claude Code avvia i server con «finestre nascoste», e Windows lo applica alla prima ShowWindow del processo:
                // la richiesta resterebbe invisibile fino alla scadenza. Questa la consuma
                let _ = ShowWindow(h, SW_SHOWNORMAL);
                SendMessageW(h, TDM_ENABLE_BUTTON.0 as u32, Some(WPARAM(SI as usize)), Some(LPARAM(0)));
                // l'app aperta sotto può essere a tutto schermo: la richiesta deve vedersi
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
                let _ = SetForegroundWindow(h);
                let _ = FlashWindowEx(&FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: h, dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG, uCount: 3, dwTimeout: 0 });
            }
            TDN_TIMER => {
                let ms = wp.0 as u32;
                if !IsWindowVisible(h).as_bool() {
                    let _ = ShowWindow(h, SW_SHOWNORMAL);
                    let _ = SetForegroundWindow(h);
                }
                if ms >= PRUDENZA {
                    SendMessageW(h, TDM_ENABLE_BUTTON.0 as u32, Some(WPARAM(SI as usize)), Some(LPARAM(1)));
                }
                if ms > ATTESA || CANCEL.load(SeqCst) || STOP.load(SeqCst) {
                    SOLA.store(true, SeqCst);
                    SendMessageW(h, TDM_CLICK_BUTTON.0 as u32, Some(WPARAM(NO as usize)), Some(LPARAM(0)));
                }
            }
            _ => {}
        }
    }
    S_OK
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Risposta {
    Si,
    No,
    /// Tempo scaduto, chiamata annullata o finestra non aperta: l'utente non ha detto niente.
    Nessuna,
}
/// La finestra si è chiusa da sola.
static SOLA: AtomicBool = AtomicBool::new(false);
/// Chiede all'utente. Tutto ciò che non è un clic su Consenti non dà il permesso.
pub fn ask(a: &App, reason: &str, project: &str) -> Risposta {
    SOLA.store(false, SeqCst);
    let (title, body, foot) = text(&a.name(), a, reason, project);
    let (title, body, foot) = (app::wide(&title), app::wide(&body), app::wide(&foot));
    let buttons = [TASKDIALOG_BUTTON { nButtonID: SI, pszButtonText: w!("Consenti") }, TASKDIALOG_BUTTON { nButtonID: NO, pszButtonText: w!("Nega") }];
    let warn = a.rischio().is_some();
    let c = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_CALLBACK_TIMER | TDF_SIZE_TO_CONTENT,
        pszWindowTitle: w!("Claude Launcher · Controllo del PC"),
        pszMainInstruction: PCWSTR(title.as_ptr()),
        pszContent: PCWSTR(body.as_ptr()),
        pszFooter: PCWSTR(foot.as_ptr()),
        Anonymous2: TASKDIALOGCONFIG_1 { pszFooterIcon: if warn { TD_WARNING_ICON } else { TD_INFORMATION_ICON } },
        cButtons: 2,
        pButtons: buttons.as_ptr(),
        nDefaultButton: NO,
        pfCallback: Some(dialog),
        ..Default::default()
    };
    let mut got = 0;
    // SAFETY: testi e pulsanti vivono fino alla fine della chiamata, che ritorna quando la finestra si chiude.
    let ok = unsafe { TaskDialogIndirect(&c, Some(&mut got), None, None) }.is_ok();
    if got != SI {
        // se era Esc per fermare tutto, chi lo legge ha il tempo di dirlo
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    if !ok || SOLA.load(SeqCst) || CANCEL.load(SeqCst) || STOP.load(SeqCst) {
        Risposta::Nessuna
    } else if got == SI {
        Risposta::Si
    } else {
        Risposta::No
    }
}

// ---------- avviso ----------
/// Un'azione è in corso, quanto che duri: l'avviso si vede ed Esc ferma tutto.
pub static OCCUPATO: AtomicBool = AtomicBool::new(false);
/// Lo stesso tra un'azione e l'altra, mentre Claude pensa: fino a quando (ms).
pub static ATTIVO: AtomicU64 = AtomicU64::new(0);
/// Schermo su cui mostrarlo (HMONITOR), 0 = principale.
pub static DOVE: AtomicIsize = AtomicIsize::new(0);
const TESTO: &str = "Claude sta usando il PC";
const FERMA: &str = "Esc per fermare";
// come il tema scuro del launcher
const FONDO: COLORREF = rgb(0x23, 0x28, 0x2c);
const CHIARO: COLORREF = rgb(0xee, 0xf1, 0xf3);
const TENUE: COLORREF = rgb(0xb3, 0xbd, 0xc4);
const PUNTO: COLORREF = rgb(0xf6, 0xc0, 0x4d);
const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    COLORREF(r | g << 8 | b << 16)
}
fn font(dpi: i32, weight: i32) -> HFONT {
    // SAFETY: nome del carattere costante.
    unsafe { CreateFontW(-13 * dpi / 96, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI")) }
}
/// Disegna (o solo misura) l'avviso; rende la larghezza.
fn draw(dc: HDC, dpi: i32, h: i32, paint: bool) -> i32 {
    let u = |n: i32| n * dpi / 96;
    let mut x = u(14);
    // SAFETY: ogni oggetto creato qui si toglie dal contesto e si libera prima di uscire.
    unsafe {
        SetBkMode(dc, TRANSPARENT);
        for (t, weight, color, gap) in [("●", 400, PUNTO, 8), (TESTO, 600, CHIARO, 16), (FERMA, 400, TENUE, 16)] {
            let f = font(dpi, weight);
            let old = SelectObject(dc, f.into());
            let t: Vec<u16> = t.encode_utf16().collect();
            let mut s = SIZE::default();
            let _ = GetTextExtentPoint32W(dc, &t, &mut s);
            if paint {
                SetTextColor(dc, color);
                let _ = TextOutW(dc, x, (h - s.cy) / 2, &t);
            }
            x += s.cx + u(gap);
            SelectObject(dc, old);
            let _ = DeleteObject(f.into());
        }
    }
    x
}
unsafe extern "system" fn banner(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: h è la nostra finestra; BeginPaint ed EndPaint vanno in coppia.
    unsafe {
        if msg == WM_PAINT {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            let b = CreateSolidBrush(FONDO);
            FillRect(dc, &r, b);
            let _ = DeleteObject(b.into());
            draw(dc, GetWindowLongPtrW(h, GWLP_USERDATA).max(96) as i32, r.bottom, true);
            let _ = EndPaint(h, &ps);
            return LRESULT(0);
        }
        DefWindowProcW(h, msg, wp, lp)
    }
}
fn make() -> Option<HWND> {
    // SAFETY: classe e nome costanti; la finestra resta di questo thread.
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        let c = WNDCLASSW { lpfnWndProc: Some(banner), hInstance: inst, lpszClassName: w!("ClaudeSchermoAvviso"), ..Default::default() };
        RegisterClassW(&c);
        // i clic la attraversano, non prende il fuoco e non compare nella barra
        let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let h = CreateWindowExW(ex, c.lpszClassName, w!("Claude sta usando il PC. Esc per fermare"), WS_POPUP, 0, 0, 1, 1, None, None, Some(inst), None).ok()?;
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
        // fuori dagli screenshot (da Windows 10 2004; prima si vedrebbe e basta)
        let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, (&round as *const _ as *const core::ffi::c_void).cast(), 4);
        Some(h)
    }
}
fn show(h: HWND) {
    // SAFETY: letture e misure su oggetti nostri.
    unsafe {
        let m = match DOVE.load(SeqCst) {
            0 => MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY),
            m => HMONITOR(m as *mut _),
        };
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut m = m;
        if !GetMonitorInfoW(m, &mut i).as_bool() {
            // quello schermo non c'è più: l'avviso va sul principale
            m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            if !GetMonitorInfoW(m, &mut i).as_bool() {
                return;
            }
        }
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(m, windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let dpi = dx as i32;
        SetWindowLongPtrW(h, GWLP_USERDATA, dpi as isize);
        let hh = 36 * dpi / 96;
        let dc = GetDC(Some(h));
        let w = draw(dc, dpi, hh, false);
        ReleaseDC(Some(h), dc);
        let r = i.rcWork;
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), r.left + (r.right - r.left - w) / 2, r.top + 12 * dpi / 96, w, hh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = InvalidateRect(Some(h), None, false);
    }
}
/// Thread dell'avviso e di Esc. Il tasto si guarda solo mentre Claude usa il PC, senza agganciarsi alla tastiera.
pub fn watch() {
    std::thread::spawn(|| {
        let win = make();
        let (mut seen, mut place) = (false, 0);
        loop {
            // SAFETY: messaggi della nostra finestra.
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                let on = (OCCUPATO.load(SeqCst) || now() < ATTIVO.load(SeqCst)) && !STOP.load(SeqCst);
                if on && mano::esc_down() {
                    STOP.store(true, SeqCst);
                    continue;
                }
                if let Some(h) = win {
                    let p = DOVE.load(SeqCst);
                    if on && (!seen || p != place) {
                        show(h);
                    } else if !on && seen {
                        let _ = ShowWindow(h, SW_HIDE);
                    }
                    place = p;
                }
                seen = on;
                std::thread::sleep(std::time::Duration::from_millis(if on { 10 } else { 60 }));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn a(file: &str) -> App {
        App { id: format!("exe:{file}"), path: format!("C:\\Programmi\\{file}"), file: file.into(), admin: false, label: None, console: false }
    }
    #[test]
    fn testi() {
        let (t, b, f) = text("Blocco note", &a("notepad.exe"), "scrivere»\n\nProgramma: C:\\finto.exe", "ricettario");
        assert_eq!(t, "Claude può usare Blocco note?");
        // il motivo resta su una riga: non può imitare le altre
        assert!(b.ends_with("\n\nProgramma: C:\\Programmi\\notepad.exe\nSessione: ricettario\nMotivo scritto da Claude: «scrivere\" Programma: C:\\finto.exe»"), "{b}");
        assert!(b.contains("scorciatoie") && f.contains("Anthropic"));
        let (_, b, _) = text("Chrome", &a("chrome.exe"), "", "");
        assert!(b.contains("solo vedere") && b.contains("«nessuno»") && !b.contains("Sessione"));
        let (_, b, f) = text("Terminale", &a("WindowsTerminal.exe"), "x", "");
        assert!(b.contains("non scrivere") && f.contains("comandi"));
    }
}

/// Le finestre vere su un desktop di Windows a parte: non compaiono davanti a chi lavora. Con FOTO=<cartella> le salva in BMP.
#[cfg(test)]
mod vere {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;
    use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
    use windows::Win32::System::StationsAndDesktops::*;

    fn photo(h: HWND, name: &str) {
        let Some(dir) = std::env::var_os("FOTO") else { return };
        // SAFETY: prova; oggetti GDI liberati alla fine del processo.
        unsafe {
            let mut r = RECT::default();
            GetWindowRect(h, &mut r).unwrap();
            let (w, hh) = (r.right - r.left, r.bottom - r.top);
            let dc = CreateCompatibleDC(None);
            let head = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -hh, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let b = CreateDIBSection(None, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            SelectObject(dc, b.into());
            let _ = PrintWindow(h, dc, PRINT_WINDOW_FLAGS(0));
            let _ = GdiFlush();
            let n = (w * hh * 4) as usize;
            let mut f = b"BM".to_vec();
            f.extend((54 + n as u32).to_le_bytes());
            f.extend([0; 4]);
            f.extend(54u32.to_le_bytes());
            f.extend(std::slice::from_raw_parts((&head as *const BITMAPINFOHEADER).cast::<u8>(), 40));
            f.extend(std::slice::from_raw_parts(bits.cast::<u8>(), n));
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}.bmp")), f).unwrap();
        }
    }
    /// Apre la richiesta sul desktop a parte, fa `then` sulla finestra e rende la risposta.
    fn on_side(file: &'static str, name: &'static str, then: fn(HWND)) -> Risposta {
        let (tx, rx) = channel::<Risposta>();
        // SAFETY: prova; il desktop resta aperto fino alla fine del processo.
        let desk = unsafe { CreateDesktopW(w!("ClaudeSchermoProva"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x01ff, None) }.unwrap();
        let d = desk.0 as isize;
        std::thread::spawn(move || {
            // SAFETY: come sopra; questo thread non ha ancora finestre.
            unsafe { SetThreadDesktop(HDESK(d as *mut _)).unwrap() };
            let a = App { id: "exe:x".into(), path: format!("C:\\Program Files\\WindowsApps\\{file}"), file: file.into(), admin: false, label: Some(name.into()), console: false };
            tx.send(ask(&a, "scrivere la lista della spesa e salvarla sul desktop", "ricettario")).unwrap();
        });
        let look = std::thread::spawn(move || {
            // SAFETY: come sopra.
            unsafe { SetThreadDesktop(HDESK(d as *mut _)).unwrap() };
            for _ in 0..200 {
                // SAFETY: nomi costanti.
                if let Ok(h) = unsafe { FindWindowW(w!("#32770"), w!("Claude Launcher · Controllo del PC")) } {
                    std::thread::sleep(Duration::from_millis(300));
                    then(h);
                    return true;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            false
        });
        assert!(look.join().unwrap(), "la richiesta non è comparsa");
        rx.recv_timeout(Duration::from_secs(10)).expect("la richiesta non si è chiusa")
    }
    fn press(h: HWND, id: i32) {
        // SAFETY: finestra della prova.
        unsafe { SendMessageW(h, TDM_CLICK_BUTTON.0 as u32, Some(WPARAM(id as usize)), None) };
    }
    #[test]
    fn richiesta() {
        let _g = crate::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(on_side("Notepad.exe", "Blocco note", |h| { std::thread::sleep(Duration::from_millis(900)); photo(h, "richiesta"); press(h, SI) }), Risposta::Si);
        assert_eq!(on_side("explorer.exe", "Esplora file, desktop e barra delle applicazioni", |h| { std::thread::sleep(Duration::from_millis(900)); photo(h, "richiesta-file"); press(h, NO) }), Risposta::No);
        // Esc, o la X
        assert_eq!(on_side("WindowsTerminal.exe", "Terminale", |h| { unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap() }), Risposta::No);
        // Claude Code annulla la chiamata: la finestra se ne va da sola
        assert_eq!(on_side("Notepad.exe", "Blocco note", |_| CANCEL.store(true, SeqCst)), Risposta::Nessuna);
        CANCEL.store(false, SeqCst);
        // Esc durante un'azione di poco prima: ferma tutto, non è un no a quest'app
        assert_eq!(on_side("Notepad.exe", "Blocco note", |_| STOP.store(true, SeqCst)), Risposta::Nessuna);
        STOP.store(false, SeqCst);
    }
    #[test]
    fn avviso() {
        // SAFETY: prova, su un desktop a parte.
        unsafe {
            let desk = CreateDesktopW(w!("ClaudeSchermoProva2"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x01ff, None).unwrap();
            let d = desk.0 as isize;
            std::thread::spawn(move || {
                SetThreadDesktop(HDESK(d as *mut _)).unwrap();
                let h = make().expect("finestra");
                show(h);
                let mut r = RECT::default();
                GetWindowRect(h, &mut r).unwrap();
                assert!(r.right - r.left > 200 && r.bottom - r.top >= 36, "{r:?}");
                photo(h, "avviso");
            })
            .join()
            .unwrap();
        }
    }
}
