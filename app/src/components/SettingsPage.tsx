// Impostazioni: cartelle, lingua delle risposte, shell, avvisi, account, aggiornamenti e versione di Claude Code.
import { useCallback, useEffect, useId, useRef, useState, useSyncExternalStore, type ReactNode } from 'react';
import { listen } from '@tauri-apps/api/event';
import { open as pickDir } from '@tauri-apps/plugin-dialog';
import { api, type Account, type AccountStatus, type Extras, type UpdateState } from '../lib/api';
import { REPLY_LANGS, SHELLS, modeName } from '../lib/options';
import { fmtDate, fmtTok, since } from '../lib/format';
import { systemStill } from '../lib/motion';
import { replyLangOf, useApp, warnOf } from '../ctx';
import { Btn, Field, Modal, Select, Switch, Wait } from './ui';

const LANG_HINT: Record<string, string> = {
  italian: 'Claude risponde in italiano. È un\'impostazione della sessione, non aggiunge testo al prompt. Di solito l\'italiano usa qualche token in più dell\'inglese.',
  english: 'Claude risponde in inglese. È un\'impostazione della sessione, non aggiunge testo al prompt. Di solito l\'inglese usa meno token.',
  '': 'Il launcher non imposta la lingua, vale quella di Claude Code.',
};

const MOTION = [{ value: '', label: 'Come Windows', hint: '' }, { value: 'on', label: 'Sempre', hint: '' }, { value: 'off', label: 'Mai', hint: '' }];

/** Una voce: nome e spiegazione a sinistra, controllo a destra. Con `field` il nome è l'etichetta del controllo. */
function Item({ title, desc, field, children }: { title: ReactNode; desc?: ReactNode; field?: boolean; children?: (a: { id: string; describedBy: string }) => ReactNode }) {
  const id = useId();
  return (
    <div className="set" {...(!field && { role: 'group', 'aria-labelledby': `${id}t` })}>
      <div className="set-t">{field ? <label htmlFor={id}>{title}</label> : <span id={`${id}t`}>{title}</span>}{desc && <p id={`${id}d`}>{desc}</p>}</div>
      <div className="set-c">{children?.({ id, describedBy: `${id}d` })}</div>
    </div>
  );
}
/** Account con la finestra di accesso aperta. Sta fuori dalla pagina: uscendo da Impostazioni la finestra resta. */
let signing: string | null = null;
const signSubs = new Set<() => void>();
const setSigning = (id: string | null) => { signing = id; signSubs.forEach((f) => f()); };
const onSigning = (f: () => void) => { signSubs.add(f); return () => { signSubs.delete(f); }; };

/** Soglia della sessione lunga, in migliaia di token. */
const WARN_MIN = 10, WARN_MAX = 1000;
const Group = ({ title, children }: { title: string; children: ReactNode }) => <section className="set-g"><h2>{title}</h2>{children}</section>;

/** Con versioni precedenti «opus» e «sonnet» avviano ancora i 5.5. */
const NEW_MODELS = [2, 1, 354];
/** v: "2.1.354 (Claude Code)". Se non si legge, false. */
const before = (v: string | null, min: number[]) => {
  const n = /^(\d+)\.(\d+)\.(\d+)/.exec(v ?? '')?.slice(1).map(Number);
  const i = min.findIndex((x, k) => n?.[k] !== x);
  return !!n && i >= 0 && n[i] < min[i];
};

const BAR_WHAT = 'Contesto, 5 ore e settimana sotto Claude.';
const barText = (x: Extras | null) => !x ? 'Lettura…'
  : x.bar === 'off' ? <>Spenta. {BAR_WHAT} Senza, il launcher non può leggere i limiti del piano.{x.error && <span className="fld-err"> In un account è rimasta: {x.error}.</span>}</>
    : x.bar === 'blocked' ? <span className="fld-err">Non parte: {x.error}. Forse la blocca un antivirus.</span>
      : x.bar === 'hooks' ? <span className="fld-err">Non si vede: gli hook sono spenti nelle impostazioni di Claude Code, e con loro la barra.</span>
        : x.bar === 'old' ? <span className="fld-err">Questa versione di Claude Code non dà i limiti del piano: aggiornalo con «claude update».</span>
          : <>{BAR_WHAT} {x.outside ? 'C\'è in tutte le sessioni nel terminale. Spegnendola torna quella che avevi.' : 'C\'è nelle sessioni avviate da qui.'} In una cartella nuova compare dopo che accetti la richiesta di fiducia.{x.error && <span className="fld-err"> {x.outside ? 'In un altro account no' : 'Fuori dal launcher no'}: {x.error}.</span>}</>;
