import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import paths

HOOK = str(paths.HERE / "hook.js")


class HookTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.cache = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def hook(self, prompt="ciao", raw=None, sid="abc-1", mode="plan"):
        data = raw if raw is not None else json.dumps({"session_id": sid, "hook_event_name": "UserPromptSubmit",
                                                       "permission_mode": mode, "prompt": prompt})
        r = subprocess.run([shutil.which("node"), HOOK], input=data.encode(), capture_output=True,
                           env={**os.environ, "FLA_CACHE": str(self.cache)}, timeout=10)
        self.assertEqual(r.returncode, 0)
        return r.stdout.decode("utf-8")

    def quota(self, five, week=10):
        paths.write_json(self.cache / "usage.json", {"rl_at": time.time(), "rate_limits": {
            "five_hour": {"used_percentage": five, "resets_at": time.time() + 3600},
            "seven_day": {"used_percentage": week, "resets_at": time.time() + 86400}}})

    def assert_short(self, out):
        self.assertEqual(out.count("\n"), 1)
        self.assertLessEqual(len(out), 80)  # ~25 token
        self.assertIn("fla", out)

    def test_simple_prompt_silent(self):
        self.quota(30)
        self.assertEqual(self.hook("che ore sono?"), "")

    def test_quota_with_a_wrong_windows_clock(self):
        self.quota(95)
        up = subprocess.run([shutil.which("node"), "-p", "Date.now() / 1000 - os.uptime()"], capture_output=True, text=True)
        boot = float(up.stdout)
        paths.write_json(self.cache / "clock.json", {"ahead": -7200, "boot": boot})  # indietro di 2 ore: la finestra è già finita
        self.assertEqual(self.hook("che ore sono?"), "")
        paths.write_json(self.cache / "clock.json", {"ahead": -7200, "boot": boot - 7200})  # poi corretto: la misura non vale più
        self.assert_short(self.hook("che ore sono?"))

    def test_quota_of_the_account_in_use(self):
        self.quota(95)
        os.environ["CLAUDE_CONFIG_DIR"] = str(self.cache / "altro")
        try:
            self.assertEqual(self.hook("che ore sono?"), "")
        finally:
            del os.environ["CLAUDE_CONFIG_DIR"]
        self.assert_short(self.hook("che ore sono?"))

    def test_mode_recorded(self):
        self.hook(mode="acceptEdits")
        self.assertEqual((self.cache / "mode" / "abc-1").read_text(encoding="utf-8"), "acceptEdits")

    def test_bad_session_id_not_used_as_path(self):
        self.hook(sid="../../evil")
        self.assertFalse((self.cache / "mode").exists() and any((self.cache / "mode").iterdir()))

    def test_heavy_prompt(self):
        out = self.hook("Implementa il modulo di parsing dei log con test e gestione degli errori per tutti i formati")
        self.assert_short(out)

    def test_long_prompt(self):
        self.assert_short(self.hook("dati " * 400))

    def test_quota_high(self):
        self.quota(92)
        out = self.hook("ciao")
        self.assert_short(out)
        self.assertIn("92%", out)

    def test_expired_quota_ignored(self):
        paths.write_json(self.cache / "usage.json", {"rate_limits": {"five_hour": {"used_percentage": 99, "resets_at": time.time() - 10}}})
        self.assertEqual(self.hook("ciao"), "")

    def test_garbage_input(self):
        for raw in ("", "{", "null", "[1]"):
            self.assertEqual(self.hook(raw=raw), "")


if __name__ == "__main__":
    unittest.main()
