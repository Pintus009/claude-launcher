// Cattura dello schermo: ciò che non è di un'app consentita diventa grigio prima di lasciare questo file.
use crate::app::{self, Livello, Win};
use std::collections::HashMap;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, PROPBAG2};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Oltre queste misure i modelli riducono l'immagine da soli, e i clic cadrebbero fuori posto.
const LONG: f64 = 1568.0;
const PIXELS: f64 = 1_150_000.0;
/// Oltre questo peso Claude Code potrebbe comprimere ancora: si passa a JPEG.
const HEAVY: usize = 700_000;
const GREY: [u8; 4] = [0x80, 0x80, 0x80, 0xff];

/// Da dove viene l'ultimo screenshot: serve a riportare le coordinate dell'immagine sullo schermo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub area: RECT,
    pub w: i32,
    pub h: i32,
}
fn size(r: &RECT) -> (i32, i32) {
    (r.right - r.left, r.bottom - r.top)
}
pub fn fit(w: i32, h: i32) -> (i32, i32) {
    let (fw, fh) = (w as f64, h as f64);
    let k = (LONG / fw.max(fh)).min((PIXELS / (fw * fh)).sqrt()).min(1.0);
    (((fw * k).round() as i32).max(1), ((fh * k).round() as i32).max(1))
}
impl View {
    pub fn new(area: RECT) -> View {
        let (w, h) = size(&area);
        let (w, h) = fit(w, h);
        View { area, w, h }
    }
    /// Centro del pixel dell'immagine, in pixel dello schermo.
    pub fn point(&self, x: f64, y: f64) -> Result<POINT, String> {
        if !x.is_finite() || !y.is_finite() || x < 0.0 || y < 0.0 || x >= self.w as f64 || y >= self.h as f64 {
            return Err(format!("coordinate [{x}, {y}] is outside the last screenshot ({}x{})", self.w, self.h));
        }
        let (aw, ah) = size(&self.area);
        let at = |v: f64, n: i32, a: i32| (((v.floor() + 0.5) * a as f64 / n as f64) as i32).min(a - 1);
        Ok(POINT { x: self.area.left + at(x, self.w, aw), y: self.area.top + at(y, self.h, ah) })
    }
}

/// Schermi, il principale per primo.
pub fn screens() -> Vec<RECT> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> windows::core::BOOL {
        // SAFETY: p punta al vettore qui sotto, vivo per tutta la chiamata.
        let out = unsafe { &mut *(p.0 as *mut Vec<(bool, RECT)>) };
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: struttura con la misura dichiarata.
        if unsafe { GetMonitorInfoW(m, &mut i) }.as_bool() {
            out.push((i.dwFlags & MONITORINFOF_PRIMARY != 0, i.rcMonitor));
        }
        true.into()
    }
    let mut v: Vec<(bool, RECT)> = vec![];
    // SAFETY: each usa solo v.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize)) };
    v.sort_by_key(|(p, r)| (!p, r.left, r.top));
    v.into_iter().map(|x| x.1).collect()
}