const FLA_WHAT = 'Claude affida ricerche, testi e codice (non le interfacce) a modelli gratuiti. I testi e i file allegati, codice compreso, vanno a servizi di terzi.';
const flaText = (x: Extras | null) => !x ? 'Lettura…'
  : x.fla === 'wired' ? 'Già collegato dalle impostazioni di Claude Code.'
    : x.missing.length ? <>{FLA_WHAT} {x.fla === 'on' ? 'È acceso, ma manca' : 'Per usarlo serve'}: {x.missing.join('; ')}.</> : FLA_WHAT;

export function SettingsPage() {
  const { db, ui, paths, account, claude, gone, updateDb, updateUi, toast, switchAccount, reloadAll, setClaude, go, confirm } = useApp();
  const workspace = db.settings.workspace || paths?.workspace || '';
  const accounts = db.settings.accounts ?? [];
  const lang = replyLangOf(ui);
  const [status, setStatus] = useState<Record<string, AccountStatus>>({});
  const [busy, setBusy] = useState<Record<string, boolean>>({}); // durante il controllo i pulsanti restano al loro posto
  const [addOpen, setAddOpen] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [shells, setShells] = useState<string[]>([]);
  useEffect(() => { api.shells().then(setShells, () => {}); }, []);
  const [extras, setExtras] = useState<Extras | null>(null);
  const [flaBusy, setFlaBusy] = useState(false);
  useEffect(() => {
    let on = true; // cambiando account, la risposta di quello di prima non conta più
    api.extras().then((x) => { if (on) setExtras(x); }, () => {});
    return () => { on = false; };
  }, [account?.id]);
  const setFla = async (on: boolean) => {
    if (flaBusy) return;
    setFlaBusy(true);
    try { setExtras(await api.setFla(on)); toast(on ? 'fla acceso: vale dalla prossima sessione' : 'fla spento'); } catch (e) { toast(String(e), 'error'); } finally { setFlaBusy(false); }
  };
  const [barBusy, setBarBusy] = useState(false);
  const setBar = async (on: boolean) => {
    if (barBusy) return;
    setBarBusy(true);
    try {
      // prima la preferenza: se non si salva, all'avvio di una sessione la barra tornerebbe com'era
      if (!await updateUi({ bar: on })) { void updateUi({ bar: !on }); toast('Scelta non salvata: la barra resta com\'era', 'error'); return; }
      const x = await api.setBar(on);
      setExtras(x);
      if (x.error) toast(`Barra non ${on ? 'messa' : 'tolta'} ovunque: ${x.error}`, 'error');
      else toast(on ? 'Barra accesa: vale dalla prossima sessione' : 'Barra spenta: vale dalla prossima sessione');
    } catch (e) { toast(String(e), 'error'); } finally { setBarBusy(false); }
  };
  const shell = ui.shell ?? '';
  const hidden = db.settings.hidden;
  const warnK = Math.round(warnOf(ui) / 1000);
  const [warnText, setWarnText] = useState(String(warnK));

  const all: { id: string; name: string; dir: string | null }[] = [{ id: '', name: 'Predefinito', dir: null }, ...accounts];

  const refresh = useCallback(async (a: { id: string; dir: string | null }) => {
    setBusy((b) => ({ ...b, [a.id]: true }));
    const r = await api.accountStatus(a.dir).catch((e): AccountStatus => ({ loggedIn: false, error: String(e) }));
    setStatus((s) => ({ ...s, [a.id]: r }));
    setBusy((b) => ({ ...b, [a.id]: false }));
  }, []);
  useEffect(() => { if (claude?.exe) all.forEach((a) => void refresh(a)); }, [claude?.exe, accounts.length]); // eslint-disable-line react-hooks/exhaustive-deps

  const change = async () => {
    try {
      const sel = await pickDir({ directory: true, multiple: false, defaultPath: workspace || undefined });
      if (typeof sel !== 'string') return;
      await updateDb((d) => { d.settings.workspace = sel; });
      await reloadAll();
      toast('Cartella dei progetti cambiata');
    } catch (e) { toast(String(e), 'error'); }
  };
  const openDir = (p: string) => api.openDir(p).catch((e) => toast(String(e), 'error'));

  const signingId = useSyncExternalStore(onSigning, () => signing);
  const signed = useRef(signingId);
  useEffect(() => {
    const a = signingId === null && signed.current !== null && all.find((x) => x.id === signed.current);
    signed.current = signingId;
    if (a) void refresh(a); // finestra chiusa, anche se aperta prima di uscire e rientrare qui
  }, [signingId]); // eslint-disable-line react-hooks/exhaustive-deps
  const login = async (a: { id: string; dir: string | null }) => {
    if (signing !== null) return;
    setSigning(a.id);
    toast('Completa l\'accesso nella finestra che si è aperta. Nel browser controlla che l\'account sia quello giusto.', 'info');
    try { if (await api.accountLogin(a.dir)) toast('Accesso non completato', 'error'); } catch (e) { toast(String(e), 'error'); } finally { setSigning(null); }
  };
  const logout = async (a: { id: string; name: string; dir: string | null }) => {
    const ok = await confirm({ title: `Uscire da “${a.name}”?`, body: 'Per usare di nuovo questo account Claude Code chiederà l\'accesso. Sessioni e impostazioni restano.', ok: 'Esci' });
    if (!ok) return;
    try { await api.accountLogout(a.dir); toast('Disconnesso'); } catch (e) { toast(String(e), 'error'); }
    void refresh(a);
  };
  const remove = async (a: Account) => {
    const ok = await confirm({ title: `Rimuovere “${a.name}”?`, body: 'L\'account sparisce dal launcher. La sua cartella con sessioni e accesso non viene cancellata.', ok: 'Rimuovi' });
    if (!ok) return;
    if (account?.id === a.id) await switchAccount('');
    await updateDb((d) => { d.settings.accounts = (d.settings.accounts ?? []).filter((x) => x.id !== a.id); });
    if (a.dir) api.barForget(a.dir).catch((e) => toast(`Barra di stato non rimessa com'era: ${e}`, 'error'));
  };
  const install = async () => {
    setInstalling(true);
    try { setClaude(await api.installClaude()); } catch (e) { toast(String(e), 'error'); } finally { setInstalling(false); }
  };

  /** Il controllo non ha dato risposta: non vuol dire che l'account sia scollegato. */
  const failed = (id: string) => { const st = status[id]; return !!st && !st.loggedIn && st.error != null; };
  const accStatus = (id: string) => {
    const st = status[id];
    if (signingId === id) return 'Accesso in corso…';
    if (busy[id] || !claude || (!st && claude.exe)) return 'Controllo accesso…';
    if (!claude.exe || st?.missing) return 'Claude Code non installato';
    if (st?.loggedIn) return `${st.email ?? 'Connesso'}${st.subscriptionType ? ` (${st.subscriptionType})` : ''}`;
    if (failed(id)) return `Controllo non riuscito${st && st.error ? `: ${st.error.slice(0, 200)}` : ''}`;
    return 'Non connesso';
  };
  const warnOk = (v: string) => { const n = Number(v); return Number.isFinite(n) && n >= WARN_MIN && n <= WARN_MAX; };
  const setWarn = (v: string) => { setWarnText(v); if (warnOk(v)) updateUi({ warnCtx: Math.round(Number(v)) * 1000 }); };

  return (
    <div className="page settings">
      <Group title="Generale">
        <Item title="Cartella dei progetti" desc={<span className="path" title={workspace}>{workspace || 'non disponibile'}</span>}>
          {(a) => <><Btn aria-describedby={a.describedBy} onClick={() => void change()}>Cambia…</Btn><Btn kind="ghost" disabled={!workspace} onClick={() => void openDir(workspace)}>Apri</Btn></>}
        </Item>
        <Item title="Cartella dei dati" desc={<><span className="path" title={paths?.data}>{paths?.data ?? ''}</span><br />Qui stanno projects.json e launcher-ui.json.</>}>
          {(a) => <Btn aria-describedby={a.describedBy} kind="ghost" disabled={!paths} onClick={() => paths && void openDir(paths.data)}>Apri</Btn>}
        </Item>
        <Item field title="Lingua delle risposte di Claude" desc={LANG_HINT[lang] ?? LANG_HINT['']}>
          {(a) => <Select id={a.id} describedBy={a.describedBy} value={lang} options={REPLY_LANGS} onChange={(v) => updateUi({ replyLang: v as '' | 'italian' | 'english' })} />}
        </Item>
        <Item field title="Shell sotto Claude" desc="Windows Terminal si apre diviso, con Claude sopra e la shell sotto, nella stessa cartella.">
          {(a) => <Select id={a.id} describedBy={a.describedBy} value={shell} options={SHELLS.filter((o) => !o.value || o.value === shell || shells.includes(o.value))} onChange={(v) => updateUi({ shell: v })} />}
        </Item>
        <Item field title="Animazioni" desc={`Con “Come Windows” seguono gli effetti di animazione di Windows, che adesso sono ${systemStill() ? 'spenti' : 'accesi'}.`}>
          {(a) => <Select id={a.id} describedBy={a.describedBy} value={ui.motion ?? ''} options={MOTION} onChange={(v) => updateUi({ motion: v as '' | 'on' | 'off' })} />}
        </Item>
        {hidden.length > 0 && (
          <details className="set-hidden">
            <summary>{hidden.length} {hidden.length === 1 ? 'progetto nascosto' : 'progetti nascosti'}</summary>
            {hidden.map((h) => (
              <Item key={h} title={h.replace(/[\\/]+$/, '').split(/[\\/]/).pop()} desc={<span className="path" title={h}>{h}</span>}>
                {(a) => <Btn aria-describedby={a.describedBy} small onClick={() => void updateDb((d) => { d.settings.hidden = d.settings.hidden.filter((x) => x !== h); })}>Mostra</Btn>}
              </Item>
            ))}
          </details>
        )}
      </Group>

      <Group title="Avvisi">
        <Item field title="Quando una sessione finisce o ti aspetta" desc="Notifica di Windows per le sessioni che lavoravano da almeno 15 secondi. Arriva solo con il launcher aperto e se non hai già davanti quella finestra.">
          {(a) => <Switch checked={ui.notify !== false} onChange={(v) => updateUi({ notify: v })} label="Quando una sessione finisce o ti aspetta" hideLabel id={a.id} describedBy={a.describedBy} />}
        </Item>
        <Item field title="Prima di riprendere una sessione lunga" desc={warnOk(warnText) ? `Chiede conferma da ${fmtTok(warnOf(ui))} token di contesto in su.` : <span className="fld-err" role="alert">Scrivi un numero da {WARN_MIN} a {WARN_MAX}.</span>}>
          {(a) => (
            <span className="unit">
              <input id={a.id} className="field num" type="number" min={WARN_MIN} max={WARN_MAX} step={10} value={warnText} aria-describedby={a.describedBy} aria-invalid={!warnOk(warnText) || undefined} onChange={(e) => setWarn(e.target.value)} onBlur={() => setWarnText(String(warnK))} />
              mila token
            </span>
          )}
        </Item>
      </Group>

      <Group title="Account">
        {all.map((a) => {
          const cur = (account?.id ?? '') === a.id;
          const st = status[a.id];
          return (
            <Item key={a.id || 'default'} title={<>{a.name}{cur && all.length > 1 && <span className="muted"> in uso</span>}</>} desc={<>{accStatus(a.id)}{a.dir && <><br /><span className="path" title={a.dir}>{a.dir}</span></>}</>}>
              {() => (
                <>
                  {busy[a.id] && <Wait />}
                  {failed(a.id) && <Btn small disabled={busy[a.id]} aria-label={`Riprova il controllo di ${a.name}`} onClick={() => void refresh(a)}>Riprova</Btn>}
                  {!cur && <Btn small aria-label={`Usa ${a.name}`} onClick={() => void switchAccount(a.id)}>Usa</Btn>}
                  {st && (st.loggedIn
                    ? <Btn small kind="ghost" disabled={busy[a.id]} aria-label={`Esci da ${a.name}`} onClick={() => void logout(a)}>Esci</Btn>
                    : <Btn small disabled={!claude?.exe || busy[a.id] || signingId !== null} aria-label={`Accedi con ${a.name}`} onClick={() => void login(a)}>Accedi</Btn>)}
                  <Btn small kind="ghost" onClick={() => void openDir(a.dir ?? paths?.claude ?? '')} aria-label={`Apri cartella di ${a.name}`}>Apri cartella</Btn>
                  {a.id !== '' && <Btn small kind="ghost" aria-label={`Rimuovi ${a.name}`} onClick={() => void remove(a as Account)}>Rimuovi</Btn>}
                </>
              )}
            </Item>
          );
        })}
        <div><Btn onClick={() => setAddOpen(true)}>Aggiungi account</Btn></div>
      </Group>

      <Updates />

      <Group title="Claude Code">
        <Item title="Versione" desc={claude ? (claude.exe ? <>{claude.version ?? 'sconosciuta'}{before(claude.version, NEW_MODELS) && '. Per Opus 5.6 e Sonnet 5.6 serve la 2.1.354 o più recente: aggiornalo con «claude update».'}</> : claude.npm ? 'La copia installata con npm è troppo vecchia o incompleta.' : 'Non è installato su questo PC.') : 'Lettura…'}>
          {() => claude && !claude.exe && <Btn kind="primary" className={installing ? 'lavora' : ''} disabled={installing} onClick={() => void install()}>{installing ? 'Installazione…' : 'Installa Claude Code'}</Btn>}
        </Item>
        <Item title="Prepara questo PC" desc="Installa Git, Node.js, FreeLLMAPI, gli strumenti di design e il resto. Mostra che cosa c'è già.">
          {() => <Btn onClick={() => go('prepare')}>Apri</Btn>}
        </Item>
        <Item field title="Barra di stato" desc={barText(extras)}>
          {(a) => (
            <>
              {extras?.bar === 'blocked' && <Btn kind="ghost" onClick={() => void api.extras().then(setExtras, () => {})}>Riprova</Btn>}
              {extras && <Switch checked={ui.bar !== false} onChange={(v) => void setBar(v)} label="Barra di stato" hideLabel id={a.id} describedBy={a.describedBy} />}
            </>
          )}
        </Item>
        <Item title="Chiavi dei modelli gratuiti" desc="Guida passo per passo, un fornitore alla volta.">
          {() => <Btn onClick={() => go('help', 'models')}>Apri la guida</Btn>}
        </Item>
        <Item field title="Delega a FreeLLMAPI (fla)" desc={flaText(extras)}>
          {(a) => extras && (extras.fla === 'on' || extras.fla === 'off' && !extras.missing.length) && <Switch checked={extras.fla === 'on'} onChange={(v) => void setFla(v)} label="Delega a FreeLLMAPI (fla)" hideLabel id={a.id} describedBy={a.describedBy} />}
        </Item>
        {(gone.length > 0 || ui.allModes) && (
          <Item
            field title="Mostra anche le modalità non disponibili"
            desc={gone.length ? <>{gone.map((m) => <span key={m.kind + m.value} className="gone"><b>{modeName(m)}</b>. {m.why}.</span>)}Spariscono dalle opzioni di avvio e tornano da sole.</> : 'Adesso sono tutte disponibili.'}
          >
            {(a) => <Switch checked={!!ui.allModes} onChange={(v) => updateUi({ allModes: v })} label="Mostra anche le modalità non disponibili" hideLabel id={a.id} describedBy={a.describedBy} />}
          </Item>
        )}
      </Group>

      <AddAccount
        open={addOpen} onClose={() => setAddOpen(false)} existing={accounts}
        onCreated={async (a) => { await updateDb((d) => { d.settings.accounts = [...(d.settings.accounts ?? []).filter((x) => x.id !== a.id), a]; }); toast(`Account “${a.name}” aggiunto`); }}
      />
    </div>
  );
}

