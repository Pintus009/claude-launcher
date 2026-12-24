// Pagina del progetto: avvio in alto, poi le schede (sessioni, all'avvio, comandi) e gli avvisi di servizio (passi, Git).
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { api, type LaunchCfg, type Project, type ProjectInfo, type SessionRow, type Skill, type StartupInfo } from '../lib/api';
import { cfgOf, usable } from '../lib/options';
import { fmtTok, localIso, since } from '../lib/format';
import { liveText, windowName, windowOf } from '../lib/live';
import { lineOf } from '../lib/lines';
import { depart, jolt, ring } from '../lib/motion';
import type { SessionDo } from '../lib/actions';
import { replyLangOf, useApp, warnOf } from '../ctx';
import { Launch } from './Launch';
import { Sessions } from './Sessions';
import { Startup, weights } from './Startup';
import { QuickCommands, usableCommands } from './QuickCommands';
import { Service } from './Service';
import { Btn, Modal, Notice, Tabs, type TabItem } from './ui';

/** Larghezza della pagina da cui passi e Git stanno a destra. */
const WIDE = 900;
const KEEP_OPENED = 60;
/** Dall'avvio a quando la sessione risulta aperta passano pochi secondi: fino ad allora un altro clic la aprirebbe due volte. */
const OPENING = 10000;

type RunOpts = { session?: string | null; prompt?: string | null; fork?: boolean };

