// Lo usa fla.py. Uso: node freellmapi-ask.js "<compito>" [file ...] [--role code|review|debug|plan|research|summary|docs|translate|json|analysis|classify|small] [--exclude id,id] [--model id]
// Prova i modelli gratuiti di FreeLLMAPI uno dopo l'altro, in silenzio. Stampa la risposta e, in ultima riga, [modello: id].
// Se falliscono tutti: "FREELLM ALL FAILED" (exit 2) e fa Claude. Mai provider a pagamento (platform custom) né "auto".
process.emitWarning = () => {};
const fs = require('fs');
const path = require('path');
const { spawn } = require('child_process');
const { DatabaseSync } = require('node:sqlite');
const { read, write, redact, isSecretFile } = require('./freellm/common');

// se 31415 è occupata FreeLLMAPI ne prende un'altra e la scrive in config.json
const port = () => { try { return Number(JSON.parse(fs.readFileSync(path.join(process.env.APPDATA, 'FreeLLMAPI', 'config.json'), 'utf8')).port) || 31415; } catch { return 31415; } };
const BASE = process.env.FREELLM_BASE || `http://127.0.0.1:${port()}`;
const EXE = path.join(process.env.LOCALAPPDATA || '', 'Programs', 'freellmapi-desktop', 'FreeLLMAPI.exe');
const MAX_CHARS = 400000;
const CALL_MS = 120000;
const TOTAL_MS = 540000;
const SYSTEM = 'Rispondi in italiano, conciso, solo il risultato. Non puoi eseguire comandi né leggere file oltre a quelli allegati.';

// Famiglie di modelli (un modello ha più ID, uno per provider) e preferiti per ruolo, provati per primi
// in quest'ordine; poi tutti gli altri per livello.
const FAM = {
  'gpt-oss-120b': /gpt-oss-120b/,
  'gpt-oss-20b': /gpt-oss-20b/,
  safeguard: /gpt-oss-safeguard-20b/,
  'agnes-2.5': /^agnes-2\.5-flash$/,
  'agnes-3.0': /^agnes-3\.0-flash$/,
  'super-vl': /nemotron-3[.-]5-super-vl/,
  lightning: /nemotron-3\.5-lightning/,
  'nano-omni': /nemotron-3-nano-omni-30b/,
  'qwen-27b': /(^|\/)qwen3\.8-27b(-free)?$/i,
  'flash-lite': /^gemini-(3\.5-flash-lite|flash-lite-latest)$/,
  typhoon: /typhoon-v2\.5-30b/,
  lfm3: /lfm-3-1\.7b/,
  'deepseek-0731': /^deepseek-v4-flash-0731$/,
  deepseek: /^deepseek-v4-flash$/,
  'qwen-flash': /^qwen3\.8-flash$/,
  luna: /^gpt-5\.6-luna$/,
  'gemini-flash': /^gemini-3\.8-flash$/,
  minimax: /^minimax-m3$/,
};
const CODE = ['gpt-oss-120b', 'deepseek-0731', 'qwen-flash', 'gpt-oss-20b', 'minimax', 'nano-omni', 'qwen-27b', 'deepseek'];
const PREF = {
  code: CODE, debug: CODE,
  review: ['gpt-oss-120b', 'qwen-flash', 'luna', 'super-vl', 'gpt-oss-20b', 'deepseek-0731', 'nano-omni'],
  plan: ['gpt-oss-120b', 'luna', 'super-vl', 'gpt-oss-20b', 'qwen-flash', 'gemini-flash'],
  research: ['gpt-oss-120b', 'gemini-flash', 'flash-lite', 'agnes-2.5', 'gpt-oss-20b', 'super-vl'],
  summary: ['agnes-2.5', 'gpt-oss-20b', 'gemini-flash', 'flash-lite', 'agnes-3.0'],
  docs: ['agnes-2.5', 'gpt-oss-120b', 'gemini-flash', 'gpt-oss-20b'],
  translate: ['agnes-2.5', 'gpt-oss-120b', 'gemini-flash', 'flash-lite', 'gpt-oss-20b'],
  json: ['gpt-oss-120b', 'agnes-3.0', 'qwen-27b', 'gemini-flash', 'flash-lite', 'gpt-oss-20b'],
  analysis: ['super-vl', 'lightning', 'gpt-oss-120b', 'luna', 'gemini-flash', 'typhoon'],
  classify: ['safeguard', 'gpt-oss-20b', 'agnes-3.0', 'lfm3'],
  small: ['lfm3', 'gpt-oss-20b'],
};
// Fornitori per ruolo, il primo e poi le riserve: vengono prima delle preferenze qui sopra, che ordinano i modelli
// dentro ciascuno. Al massimo PER_PROV modelli l'uno, così un fornitore fermo non consuma il tempo delle riserve.
// Codice: Groq rifiuta le richieste oltre 7-8.000 token, quelle grandi vanno alle riserve.
const CODING = ['groq', 'agnes', 'typhoon'], ANALYSIS = ['openrouter', 'nvidia', 'typhoon'];
const PROV = {
  research: ['google'], summary: ['google', 'agnes'], translate: ['google', 'agnes'], docs: ['agnes'],
  code: CODING, debug: CODING, review: CODING, plan: CODING,
  analysis: ANALYSIS, classify: ANALYSIS, small: ['simplellm'],
};
const PER_PROV = 2;
const BLOCK = /poolside/; // mai usati: troppo lenti
// Livelli per intelligence_rank (più basso = più forte). Il livello D (modelli piccoli) non tocca mai il codice.
const tier = (rank) => (rank <= 40 ? 0 : rank <= 70 ? 1 : rank <= 95 ? 2 : 3);
const HARD = new Set(['code', 'review', 'debug', 'plan', 'analysis']);