/** Versione del launcher e aggiornamenti. Controllo, scaricamento e installazione li fa update.rs, anche senza questa pagina. */
function Updates() {
  const { toast } = useApp();
  const [u, setU] = useState<UpdateState | null>(null);
  const [busy, setBusy] = useState<'' | 'check' | 'now'>('');
  useEffect(() => {
    let on = true, off: (() => void) | undefined;
    const read = () => api.updateState().then((x) => { if (on) setU(x); }, () => {});
    void read();
    listen('update', () => void read()).then((f) => { if (on) off = f; else f(); }).catch(() => {});
    return () => { on = false; off?.(); };
  }, []);
  const check = async () => {
    if (busy) return;
    setBusy('check');
    try {
      const x = await api.updateCheck();
      setU(x);
      if (x.error) toast('Controllo non riuscito. Il launcher riprova da solo tra un\'ora', 'error');
      else toast(x.ready ? `La ${x.ready} è pronta` : 'Hai già l\'ultima versione');
    } catch (e) { toast(String(e), 'error'); } finally { setBusy(''); }
  };
  const now = async () => {
    if (busy) return;
    setBusy('now');
    try { await api.updateNow(); } catch (e) {
      toast(String(e), 'error');
      setBusy('');
      api.updateState().then(setU, () => {});
    }
  };
  const page = () => void api.updatePage().catch((e) => toast(String(e), 'error'));
  const last = u?.checked ? `ultimo controllo ${fmtDate(u.checked)}` : 'nessun controllo finora';
  const desc = !u ? 'Lettura…'
    : u.kind === 'dev' ? 'Copia di sviluppo: cambia quando la compili, non si aggiorna da sola.'
      : u.kind === 'manual' ? 'Questa copia non si aggiorna da sola. Installa il setup una volta: da lì in poi lo fa.'
        : u.blocked ? <span className="fld-err">La {u.ready} non si è installata in due tentativi. Forse la blocca un antivirus.</span>
          : u.ready ? `La ${u.ready} è pronta: si installa la prossima volta che apri il launcher. Le sessioni nei terminali restano aperte.`
            : u.late ? <span className="fld-err">{u.checked ? `Nessun controllo riuscito da ${since(u.checked)}.` : 'Nessun controllo è mai riuscito.'} Verifica la connessione, oppure scarica il setup a mano.</span>
              : u.error ? `Il controllo non è riuscito, riprova da solo tra un'ora (${last}).`
                : `${u.checked ? 'Aggiornato, ' : ''}${last}. Controlla una volta al giorno su GitHub e installa le versioni nuove quando lo apri.`;
  const auto = u?.kind === 'auto';
  return (
    <Group title="Aggiornamenti">
      <Item title={u ? `Claude Launcher ${u.version}` : 'Claude Launcher'} desc={desc}>
        {(a) => (
          <>
            {(u?.kind === 'manual' || auto && (u.blocked || u.late)) && <Btn aria-describedby={a.describedBy} kind="ghost" onClick={page}>{auto ? 'Scarica a mano' : 'Scarica il setup'}</Btn>}
            {auto && (u.ready
              ? <Btn aria-describedby={a.describedBy} kind={u.blocked ? undefined : 'primary'} className={busy === 'now' ? 'lavora' : ''} disabled={!!busy} onClick={() => void now()}>{u.blocked ? 'Riprova' : 'Riavvia e aggiorna'}</Btn>
              : <Btn aria-describedby={a.describedBy} className={busy === 'check' ? 'lavora' : ''} disabled={!!busy} onClick={() => void check()}>{busy === 'check' ? 'Controllo…' : 'Controlla adesso'}</Btn>)}
          </>
        )}
      </Item>
    </Group>
  );
}

