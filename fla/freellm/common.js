// Parti comuni dei wrapper e dell'hook: stato su disco e filtro segreti.
const fs = require('fs');
const path = require('path');
const DIR = process.env.FREELLM_STATE || path.join(__dirname, 'state');

const read = (name, def) => { try { return JSON.parse(fs.readFileSync(path.join(DIR, name), 'utf8')); } catch { return def; } };
const write = (name, v) => { fs.mkdirSync(DIR, { recursive: true }); fs.writeFileSync(path.join(DIR, name), JSON.stringify(v)); };

const SECRET_FILE = /(^|[\\/])(\.env(\.[\w-]+)?|\.credentials\.json|\.claude\.json|id_(rsa|ed25519|ecdsa)|secrets?\.(json|ya?ml|toml|h))$|\.(pem|key|pfx|p12|kdbx)$/i;
const isSecretFile = (f) => SECRET_FILE.test(f) && !/\.(example|sample|template)$/i.test(f);

const PATTERNS = [
  /-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?(-----END [A-Z ]*PRIVATE KEY-----|$)/g,
  /\b(sk-[A-Za-z0-9_-]{16,}|AIza[0-9A-Za-z_-]{30,}|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_\w{30,}|AKIA[0-9A-Z]{16}|xox[baprs]-[\w-]{10,}|hf_[A-Za-z0-9]{30,}|freellmapi-[A-Za-z0-9_-]{16,})/g,
  /\beyJ[\w-]{10,}\.[\w-]{10,}\.[\w-]{10,}/g,
  /(\bBearer\s+)[A-Za-z0-9._~+/-]{16,}=*/g,
  /(:\/\/[^\s/:@]+:)[^\s/@]+(?=@)/g,
];
// assegnazioni tipo API_KEY=..., "password": "..."  (solo valori letterali, non chiamate come getToken())
const ASSIGN = /((?:api[_-]?key|secret|token|passw(?:or)?d|pwd|psk)[\w-]*["']?\s*(?:[:=]|#define\s)\s*)(["'])([^"'\r\n]{4,})\2/gi;
const DEFINE = /(#define\s+\w*(?:KEY|SECRET|TOKEN|PASS|PSK|PWD)\w*\s+)(["'])([^"'\r\n]{4,})\2/gi;
const ENVLINE = /^([ \t]*(?:export\s+|#define\s+)?[A-Z0-9_]*(?:KEY|SECRET|TOKEN|PASSWORD|PASS|PSK)[A-Z0-9_]*[ \t]*[= \t][ \t]*)(?!["'])([^\s(){};]{6,})[ \t]*$/gm;

function redact(text) {
  let t = text;
  for (const re of PATTERNS) t = t.replace(re, (m, pre) => (typeof pre === 'string' && m.startsWith(pre) && /Bearer|:\/\//.test(pre) ? pre : '') + '[SEGRETO]');
  return t.replace(DEFINE, '$1$2[SEGRETO]$2').replace(ASSIGN, '$1$2[SEGRETO]$2').replace(ENVLINE, '$1[SEGRETO]');
}

module.exports = { read, write, redact, isSecretFile };