/// Che cosa fa una finestra ai pixel che copre.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tocco {
    Mostra,
    /// Consentita, ma potrebbe lasciar vedere ciò che ha dietro: dove dietro c'è altro si usa un'immagine della sola finestra.
    Velo,
    Copre,
    /// Lascia com'è ciò che sta sotto: trasparente, oppure uno strato a tutto schermo che non prende clic.
    Niente,
}
/// Valori della maschera: coperto, dallo schermo, oppure da SOLA in su l'immagine della sola finestra numero `v - SOLA`.
const NO: u32 = 0;
const SI: u32 = 1;
const SOLA: u32 = 2;
/// Dall'alto verso il basso. Dove non c'è nessuna finestra consentita resta coperto.
pub fn mask(area: &RECT, wins: &[(RECT, Tocco)]) -> Vec<u32> {
    let (w, h) = size(area);
    let mut m = vec![NO; (w * h) as usize];
    for (i, (r, t)) in wins.iter().enumerate().rev().filter(|x| x.1 .1 != Tocco::Niente) {
        let (x0, x1) = ((r.left - area.left).clamp(0, w), (r.right - area.left).clamp(0, w));
        for y in (r.top - area.top).clamp(0, h)..(r.bottom - area.top).clamp(0, h) {
            if x0 < x1 {
                let row = &mut m[(y * w + x0) as usize..(y * w + x1) as usize];
                match t {
                    Tocco::Mostra => row.fill(SI),
                    Tocco::Velo => row.iter_mut().filter(|v| **v != SI).for_each(|v| *v = SOLA + i as u32),
                    _ => row.fill(NO),
                }
            }
        }
    }
    m
}
/// La finestra lascia vedere ciò che ha dietro? Allora non basta che sia consentita lei.
fn see_through(w: &Win) -> bool {
    // SAFETY: letture su un handle che Windows controlla.
    unsafe {
        if w.style.contains(WS_EX_LAYERED) {
            let (mut alpha, mut flags) = (0u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
            let ok = GetLayeredWindowAttributes(w.h, None, Some(&mut alpha), Some(&mut flags)).is_ok();
            if !ok || flags.contains(LWA_COLORKEY) || flags.contains(LWA_ALPHA) && alpha < 255 {
                return true;
            }
        }
        let mut r = RECT::default();
        w.style.contains(WS_EX_TRANSPARENT) || GetWindowRgnBox(w.h, &mut r) == COMPLEXREGION
    }
}
/// Copre tutto uno schermo?
fn covers(r: &RECT, screens: &[RECT]) -> bool {
    screens.iter().any(|s| r.left <= s.left + 8 && r.top <= s.top + 8 && r.right >= s.right - 8 && r.bottom >= s.bottom - 8)
}
/// Windows disegna la trasparenza di queste finestre senza dirlo negli stili: può esserci o no. I terminali la offrono quasi tutti.
fn maybe_through(style: WINDOW_EX_STYLE, class: &str, l: Livello) -> bool {
    style.contains(WS_EX_NOREDIRECTIONBITMAP) || matches!(class, "Windows.UI.Core.CoreWindow" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") || l == Livello::Clic
}
/// La parte della finestra che si vede davvero, se ha una forma sua.
fn shape(w: &Win) -> RECT {
    // SAFETY: letture su un handle che Windows controlla.
    let (style, max, dpi) = unsafe { (GetWindowLongPtrW(w.h, GWL_STYLE) as u32, IsZoomed(w.h).as_bool(), windows::Win32::UI::HiDpi::GetDpiForWindow(w.h) as i32) };
    let r = region(w);
    // il bordo di una finestra ridimensionabile è trasparente: ci si vede un filo di ciò che ha dietro
    if style & WS_THICKFRAME.0 != 0 && !max { inset(r, (dpi + 95) / 96) } else { r }
}
fn inset(r: RECT, n: i32) -> RECT {
    RECT { left: r.left + n, top: r.top + n, right: r.right - n, bottom: r.bottom - n }
}
fn region(w: &Win) -> RECT {
    let (mut g, mut o) = (RECT::default(), RECT::default());
    // SAFETY: letture su un handle che Windows controlla.
    unsafe {
        match GetWindowRgnBox(w.h, &mut g) {
            NULLREGION => RECT::default(),
            SIMPLEREGION if GetWindowRect(w.h, &mut o).is_ok() => {
                RECT { left: w.rect.left.max(o.left + g.left), top: w.rect.top.max(o.top + g.top), right: w.rect.right.min(o.left + g.right), bottom: w.rect.bottom.min(o.top + g.bottom) }
            }
            _ => w.rect,
        }
    }
}
/// `may`: livello dell'app, se ha il permesso.
fn touches(wins: &[Win], screens: &[RECT], may: &dyn Fn(HWND) -> Option<Livello>) -> Vec<(RECT, Tocco)> {
    wins.iter()
        .map(|w| {
            let through = see_through(w);
            match may(w.h) {
                Some(_) if through => (w.rect, Tocco::Niente),
                Some(l) if maybe_through(w.style, &w.class, l) => (shape(w), Tocco::Velo),
                Some(_) => (shape(w), Tocco::Mostra),
                None if through && w.style.contains(WS_EX_TRANSPARENT) && covers(&w.rect, screens) => (w.rect, Tocco::Niente),
                None => (w.rect, Tocco::Copre),
            }
        })
        .collect()
}
/// Immagine di una sola finestra, senza ciò che ha dietro o davanti: angolo in alto a sinistra, larghezza, pixel.
type Sola = (POINT, i32, Vec<u8>);
fn alone(h: HWND) -> Option<Sola> {
    let h = h.0 as isize;
    // una finestra bloccata potrebbe non rispondere mai
    crate::within(2000, move || {
        let h = HWND(h as *mut _);
        let mut r = RECT::default();
        // SAFETY: letture su un handle che Windows controlla.
        if unsafe { IsHungAppWindow(h).as_bool() || GetWindowRect(h, &mut r).is_err() } {
            return None;
        }
        let (w, hh) = size(&r);
        // 2 = PW_RENDERFULLCONTENT: anche ciò che disegna la scheda video
        // SAFETY: dc è valido per tutta la chiamata.
        let px = picture(w, hh, |dc, _| unsafe { PrintWindow(h, dc, PRINT_WINDOW_FLAGS(2)) }.as_bool())?;
        Some((POINT { x: r.left, y: r.top }, w, px))
    })
    .flatten()
}
/// Le due maschere, prese prima e dopo la cattura, devono dire la stessa cosa: dove no, si copre.
fn compose(px: &mut [u8], area: &RECT, a: (&[u32], &[HWND]), b: (&[u32], &[HWND]), one: &mut dyn FnMut(HWND) -> Option<Sola>) {
    let w = size(area).0 as usize;
    let mut done: HashMap<isize, Option<Sola>> = HashMap::new();
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        let (x, y) = (a.0[i], b.0[i]);
        if x == SI && y == SI {
            continue;
        }
        let mut c = GREY;
        if x >= SOLA && y >= SOLA && a.1[(x - SOLA) as usize] == b.1[(y - SOLA) as usize] {
            let h = b.1[(y - SOLA) as usize];
            if let Some((o, ww, v)) = done.entry(h.0 as isize).or_insert_with(|| one(h)) {
                let (sx, sy) = (area.left + (i % w) as i32 - o.x, area.top + (i / w) as i32 - o.y);
                if sx >= 0 && sx < *ww && sy >= 0 {
                    let n = (sy as usize * *ww as usize + sx as usize) * 4;
                    if let Some(q) = v.get(n..n + 4) {
                        c.copy_from_slice(q);
                    }
                }
            }
        }
        p.copy_from_slice(&c);
    }
}

pub struct Shot {
    pub data: Vec<u8>,
    pub mime: &'static str,
    pub w: i32,
    pub h: i32,
    /// Nomi delle app coperte che si vedrebbero.
    pub hidden: Vec<String>,
}
/// `granted`: l'app ha il permesso in questa sessione? Il livello si controlla qui.
pub fn shoot(area: RECT, granted: &dyn Fn(&app::App) -> bool) -> Result<Shot, String> {
    let may = |h: HWND| app::of_window(h).filter(|a| a.livello() >= Livello::Guarda && granted(a)).map(|a| a.livello());
    let screens = screens();
    let look = || -> Result<(Vec<Win>, Vec<u32>, Vec<HWND>), String> {
        let v = app::windows();
        if v.iter().any(app::preview) {
            return Err("Task View or a taskbar preview is open and shows the other apps too. Move the pointer away from the taskbar, or ask the user to close it, then try again".into());
        }
        let m = mask(&area, &touches(&v, &screens, &may));
        let h = v.iter().map(|w| w.h).collect();
        Ok((v, m, h))
    };
    // prima e dopo: una finestra comparsa nel frattempo resta coperta. L'attesa lascia finire a Windows l'animazione di una che si è appena chiusa
    let (_, a, ah) = look()?;
    std::thread::sleep(std::time::Duration::from_millis(220));
    let mut px = grab(&area)?;
    let (after, b, bh) = look()?;
    compose(&mut px, &area, (&a, &ah), (&b, &bh), &mut alone);
    let aw = size(&area).0;
    let greyed = |r: &RECT| {
        let (x0, x1) = ((r.left - area.left).max(0), (r.right - area.left).min(aw));
        x0 < x1 && ((r.top - area.top).max(0)..(r.bottom - area.top).min(area.bottom - area.top)).any(|y| b[(y * aw + x0) as usize..(y * aw + x1) as usize].contains(&NO))
    };
    let mut hidden = vec![];
    for w in after.iter().filter(|w| !w.title.is_empty() && greyed(&w.rect) && may(w.h).is_none()) {
        if let Some(x) = app::of_window(w.h) {
            let n = x.name();
            if !hidden.contains(&n) && hidden.len() < 12 {
                hidden.push(n);
            }
        }
    }
    let (w, h) = size(&area);
    let (tw, th) = fit(w, h);
    let (data, mime) = encode(&px, w, h, tw, th).map_err(|e| format!("screenshot not encoded: {e}"))?;
    Ok(Shot { data, mime, w: tw, h: th, hidden })
}

/// Pixel dello schermo, 4 byte l'uno (blu, verde, rosso, niente).
fn grab(r: &RECT) -> Result<Vec<u8>, String> {
    let (w, h) = size(r);
    if w <= 0 || h <= 0 || w as i64 * h as i64 > 200_000_000 {
        return Err("invalid area".into());
    }
    // SAFETY: i due contesti sono validi per tutta la chiamata; la bitmap è di w*h pixel.
    picture(w, h, |mem, screen| unsafe { BitBlt(mem, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY) }.is_ok()).ok_or_else(|| "Windows did not allow the capture: the screen may be locked".into())
}
/// Bitmap di w*h pixel su cui disegna `f` (contesto nuovo, contesto dello schermo).
fn picture(w: i32, h: i32, f: impl FnOnce(HDC, HDC) -> bool) -> Option<Vec<u8>> {
    if w <= 0 || h <= 0 || w as i64 * h as i64 > 200_000_000 {
        return None;
    }
    // SAFETY: ogni oggetto GDI è controllato e liberato; la bitmap è di w*h pixel da 4 byte, quanti se ne copiano.
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let mem = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let out = match &bmp {
            Ok(b) if !bits.is_null() && !mem.is_invalid() => {
                let old = SelectObject(mem, (*b).into());
                let ok = f(mem, screen);
                let _ = GdiFlush();
                let v = ok.then(|| std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize).to_vec());
                SelectObject(mem, old);
                v
            }
            _ => None,
        };
        if let Ok(b) = bmp {
            let _ = DeleteObject(b.into());
        }
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        out
    }
}

