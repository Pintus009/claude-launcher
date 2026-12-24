import json
import re
import subprocess
import sys
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import flow
import paths
import test_fla
from fakefla import make_db


class FlowTest(unittest.TestCase):
    tearDown, fla, poll = test_fla.FlaTest.tearDown, test_fla.FlaTest.fla, test_fla.FlaTest.poll

    def setUp(self):
        test_fla.FlaTest.setUp(self)
        self.flows = Path(self.tmp.name) / "flow"
        self.env.update(FLA_FLOWS=str(self.flows), CLAUDE_CODE_SESSION_ID="sess-1")

    def flow(self, agents, ok=True, **extra):
        f = Path(self.tmp.name) / "flusso.json"
        f.write_text(json.dumps({"nome": "Prova del flusso", "agenti": agents, **extra}), encoding="utf-8-sig")
        return self.fla("flow", str(f), ok=ok)

    def saved(self):
        return paths.read_json(next(self.flows.glob("sess-1.*.json")))

    def test_parallel_then_dependent(self):
        make_db(self.db, cooled=[("prov-a", "m-down"), ("prov-a", "m-quota")])
        self.poll()
        t = time.perf_counter()
        _, out = self.flow([
            {"nome": "sintesi", "tipo": "doc", "compito": "unisci", "dopo": ["uno", "due"]},
            {"nome": "uno", "tipo": "ricerca", "compito": "cerca A"},
            {"nome": "due", "tipo": "riassunto", "compito": "cerca B"}])
        self.assertLess(time.perf_counter() - t, 2 * 1.0 + 4)
        self.assertEqual(len(re.findall(r"^(?:uno|due|sintesi): ok [0-9a-f]{4} \[m-ok2?\]", out, re.M)), 3, out)
        self.assertTrue(out.strip().splitlines()[-1].startswith("sintesi"), out)
        last = self.server.calls[-1][1]
        self.assertIn("unisci", last)
        self.assertEqual(last.count("risultato di m-ok"), 2)
        self.assertIn("agente «uno»", last)
        st = self.saved()
        self.assertTrue(st["ended"])
        self.assertEqual({a["status"] for a in st["agents"]}, {"ok"})
        self.assertFalse(list(self.jobs.glob("*.now")))
        self.assertEqual(self.fla("status")[1].count(" ok "), 3)

    def test_failure_skips_dependents_only(self):
        make_db(self.db, cooled=[("prov-a", "m-down"), ("prov-a", "m-quota")])
        self.poll()
        secret = Path(self.tmp.name) / ".env"
        secret.write_text("X=1", encoding="utf-8")
        code, out = self.flow([
            {"nome": "rotto", "tipo": "doc", "compito": "x", "file": [str(secret)]},
            {"nome": "dopo", "tipo": "doc", "compito": "y", "dopo": "rotto"},
            {"nome": "dopo2", "tipo": "doc", "compito": "z", "dopo": ["dopo"]},
            {"nome": "sano", "tipo": "doc", "compito": "w"}], ok=False)
        self.assertEqual(code, 2, out)
        self.assertEqual([a["status"] for a in self.saved()["agents"]], ["fail", "saltato", "saltato", "ok"])
        self.assertIn("rotto: FALLITO", out)
        self.assertEqual(out.count("SALTATO"), 2)

    def test_live_model(self):
        make_db(self.db)
        f = Path(self.tmp.name) / "f.json"
        f.write_text('{"nome": "Titolo chiaro", "agenti": [{"nome": "a", "tipo": "codice", "compito": "x"}]}', encoding="utf-8")
        p = subprocess.Popen(test_fla.FLA + ["flow", str(f)], env=self.env, stdout=subprocess.PIPE)
        seen = set()
        while p.poll() is None:
            for s in self.flows.glob("*.json"):
                a = (paths.read_json(s) or {"agents": [{}]})["agents"][0]
                seen.add((a.get("status"), a.get("model")))
            time.sleep(0.05)
        p.communicate()
        self.assertIn(("lavora", "m-ok"), seen)

    def test_stdin(self):
        make_db(self.db)
        spec = json.dumps({"nome": "Città", "agenti": [{"nome": "è", "tipo": "doc", "compito": "x"}]}, ensure_ascii=False).encode()
        r = subprocess.run(test_fla.FLA + ["flow", "-"], input=spec, env=self.env, capture_output=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertEqual(self.saved()["name"], "Città")

    def test_long_task(self):
        make_db(self.db)
        _, out = self.flow([{"nome": "a", "tipo": "riassunto", "compito": "parola " * 6000 + "FINE"}])
        self.assertIn("a: ok", out)
        self.assertIn("FINE", self.server.calls[-1][1])

    def test_result_survives_locked_progress_file(self):
        make_db(self.db)
        f = Path(self.tmp.name) / "f.json"
        f.write_text('{"nome": "Titolo chiaro", "agenti": [{"nome": "a", "tipo": "doc", "compito": "x"}]}', encoding="utf-8")
        p = subprocess.Popen(test_fla.FLA + ["flow", str(f)], env=self.env, stdout=subprocess.PIPE)
        held = None
        while p.poll() is None:
            held = held or next((open(n, encoding="utf-8") for n in self.jobs.glob("*.now")), None)
            time.sleep(0.02)
        out = p.communicate()[0].decode("utf-8")
        self.assertIsNotNone(held)
        held.close()
        self.assertEqual((p.returncode, "a: ok" in out), (0, True), out)

    def test_invalid(self):
        base = {"nome": "a", "tipo": "doc", "compito": "x"}
        for agents, why in [([], "almeno un agente"), ([{**base, "tipo": "boh"}], "tipo non valido"), ([{**base, "tipo": ["doc"]}], "tipo non valido"), ([base, base], "stesso nome"),
                            ([{**base, "dopo": ["z"]}], "non c'è"), ([{**base, "dopo": ["a"]}], "gira in tondo"),
                            ([{**base, "file": ["manca.txt"]}], "file non trovato"), ([{**base, "dipende": []}], "sconosciuti"),
                            ([{"nome": "a", "tipo": "doc"}], "servono nome e compito"), (["x"], "non è un oggetto")]:
            with self.subTest(why), self.assertRaises(ValueError) as e:
                flow.check({"nome": "Titolo chiaro", "agenti": agents})
            self.assertIn(why, str(e.exception))
        for title in (None, "", " Workflow ", 3):
            with self.subTest(title), self.assertRaisesRegex(ValueError, "oggetto di una mail"):
                flow.check({"nome": title, "agenti": [base]})
        code, out = self.flow([], ok=False)
        self.assertEqual((code, out.startswith("flusso non valido")), (1, True))


if __name__ == "__main__":
    unittest.main()