function AddAccount({ open, onClose, existing, onCreated }: { open: boolean; onClose: () => void; existing: Account[]; onCreated: (a: Account) => Promise<void> }) {
  const [name, setName] = useState('');
  const [copy, setCopy] = useState(true);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => { if (open) { setName(''); setCopy(true); setErr(''); } }, [open]);
  const create = async () => {
    if (!name.trim() || busy) return;
    setBusy(true); setErr('');
    try {
      const a = await api.accountCreate(name.trim(), copy);
      if (existing.some((x) => x.id === a.id)) throw new Error('Esiste già un account con questo nome');
      await onCreated(a);
      onClose();
    } catch (e) { setErr(String(e instanceof Error ? e.message : e)); field.current?.focus(); } finally { setBusy(false); }
  };
  return (
    <Modal
      open={open} onClose={onClose} title="Aggiungi account" onSubmit={() => void create()}
      actions={<><Btn kind="primary" type="submit" disabled={!name.trim() || busy}>Crea</Btn><Btn kind="ghost" onClick={onClose}>Annulla</Btn></>}
    >
      <Field label="Nome" error={err} hint="Crea la cartella .claude-nome nella tua cartella utente. Poi usa “Accedi”.">
        {(a) => <input {...a} ref={field} className="field" value={name} spellCheck={false} autoComplete="off" onChange={(e) => setName(e.target.value)} />}
      </Field>
      <label className="check"><input type="checkbox" checked={copy} onChange={(e) => setCopy(e.target.checked)} />Copia impostazioni, CLAUDE.md, skill, comandi e agenti dall'account predefinito (mai l'accesso)</label>
    </Modal>
  );
}
