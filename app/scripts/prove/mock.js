// Backend finto per gli screenshot: risponde ai comandi del launcher con dati inventati. Varianti da window.__V.
(() => {
  const V = window.__V || {};
  const now = Date.now(), H = 3600e3, D = 24 * H;
  const base = 'C:\\Users\\mario\\Progetti';
  const names = ['Cartella base', 'ricettario', 'Fatture', 'Meteo', 'Serra automatica', 'quaderno spese', 'Dispense', 'Catalogo libri', 'api-orari', 'sito-coro', 'Turni', 'Galleria', 'mappe', 'Portfolio', 'podcast-note', 'Magazzino', 'Scacchi'];
  const path = (n) => n === 'Cartella base' ? base : `${base}\\${n}`;
  const uid = (i) => `${String(i).padStart(8, '0')}-0000-4000-8000-000000000000`;
  let db = { settings: { model: 'sonnet', effort: 'medium', perm: 'default', speed: 'standard', hidden: V.hidden ? [path('Scacchi'), path('mappe')] : [], archived: [], accounts: V.accounts ? [{ id: 'lavoro', name: 'Lavoro', dir: 'C:\\Users\\mario\\.claude-lavoro' }] : [], account: '' },
    projects: V.empty ? [] : names.map((n, i) => ({ name: n, path: path(n), pinned: i < 2, launches: 3, lastUsed: null, launch: n === 'ricettario' ? { model: V.model || 'opus', effort: 'xhigh', perm: 'acceptEdits', ultracode: true } : undefined })) };
  if (V.long && db.projects[1]) { db.projects[1].name = 'progetto con un nome davvero lunghissimo che non finisce mai e continua ancora'; }
  const upd = { version: '5.3.0', kind: 'auto', checked: now - 3 * H, error: null, ready: null, blocked: false, late: false };
  const agg = () => ({ ...upd, ...({ pronto: { ready: '5.4.0' }, bloccato: { ready: '5.4.0', blocked: true }, errore: { error: 'rete' }, vecchio: { checked: now - 16 * D, error: 'rete', late: true }, mano: { kind: 'manual' }, sviluppo: { kind: 'dev' } })[V.agg] });
  const prefs = { theme: 'dark', ui: { selected: path(V.sel || 'ricettario'), replyLang: 'italian', opened: { [uid(1)]: now - 4 * 60e3 - 2000 }, ...(V.w ? { sidebarW: V.w } : {}) } };
  if ('launch' in V && db.projects[1]) db.projects[1].launch = V.launch;
  if (V.line) db.projects.forEach((p) => { p.line = V.line; });
  Object.assign(db.settings, V.settings || {});
  Object.assign(prefs.ui, V.ui || {});
  const titles = ['Ricerca per ingrediente', 'Dosi in grammi e in tazze', 'Controllo completo della versione 2 e correzione dei difetti', 'Stampa della ricetta su una pagina', 'Perché il timer riparte da zero', 'Foto più leggere nella galleria', 'Passaggio a SQLite', 'Scorciatoie da tastiera', 'Lista della spesa condivisa', 'Menu della settimana', 'Importazione da un foglio di calcolo', 'Prime prove con il database', 'Schema delle tabelle', 'Prova'];
  const models = ['claude-opus-5-5', 'claude-sonnet-5-5', 'claude-opus-5-5', 'claude-fable-5', 'claude-haiku-5-5'];
  const sessions = V.nosess ? [] : titles.map((t, i) => ({ id: uid(i + 1), title: i === 2 && V.long ? t + ' '.repeat(1) + t + t : t, mtime: now - [4 * 60e3, 3 * H, 1.1 * D, 2 * D, 3 * D, 6 * D, 9 * D, 14 * D, 20 * D, 31 * D, 40 * D, 60 * D, 90 * D, 400 * D][i], size: 1e6, model: models[i % 5], ctx: [82000, 41000, 187000, 12300, 960, 164000, 55000, 23000, 71000, 9100, 33000, null, 18000, 4000][i], first: 'Vorrei che…', startCtx: 21000, appArchived: i === 7 || i === 11 }));
  const live = V.live === false ? [] : [
    { id: uid(1), pid: 101, cwd: path('ricettario'), title: titles[0], status: V.st || 'busy', since: now - 4 * 60e3, started: now - 4 * 60e3, prompted: true },
    { id: uid(90), pid: 102, cwd: path('Catalogo libri'), title: 'Importazione dei codici ISBN', status: 'waiting', since: now - 2 * 60e3, started: now - 2 * H, prompted: true },
    { id: uid(91), pid: 103, cwd: 'D:\\altro\\prova', title: 'Pulizia dei file temporanei', status: 'idle', since: now - 12 * 60e3, started: now - 2 * H, prompted: true },
  ];
  const nt = (x) => ({ tokens: x });
  // «Prepara questo PC»: id, dipendenze, versione se c'è già. V.prep: fresco (niente installato), meta (a metà lavoro, fermo), tutto
  const PC = [['claude', [], '2.1.354'], ['terminal', [], ''], ['git', [], null], ['node', [], null], ['python', [], null], ['freellmapi', [], null], ['openpencil', [], null], ['openpencil-cli', ['node'], null], ['phosphor', [], null], ['vscode', [], null], ['gh', [], null], ['uv', [], null], ['rtk', [], null], ['skillspector', ['uv', 'git'], null], ['buildtools', [], null], ['rust', ['buildtools'], null], ['config', ['claude', 'node', 'python', 'rtk', 'freellmapi'], null]];
  const P = { queue: [], batch: [], now: null, stop: false, out: {} };
  if (V.prep === 'meta') Object.assign(P, { batch: ['git', 'node', 'python', 'freellmapi', 'phosphor'], queue: ['phosphor'], now: 'freellmapi', out: { git: 'ok', node: 'Installazione annullata, oppure permesso di Windows non dato.', python: 'reboot' } });
  const prep = () => ({ running: !!P.now, stopping: P.stop, winget: !V.nowinget, batch: P.batch, items: PC.map(([id, needs, v]) => {
    const has = V.prep === 'tutto' || (V.prep !== 'fresco' && v !== null) || P.out[id] === 'ok', o = P.out[id];
    return { id, needs, state: P.now === id ? 'now' : P.queue.includes(id) ? 'wait' : has ? 'there' : o === 'reboot' ? 'reboot' : o ? 'error' : 'missing', version: has ? v ?? '1.2.3' : null, error: has || !o || o === 'reboot' ? null : o, note: null };
  }) });
  const passo = () => {
    if (P.now) P.out[P.now] = V.prepko === P.now ? 'manca:node' : 'ok';
    if (P.stop) { P.batch = P.batch.filter((b) => !P.queue.includes(b)); P.queue = []; }
    P.now = P.queue.shift() ?? null; if (!P.now) P.stop = false;
    (lis.prepara || []).forEach((h) => cbs[h]?.({ event: 'prepara', payload: null }));
    if (P.now) setTimeout(passo, V.passo || 400);
  };
  const extra = () => ({ bar: V.bar || 'on', outside: (!V.bar || V.bar === 'on') && !V.barerr, error: V.bar === 'blocked' ? 'claude-stato.exe non parte' : V.barerr || null, fla: V.fla || 'off', missing: V.miss || [] });
  const R = {
    sync_db: () => { window.__synced = true; window.__db ??= structuredClone(db); if (V.fatal) throw 'projects.json non leggibile (Accesso negato)'; return structuredClone(db); },
    save_db: (a) => { db = a.db; window.__db = a.db; }, load_prefs: () => prefs, save_prefs: () => {}, warnings: () => [], shells: () => ['powershell', 'cmd', 'gitbash'],
    paths: () => ({ data: base + '\\launcher', workspace: base, claude: 'C:\\Users\\mario\\.claude' }),
    summaries: (a) => a.paths.map((p, i) => ({ count: 5, last: now - i * i * 7 * H - 5 * 60e3 })),
    project_info: () => ({
      git: V.nogit ? null : { branch: 'main', upstream: 'origin/main', ahead: 2, behind: 0, total: 14, files: ['src/App.tsx', 'src/ricette/cerca.ts', 'src/ricette/ingredienti.ts', 'src/pagine/Ricetta.tsx', 'src/pagine/Elenco.tsx', 'src/stile/pagina.css', 'db/schema.sql', 'README.md', 'package.json', 'index.html'].map((p, i) => ({ status: i % 4 ? ' M' : 'AM', path: p })) },
      steps: V.nosteps ? null : { file: 'STATE.md', text: '# Stato\n\n## Prossimi passi\n- [ ] Provare la ricerca con **mille ricette** e misurare quanto impiega\n- [ ] Importare le vecchie ricette dal foglio di calcolo, con le foto e le note\n- [ ] Scrivere la guida\n- [ ] Tradurre il README\n' },
    }),
    list_sessions: () => sessions, search_sessions: (a) => sessions.slice(2, 5).map((s) => ({ id: s.id, snippet: `...nel messaggio si parla di ${a.q} e di come ordinare i risultati senza perdere la posizione nell'elenco...`, session: s })),
    startup_info: () => { if (V.starterr) throw 'settings.json: virgola mancante alla riga 12'; return {
      claudemd: [{ path: 'C:\\Users\\mario\\.claude\\CLAUDE.md', scope: 'utente', tokens: 14, imports: [{ path: 'C:\\Users\\mario\\.claude\\REGOLE.md', tokens: 184 }, { path: 'C:\\Users\\mario\\.claude\\STILE.md', tokens: 620 }] }, { path: base + '\\CLAUDE.md', scope: 'cartella superiore', tokens: 310, imports: [] }],
      memory: { path: 'C:\\Users\\mario\\.claude\\projects\\x\\memory\\MEMORY.md', tokens: 40, instructions: 1900 },
      hooks: [{ event: 'SessionStart', source: 'utente', command: 'node C:/Users/mario/.claude/avvio.js', context: true }, { event: 'UserPromptSubmit', source: 'utente', command: 'node promemoria.js', context: true }, { event: 'PreToolUse', source: 'utente', command: 'node controlla.js', context: false }],
      plugins: [{ key: 'team@esempio', name: 'strumenti-team', enabled: true, tokens: 1450, skills: 10, agents: 0, commands: 0, hooks: 0, mcp: ['attività', 'documenti'] }, { key: 'guide@esempio', name: 'guide-api', enabled: true, tokens: 210, skills: 1, agents: 0, commands: 0, hooks: 0, mcp: ['docs'] }, { key: 'python@esempio', name: 'python-lsp', enabled: false, tokens: 0, skills: 0, agents: 0, commands: 0, hooks: 0, mcp: [] }],
      skills: [{ name: 'accessibilità', source: 'utente', tokens: 95, description: 'Controlla una pagina web con le regole WCAG 2.2.' }, { name: 'riassunto', source: 'utente', tokens: 80, description: 'Riassume un file lungo in dieci righe.' }],
      agents: [{ name: 'ricercatore', source: 'utente', tokens: 60 }], mcp: [{ name: 'browser', source: 'utente' }], measured: { ctx: 34200, id: 'x', mtime: now } }; },
    skills: () => ['accessibilita', 'riassunto', 'traduci', 'pulizia', 'architettura', 'revisione', 'debug', 'documenti', 'diario', 'prove'].map((n, i) => ({ name: n, description: i === 3 ? null : `Descrizione di ${n}: use when the user asks for something long enough to be cut at the end of the line, here and there.`, source: i < 4 ? 'user' : 'strumenti-team', kind: 'skill', enabled: true })),
    launch: (a) => { (window.__launches ||= []).push(a.opts); if (V.launcherr) throw "La cartella non c'è (disco scollegato o cartella spostata): D:\\progetti\\prova"; return { wt: !V.nowt, bar: V.bar === 'blocked' ? 'claude-stato.exe non parte' : null, screen: V.noscreen && a.opts.screen ? 'il programma non parte' : null }; },
    claude_info: () => (V.noclaude ? { exe: null, version: null } : { exe: 'C:\\claude.exe', version: (V.cli || '2.1.354') + ' (Claude Code)' }),
    account_status: (a) => (a.dir ? { loggedIn: false } : { loggedIn: true, email: 'mario@example.com', subscriptionType: 'max' }),
    wiki_docs: () => ({ docs: {}, errors: [] }), open_sessions: () => live, focus_session: () => {}, paint_caption: (a) => { window.__caption = a; }, ready: () => { window.__ready = true; if (V.ferma) return new Promise((ok) => { window.__vai = ok; window.__ferma = true; }); },
    // V.lim: never, exp, hot, oppure il motivo per cui mancano (off, blocked, hooks, old, plan)
    plan_limits: () => (['off', 'blocked', 'hooks', 'old', 'plan'].includes(V.lim) ? { fiveHour: null, sevenDay: null, at: null, why: V.lim } : V.lim === 'never' ? { fiveHour: null, sevenDay: null, at: null } : { fiveHour: V.lim === 'exp' ? null : { pct: V.lim === 'hot' ? 93 : 60, reset: Math.floor(now / 1000) + 5400 }, sevenDay: { pct: V.lim === 'hot' ? 74 : 47, reset: Math.floor(now / 1000) + 2.2 * 86400 }, at: Math.floor(now / 1000) - (V.at || 190) }),
    new_project: (a) => { if (/esiste/.test(a.name)) throw 'Esiste già un file con questo nome'; return { path: `${base}\\${a.name}`, created: !/vecchio/.test(a.name) }; },
    modes: () => V.modes || [], extras: () => extra(), set_bar: (a) => { V.bar = a.on ? 'on' : 'off'; return extra(); }, bar_forget: () => {}, bar_news: () => V.barnews || null, set_fla: (a) => ({ bar: 'on', outside: true, error: null, fla: a.on ? 'on' : 'off', missing: [] }),
    install_claude: () => ({ exe: 'C:\\claude.exe', version: '2.1.354 (Claude Code)' }), account_login: () => 0, account_logout: () => {}, 'plugin:dialog|open': () => 'D:\\Progetti nuovi',
    set_account: () => {}, open_dir: () => {}, open_code: () => {}, account_create: (a) => ({ id: 'x', name: a.name, dir: 'C:\\x' }),
    // V.agg: pronto, bloccato, errore, vecchio, mano, sviluppo; niente = aggiornato
    update_state: () => agg(), update_check: () => (upd.checked = Date.now(), agg()), update_now: () => { throw 'Prova: niente da installare'; }, update_ok: () => {}, update_page: () => {},
    prepara_state: () => prep(), prepara_stop: () => { P.stop = true; return prep(); }, prepara_winget: () => { V.nowinget = false; return prep(); },
    prepara_start: (a) => { P.batch = PC.filter((c) => a.ids.includes(c[0])).map((c) => c[0]); P.queue = [...P.batch]; P.batch.forEach((i) => delete P.out[i]); passo(); return prep(); },
    open_page: () => {}, freellm_open: () => {}, freellm_test: () => { if (V.testko) throw 'Nessun modello ha risposto. 3 modelli provati, ultimo errore: HTTP 429'; return 'gpt-oss-120b'; },
    freellm_state: () => (V.nollm ? { installed: false, opened: false, keys: null } : { installed: true, opened: true, keys: V.keys || { google: 'healthy', agnes: 'invalid' } }),
    'plugin:event|listen': (a) => { (lis[a.event] ||= []).push(a.handler); return a.handler; }, 'plugin:event|unlisten': () => {},
  };
  const cbs = {}, lis = {}; let cbn = 0;
  window.__emit = (event, payload) => (lis[event] || []).forEach((h) => cbs[h]?.({ event, id: h, payload }));
  window.__live = live;
  window.__calls = [];
  window.__TAURI_INTERNALS__ = { transformCallback: (cb) => { cbs[++cbn] = cb; return cbn; }, metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
    invoke: async (cmd, a) => { window.__calls.push([cmd, a]); await new Promise((r) => setTimeout(r, 5)); if (!(cmd in R)) throw `comando finto mancante: ${cmd}`; if (V.lento && cmd === 'list_sessions') await new Promise((r) => setTimeout(r, 60000)); const r = await R[cmd](a || {}); return r === undefined ? null : structuredClone(r); } };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
})();
