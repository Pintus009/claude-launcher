// Hook UserPromptSubmit del launcher: nessun modello, nessuna rete, esce sempre con 0.
// Salva il permission mode per la statusline. Inietta al massimo una riga (≤25 token) solo se il prompt è pesante
// o la quota è quasi finita; altrimenti non scrive nulla (stdout vuoto = zero token).
const fs = require('fs');
const path = require('path');

// installato dal launcher e poi spento con questa sessione ancora aperta: non suggerisce un comando che non c'è più
const OFF = process.env.CLAUDE_PLUGIN_ROOT && !fs.existsSync(path.join(__dirname, '..', '..', 'fla.py'));
const CACHE = process.env.FLA_CACHE || path.join(__dirname, '..', 'statusline', 'cache');
// quota dell'account in uso: stesso nome di file di claude-stato.exe
const DIR = path.resolve(process.env.CLAUDE_CONFIG_DIR || path.join(require('os').homedir(), '.claude')).toLowerCase();
const USAGE = DIR === path.join(require('os').homedir(), '.claude').toLowerCase() ? 'usage.json' : `usage-${require('crypto').createHash('sha1').update(DIR).digest('hex').slice(0, 8)}.json`;
const HEAVY = /\b(implementa|scrivi|crea|genera|riscrivi|refactor|riassumi|traduci|documenta|ricerca|review|rivedi|debug|analizza)/i;

try {
  const raw = fs.readFileSync(0, 'utf8');
  const input = raw.trim() ? JSON.parse(raw) : null;
  if (!OFF && input && typeof input === 'object' && !Array.isArray(input)) {
    const sid = String(input.session_id || '');
    if (/^[\w-]+$/.test(sid) && input.permission_mode) {
      fs.mkdirSync(path.join(CACHE, 'mode'), { recursive: true });
      fs.writeFileSync(path.join(CACHE, 'mode', sid), String(input.permission_mode));
    }
    const prompt = String(input.prompt || '');
    const heavy = prompt.length > 1500 || (prompt.length > 60 && HEAVY.test(prompt));
    let quota = null;
    try {
      const snap = JSON.parse(fs.readFileSync(path.join(CACHE, USAGE), 'utf8'));
      let now = Date.now() / 1000;
      // orologio di Windows avanti o indietro, misurato dal launcher (orologio.rs): le quote finiscono a un'ora del server
      try {
        const c = JSON.parse(fs.readFileSync(path.join(CACHE, 'clock.json'), 'utf8'));
        if (Math.abs(now - require('os').uptime() - c.boot) < 60) now -= c.ahead || 0;
      } catch {}
      for (const [key, label, limit] of [['five_hour', '5h', 85], ['seven_day', 'sett', 90]]) {
        const w = snap.rate_limits?.[key];
        if (w && w.used_percentage >= limit && (w.resets_at == null || w.resets_at > now)) { quota = `quota ${label} ${Math.round(w.used_percentage)}%`; break; }
      }
    } catch {}
    if (quota && heavy) process.stdout.write(`Claude Launcher: ${quota} e lavoro pesante: delega con fla, sii breve.\n`);
    else if (quota) process.stdout.write(`Claude Launcher: ${quota}: delega a fla, sii breve.\n`);
    else if (heavy) process.stdout.write('Claude Launcher: lavoro pesante, delega con fla (skill delega).\n');
  }
} catch {}
process.exitCode = 0;