const note = (ok, model) => write('last.json', { ts: Date.now(), ok, model });
const fail = (m) => { console.log('FREELLM ERR', m); process.exit(1); };
const allFailed = (m) => { note(false); console.log('FREELLM ALL FAILED:', m, '-> fa Claude'); process.exit(2); };
// Con FREELLM_PROGRESS=<file> scrive lì il modello che sta provando (lo mostra la righetta di fla flow).
const progress = (id) => { if (process.env.FREELLM_PROGRESS) try { fs.writeFileSync(process.env.FREELLM_PROGRESS, id); } catch {} };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const args = process.argv.slice(2);
const opt = (name, def) => {
  const i = args.indexOf(name);
  if (i === -1) return def;
  const v = args[i + 1];
  if (!v) fail(name + ' senza valore');
  args.splice(i, 2);
  return v;
};
const role = opt('--role', 'code');
const forced = opt('--model', '');
const exclude = opt('--exclude', '').split(',').filter(Boolean);
if (!PREF[role]) fail('ruolo non valido: ' + role);
const [task, ...files] = args;
if (!task) fail('uso: freellmapi-ask.js "<compito>" [file ...] [--role r] [--exclude id] [--model id]');

let prompt = task;
for (const f of files) {
  if (isSecretFile(f)) fail('file con segreti, non inviabile: ' + f);
  let t;
  try { t = fs.readFileSync(f, 'utf8'); } catch { fail('file non leggibile: ' + f); }
  prompt += `\n\n--- FILE: ${f} ---\n${t}\n--- FINE FILE ---`;
}
prompt = redact(prompt);
if (prompt.length > MAX_CHARS) fail(`input troppo grande (${prompt.length} caratteri, max ${MAX_CHARS})`);

const need = (SYSTEM.length + prompt.length) / 3;
let key, rows;
try {
  const db = new DatabaseSync(process.env.FREELLM_DB || path.join(process.env.APPDATA, 'FreeLLMAPI', 'freeapi.db'), { readOnly: true });
  key = db.prepare("SELECT value FROM settings WHERE key = 'unified_api_key'").get()?.value;
  // plats: solo i fornitori il cui limite di token al minuto basta per questa richiesta, con un 10% in più perché la stima è
  // un po' bassa. Senza, Groq rifiuta (413) e si passa a riserve lente. NULL se non basta nessuno
  rows = db.prepare(`SELECT m.model_id id, MIN(m.intelligence_rank) rank, MAX(m.context_window) ctx, MAX(m.platform = 'custom') paid,
    GROUP_CONCAT(DISTINCT CASE WHEN COALESCE(m.tpm_limit, 0) = 0 OR m.tpm_limit >= ? THEN m.platform END) plats
    FROM models m WHERE m.enabled = 1 AND m.platform IN (SELECT platform FROM api_keys WHERE enabled = 1)
    GROUP BY m.model_id ORDER BY rank`).all(need * 1.1);
  db.close();
} catch (e) { allFailed('DB FreeLLMAPI non leggibile: ' + e.message); }
if (!key) allFailed('chiave unificata non trovata');

