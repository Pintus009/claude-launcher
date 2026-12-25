import os
import re
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import paths
from fakefla import Server, make_db

FLA = [sys.executable, str(paths.HERE / "fla.py")]


class FlaTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        t = Path(self.tmp.name)
        self.db, self.cache, self.state, self.jobs = t / "freeapi.db", t / "cache", t / "state", t / "jobs"
        self.server = Server(delay=1.0)
        self.env = {**os.environ, "FREELLM_DB": str(self.db), "FREELLM_BASE": self.server.url,
                    "FREELLM_STATE": str(self.state), "FLA_CACHE": str(self.cache), "FLA_JOBS": str(self.jobs)}

    def tearDown(self):
        self.server.close()
        self.tmp.cleanup()

    def fla(self, *args, ok=True):
        r = subprocess.run(FLA + list(args), capture_output=True, env=self.env, timeout=120)
        out = r.stdout.decode("utf-8")
        if ok:
            self.assertEqual(r.returncode, 0, out + r.stderr.decode("utf-8", "replace"))
        return r.returncode, out

    def poll(self):
        r = subprocess.run([sys.executable, str(paths.HERE / "flapoll.py"), str(self.cache)], env=self.env, capture_output=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        return paths.read_json(self.cache / "fla.json")

    def test_poller(self):
        make_db(self.db, cooled=[("prov-a", "m-quota")], quota=[("prov-b", 1000, 250, "2030-01-01T00:00:00Z")],
                errors=["Key 3 transport error"])
        fla = self.poll()
        self.assertTrue(fla["up"])
        self.assertEqual((fla["active"], fla["total"]), (3, 4))  # niente custom (a pagamento) né piattaforme senza chiave
        self.assertEqual(fla["cooled"], ["m-quota"])
        prov = {p["platform"]: p for p in fla["providers"]}
        self.assertEqual((prov["prov-b"]["remaining"], prov["prov-b"]["limit"]), (250, 1000))
        self.assertEqual(prov["prov-a"]["active"], 1)
        self.assertEqual(fla["errors"][0], "Key 3 transport error")

    def test_poller_down(self):
        make_db(self.db)
        self.server.close()
        self.env["FREELLM_BASE"] = "http://127.0.0.1:9"
        self.assertFalse(self.poll()["up"])
        self.server = Server()

    def test_busy_app_is_up(self):
        """Accesa ma impegnata: la porta accetta e la risposta non arriva."""
        make_db(self.db)
        with socket.create_server(("127.0.0.1", 0)) as s:
            self.env["FREELLM_BASE"] = f"http://127.0.0.1:{s.getsockname()[1]}"
            self.assertTrue(self.poll()["up"])

    def test_status_reads_again_when_old(self):
        make_db(self.db)
        for old in ({"at": time.time() - 7200, "up": True}, {"at": time.time(), "up": False}):
            paths.write_json(self.cache / "fla.json", old)
            self.assertRegex(self.fla("status")[1], r"FreeLLMAPI: 4/4 modelli \(aggiornato \d s fa\)")

    def test_fallback_silent_and_result_file(self):
        make_db(self.db)
        _, out = self.fla("run", "codice", "scrivi una funzione")
        self.assertRegex(out, r"^ok [0-9a-f]{4} ")
        self.assertIn("m-ok", out)
        self.assertIn("risultato di m-ok", out)
        self.assertNotRegex(out.lower(), r"503|429|errore|down|quota")
        self.assertLessEqual(len(out.strip().splitlines()), 2)
        jid = out.split()[1]
        text = (self.jobs / f"{jid}.md").read_text(encoding="utf-8")
        self.assertIn("terza riga", text)
        self.assertNotIn("[modello:", text)
        self.assertEqual([c[0] for c in self.server.calls], ["m-down", "m-quota", "m-ok"])

    def test_provider_order(self):
        make_db(self.db)
        conn = sqlite3.connect(self.db)
        for p in ("google", "agnes", "groq", "openrouter", "nvidia", "typhoon", "simplellm"):
            conn.execute("INSERT INTO api_keys (platform) VALUES (?)", (p,))
            conn.execute(
                "INSERT INTO models (platform, model_id, intelligence_rank, context_window) VALUES (?,?,?,100000)",
                (p, f"x-{p}", 90),
            )
        conn.commit()
        conn.close()
        cases = [
            ("ricerca", "google"),
            ("riassunto", "google"),
            ("traduzione", "google"),
            ("doc", "agnes"),
            ("codice", "groq"),
            ("review", "groq"),
            ("piano", "groq"),
            ("analisi", "openrouter"),
            ("classifica", "openrouter"),
            ("piccolo", "simplellm"),
        ]
        for tipo, prov in cases:
            with self.subTest(tipo=tipo):
                self.server.calls.clear()
                self.fla("run", tipo, "prova")
                self.assertEqual([c[0] for c in self.server.calls], [f"x-{prov}"])

    def test_provider_reserves(self):
        make_db(self.db)
        conn = sqlite3.connect(self.db)
        for p in ("openrouter", "nvidia", "typhoon"):
            conn.execute("INSERT INTO api_keys (platform) VALUES (?)", (p,))
        conn.execute("DELETE FROM models")
        conn.executemany("INSERT INTO models (platform, model_id, intelligence_rank, context_window) VALUES (?,?,?,100000)",
                         [("openrouter", "m-down", 10), ("nvidia", "m-quota", 20), ("typhoon", "m-ok", 90), ("prov-b", "m-ok2", 1)])
        conn.commit()
        conn.close()
        self.server.calls.clear()
        self.fla("run", "analisi", "prova")
        self.assertEqual([c[0] for c in self.server.calls], ["m-down", "m-quota", "m-ok"])

    def test_code_reserves(self):
        """Codice, review e piano: Groq, poi Agnes (prima la 3.0), poi Typhoon, anche se altri modelli sono più forti."""
        for tipo in ("codice", "review", "piano"):
            with self.subTest(tipo=tipo):
                self.db.unlink(missing_ok=True)
                make_db(self.db)
                conn = sqlite3.connect(self.db)
                conn.execute("DELETE FROM models")
                conn.executemany("INSERT INTO api_keys (platform) VALUES (?)", [("groq",), ("agnes",), ("typhoon",)])
                conn.executemany("INSERT INTO models (platform, model_id, intelligence_rank, context_window, tpm_limit) VALUES (?,?,?,?,?)",
                                 [("groq", "x-groq", 39, 131072, 7000), ("agnes", "agnes-2.5-flash", 63, 262144, None),
                                  ("agnes", "agnes-3.0-flash", 35, None, None), ("typhoon", "x-typhoon", 50, 131072, None),
                                  ("prov-b", "gpt-oss-120b", 1, 131072, None)])
                conn.commit()
                conn.close()
                big = Path(self.tmp.name) / "grande.txt"
                big.write_text("parola " * 3500, encoding="utf-8")
                self.server.calls.clear()
                self.fla("run", tipo, "prova")
                self.fla("run", tipo, "prova", "--file", str(big))
                self.assertEqual([c[0] for c in self.server.calls], ["x-groq", "agnes-3.0-flash"])
                conn = sqlite3.connect(self.db)
                conn.execute("UPDATE models SET model_id = 'm-down' WHERE platform = 'groq'")
                conn.execute("UPDATE models SET model_id = 'm-quota' WHERE platform = 'agnes' AND model_id LIKE '%3.0%'")
                conn.execute("DELETE FROM models WHERE model_id = 'agnes-2.5-flash'")
                conn.commit()
                conn.close()
                (self.state / "health.json").unlink(missing_ok=True)
                self.server.calls.clear()
                self.fla("run", tipo, "prova")
                self.assertEqual([c[0] for c in self.server.calls], ["m-down", "m-quota", "x-typhoon"])

    def test_tpm_limit(self):
        """Una richiesta oltre il limite al minuto salta subito i modelli che la rifiuterebbero (Groq: 8.000 token)."""
        def sql(text):
            conn = sqlite3.connect(self.db)
            conn.executescript(text)
            conn.close()
        make_db(self.db)
        sql("""INSERT INTO api_keys (platform) VALUES ('groq');
            INSERT INTO models (platform, model_id, intelligence_rank, context_window, tpm_limit) VALUES
            ('groq', 'x-120b', 10, 131072, 8000), ('groq', 'x-20b', 20, 131072, 8000), ('groq', 'x-27b', 39, 131072, 70000);""")
        big = Path(self.tmp.name) / "grande.txt"
        big.write_text("parola " * 3500, encoding="utf-8")  # 24.500 caratteri, come la richiesta rifiutata davvero

        def calls(*args):
            self.server.calls.clear()
            self.fla("run", *args)
            return [c[0] for c in self.server.calls]
        self.assertEqual(calls("codice", "prova"), ["x-120b"])
        for tipo in ("codice", "review", "piano"):
            with self.subTest(tipo=tipo):
                self.assertEqual(calls(tipo, "prova", "--file", str(big)), ["x-27b"])
        # lo stesso modello anche da un fornitore senza limite: si usa, ma nell'ordine normale e non più per primo come Groq
        sql("""INSERT INTO models (platform, model_id, intelligence_rank, context_window) VALUES ('prov-b', 'x-120b', 11, 131072);
            DELETE FROM models WHERE model_id = 'x-27b'; UPDATE models SET intelligence_rank = 5 WHERE model_id = 'm-ok';""")
        self.assertEqual(calls("codice", "prova", "--file", str(big)), ["m-ok"])
        sql("DELETE FROM models WHERE model_id LIKE 'm-%'")
        self.assertEqual(calls("codice", "prova", "--file", str(big)), ["x-120b"])
        # nessuno ci sta: si prova lo stesso, la stima può essere alta
        sql("DELETE FROM models WHERE platform <> 'groq'")
        self.assertEqual(calls("codice", "prova", "--file", str(big)), ["x-120b"])

    def test_cooled_models_skipped(self):
        make_db(self.db, cooled=[("prov-a", "m-down"), ("prov-a", "m-quota")])
        self.poll()
        self.fla("run", "review", "rivedi")
        self.assertEqual([c[0] for c in self.server.calls], ["m-ok"])

    def test_three_parallel_jobs(self):
        make_db(self.db, cooled=[("prov-a", "m-down"), ("prov-a", "m-quota")])
        self.poll()
        t = time.perf_counter()
        ids = []
        for kind in ("codice", "riassunto", "doc"):
            _, out = self.fla("run", kind, f"compito {kind}", "--bg")
            m = re.match(r"job ([0-9a-f]{4}) avviato", out)
            self.assertTrue(m, out)
            ids.append(m.group(1))
        _, out = self.fla("wait", *ids)
        elapsed = time.perf_counter() - t
        self.assertEqual(sum(l.startswith("ok ") for l in out.splitlines()), 3, out)
        self.assertLess(elapsed, 3 * 1.0 + 4)  # in serie sarebbero almeno 3 s di risposta più 3 avvii
        _, st = self.fla("status")
        for jid in ids:
            self.assertIn(jid, st)

    def test_files_attached_and_fix_limit(self):
        make_db(self.db, cooled=[("prov-a", "m-down"), ("prov-a", "m-quota")])
        self.poll()
        src = Path(self.tmp.name) / "mod.py"
        src.write_text("def f():\n    return 42\n", encoding="utf-8")
        _, out = self.fla("run", "review", "--file", str(src))
        jid = out.split()[1]
        self.assertIn("return 42", self.server.calls[-1][1])
        self.assertEqual(self.fla("fix", jid, "--bg", ok=False)[0], 1)  # manca la correzione
        for n in range(3):
            _, out = self.fla("fix", jid, f"correzione {n}", *(["--bg"] if n == 1 else []))
            if n == 1:
                _, out = self.fla("wait", jid)
                self.assertNotIn("--bg", self.server.calls[-1][1])
            self.assertTrue(out.startswith(f"ok {jid}"), out)
            self.assertIn(f"correzione {n}", self.server.calls[-1][1])
            self.assertIn("risultato di", self.server.calls[-1][1])  # riceve l'output precedente
        code, out = self.fla("fix", jid, "quarta", ok=False)
        self.assertEqual(code, 3)
        self.assertIn("3 correzioni", out)

    def test_all_failed(self):
        make_db(self.db, cooled=[("prov-b", "m-ok"), ("prov-b", "m-ok2")])
        self.poll()
        code, out = self.fla("run", "codice", "x", ok=False)
        self.assertEqual(code, 2)
        self.assertIn("fai tu", out)
        # correggere un lavoro mai riuscito: riparte dal compito, con la nota
        db = sqlite3.connect(self.db)
        db.execute("DELETE FROM rate_limit_cooldowns")
        db.commit()
        db.close()
        self.poll()
        _, out = self.fla("fix", out.split()[1].rstrip(":"), "più breve")
        self.assertTrue(out.startswith("ok"), out)
        self.assertIn("più breve", self.server.calls[-1][1])


if __name__ == "__main__":
    unittest.main()