export function ProjectPage({ project, onLaunched }: { project: Project; onLaunched: () => void }) {
  const { db, ui, account, claude, live, hidden, rev, updateDb, updateUi, toast, setClaude } = useApp();
  const path = project.path;
  const cfg = useMemo(() => usable(cfgOf(project, db.settings), hidden), [project, db.settings, hidden]);
  const warn = warnOf(ui);

  const [info, setInfo] = useState<ProjectInfo | null | undefined>(undefined);
  const [sessions, setSessions] = useState<SessionRow[] | null>(null);
  const [startup, setStartup] = useState<StartupInfo | null | undefined>(undefined);
  const [startupErr, setStartupErr] = useState<string | null>(null);
  const [skills, setSkills] = useState<Skill[] | null>(null);
  const [longAsk, setLongAsk] = useState<{ s: SessionRow; fork: boolean } | null>(null);
  const [openAsk, setOpenAsk] = useState<SessionRow | null>(null);
  const [installing, setInstalling] = useState(false);
  const [tab, setTab] = useState('sessions');

  // due colonne solo se c'è posto
  const root = useRef<HTMLDivElement>(null);
  const [wide, setWide] = useState(true);
  useLayoutEffect(() => {
    const el = root.current;
    if (!el) return;
    const o = new ResizeObserver(() => setWide(el.clientWidth >= WIDE));
    setWide(el.clientWidth >= WIDE);
    o.observe(el);
    return () => o.disconnect();
  }, []);

  // vale solo l'ultima risposta (le letture sono asincrone)
  const seq = useRef(0);
  const loadSessions = useCallback(() => {
    const n = ++seq.current;
    api.listSessions(path).then((s) => {
      if (n === seq.current) setSessions(s);
    }, () => {
      if (n === seq.current) setSessions([]);
    });
  }, [path]);
  const loadInfo = useCallback(() => {
    api.projectInfo(path).then(setInfo, () => setInfo(null));
  }, [path]);

  useEffect(() => {
    loadInfo();
    loadSessions();
    setStartupErr(null);
    api.startupInfo(path).then(setStartup, (e) => {
      setStartup(null);
      setStartupErr(String(e));
    });
    api.skills(path).then(setSkills, () => setSkills([]));
  }, [path, rev, loadInfo, loadSessions]);

  useEffect(() => {
    const h = () => {
      loadSessions();
      loadInfo();
    };
    window.addEventListener('focus', h);
    return () => window.removeEventListener('focus', h);
  }, [loadSessions, loadInfo]);

  const archived = useMemo(() => new Set(db.settings.archived), [db.settings.archived]);
  const isArch = useCallback((s: SessionRow) => s.appArchived || archived.has(s.id), [archived]);
  const last = sessions?.find((s) => !isArch(s)) ?? null;

  const setCfg = (patch: Partial<LaunchCfg>) => updateDb((d) => {
    const p = d.projects.find((x) => x.path === path);
    if (!p) return;
    // solo ciò che cambia: una scelta oggi nascosta resta salvata
    p.launch = { ...(p.launch ?? {}), ...patch, ...(patch.model && { speed: 'standard' }) }; // Fast costa: cambiando modello si riaccende solo a mano
  });

  const opening = useRef<Record<string, number>>({}); // ultimo avvio per sessione, anche senza Windows Terminal
  const busy = useRef(false); // un doppio clic o un tasto tenuto premuto avviano una sola sessione
  const run = useCallback(async (o: RunOpts) => {
    if (busy.current) return;
    busy.current = true;
    const c = cfg;
    const lang = replyLangOf(ui);
    // la copia e la sessione nuova nascono con un id scelto qui: la loro finestra si può ritrovare
    const newId = o.session && !o.fork ? null : crypto.randomUUID();
    const id = newId ?? o.session!, at = Date.now();
    // si vede subito da dove parte: il pulsante, o la fermata della sessione
    const page = root.current, stop = o.session ? page?.querySelector<HTMLElement>(`.stop[data-id="${CSS.escape(o.session)}"] .stop-i`) ?? null : null;
    const btn = o.session ? (o.session === last?.id && !o.fork ? page?.querySelector<HTMLElement>('.go-last') : null) : o.prompt ? null : page?.querySelector<HTMLElement>('.go-new');
    depart(btn ?? null);
    ring(stop);
    try {
      const { wt, bar } = await api.launch({
        path,
        session: o.session ?? null,
        model: c.model,
        effort: c.effort,
        ultracode: c.ultracode,
        perm: c.perm,
        speed: c.model === 'opus' && c.speed === 'fast' ? 'fast' : 'standard',
        language: lang || null,
        off: c.off,
        account: account?.dir ?? null,
        prompt: o.prompt ?? null,
        shell: ui.shell ?? '',
        title: project.name,
        color: lineOf(project).scheda,
        fork: !!o.fork,
        newId,
        window: windowName(id, at),
      });
      opening.current[id] = at;
      const where = wt ? 'in Windows Terminal' : ui.shell ? 'in PowerShell. Per il riquadro sotto serve Windows Terminal' : 'in PowerShell';
      toast(`${o.fork ? 'Copia aperta' : o.session ? 'Ripresa' : 'Avviata'} ${where}`);
      if (bar) toast(`Sessione senza barra di stato e limiti: ${bar}. Vedi Impostazioni`, 'error');
      const opened = Object.entries({ ...(ui.opened ?? {}), [id]: at }).sort((a, b) => b[1] - a[1]).slice(0, KEEP_OPENED);
      if (wt) updateUi({ opened: Object.fromEntries(opened) }); // la console non ha un nome con cui ritrovarla
      await updateDb((d) => {
        const p = d.projects.find((x) => x.path === path);
        if (p) {
          p.launches = (Number(p.launches) || 0) + 1;
          p.lastUsed = localIso();
        }
      });
      onLaunched();
      window.setTimeout(loadSessions, 4000);
      window.setTimeout(loadSessions, 12000);
    } catch (e) {
      toast(`Avvio non riuscito: ${e}`, 'error');
      jolt(btn ?? stop);
    } finally {
      window.setTimeout(() => { busy.current = false; }, 800);
    }
  }, [project, cfg, ui, path, account, last?.id, toast, updateDb, updateUi, onLaunched, loadSessions]);

  const start = useCallback((s: SessionRow, fork: boolean) => {
    if ((s.ctx ?? 0) >= warn) setLongAsk({ s, fork });
    else void run({ session: s.id, fork });
  }, [warn, run]);
  const go: SessionDo = useMemo(() => ({
    // la stessa conversazione aperta due volte può perdere messaggi: prima si chiede
    resume: (s) => {
      if (live.byId.has(s.id)) setOpenAsk(s);
      else if (Date.now() - Math.max(ui.opened?.[s.id] ?? 0, opening.current[s.id] ?? 0) < OPENING) toast('Si sta già aprendo', 'info');
      else start(s, false);
    },
    fork: (s) => start(s, true),
    focus: (s) => {
      const lv = live.byId.get(s.id), w = windowOf(lv, ui.opened);
      if (lv && w) api.focusSession(lv.pid, w).catch((e) => toast(String(e), 'error'));
    },
  }), [live, start, toast, ui.opened]);

  // Ctrl+Invio: nuova sessione. In cattura: riga, ricerca o menu con il fuoco non devono reagire allo stesso Invio
  const runRef = useRef(run);
  runRef.current = run;
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key === 'Enter' && !document.querySelector('dialog[open]')) {
        e.preventDefault();
        e.stopPropagation();
        if (!e.repeat) void runRef.current({});
      }
    };
    window.addEventListener('keydown', k, true);
    return () => window.removeEventListener('keydown', k, true);
  }, []);

  const install = async () => {
    setInstalling(true);
    try {
      const i = await api.installClaude();
      setClaude(i);
      toast(i.exe ? `Claude Code ${i.version ?? ''} installato` : 'Claude Code non trovato: controlla la finestra di PowerShell', i.exe ? 'success' : 'error');
    } catch (e) {
      toast(String(e), 'error');
    } finally {
      setInstalling(false);
    }
  };

  const nSess = sessions?.filter((s) => !isArch(s)).length;
  const nCmd = usableCommands(skills, cfg.off).length;
  // schede: una funzione nuova è una voce in più
  const tabs: TabItem[] = [
    { id: 'sessions', label: 'Sessioni', count: nSess, view: () => <Sessions sessions={sessions} isArch={isArch} warn={warn} path={path} go={go} /> },
    { id: 'startup', label: 'All\'avvio', count: startup ? `${fmtTok(weights(startup, cfg.off).total)} token` : undefined, view: () => <Startup info={startup} error={startupErr} off={cfg.off} setOff={(off) => setCfg({ off })} /> },
    { id: 'commands', label: 'Comandi', count: skills ? nCmd : undefined, view: () => <QuickCommands skills={skills} off={cfg.off} onRun={(name) => void run({ prompt: `/${name}` })} /> },
  ];
  const openLive = openAsk && live.byId.get(openAsk.id);
  const mine = !!windowOf(openLive || undefined, ui.opened);
  const noClaude = !!claude && !claude.exe;

  return (
    <div className={`page project${wide ? ' wide' : ''}`} ref={root}>
      {noClaude && (
        <Notice action={<Btn small kind="primary" className={installing ? 'lavora' : ''} onClick={install} disabled={installing}>{installing ? 'Installazione…' : 'Installa Claude Code'}</Btn>}>
          {claude?.npm
            ? 'Claude Code installato con npm è troppo vecchio o incompleto. Installalo da qui: le sessioni useranno la copia nuova.'
            : 'Claude Code non è installato su questo PC. Senza, le sessioni non possono partire.'}
        </Notice>
      )}
      <Launch path={path} cfg={cfg} setCfg={setCfg} warn={warn} last={last} loading={!sessions} noClaude={noClaude} onNew={() => void run({})} go={go} />
      {!wide && <Service info={info} wide={false} />}
      <div className="work">
        <div className="work-main">
          <Tabs items={tabs} value={tab} onChange={setTab} label="Contenuto del progetto" />
        </div>
        {wide && <Service info={info} wide />}
      </div>

      <Modal
        open={!!longAsk} onClose={() => setLongAsk(null)} title="Sessione lunga"
        actions={(
          <>
            <Btn kind="primary" onClick={() => { setLongAsk(null); void run({}); }}>Nuova sessione</Btn>
            <Btn onClick={() => { const a = longAsk; setLongAsk(null); if (a) void run({ session: a.s.id, fork: a.fork }); }}>{longAsk?.fork ? 'Apri la copia comunque' : 'Riprendi comunque'}</Btn>
            <Btn kind="ghost" onClick={() => setLongAsk(null)}>Annulla</Btn>
          </>
        )}
      >
        {longAsk && (
          <p>
            Ha circa {fmtTok(longAsk.s.ctx)} token di contesto. Riprenderla li rilegge tutti alla prima risposta
            {Date.now() - longAsk.s.mtime > 3600000 ? ` (cache probabilmente scaduta: ultima attività ${since(longAsk.s.mtime)} fa).` : '.'}
          </p>
        )}
      </Modal>

      <Modal
        open={!!openAsk} onClose={() => setOpenAsk(null)} title={openLive ? 'Sessione già aperta' : 'Sessione chiusa'}
        actions={(
          <>
            {!openLive && <Btn kind="primary" onClick={() => { const s = openAsk; setOpenAsk(null); if (s) start(s, false); }}>Riprendi</Btn>}
            {mine && <Btn kind="primary" onClick={() => { const s = openAsk; setOpenAsk(null); if (s) go.focus(s); }}>Vai alla finestra</Btn>}
            <Btn kind={mine || !openLive ? 'plain' : 'primary'} onClick={() => { const s = openAsk; setOpenAsk(null); if (s) go.fork(s); }}>Apri una copia</Btn>
            <Btn kind="ghost" onClick={() => setOpenAsk(null)}>Annulla</Btn>
          </>
        )}
      >
        {openAsk && (openLive ? (
          <>
            <p>“{openAsk.title}” è già aperta{openLive.status === 'open' ? '' : ` e ${liveText(openLive)}`}. Aprirla due volte può far perdere messaggi.</p>
            <p>{mine ? '' : 'Non è stata avviata da qui. Cercala tra le finestre aperte. '}La copia riparte con la stessa conversazione e lascia com'è l'originale.</p>
          </>
        ) : <p>“{openAsk.title}” nel frattempo si è chiusa. Ora puoi riprenderla.</p>)}
      </Modal>
    </div>
  );
}