const health = read('health.json', {});
const pref = (id) => { const i = PREF[role].findIndex((f) => FAM[f].test(id)); return i === -1 ? 999 : i; };
let chain = rows.filter((m) => !m.paid && !exclude.includes(m.id) && !(health[m.id] > Date.now())
  && !(m.ctx && m.ctx < need) && !(HARD.has(role) && tier(m.rank) === 3) && !BLOCK.test(m.id));
// chi non ci sta va in fondo: resta come ultima risorsa
chain.sort((a, b) => !a.plats - !b.plats || pref(a.id) - pref(b.id) || tier(a.rank) - tier(b.rank) || a.rank - b.rank);
const first = (PROV[role] || []).flatMap((p) => chain.filter((m) => m.plats?.split(',').includes(p)).slice(0, PER_PROV));
chain = [...new Set([...first, ...chain])];
if (forced) chain = chain.filter((m) => m.id === forced);
if (!chain.length) allFailed('nessun modello disponibile');

const cool = (id, ms) => { health[id] = Date.now() + ms; write('health.json', health); };
const call = (model, ms) => fetch(BASE + '/v1/chat/completions', {
  method: 'POST',
  headers: { Authorization: 'Bearer ' + key, 'Content-Type': 'application/json' },
  body: JSON.stringify({ model, messages: [{ role: 'system', content: SYSTEM }, { role: 'user', content: prompt }] }),
  signal: AbortSignal.timeout(ms),
});

async function ensureUp() {
  try { await fetch(BASE + '/v1/models', { signal: AbortSignal.timeout(5000) }); return; }
  catch (e) { if (e.cause?.code !== 'ECONNREFUSED') return; }
  if (!process.env.FREELLM_BASE) spawn(EXE, [], { detached: true, stdio: 'ignore' }).on('error', () => {}).unref();
  for (const t0 = Date.now(); Date.now() - t0 < 40000;) {
    await sleep(1000);
    try { await fetch(BASE + '/v1/models', { signal: AbortSignal.timeout(5000) }); return; } catch {}
    if (process.env.FREELLM_BASE) break;
  }
  allFailed('FreeLLMAPI non raggiungibile su ' + BASE);
}

(async () => {
  await ensureUp();
  const end = Date.now() + TOTAL_MS;
  let tried = 0, last = '';
  for (const m of chain) {
    const left = end - Date.now();
    if (left < 5000) break;
    tried++;
    progress(m.id);
    try {
      const r = await call(m.id, Math.min(CALL_MS, left));
      const body = await r.text();
      if (r.status === 401) allFailed('chiave rifiutata (401)');
      if ((r.headers.get('x-routed-via') || '').startsWith('custom')) { cool(m.id, 86400000); continue; }
      if (!r.ok) {
        last = 'HTTP ' + r.status;
        const s = body.match(/reset[^~]*~(\d+)\s*([smh])/i);
        const wait = s ? Number(s[1]) * { s: 1000, m: 60000, h: 3600000 }[s[2].toLowerCase()] : 120000;
        if (r.status === 429) cool(m.id, wait);
        else if (r.status === 404) cool(m.id, 86400000);
        else if (r.status >= 500) cool(m.id, 900000);
        continue;
      }
      let out;
      try { out = JSON.parse(body).choices[0].message.content; } catch {}
      if (!out || !out.trim()) { last = 'risposta vuota'; cool(m.id, 900000); continue; }
      note(true, m.id);
      console.log(out.trim() + `\n[modello: ${m.id}]`);
      return;
    } catch (e) { last = e.name; cool(m.id, 900000); }
  }
  allFailed(`${tried} modelli provati, ultimo errore: ${last || 'nessuno'}`);
})().catch((e) => allFailed(e.message));