fn encode(px: &[u8], w: i32, h: i32, tw: i32, th: i32) -> windows::core::Result<(Vec<u8>, &'static str)> {
    let png = encode_as(px, w, h, tw, th, false)?;
    if png.len() <= HEAVY {
        return Ok((png, "image/png"));
    }
    let jpg = encode_as(px, w, h, tw, th, true)?;
    Ok(if jpg.len() < png.len() { (jpg, "image/jpeg") } else { (png, "image/png") })
}
fn encode_as(px: &[u8], w: i32, h: i32, tw: i32, th: i32, jpeg: bool) -> windows::core::Result<Vec<u8>> {
    // SAFETY: COM è pronto in questo thread; WIC copia px, che è lungo w*h*4; si legge dallo stream quanto dice di avere.
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let src: IWICBitmapSource = windows::core::Interface::cast(&f.CreateBitmapFromMemory(w as u32, h as u32, &GUID_WICPixelFormat32bppBGR, w as u32 * 4, px)?)?;
        let src: IWICBitmapSource = if (w, h) == (tw, th) {
            src
        } else {
            let s = f.CreateBitmapScaler()?;
            s.Initialize(&src, tw as u32, th as u32, WICBitmapInterpolationModeFant)?;
            windows::core::Interface::cast(&s)?
        };
        let mem = CreateStreamOnHGlobal(Default::default(), true)?;
        let out = f.CreateStream()?;
        out.InitializeFromIStream(&mem)?;
        let enc = f.CreateEncoder(if jpeg { &GUID_ContainerFormatJpeg } else { &GUID_ContainerFormatPng }, std::ptr::null())?;
        enc.Initialize(&out, WICBitmapEncoderNoCache)?;
        let (mut frame, mut bag) = (None, None);
        enc.CreateNewFrame(&mut frame, &mut bag)?;
        let frame = frame.ok_or(windows::core::Error::empty())?;
        if let (true, Some(bag)) = (jpeg, &bag) {
            let mut name = app::wide("ImageQuality");
            let opt = PROPBAG2 { pstrName: windows::core::PWSTR(name.as_mut_ptr()), ..Default::default() };
            let v = windows::Win32::System::Variant::VARIANT::from(0.85f32);
            bag.Write(1, &opt, &v)?;
        }
        frame.Initialize(bag.as_ref())?;
        frame.SetSize(tw as u32, th as u32)?;
        let mut fmt = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut fmt)?;
        let conv = WICConvertBitmapSource(&fmt, &src)?;
        frame.WriteSource(&conv, std::ptr::null())?;
        frame.Commit()?;
        enc.Commit()?;
        let mut st = STATSTG::default();
        mem.Stat(&mut st, STATFLAG_NONAME)?;
        mem.Seek(0, STREAM_SEEK_SET, None)?;
        let mut b = vec![0u8; st.cbSize as usize];
        let mut n = 0u32;
        mem.Read(b.as_mut_ptr().cast(), b.len() as u32, Some(&mut n)).ok()?;
        b.truncate(n as usize);
        Ok(b)
    }
}

