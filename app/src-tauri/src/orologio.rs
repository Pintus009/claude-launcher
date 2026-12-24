//! Orologio di Windows sbagliato. Le quote del piano finiscono a un'ora del server: con l'orologio avanti sembrano già scadute e
//! spariscono, con l'orologio indietro restano oltre la fine. Il launcher misura la differenza e la scrive in clock.json, accanto
//! alle quote: la usano anche claude-stato.exe e l'hook di fla.
use super::*;
use std::time::Instant;

/// Sotto il minuto non cambia niente: vale come orologio giusto.
const SMALL: i64 = 60;
const EVERY: Duration = Duration::from_secs(6 * 3600);
const RETRY: Duration = Duration::from_secs(300);

fn file() -> PathBuf {
    here().join("statusline").join("cache").join("clock.json")
}
#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount64() -> u64;
}
/// L'ora di accensione del PC secondo l'orologio di Windows: cambia solo se qualcuno sposta l'orologio, o se il PC si riavvia.
fn boot() -> i64 {
    seconds() - (unsafe { GetTickCount64() } / 1000) as i64
}
/// Di quanti secondi l'orologio di Windows è avanti (negativo: indietro). La misura vale finché l'orologio non viene spostato: se
/// l'ora di accensione non è più quella, conta come orologio giusto fino alla prossima. Uguale in claude-stato e nell'hook di fla.
pub fn ahead() -> i64 {
    read_json(&file()).map_or(0, |v| valid(&v, boot()))
}
fn valid(v: &Value, boot: i64) -> i64 {
    v["ahead"].as_i64().filter(|_| v["boot"].as_i64().is_some_and(|b| (b - boot).abs() < SMALL)).unwrap_or(0)
}
fn seconds() -> i64 {
    (ms(SystemTime::now()) / 1000) as i64
}
/// Intestazione Date di una risposta HTTP ("Thu, 24 Dec 2026 22:16:43 GMT") in secondi dal 1970.
fn date_of(head: &str) -> Option<i64> {
    let line = head.lines().rev().find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("date")))?.1;
    let p: Vec<&str> = line.split_whitespace().collect();
    let [_, d, m, y, t, "GMT"] = p[..] else { return None };
    let m = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].iter().position(|x| *x == m)? as i64 + 1;
    let (d, y) = (d.parse::<i64>().ok()?, y.parse::<i64>().ok()?);
    let t = t.split(':').map(|x| x.parse::<i64>().ok()).collect::<Option<Vec<_>>>()?;
    let [h, mi, s] = t[..] else { return None };
    // giorni dal 1970 (calendario gregoriano), come parse_iso in stato/src/main.rs
    let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let (era, yoe) = (yy.div_euclid(400), yy.rem_euclid(400));
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * mm + 2) / 5 + d - 1 - 719468;
    Some(days * 86400 + h * 3600 + mi * 60 + s)
}
/// Differenza vera, o 0 se è piccola. `before` e `after`: l'ora di Windows prima e dopo la richiesta.
fn skew(before: i64, after: i64, server: i64) -> i64 {
    let d = (before + after) / 2 - server;
    if d.abs() < SMALL { 0 } else { d }
}
/// Chiede l'ora al server di Claude, dove Claude Code arriva di sicuro: solo le intestazioni, senza accesso né dati.
/// Senza il controllo di revoca: gli elenchi valgono pochi giorni, e con la data sbagliata fallirebbe sempre.
fn measure() -> bool {
    let before = seconds();
    let Ok(o) = hidden_cmd("curl.exe").args(["--ssl-no-revoke", "-sSI", "--max-time", "10", "https://api.anthropic.com/"]).output() else { return false };
    let after = seconds();
    // l'orologio corretto proprio adesso, o una rete lentissima: si rifà
    let Some(server) = date_of(&String::from_utf8_lossy(&o.stdout)).filter(|_| (0..=15).contains(&(after - before))) else { return false };
    let d = skew(before, after, server);
    let (old, boot) = (read_json(&file()).unwrap_or(Value::Null), boot());
    let close = |k: &str, x: i64| old[k].as_i64().is_some_and(|o| (o - x).abs() < 5);
    if (d == 0 && valid(&old, boot) == 0) || (d != 0 && close("ahead", d) && close("boot", boot)) {
        return true;
    }
    fs::create_dir_all(file().parent().unwrap_or(Path::new("."))).is_ok() && write_atomic(&file(), json!({ "ahead": d, "boot": boot }).to_string().as_bytes()).is_ok()
}
/// All'apertura, ogni 6 ore e quando l'orologio salta (l'utente o Windows lo hanno corretto). Senza rete riprova dopo 5 minuti.
pub fn watch() {
    let mut last: Option<(Instant, SystemTime, bool)> = None;
    loop {
        let due = last.is_none_or(|(at, wall, ok)| {
            let gone = at.elapsed();
            let jumped = (ms(SystemTime::now()) as i64 - ms(wall) as i64 - gone.as_millis() as i64).abs() > 30_000;
            jumped || gone >= if ok { EVERY } else { RETRY }
        });
        if due {
            let ok = measure();
            last = Some((Instant::now(), SystemTime::now(), ok));
        }
        std::thread::sleep(Duration::from_secs(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_del_server() {
        let h = "HTTP/1.1 404 Not Found\r\nDate: Thu, 24 Dec 2026 22:16:43 GMT\r\nServer: x\r\n\r\n";
        assert_eq!(date_of(h), Some(1_798_150_603));
        // con un proxy ci sono due risposte: vale l'ultima
        assert_eq!(date_of(&format!("HTTP/1.1 200 Connection established\r\ndate: Thu, 01 Jan 1970 00:00:09 GMT\r\n\r\n{h}")), Some(1_798_150_603));
        assert_eq!((date_of(""), date_of("Date: ieri"), date_of("Date: Thu, 24 Foo 2026 22:16:43 GMT")), (None, None, None));
    }
    #[test]
    fn misura_valida_finche_l_orologio_non_cambia() {
        let v = json!({ "ahead": 3600, "boot": 1000 });
        assert_eq!((valid(&v, 1000), valid(&v, 1040), valid(&v, 1000 - 3600), valid(&v, 90_000)), (3600, 3600, 0, 0));
        assert_eq!(valid(&json!({ "ahead": 3600 }), 1000), 0);
        assert!((boot() - boot()).abs() <= 1 && boot() < seconds());
    }
    #[test]
    fn differenza_piccola_ignorata() {
        assert_eq!((skew(1000, 1002, 1000), skew(1059, 1059, 1000), skew(4600, 4600, 1000), skew(1000, 1000, 4600)), (0, 0, 3600, -3600));
    }
}
