// Tipi e comandi del backend (src-tauri/src/lib.rs). Le chiavi di invoke sono i nomi dei parametri Rust.
import { invoke } from '@tauri-apps/api/core';

/** Cosa togliere da una sessione avviata dal launcher (passato a Claude Code con --settings). */
export type Off = { claudemd: string[]; memory: boolean; hooks: boolean; plugins: string[]; skills: string[]; mcp: string[] };
/** Impostazioni di avvio ricordate per progetto (projects[i].launch). */
export type LaunchCfg = { model: string; effort: string; ultracode: boolean; /** Controllo del PC. */ screen: boolean; perm: string; speed: string; off: Off };

export type Project = {
  name: string; path: string; pinned: boolean; launches: number; lastUsed: string | null;
  launch?: Partial<LaunchCfg>;
  /** Colore della linea (lib/lines.ts). */
  line?: string;
  [k: string]: unknown;
};
/** Account aggiuntivo di Claude Code: dir = cartella CLAUDE_CONFIG_DIR. */
export type Account = { id: string; name: string; dir: string };
export type Settings = {
  model: string; effort: string; perm: string; speed: string;
  accounts?: Account[]; account?: string; workspace?: string;
  hidden: string[]; archived: string[];
  [k: string]: unknown;
};
export type Db = { settings: Settings; projects: Project[]; [k: string]: unknown };
export type Ui = {
  sidebarW?: number; collapsed?: boolean; selected?: string; tab?: string; lang?: string;
  /** Lingua delle risposte: "" = come in Claude Code. */
  replyLang?: '' | 'italian' | 'english';
  /** Contesto (token) oltre cui riprendere una sessione chiede conferma. */
  warnCtx?: number;
  /** Shell aperta sotto Claude in Windows Terminal: "" = nessuna. */
  shell?: string;
  /** Avviso di Windows quando una sessione finisce o aspetta (false = spento). Lo legge anche il backend. */
  notify?: boolean;
  /** Animazioni: "" = come Windows, "on" = sempre, "off" = mai. */
  motion?: '' | 'on' | 'off';
  /** «Prepara questo PC»: open si riapre all'avvio (mai concluso), done no. Manca su chi ha aggiornato. */
  prepare?: 'open' | 'done';
  /** Mostra anche le modalità che risultano non disponibili. */
  allModes?: boolean;
  /** Barra del launcher in tutte le sessioni di Claude Code; accesa se manca. La legge barra.rs. */
  bar?: boolean;
  /** Sessioni avviate dal launcher (id -> ora): la loro finestra di Windows Terminal ha un nome e si può ritrovare. */
  opened?: Record<string, number>;
  [k: string]: unknown;
};
export type Prefs = { ui?: Ui; [k: string]: unknown };
export type Paths = { data: string; workspace: string; claude: string };
export type Summary = { count: number; last: number };

export type GitInfo = {
  branch: string | null; upstream: string | null; ahead: number; behind: number;
  files: { status: string; path: string }[]; total: number;
};
/** git: null se non è un repository, error se Git manca o non risponde. */
export type ProjectInfo = { git: GitInfo | { error: true } | null; steps: { file: 'STATE.md' | 'NOTE.md'; text: string } | null };

export type SessionRow = {
  id: string; title: string; mtime: number; size: number; model: string | null; ctx: number | null;
  first: string | null; startCtx: number | null; appArchived: boolean;
};
/** session: dati della riga, anche se la sessione è oltre quelle in elenco. */
export type SearchHit = { id: string; snippet: string; session: SessionRow };

export type StartupInfo = {
  claudemd: { path: string; scope: 'utente' | 'progetto' | 'cartella superiore' | 'locale' | 'regole'; tokens: number; imports: { path: string; tokens: number }[] }[];
  memory: { path: string | null; tokens: number; instructions: number };
  hooks: { event: string; source: string; command: string; context: boolean }[];
  plugins: { key: string; name: string; enabled: boolean; tokens: number; skills: number; agents: number; commands: number; hooks: number; mcp: string[] }[];
  skills: { name: string; source: 'utente' | 'progetto'; tokens: number; description: string }[];
  agents: { name: string; source: string; tokens: number }[];
  mcp: { name: string; source: string }[];
  measured: { ctx: number; id: string; mtime: number } | null;
};

