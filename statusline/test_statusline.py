"""py -3 statusline/test_statusline.py : prove dell'indicatore con dati finti (niente rete, niente cache reale)."""
import json
import os
import re
import socket
import shutil
import statistics
import subprocess
import tempfile
import time
import unittest
from datetime import datetime, timezone
from pathlib import Path

NOW = 1_800_000_000.0
STATO = Path(__file__).resolve().parent.parent / "app" / "src-tauri" / "stato"
# STATUS_EXE: un altro programma da provare al posto di quello appena compilato
CLOSED = "http://127.0.0.1:9"  # porta su cui non ascolta nessuno
CMD = [os.environ["STATUS_EXE"]] if os.environ.get("STATUS_EXE") else [str(STATO / "target" / "release" / "claude-stato.exe")]
if CMD[0].endswith(".js"):
    CMD = [shutil.which("node"), *CMD]


def iso(t):
    return datetime.fromtimestamp(t, timezone.utc).isoformat().replace("+00:00", "Z")


class StatuslineTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.log = self.dir / "x.jsonl"
        self.toasts = self.dir / "toasts.log"

    def tearDown(self):
        self.tmp.cleanup()

    def payload(self, five=63.0, week=31.0, ctx=42.0, cost=0.8, rl=True, reset=NOW + 2 * 3600 + 600, **extra):
        p = {"session_id": "sid1", "model": {"display_name": "Opus 5.6"}, "effort": {"level": "high"},
             "context_window": {"used_percentage": ctx}, "cost": {"total_cost_usd": cost},
             "transcript_path": str(self.log), **extra}
        if rl:
            p["rate_limits"] = {"five_hour": {"used_percentage": five, "resets_at": reset},
                                "seven_day": {"used_percentage": week, "resets_at": NOW + 2 * 86400 + 11 * 3600}}
        return p

    def put(self, name, data):
        (self.dir / name).write_text(json.dumps(data), encoding="utf-8")

    def env(self, **env):
        e = {k: v for k, v in os.environ.items() if not k.startswith(("CLAUDE_LAUNCHER_", "CLAUDE_CONFIG_DIR", "PRISM_", "STATUS_")) and k != "COLUMNS"}
        return {**e, "STATUS_CACHE": self.tmp.name, "STATUS_TMP": self.tmp.name, "STATUS_NOW": str(NOW), "STATUS_UPTIME": "5000",
                "STATUS_NO_POLL": "1", "FREELLM_DB": __file__, "STATUS_FLAPOLL": __file__, "FREELLM_BASE": CLOSED, "STATUS_TOAST_LOG": str(self.toasts), **env}

    def line(self, p, **env):
        raw = p if isinstance(p, str) else json.dumps(p)
        r = subprocess.run(CMD, input=raw.encode(), capture_output=True, env=self.env(**env))
        self.assertEqual((r.returncode, r.stderr), (0, b""))
        return re.sub(r"\x1b\[[0-9;]*m", "", r.stdout.decode("utf-8")).rstrip("\n")

    def sent(self):
        return self.toasts.read_text(encoding="utf-8").splitlines() if self.toasts.exists() else []

    def add(self, t, **rec):
        with self.log.open("a", encoding="utf-8") as f:
            f.write(json.dumps({"timestamp": iso(t), **rec}, separators=(",", ":")) + "\n")

    def test_full_line(self):
        self.put("fla.json", {"at": NOW - 5, "up": True, "active": 40, "total": 52})
        self.assertEqual(self.line(self.payload()),
                         "Opus 5.6 · alto │ ctx ▰▰▱▱▱ 42% │ 5h 63% ↻2h10 │ sett 31% ↻2g11h │ $0.80 │ FLA 40/52")

    def test_ultracode_and_fast_only_when_on(self):
        out = self.line(self.payload(fast_mode=False), CLAUDE_LAUNCHER_ULTRACODE="0")
        self.assertNotIn("ultracode", out)
        self.assertNotIn("fast", out)
        out = self.line(self.payload(fast_mode=True, session_id="sid2"), CLAUDE_LAUNCHER_ULTRACODE="1",
                        CLAUDE_LAUNCHER_START=str(int(NOW - 100)))
        self.assertTrue(out.startswith("Opus 5.6 · alto · ultracode · fast │"), out)

    def test_ultracode_follows_the_session(self):
        env = {"CLAUDE_LAUNCHER_ULTRACODE": "0", "CLAUDE_LAUNCHER_START": str(int(NOW - 100))}
        self.add(NOW - 5000, type="attachment", attachment={"type": "ultra_effort_enter"})  # avvio precedente
        self.assertNotIn("ultracode", self.line(self.payload(), **env))
        self.add(NOW - 50, type="user", message={"content": "<local-command-stdout>Ultracode on (this session only)</local-command-stdout>"})
        self.assertIn("ultracode", self.line(self.payload(), **env))
        self.add(NOW - 40, type="attachment", attachment={"type": "ultra_effort_exit"})
        self.assertNotIn("ultracode", self.line(self.payload(), **env))
        # testo che ne parla soltanto (output di un comando) e agenti: non contano
        self.add(NOW - 30, type="user", message={"content": [{"type": "tool_result", "content": '"ultra_effort_enter" <local-command-stdout>Ultracode on'}]})
        self.add(NOW - 20, type="attachment", isSidechain=True, attachment={"type": "ultra_effort_enter"})
        self.assertNotIn("ultracode", self.line(self.payload(), **env))

    def test_ultracode_half_written_line(self):
        env = {"CLAUDE_LAUNCHER_START": str(int(NOW - 100))}
        rec = json.dumps({"timestamp": iso(NOW), "attachment": {"type": "ultra_effort_enter"}}, separators=(",", ":"))
        self.log.write_text(rec[:40], encoding="utf-8")
        self.assertNotIn("ultracode", self.line(self.payload(), **env))
        with self.log.open("a", encoding="utf-8") as f:
            f.write(rec[40:] + "\n")
        self.assertIn("ultracode", self.line(self.payload(), **env))

    def test_ultracode_survives_clear(self):
        """/clear apre una sessione nuova nello stesso avvio e lascia ultracode com'era."""
        env = {"CLAUDE_LAUNCHER_ULTRACODE": "1", "CLAUDE_LAUNCHER_START": str(int(NOW - 100))}
        self.add(NOW - 50, type="user", message={"content": "<local-command-stdout>Ultracode off. Effort stays medium.</local-command-stdout>"})
        self.assertNotIn("ultracode", self.line(self.payload(), **env))
        self.log = self.dir / "y.jsonl"
        self.add(NOW - 10, type="user", message={"content": "ciao"})
        self.assertNotIn("ultracode", self.line(self.payload(session_id="sid2"), **env))
        env["CLAUDE_LAUNCHER_START"] = str(int(NOW - 5))  # un altro avvio riparte dalla scelta del launcher
        self.assertIn("ultracode", self.line(self.payload(session_id="sid3"), **env))

    def test_ultracode_unknown_outside_the_launcher(self):
        self.add(NOW - 90000, type="attachment", attachment={"type": "ultra_effort_enter"})
        self.assertNotIn("ultracode", self.line(self.payload()))

    def test_narrow_window_drops_extras_first(self):
        self.put("fla.json", {"at": NOW, "up": True, "active": 40, "total": 52})
        full = self.line(self.payload(), COLUMNS="200")
        self.assertIn("$0.80", full)
        a = self.line(self.payload(), COLUMNS=str(len(full) + 3))
        self.assertNotIn("$0.80", a)
        self.assertIn("↻2g11h", a)
        b = self.line(self.payload(), COLUMNS="40")
        for part in ("Opus 5.6", "alto", "ctx", "5h 63%", "sett 31%", "FLA 40/52"):
            self.assertIn(part, b)
        self.assertNotIn("↻", b)

    def test_no_permission_mode(self):
        """Claude Code non la passa e la cambia con Maiusc+Tab: la barra non deve dirne una vecchia."""
        (self.dir / "mode").mkdir()
        (self.dir / "mode" / "sid1").write_text("plan", encoding="utf-8")
        out = self.line(self.payload(), CLAUDE_LAUNCHER_MODE="bypassPermissions")
        self.assertTrue(out.startswith("Opus 5.6 · alto │"), out)

    def test_fla_down(self):
        for at, up in ((NOW, False), (NOW - 7200, False), (NOW - 7200, True), (NOW + 7200, True)):  # anche se era accesa due ore fa
            self.put("fla.json", {"at": at, "up": up, "active": 40, "total": 52})
            self.assertIn("FLA spento", self.line(self.payload()))

    def test_fla_opened_after_the_last_reading(self):
        """Lettura vecchia «spento» e FreeLLMAPI accesa: la prima riga dice già acceso."""
        with socket.create_server(("127.0.0.1", 0)) as s:
            base = f"http://127.0.0.1:{s.getsockname()[1]}"
            for at in (NOW, NOW - 7200):
                self.put("fla.json", {"at": at, "up": False, "active": 40, "total": 52})
                self.assertIn("FLA 40/52", self.line(self.payload(), FREELLM_BASE=base))
                self.assertIn("FLA 40/52", self.line(self.payload(), FREELLM_BASE=base.replace("127.0.0.1", "localhost") + "/v1"))
        # nome da cercare in rete: vale l'ultima lettura
        self.assertIn("FLA spento", self.line(self.payload(), FREELLM_BASE="http://nome.invalid:1"))

    def test_fla_port_from_its_config(self):
        with socket.create_server(("127.0.0.1", 0)) as s:
            (self.dir / "FreeLLMAPI").mkdir()
            self.put("FreeLLMAPI/config.json", {"port": s.getsockname()[1]})
            self.put("fla.json", {"at": NOW, "up": False, "active": 40, "total": 52})
            self.assertIn("FLA 40/52", self.line(self.payload(), FREELLM_BASE="", APPDATA=str(self.dir)))

    def test_one_reading_a_minute(self):
        """Il blocco si rinnova a ogni lettura: scriverlo vuoto lasciava la data della prima volta."""
        lock = self.dir / "fla.lock"
        lock.write_text("")
        os.utime(lock, (NOW - 7200, NOW - 7200))
        env = {k: v for k, v in self.env(STATUS_NOW=str(time.time())).items() if k != "STATUS_NO_POLL"}
        subprocess.run(CMD, input=b"{}", capture_output=True, env=env)
        self.assertLess(abs(time.time() - lock.stat().st_mtime), 10)

    def test_no_fla_without_freellmapi(self):
        self.put("fla.json", {"at": NOW, "up": True, "active": 40, "total": 52})
        self.assertNotIn("FLA", self.line(self.payload(), FREELLM_DB=str(self.dir / "manca.db")))
        self.assertNotIn("FLA", self.line(self.payload(), STATUS_FLAPOLL=str(self.dir / "manca.py")))

    def test_slow_child_does_not_hold_the_line(self):
        """Il lettore di FreeLLMAPI resta vivo dopo la riga: non deve tenerne aperta l'uscita."""
        slow = self.dir / "lento à.py"
        slow.write_text("import sys, time, pathlib\ntime.sleep(2)\npathlib.Path(sys.argv[1], 'fatto').write_text('x')", encoding="utf-8")
        env = {k: v for k, v in self.env(STATUS_FLAPOLL=str(slow)).items() if k != "STATUS_NO_POLL"}
        t = time.perf_counter()
        subprocess.run(CMD, input=b"{}", capture_output=True, env=env)
        self.assertLess(time.perf_counter() - t, 1)
        for _ in range(60):
            if (self.dir / "fatto").exists():
                break
            time.sleep(0.1)
        self.assertTrue((self.dir / "fatto").exists())

    def test_line_has_colours(self):
        """Modello arancio, quote verdi, poi gialle e rosse: la barra non deve mai diventare in bianco e nero."""
        for env in ({"COLORTERM": "truecolor"}, {"COLORTERM": "", "WT_SESSION": "", "NO_COLOR": "1"}):
            r = subprocess.run(CMD, input=json.dumps(self.payload(five=75, week=95, reset=NOW + 9000)).encode(), capture_output=True, env=self.env(**env))
            out = r.stdout.decode("utf-8")
            for color, text in (("232;138;95", "Opus 5.6"), ("108;203;95", "42%"), ("252;225;0", "5h 75%"), ("255;153;164", "sett 95%")):
                self.assertIn(f"38;2;{color}m{text}", out)

    def test_old_hook_is_silent(self):
        """Le sessioni aperte da un launcher fino alla 5.4.2 lo chiamano a ogni messaggio: ciò che scrive finirebbe a Claude."""
        for raw in ('{"session_id": "sid1", "permission_mode": "plan", "prompt": "ciao"}', "{", ""):
            r = subprocess.run([*CMD, "hook"], input=raw.encode(), capture_output=True, env=self.env())
            self.assertEqual((r.returncode, r.stdout, r.stderr), (0, b"", b""))

    def test_snapshot_kept_and_aged(self):
        self.line(self.payload())
        out = self.line(self.payload(rl=False), STATUS_NOW=str(NOW + 720))
        self.assertIn("5h 63%", out)
        self.assertEqual(out.count("(12m fa)"), 1)
        self.assertIn("(4h30 fa)", self.line(self.payload(rl=False), STATUS_NOW=str(NOW + 4.5 * 3600)))

    def test_stale_lower_value_in_same_window_ignored(self):
        self.line(self.payload(five=42, week=28))
        out = self.line(self.payload(five=0, week=22))
        self.assertIn("5h 42%", out)
        self.assertIn("sett 28%", out)
        self.assertIn("5h 3%", self.line(self.payload(five=3, week=28, reset=NOW + 5 * 3600)))

    def test_manual_reset_in_same_window(self):
        """Il reset chiesto dall'utente abbassa l'uso ma non cambia la scadenza."""
        def go(sid, ms, week, **kw):
            p = self.payload(five=10, week=week, session_id=sid, **kw)
            p["cost"]["total_api_duration_ms"] = ms
            return self.line(p)
        go("a", 0, 71)
        go("b", 500, 71)
        self.assertIn("sett 71%", go("c", 0, 4))     # appena aperta: non si sa quanto è recente
        self.assertIn("sett 4%", go("a", 900, 4))    # il server ha risposto: vale
        self.assertIn("sett 4%", go("b", 500, 71))   # ferma da prima del reset: non conta
        self.assertIn("sett 4%", go("d", 700, 71))   # mai vista, valore vecchio: non conta
        self.assertIn("sett 6%", go("b", 800, 6))    # riparte: vale
        self.assertIn("5h 10%", go("b", 900, 6, reset=NOW + 3600))  # anche se la scadenza si anticipa
        self.assertIn("↻1h00", go("b", 900, 6, reset=NOW + 3600))

    def test_alerts_rearm_after_manual_reset(self):
        for ms, pct in enumerate((10, 81, 79, 82, 4, 83)):
            p = self.payload(five=pct, week=10)
            p["cost"]["total_api_duration_ms"] = ms
            self.line(p)
        self.assertEqual(self.sent(), ["Claude 5h: 80%", "Claude 5h: 80%"])

    def test_expired_window(self):
        self.line(self.payload())
        self.assertIn("5h –", self.line(self.payload(rl=False), STATUS_NOW=str(NOW + 3 * 3600)))

    def test_alerts_once_per_threshold_and_rearm(self):
        for pct in (79, 81, 85, 91, 96, 97):
            self.line(self.payload(five=pct, week=10))
        self.assertEqual(self.sent(), ["Claude 5h: 80%", "Claude 5h: 90%", "Claude 5h: 95%"])
        self.line(self.payload(five=96, week=10, reset=NOW + 5 * 3600))
        self.assertEqual(self.sent()[3:], ["Claude 5h: 95%"])

    def test_old_window_from_idle_session_ignored(self):
        """Una sessione ferma rimanda la finestra di prima: non copre quella nuova e non ripete gli avvisi."""
        new = NOW + 5 * 3600
        self.line(self.payload(five=85, week=10, reset=new))
        for old in (NOW - 60, NOW + 60):  # già scaduta, oppure più vecchia di quella salvata
            self.assertIn("5h 85%", self.line(self.payload(five=96, week=10, reset=old)))
            self.assertIn("5h 85%", self.line(self.payload(five=85, week=10, reset=new)))
        self.assertEqual(self.sent(), ["Claude 5h: 80%"])

    def test_wrong_windows_clock(self):
        # avanti di 3 ore: la finestra finisce tra 2h10, ma per Windows è già finita
        p = lambda ms, reset=NOW - 3 * 3600 + 2 * 3600 + 600: self.payload(reset=reset, cost=0.8) | {"cost": {"total_cost_usd": 0.8, "total_api_duration_ms": ms}}
        self.line(p(1))
        self.assertIn("5h –", self.line(p(2)))
        self.put("clock.json", {"ahead": 3 * 3600, "boot": NOW - 5000})
        self.assertIn("5h 63% ↻2h10", self.line(p(3)))
        self.assertIn("sett 31% ↻2g14h", self.line(p(3)))
        # indietro di un'ora: finita davvero, anche se l'ultima risposta è di un attimo prima
        self.put("clock.json", {"ahead": -3600, "boot": NOW - 5000})
        self.assertIn("5h –", self.line(p(4, NOW + 1800)))
        self.assertEqual(json.loads((self.dir / "clock.json").read_text(encoding="utf-8"))["ahead"], -3600)

    def test_clock_fixed_with_the_launcher_closed(self):
        # corretto (indietro di un'ora) o PC riavviato: l'ora di accensione non è più quella, la misura non vale più
        for boot in (NOW - 5000 + 3600, NOW - 90000):
            self.put("clock.json", {"ahead": 3600, "boot": boot})
            self.assertIn("↻2h10", self.line(self.payload()))
        self.put("clock.json", {"ahead": 3600, "boot": NOW - 5000 + 20})  # lo scarto di giorni acceso
        self.assertIn("↻3h10", self.line(self.payload()))

    def test_accounts_do_not_share_quota(self):
        self.line(self.payload(five=85, week=10, reset=NOW + 5 * 3600))
        other = {"CLAUDE_CONFIG_DIR": str(self.dir / ".claude-due")}
        self.assertIn("5h 20%", self.line(self.payload(five=20, week=5, reset=NOW + 3600), **other))
        self.assertIn("5h 20%", self.line(self.payload(rl=False), **other))
        self.assertIn("5h 85%", self.line(self.payload(rl=False)))

    def faults(self):
        return json.loads((self.dir / "usage.json").read_text(encoding="utf-8")).get("faults", {})

    def test_modes_asked_and_not_given(self):
        opus = {"model": {"display_name": "Opus 5.6", "id": "claude-opus-5-6"}, "version": "2.1.354"}
        env = lambda ask, n: {"CLAUDE_LAUNCHER_ASK": ask, "CLAUDE_LAUNCHER_START": str(int(NOW - 100 + n))}
        self.line(self.payload(**opus), **env("opus", 0))
        self.assertEqual(self.faults(), {})
        # contata una volta per avvio, anche se la riga si ridisegna o cambia sessione con /clear
        for sid in ("sid1", "sid1", "sid2"):
            self.line(self.payload(**{**opus, "session_id": sid}), **env("fable", 1))
        self.assertEqual({k: v["n"] for k, v in self.faults().items()}, {"model:fable": 1})
        self.line(self.payload(**opus), **env("fable", 2))
        self.assertEqual(self.faults()["model:fable"], {"n": 2, "at": NOW, "version": "2.1.354"})
        # con un'altra versione si riconta; quando funziona si azzera
        self.line(self.payload(**{**opus, "version": "2.1.355"}), **env("fable", 3))
        self.assertEqual(self.faults()["model:fable"]["n"], 1)
        self.line(self.payload(**{**opus, "model": {"id": "claude-fable-5-2"}}), **env("fable", 4))
        self.assertNotIn("model:fable", self.faults())
        # il cambio fatto dall'utente dopo l'avvio non conta, né le sessioni aperte senza launcher
        self.line(self.payload(**{**opus, "model": {"id": "claude-sonnet-5-6"}}), **env("fable", 4))
        self.line(self.payload(**opus))
        self.assertNotIn("model:fable", self.faults())

    def api(self, ms, sid="sid1", **k):
        p = self.payload(session_id=sid, **k)
        p["cost"]["total_api_duration_ms"] = ms
        return p

    def usage(self, name="usage.json"):
        return json.loads((self.dir / name).read_text(encoding="utf-8"))

    def test_idle_session_does_not_refresh_the_reading(self):
        self.line(self.api(0, rl=False))
        self.line(self.api(900))
        out = self.line(self.api(900), STATUS_NOW=str(NOW + 720))
        self.assertIn("(12m fa)", out)
        self.assertEqual(self.usage()["rl_at"], NOW)
        self.assertNotIn(" fa)", self.line(self.api(1500), STATUS_NOW=str(NOW + 720)))
        self.assertEqual(self.usage()["rl_at"], NOW + 720)

    def test_reading_not_lost_when_the_quota_is_not_saved(self):
        """Quota non salvata: la risposta resta da leggere, non segnata come già vista."""
        self.line(self.api(0, rl=False))
        self.line(self.api(900, five=40))
        (self.dir / "usage.json").unlink()
        (self.dir / "usage.json").mkdir()  # la scrittura non riesce
        self.line(self.api(1500, five=5))
        self.assertEqual(json.loads((self.dir / "api-sid1.json").read_text())["ms"], 900)

    def test_quota_of_the_previous_login_dropped(self):
        cfg = self.dir / "account"
        cfg.mkdir()
        env = {"CLAUDE_CONFIG_DIR": str(cfg)}
        login = lambda u: (cfg / ".claude.json").write_text(json.dumps({"oauthAccount": u and {"accountUuid": u, "organizationUuid": "o"}}), encoding="utf-8")
        login("uno")
        self.line(self.api(0, rl=False), **env)
        self.assertIn("5h 63%", self.line(self.api(900), **env))
        self.assertNotIn("uno", "".join(f.read_text(encoding="utf-8") for f in self.dir.glob("usage-*.json")))
        login("due")
        self.assertIn("5h –", self.line(self.api(0, "sid2", rl=False), **env))
        self.assertIn("5h –", self.line(self.api(900), **env))  # sessione ferma del vecchio accesso
        self.assertIn("5h 7%", self.line(self.api(500, "sid2", five=7), **env))
        # la sessione ferma insiste, con un reset più tardi: dopo la prima risposta del nuovo non deve tornare
        self.assertIn("5h 7%", self.line(self.api(900, reset=NOW + 4 * 3600), **env))
        self.assertEqual(json.loads(next(self.dir.glob("usage-*.json")).read_text(encoding="utf-8"))["rate_limits"]["five_hour"]["used_percentage"], 7)
        (cfg / ".claude.json").write_text("{", encoding="utf-8")  # file a metà: non si butta niente
        self.assertIn("5h 7%", self.line(self.api(500, "sid2", rl=False), **env))
        login(None)
        self.assertIn("5h –", self.line(self.api(0, "sid3", rl=False), **env))

    def test_answers_without_limits_are_noted(self):
        self.line(self.api(0, rl=False))
        self.assertNotIn("no_limits", self.usage())
        self.line(self.api(900, rl=False))
        self.assertTrue(self.usage()["no_limits"])
        self.line(self.api(1200))
        self.assertNotIn("no_limits", self.usage())

    def test_resumed_session_is_not_an_answer(self):
        """Riprendendo una sessione il tempo API può ripartire da quello di prima: non è una risposta senza limiti."""
        self.line(self.api(90_000, rl=False))
        self.assertNotIn("no_limits", self.usage())

    def test_bad_input_never_crashes(self):
        for raw in ("", "{", "[]", "null", json.dumps({"rate_limits": {"five_hour": None}}), json.dumps({"context_window": {"used_percentage": -3}})):
            self.assertTrue(self.line(raw).strip())

    def test_speed(self):
        self.log.write_text(("x" * 2000 + "\n") * 4000, encoding="utf-8")  # 8 MB
        data = json.dumps(self.payload(five=10, week=10)).encode()
        times = []
        for _ in range(9):
            t = time.perf_counter()
            subprocess.run(CMD, input=data, capture_output=True, env=self.env())
            times.append((time.perf_counter() - t) * 1000)
        med = statistics.median(times)
        print(f"\nindicatore: mediana {med:.0f} ms, prima volta {times[0]:.0f} ms (avvio incluso)")
        self.assertLess(med, 80)


if __name__ == "__main__":
    unittest.main()