pub fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { T[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn misure() {
        assert_eq!(fit(1920, 1080), (1430, 804));
        assert_eq!(fit(1280, 800), (1280, 800));
        for (w, h) in [(3840, 2160), (2560, 1600), (5120, 1440), (1080, 1920), (3440, 1440), (1366, 768)] {
            let (a, b) = fit(w, h);
            assert!(a <= 1568 && b <= 1568 && a * b <= 1_152_000, "{a}x{b}");
            assert!((a as f64 / b as f64 - w as f64 / h as f64).abs() < 0.01);
        }
    }
    #[test]
    fn coordinate() {
        // schermo a sinistra del principale: coordinate negative
        let v = View::new(r(-2560, -200, 0, 1240));
        assert_eq!((v.w, v.h), (1430, 804));
        let p = v.point(0.0, 0.0).unwrap();
        assert!(p.x == -2560 && p.y == -200, "{p:?}");
        let p = v.point(1429.0, 803.0).unwrap();
        assert!(p.x < 0 && p.x >= -3 && p.y < 1240 && p.y >= 1237, "{p:?}");
        for (x, y) in [(1430.0, 0.0), (0.0, 804.0), (-1.0, 0.0), (f64::NAN, 0.0)] {
            assert!(v.point(x, y).is_err());
        }
        let v = View::new(r(0, 0, 1000, 700));
        for x in 0..1000 {
            assert_eq!(v.point(x as f64, 5.0).unwrap(), POINT { x, y: 5 });
        }
    }
    #[test]
    fn maschera() {
        use Tocco::*;
        let area = r(100, 0, 110, 4);
        let at = |m: &[u32], x: i32, y: i32| m[(y * 10 + x) as usize] == SI;
        assert!(mask(&area, &[]).iter().all(|x| *x == NO));
        // sotto una consentita, sopra una no: si vede solo ciò che resta scoperto
        let m = mask(&area, &[(r(105, 0, 120, 4), Copre), (r(90, 1, 108, 4), Mostra)]);
        assert!(at(&m, 0, 1) && at(&m, 4, 3) && !at(&m, 5, 1) && !at(&m, 0, 0) && !at(&m, 9, 2));
        // al contrario
        let m = mask(&area, &[(r(90, 1, 108, 4), Mostra), (r(100, 0, 110, 4), Copre)]);
        assert!(at(&m, 7, 1) && !at(&m, 8, 1));
        // una trasparente consentita non scopre ciò che ha sotto
        let m = mask(&area, &[(area, Niente), (r(100, 0, 105, 4), Mostra), (area, Copre)]);
        assert!(at(&m, 4, 0) && !at(&m, 5, 0));
        assert!(mask(&area, &[(r(0, 0, 50, 4), Mostra)]).iter().all(|x| *x == NO));
        // forse trasparente: dallo schermo solo sopra ciò che è consentito, altrove la sua immagine; una coperta sopra vince
        let m = mask(&area, &[(r(100, 0, 101, 4), Copre), (area, Velo), (r(100, 0, 105, 4), Mostra), (area, Copre)]);
        assert_eq!(m[..10], [NO, SI, SI, SI, SI, SOLA + 1, SOLA + 1, SOLA + 1, SOLA + 1, SOLA + 1]);
    }
    #[test]
    fn dietro_una_finestra_trasparente_non_si_vede() {
        let area = r(100, 0, 104, 1);
        let (term, other) = (HWND(7 as *mut _), HWND(9 as *mut _));
        let screen: Vec<u8> = (0..4).flat_map(|i| [i, i, i, 0]).collect();
        let own = |_: HWND| Some((POINT { x: 99, y: 0 }, 4, (0..4).flat_map(|i| [100 + i, 0, 0, 0]).collect::<Vec<u8>>()));
        // 0 dallo schermo, 1 e 3 dalla sola finestra (il 3 è fuori dalla sua immagine), 2 coperto prima
        let (a, b) = ([SI, SOLA, NO, SOLA], [SI, SOLA + 1, SOLA + 1, SOLA + 1]);
        let mut px = screen.clone();
        compose(&mut px, &area, (&a, &[term]), (&b, &[other, term]), &mut |h| own(h));
        assert_eq!(px, [&[0, 0, 0, 0][..], &[102, 0, 0, 0], &GREY, &GREY].concat());
        // un'altra finestra al suo posto, o l'immagine che non riesce: coperto
        let mut px = screen.clone();
        compose(&mut px, &area, (&a, &[term]), (&b, &[term, other]), &mut |h| own(h));
        assert_eq!(px[4..], GREY.repeat(3));
        let mut px = screen;
        compose(&mut px, &area, (&a, &[term]), (&b, &[other, term]), &mut |_| None);
        assert_eq!(px[4..], GREY.repeat(3));
    }
    #[test]
    fn strati_e_trasparenze() {
        let s = [r(0, 0, 1920, 1080), r(1920, 0, 3840, 1080)];
        assert!(covers(&r(0, 0, 1920, 1080), &s) && covers(&r(1912, -8, 3848, 1088), &s));
        // grande quanto il ritaglio di zoom ma non quanto lo schermo: resta coperta
        assert!(!covers(&r(100, 100, 500, 300), &s) && !covers(&r(100, 0, 2020, 1080), &s));
        assert!(maybe_through(WS_EX_NOREDIRECTIONBITMAP, "x", Livello::Tutto) && maybe_through(WS_EX_LEFT, "Alacritty", Livello::Clic));
        assert!(!maybe_through(WS_EX_LEFT, "Notepad", Livello::Tutto));
    }
    #[test]
    fn immagine() {
        // SAFETY: prova.
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED); }
        let px: Vec<u8> = (0..200 * 100).flat_map(|i| [(i % 251) as u8, 0, 255, 0]).collect();
        let (b, m) = encode(&px, 200, 100, 100, 50).unwrap();
        assert_eq!((m, &b[1..4]), ("image/png", &b"PNG"[..]));
        assert_eq!((b[16..20].to_vec(), b[20..24].to_vec()), (100u32.to_be_bytes().to_vec(), 50u32.to_be_bytes().to_vec()));
        let mut s = 1u32;
        let noise: Vec<u8> = (0..900 * 700 * 4).map(|_| { s ^= s << 13; s ^= s >> 17; s ^= s << 5; s as u8 }).collect();
        let (b, m) = encode(&noise, 900, 700, 900, 700).unwrap();
        assert_eq!((m, &b[..2]), ("image/jpeg", &[0xff, 0xd8][..]));
    }
    #[test]
    fn testo_in_base64() {
        for (a, b) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(a.as_bytes()), b);
        }
    }
}