export type Skill = { name: string; description: string | null; source: string; kind: 'skill' | 'command'; enabled: boolean };
export type AccountStatus = { loggedIn: boolean; email?: string; subscriptionType?: string; authMethod?: string; configDirectory?: string; missing?: boolean; error?: string };
/** Componente di «Prepara questo PC». error: messaggio, oppure "manca:<id>" se non c'è un componente che gli serve. */
export type SetupItem = { id: string; needs: string[]; state: 'missing' | 'there' | 'wait' | 'now' | 'error' | 'reboot'; version: string | null; error: string | null; note: string | null };
/** batch: i componenti dell'ultima installazione. */
export type Setup = { running: boolean; stopping: boolean; winget: boolean; batch: string[]; items: SetupItem[] };
/** keys: fornitore -> esito dell'ultimo controllo; null se non si può leggere. La chiave non arriva mai qui. */
export type FreeLlm = { installed: boolean; opened: boolean; keys: Record<string, string> | null };
/** npm: c'è solo una copia di npm che non si può usare (troppo vecchia o a metà). */
export type ClaudeInfo = { exe: string | null; version: string | null; npm?: boolean };
export type WikiDocs = { docs: Record<string, { text: string; mtime: number }>; errors: string[] };

/** Modalità che adesso non si può usare (hidden_modes in lib.rs), con il motivo. */
export type HiddenMode = { kind: 'model' | 'effort' | 'perm' | 'speed' | 'ultracode' | 'screen'; value: string; why: string };

export type LaunchOpts = {
  path: string; session: string | null; model: string; effort: string; ultracode: boolean; screen: boolean; perm: string; speed: 'standard' | 'fast';
  language: string | null; off: Off; account: string | null; prompt: string | null; shell: string;
  /** Nome e colore della scheda di Windows Terminal. */
  title: string; color: string;
  /** Con `session`: apre una copia e lascia com'è l'originale. */
  fork: boolean;
  /** ID della sessione che nasce, nuova o copia. */
  newId: string | null;
  /** Nome della finestra di Windows Terminal (windowName in lib/live.ts): serve a ritrovarla. */
  window: string;
};

/** Sessione di Claude Code aperta adesso. started: avvio del processo; since: da quando è in questo stato (ms). */
export type LiveSession = {
  id: string; pid: number; cwd: string; title: string; status: 'busy' | 'waiting' | 'idle' | 'open'; since: number;
  started: number; prompted: boolean;
  /** Sessione con cui è partito il processo: dopo /clear `id` cambia, questa no. */
  origin?: string | null;
};
/** Quota usata (0-100) e fine della finestra in secondi; null se scaduta o mai letta. at: ora della lettura, in secondi. */
export type Limit = { pct: number; reset: number | null };
/** Perché la barra di stato, e con lei i limiti, non c'è: spenta qui, bloccata, hook spenti in Claude Code, Claude Code vecchio. */
export type BarWhy = 'off' | 'blocked' | 'hooks' | 'old';
/** why, se manca una quota e una nuova non arriverà: quello della barra, oppure plan = Claude ha risposto senza darle (non è un piano Pro, Max o Ultra). */
export type PlanLimits = { fiveHour: Limit | null; sevenDay: Limit | null; at: number | null; why?: BarWhy | 'plan' | null };

/** Barra di stato e fla (extras in lib.rs). outside: la barra c'è anche nelle sessioni aperte a mano. fla: wired = collegato a mano. */
export type Extras = { bar: 'on' | BarWhy; outside: boolean; error: string | null; fla: 'wired' | 'on' | 'off'; missing: string[] };

/** Aggiornamenti del launcher (update.rs). kind: auto = copia messa dal setup, dev = dentro i sorgenti, manual = exe da solo.
 *  ready: versione scaricata che aspetta; blocked: non si è installata in due tentativi; late: due settimane senza un controllo riuscito. */
export type UpdateState = { version: string; kind: 'auto' | 'dev' | 'manual'; checked: number; error: string | null; ready: string | null; blocked: boolean; late: boolean };

