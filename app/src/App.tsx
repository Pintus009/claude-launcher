// Guscio dell'app: carica projects.json e launcher-ui.json; fascia in alto, barra dei progetti a sinistra, pagina al centro.
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { listen } from '@tauri-apps/api/event';
import { api, type ClaudeInfo, type Db, type HiddenMode, type LiveSession, type Paths, type Prefs, type Project, type Summary, type Ui } from './lib/api';
import { accountOf, normDb } from './lib/options';
import { useLive, windowOf } from './lib/live';
import { useModes } from './lib/modes';
import { useFocusKeeper } from './lib/focus';
import { codes as codesOf, lineOf, missingLines } from './lib/lines';
import { openScene, setMotion } from './lib/motion';
import { Ctx, type AppCtx, type Intent } from './ctx';
import { Band } from './components/Band';
import { Sidebar, type Page } from './components/Sidebar';
import { ProjectPage } from './components/ProjectPage';
import { SettingsPage } from './components/SettingsPage';
import { HelpPage } from './components/HelpPage';
import { PreparePage } from './components/PreparePage';
import { Btn, MenuHost, Modal, Toasts, Wait, type MenuReq, type ToastMsg } from './components/ui';

type Ask = { title: string; body: string; ok: string; resolve: (v: boolean) => void };
const TITLES: Record<Exclude<Page, 'project'>, string> = { settings: 'Impostazioni', help: 'Guida', prepare: 'Prepara questo PC' };

/** Tema scuro di Windows, anche quando cambia con l'app aperta. Alla pagina basta il CSS; serve alla barra del titolo. */
function useDark() {
  const [mq] = useState(() => window.matchMedia('(prefers-color-scheme: dark)'));
  const [dark, setDark] = useState(mq.matches);
  useEffect(() => {
    const h = (e: MediaQueryListEvent) => setDark(e.matches);
    mq.addEventListener('change', h);
    return () => mq.removeEventListener('change', h);
  }, [mq]);
  return dark;
}