export const api = {
  syncDb: () => invoke<Db>('sync_db'),
  saveDb: (db: Db) => invoke<void>('save_db', { db }),
  loadPrefs: () => invoke<Prefs>('load_prefs'),
  savePrefs: (prefs: Prefs) => invoke<void>('save_prefs', { prefs }),
  /** Avvisi del backend da mostrare una volta (file illeggibili messi da parte). */
  warnings: () => invoke<string[]>('warnings'),
  /** Shell presenti sul PC per il riquadro sotto Claude. */
  shells: () => invoke<string[]>('shells'),
  paths: () => invoke<Paths>('paths'),
  /** created: false se la cartella c'era già. */
  newProject: (name: string) => invoke<{ path: string; created: boolean }>('new_project', { name }),
  summaries: (paths: string[]) => invoke<Summary[]>('summaries', { paths }),
  projectInfo: (path: string) => invoke<ProjectInfo>('project_info', { path }),
  listSessions: (path: string) => invoke<SessionRow[]>('list_sessions', { path }),
  searchSessions: (path: string, q: string) => invoke<SearchHit[]>('search_sessions', { path, q }),
  startupInfo: (path: string) => invoke<StartupInfo>('startup_info', { path }),
  skills: (path: string) => invoke<Skill[]>('skills', { path }),
  /** wt: si è aperta in Windows Terminal (altrimenti in una finestra di PowerShell); bar: perché la barra di stato non parte. */
  launch: (opts: LaunchOpts) => invoke<{ wt: boolean; bar: string | null; screen: string | null }>('launch', { opts }),
  openCode: (path: string) => invoke<void>('open_code', { path }),
  openDir: (path: string) => invoke<void>('open_dir', { path }),
  setAccount: (dir: string | null) => invoke<void>('set_account', { dir }),
  accountCreate: (name: string, copy: boolean) => invoke<Account>('account_create', { name, copy }),
  accountStatus: (dir: string | null) => invoke<AccountStatus>('account_status', { dir }),
  /** Finestra con `claude auth login`; risolve quando si chiude. */
  accountLogin: (dir: string | null) => invoke<number | null>('account_login', { dir }),
  accountLogout: (dir: string | null) => invoke<void>('account_logout', { dir }),
  claudeInfo: () => invoke<ClaudeInfo>('claude_info'),
  installClaude: () => invoke<ClaudeInfo>('install_claude'),
  wikiDocs: (force: boolean) => invoke<WikiDocs | null>('wiki_docs', { force }),
  modes: (path: string | null) => invoke<HiddenMode[]>('modes', { path }),
  openSessions: () => invoke<LiveSession[]>('open_sessions'),
  /** Porta davanti la finestra di Windows Terminal di una sessione avviata dal launcher. */
  focusSession: (pid: number, window: string) => invoke<void>('focus_session', { pid, window }),
  planLimits: () => invoke<PlanLimits>('plan_limits'),
  extras: () => invoke<Extras>('extras'),
  setBar: (on: boolean) => invoke<Extras>('set_bar', { on }),
  /** Account tolto dal launcher: nelle sue impostazioni torna la barra di prima. */
  barForget: (dir: string) => invoke<void>('bar_forget', { dir }),
  /** Una volta sola: barra appena messa nelle impostazioni di Claude Code, o perché non si può mettere (on) o togliere. */
  barNews: () => invoke<{ on: boolean; set: boolean; error: string | null } | null>('bar_news'),
  setFla: (on: boolean) => invoke<Extras>('set_fla', { on }),
  /** scan: riprova tutti i programmi; altrimenti lo stato che il backend conosce già. */
  setupState: (scan: boolean) => invoke<Setup>('prepara_state', { scan }),
  setupStart: (ids: string[]) => invoke<Setup>('prepara_start', { ids }),
  setupStop: () => invoke<Setup>('prepara_stop'),
  setupWinget: () => invoke<Setup>('prepara_winget'),
  openPage: (id: string) => invoke<void>('open_page', { id }),
  freellmState: () => invoke<FreeLlm>('freellm_state'),
  freellmOpen: () => invoke<void>('freellm_open'),
  freellmTest: () => invoke<string>('freellm_test'),
  updateState: () => invoke<UpdateState>('update_state'),
  /** Controlla e scarica; una rete che manca finisce in `error`. */
  updateCheck: () => invoke<UpdateState>('update_check'),
  /** Installa la versione scaricata: se riesce il launcher si chiude e si riapre. */
  updateNow: () => invoke<void>('update_now'),
  /** La prima schermata si vede: questa versione funziona. */
  updateOk: () => invoke<void>('update_ok'),
  /** Pagina del setup nel browser. */
  updatePage: () => invoke<void>('update_page'),
  /** Barra del titolo di Windows nel colore della linea. */
  paintCaption: (color: string, text: string) => invoke<void>('paint_caption', { color, text }),
  /** Prima schermata pronta: il backend mostra la finestra. */
  ready: () => invoke<void>('ready'),
};