export default function App() {
  const [db, setDb] = useState<Db | null>(null);
  const [prefs, setPrefs] = useState<Prefs | null>(null);
  const [paths, setPaths] = useState<Paths | null>(null);
  const [sums, setSums] = useState<Record<string, Summary>>({});
  const [claude, setClaude] = useState<ClaudeInfo | undefined>(undefined);
  const [page, setPage] = useState<Page>('project');
  const [helpTab, setHelpTab] = useState('guide');
  const [rev, setRev] = useState(0);
  const [ask, setAsk] = useState<Ask | null>(null);
  const [menuReq, setMenuReq] = useState<MenuReq | null>(null);
  const [newOpen, setNewOpen] = useState(false);
  const [fatal, setFatal] = useState<string | null>(null);
  const [prefsErr, setPrefsErr] = useState<string | null>(null);
  const [toasts, setToasts] = useState<ToastMsg[]>([]);
  const dbRef = useRef<Db | null>(null);
  dbRef.current = db;
  const dbGen = useRef(0); // cresce a ogni modifica di projects.json fatta qui
  const prefsRef = useRef<Prefs>({});
  const live = useLive();
  const dark = useDark();
  useFocusKeeper();

  const toastId = useRef(0);
  const toast = useCallback((text: string, intent: Intent = 'success') => {
    const id = ++toastId.current, at = Date.now();
    // lo stesso avviso non si ripete; ciò che riesce toglie gli errori ormai letti
    setToasts((l) => [...l.filter((t) => t.text !== text && !(intent === 'success' && t.intent === 'error' && at - t.at > 5000)).slice(-3), { id, at, text, intent }]);
  }, []);
  const dropToast = useCallback((id: number) => setToasts((l) => l.filter((t) => t.id !== id)), []);
  const closeMenu = useCallback(() => setMenuReq(null), []);

  // ---------- avvio ----------
  useEffect(() => {
    (async () => {
      let unread = false;
      const [d, p] = await Promise.all([api.syncDb(), api.loadPrefs().catch((e) => { unread = true; setPrefsErr(String(e)); return {} as Prefs; })]);
      prefsRef.current = p ?? {};
      // launcher mai aperto su questo PC, oppure preparazione lasciata a metà (per esempio per un riavvio)
      if (!unread && (!Object.keys(prefsRef.current).length || prefsRef.current.ui?.prepare === 'open')) {
        prefsRef.current = { ...prefsRef.current, ui: { ...prefsRef.current.ui, prepare: 'open' } };
        api.savePrefs(prefsRef.current).catch(() => {});
        setPage('prepare');
      }
      setMotion(prefsRef.current.ui?.motion); // prima del disegno: lo leggono le animazioni che nascono con la pagina
      setPrefs(prefsRef.current);
      setDb(normDb(d));
    })().catch((e) => setFatal(String(e)));
    api.paths().then(setPaths).catch(() => {});
    api.claudeInfo().then(setClaude, () => setClaude({ exe: null, version: null }));
  }, []);

  // avvisi di lettura, quando i messaggi si possono mostrare
  const ready = !!db && !!prefs;
  useEffect(() => {
    if (!ready) return;
    if (prefsErr) toast(`Preferenze non leggibili, le modifiche non verranno salvate: ${prefsErr}`, 'error');
    api.warnings().then((w) => w.forEach((x) => toast(x, 'error'))).catch(() => {});
  }, [ready, prefsErr, rev, toast]);
  // barra appena collegata, e versione nuova scaricata mentre il launcher è aperto: si dicono una volta
  const said = useRef('');
  useEffect(() => {
    if (!ready) return;
    let on = true;
    const offs: (() => void)[] = [];
    const bar = () => api.barNews().then((n) => {
      if (n?.set) toast('Barra di stato attiva in tutte le sessioni di Claude Code. Si spegne in Impostazioni', 'info');
      if (n?.error) toast(`Barra di stato non ${n.on ? 'messa' : 'tolta'} ovunque: ${n.error}`, 'error');
    }).catch(() => {});
    const update = () => api.updateState().then((u) => {
      if (u.kind !== 'auto' || !u.ready || u.blocked || said.current === u.ready) return;
      said.current = u.ready;
      toast(`La ${u.ready} è pronta: riapri il launcher, o installala da Impostazioni`, 'info');
    }).catch(() => {});
    void bar();
    for (const [name, f] of [['bar', bar], ['update', update]] as const) listen(name, () => void f()).then((o) => { if (on) offs.push(o); else o(); }).catch(() => {});
    return () => { on = false; offs.forEach((o) => o()); };
  }, [ready, toast]);
  // la finestra nasce nascosta: si mostra con la prima schermata già disegnata, e solo allora la scena d'apertura parte
  useEffect(() => {
    if (!ready && !fatal) return;
    if (ready) api.updateOk().catch(() => {});
    const t = window.setTimeout(openScene, 1500); // se la risposta non arriva la pagina non resta ferma a metà
    void document.fonts.ready.then(() => requestAnimationFrame(() => { api.ready().catch(() => {}).then(() => { window.clearTimeout(t); openScene(); }); }));
  }, [ready, fatal]);

  const ui: Ui = useMemo(() => prefs?.ui ?? {}, [prefs]);

  // preferenze: le chiavi sconosciute restano. Salvate subito, così chiudere la finestra non le perde.
  const updateUi = useCallback(async (p: Partial<Ui> | ((ui: Ui) => Partial<Ui>)): Promise<boolean> => {
    const patch = typeof p === 'function' ? p(prefsRef.current.ui ?? {}) : p;
    const next: Prefs = { ...prefsRef.current, ui: { ...(prefsRef.current.ui ?? {}), ...patch } };
    prefsRef.current = next;
    if ('motion' in patch) setMotion(patch.motion);
    setPrefs(next);
    if (prefsErr) return false; // file non letto: non va sovrascritto
    try { await api.savePrefs(next); return true; } catch (e) { toast(`Preferenze non salvate: ${e}`, 'error'); return false; }
  }, [prefsErr, toast]);

  const updateDb = useCallback((fn: (d: Db) => void): Promise<void> => {
    const cur = dbRef.current;
    if (!cur) return Promise.resolve();
    const next: Db = JSON.parse(JSON.stringify(cur));
    fn(next);
    dbRef.current = next;
    dbGen.current++;
    setDb(next);
    return api.saveDb(next).catch((e) => toast(`Salvataggio non riuscito: ${e}`, 'error'));
  }, [toast]);

  const projectPaths = useMemo(() => db?.projects.map((p) => p.path) ?? [], [db?.projects]);
  const pathsKey = projectPaths.join('|');
  const loadSums = useCallback(() => {
    if (!projectPaths.length) return;
    api.summaries(projectPaths).then((r) => setSums(Object.fromEntries(projectPaths.map((p, i) => [p, r[i]])))).catch(() => {});
  }, [pathsKey]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(loadSums, [loadSums]);

  const reloadAll = useCallback(async () => {
    // una modifica fatta durante la lettura non è nel risultato: si rilegge
    let gen: number, d: Db;
    do {
      gen = dbGen.current;
      d = normDb(await api.syncDb());
      // il backend legge sessioni e skill dall'account mostrato
      await api.setAccount(accountOf(d.settings)?.dir ?? null).catch(() => {});
    } while (gen !== dbGen.current);
    dbRef.current = d;
    setDb(d);
    api.paths().then(setPaths).catch(() => {});
    loadSums();
    setRev((r) => r + 1);
  }, [loadSums]);

  // Cambio di account: prima il backend, poi projects.json, poi la rilettura (importa i progetti del nuovo account).
  const switchAccount = useCallback(async (id: string) => {
    const a = dbRef.current?.settings.accounts?.find((x) => x.id === id) ?? null;
    try {
      await api.setAccount(a?.dir ?? null);
      await updateDb((d) => { d.settings.account = a ? a.id : ''; });
      await reloadAll();
      toast(`Account in uso: ${a ? a.name : 'predefinito'}`);
    } catch (e) { toast(String(e), 'error'); }
  }, [updateDb, reloadAll, toast]);

  const confirm = useCallback((o: { title: string; body: string; ok: string }) =>
    new Promise<boolean>((resolve) => setAsk({ ...o, resolve })), []);
  const answer = (v: boolean) => { ask?.resolve(v); setAsk(null); };

  // ---------- progetti visibili e selezione ----------
  const visible = useMemo(() => {
    if (!db) return [];
    const hidden = new Set(db.settings.hidden.map((h) => h.toLowerCase()));
    const last = (p: Project) => Math.max(sums[p.path]?.last ?? 0, p.lastUsed ? new Date(p.lastUsed).getTime() || 0 : 0);
    return db.projects
      .filter((p) => !hidden.has(p.path.toLowerCase()))
      .sort((a, b) => Number(!!b.pinned) - Number(!!a.pinned) || last(b) - last(a));
  }, [db, sums]);
  // senza una scelta valida resta il primo mostrato, anche se poi l'ordine cambia
  const firstShown = useRef<string | null>(null);
  const cur = visible.find((p) => p.path === ui.selected) ?? visible.find((p) => p.path === firstShown.current) ?? visible[0] ?? null;
  if (Object.keys(sums).length) firstShown.current = cur?.path ?? null;

  const gone = useModes(cur?.path ?? null, ready, `${rev}|${db?.settings.account ?? ''}|${claude?.version ?? ''}`);
  const hidden = useMemo<HiddenMode[]>(() => (ui.allModes ? [] : gone), [ui.allModes, gone]);

  // chi non ha ancora un colore lo riceve quando l'ordine d'uso è noto: ai più usati i primi
  const codes = useMemo(() => codesOf(db?.projects ?? []), [db?.projects]);
  useEffect(() => {
    if (!Object.keys(sums).length) return;
    const miss = missingLines(visible);
    if (Object.keys(miss).length) void updateDb((d) => { for (const p of d.projects) if (miss[p.path]) p.line = miss[p.path]; });
  }, [visible, sums, updateDb]);

  // barra del titolo di Windows e fascia dello stesso colore; neutre fuori dai progetti
  const line = page === 'project' && cur ? lineOf(cur) : null;
  const band = dark ? { bg: line?.scuro ?? '#14181a', fg: '#eef1f3' } : { bg: line?.chiaro ?? '#e3e7e9', fg: '#191c1f' };
  useEffect(() => { api.paintCaption(band.bg, band.fg).catch(() => {}); }, [band.bg, band.fg, dark]);

  // pagina o progetto nuovo: si riparte dall'alto
  const mainRef = useRef<HTMLElement>(null);
  useLayoutEffect(() => { mainRef.current?.scrollTo(0, 0); }, [page, cur?.path]);

  // aggiornamento leggero quando la finestra torna in primo piano
  useEffect(() => {
    const h = () => loadSums();
    window.addEventListener('focus', h);
    return () => window.removeEventListener('focus', h);
  }, [loadSums]);
  // Claude Code si installa o si aggiorna anche da fuori e da «Prepara questo PC»: tornando qui, e a ogni passo di quella, si guarda di nuovo
  const looked = useRef(0);
  useEffect(() => {
    if (!claude) return;
    let on = true, off = () => {};
    const look = () => {
      api.claudeInfo().then((i) => {
        if (!on || (i.exe === claude.exe && !i.version)) return; // la copia si sta aggiornando: vale ancora la versione di prima
        if (i.exe !== claude.exe || i.version !== claude.version || i.npm !== claude.npm) setClaude(i);
      }, () => {});
    };
    // chiedere la versione avvia claude.exe: se c'è già, al massimo ogni 10 secondi
    const h = () => {
      if (claude.exe && Date.now() - looked.current < 10000) return;
      looked.current = Date.now();
      look();
    };
    window.addEventListener('focus', h);
    listen('prepara', look).then((f) => { if (on) off = f; else f(); }).catch(() => {});
    return () => { on = false; off(); window.removeEventListener('focus', h); };
  }, [claude]);

  if (fatal) {
    return (
      <main className="page empty fatal">
        <h1>Impossibile leggere i dati del launcher</h1>
        <p role="alert">{fatal}</p>
        <div className="modal-a">
          <Btn kind="primary" onClick={() => location.reload()}>Riprova</Btn>
          <Btn disabled={!paths} onClick={() => paths && void api.openDir(paths.data).catch(() => {})}>Apri la cartella dei dati</Btn>
        </div>
      </main>
    );
  }
  const go = (p: Page, tab = 'guide') => { setHelpTab(tab); setPage(p); };
  if (!db || !prefs) return <div className="center"><Wait label="Caricamento…" /></div>;

  const ctx: AppCtx = {
    db, ui, paths, account: accountOf(db.settings), claude, live, gone, hidden, codes, rev,
    updateDb, updateUi, toast, menu: setMenuReq, switchAccount, reloadAll, setClaude, go, confirm,
  };
  const select = (path: string) => { updateUi({ selected: path }); setPage('project'); };
  // sessione aperta: si passa al suo progetto e, se la finestra è nostra, la si porta davanti
  const onLive = (s: LiveSession, p: Project | null) => {
    if (p && visible.some((v) => v.path === p.path)) select(p.path); // un progetto nascosto non si apre
    const w = windowOf(s, ui.opened);
    if (w) api.focusSession(s.pid, w).catch((e) => toast(String(e), 'error'));
    else toast('Non è stata avviata da qui. Cercala tra le finestre aperte', 'info');
  };

  return (
    <Ctx.Provider value={ctx}>
      <div className="app" style={{ '--fascia': band.bg, '--su-fascia': band.fg, ...(line && { '--linea': line.color, '--su-linea': line.on, '--azione': line.color, '--su-azione': line.on }) } as CSSProperties}>
        <Band title={page === 'project' ? cur?.name ?? 'Claude Launcher' : TITLES[page]} code={line && cur ? codes.get(cur.path) : undefined} bg={band.bg} from={dark ? '#14181a' : '#e3e7e9'} dark={dark} />
        <div className="body">
          <Sidebar projects={visible} sums={sums} current={cur?.path ?? null} page={page} onSelect={select} onPage={go} onLive={onLive} newOpen={newOpen} setNewOpen={setNewOpen} />
          <main className="main" ref={mainRef} aria-label="Contenuto">
            {page === 'settings' ? <SettingsPage />
              : page === 'prepare' ? <PreparePage />
              : page === 'help' ? <HelpPage key={helpTab} start={helpTab} />
                : cur ? <ProjectPage key={`${cur.path}|${ctx.account?.id ?? ''}`} project={cur} onLaunched={loadSums} />
                  : (
                    <div className="page empty">
                      <h2>Nessun progetto</h2>
                      <p>Creane uno, oppure avvia Claude Code in una cartella e la troverai qui.</p>
                      <Btn kind="primary" onClick={() => setNewOpen(true)}>Nuovo progetto</Btn>
                    </div>
                  )}
            <MenuHost req={menuReq} onClose={closeMenu} />
          </main>
        </div>
      </div>
      <Modal
        open={!!ask} onClose={() => answer(false)} title={ask?.title ?? ''}
        actions={<><Btn kind="primary" onClick={() => answer(true)}>{ask?.ok}</Btn><Btn kind="ghost" onClick={() => answer(false)}>Annulla</Btn></>}
      >
        <p>{ask?.body}</p>
      </Modal>
      <Toasts list={toasts} onDone={dropToast} />
    </Ctx.Provider>
  );
}
