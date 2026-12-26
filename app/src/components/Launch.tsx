// Avvio: percorso e limiti del piano, i due pulsanti, le opzioni sempre in vista e una riga che spiega quella sotto il mouse.
import { useCallback, useEffect, useState } from 'react';
import { Code20Regular, FolderOpen20Regular, History20Regular, Play20Filled, Window20Regular } from '@fluentui/react-icons';
import { api, type Account, type LaunchCfg, type Limit, type BarWhy, type PlanLimits, type SessionRow } from '../lib/api';
import { EFFORTS, MODELS, PERMS, SPEEDS, optOf, shownOf, type Opt } from '../lib/options';
import { ago, fmtDate, fmtTok } from '../lib/format';
import { liveText, useTick, windowOf } from '../lib/live';
import type { SessionDo } from '../lib/actions';
import { useApp } from '../ctx';
import { Btn, IconBtn, Roll, Segments, Select, Stops, Switch } from './ui';

const ULTRA_HINT = 'Più agenti insieme sui lavori importanti. Con fla usa i modelli gratuiti, senza fla consuma molta più quota.';
const SCREEN_HINT = 'Usa schermo, mouse e tastiera, con il tuo permesso per ogni app. Consuma molta quota.';
const ACCOUNT_HINT = 'Ogni account ha il suo accesso, le sue sessioni e le sue impostazioni.';

type Props = {
  path: string; cfg: LaunchCfg; setCfg: (p: Partial<LaunchCfg>) => void; warn: number;
  last: SessionRow | null; loading: boolean; noClaude: boolean;
  onNew: () => void; go: SessionDo;
};

export function Launch({ path, cfg, setCfg, warn, last, loading, noClaude, onNew, go }: Props) {
  const { db, ui, live, hidden, account, switchAccount, toast } = useApp();
  const speeds = shownOf(SPEEDS, 'speed', hidden);
  const perms = shownOf(PERMS, 'perm', hidden);
  const lastLive = last ? live.byId.get(last.id) : undefined;
  const mine = !!windowOf(lastLive, ui.opened);
  useTick(!!lastLive);
  const accounts: Account[] = db.settings.accounts ?? [];
  const open = (f: (p: string) => Promise<void>) => void f(path).catch((e) => toast(String(e), 'error'));
  const [hint, setHint] = useState<Hint>(null);
  const show = (o: Opt | null) => setHint(o && { name: o.label, text: o.hint });
  const model = optOf(MODELS, cfg.model);
  const h = hint ?? { name: model.label, text: model.hint };
  const long = (last?.ctx ?? 0) >= warn;

  return (
    <section className="launch" aria-label="Avvio">
      <div className="info">
        <span className="path ellipsis" title={path}><bdi dir="ltr">{path}</bdi></span>
        <IconBtn label="Apri la cartella" title={`Apri la cartella\n${path}`} icon={<FolderOpen20Regular className="i-cartella" />} onClick={() => open(api.openDir)} />
        <IconBtn label="Apri in VS Code" icon={<Code20Regular className="i-codice" />} onClick={() => open(api.openCode)} />
        <Limits />
      </div>

      <div className="go">
        <Btn kind={noClaude ? 'plain' : 'primary'} className="go-new" icon={<Play20Filled className="i-parte" />} onClick={onNew} aria-keyshortcuts="Control+Enter">
          Nuova sessione<kbd>Ctrl+Invio</kbd>
        </Btn>
        <Btn className="go-last" icon={mine ? <Window20Regular className="i-finestra" /> : <History20Regular className="i-storia" />} disabled={!last} onClick={() => last && (mine ? go.focus(last) : go.resume(last))}>
          <span className="go-in" key={last ? `${last.id}${mine}` : String(loading)}>
          {last && <b>{mine ? 'Vai alla finestra' : 'Riprendi'}</b>}
          {last ? (
            <>
              <span className="ellipsis" title={last.title}>{last.title}</span>
              <span className="go-when">{lastLive ? liveText(lastLive) : fmtDate(last.mtime)}</span>
              {last.ctx != null && <span className={long ? 'go-when warn-text' : 'go-when'} title={long ? 'Sessione lunga: riprenderla rilegge tutto il contesto' : 'Token di contesto'}>{fmtTok(last.ctx)}<span className="go-u"> token</span></span>}
            </>
          ) : <span>{loading ? 'Lettura delle sessioni…' : 'Nessuna sessione da riprendere'}</span>}
          </span>
        </Btn>
      </div>

      <div className="opts">
        <Segments label="Modello" value={cfg.model} options={shownOf(MODELS, 'model', hidden)} onChange={(v) => setCfg({ model: v })} onHint={show} />
        <Stops label="Sforzo" value={cfg.effort} options={shownOf(EFFORTS, 'effort', hidden)} onChange={(v) => setCfg({ effort: v })} onHint={show} />
        {!hidden.some((m) => m.kind === 'ultracode') && <Flag label="Ultracode" text={ULTRA_HINT} on={cfg.ultracode} set={(v) => setCfg({ ultracode: v })} onHint={setHint} />}
        {!hidden.some((m) => m.kind === 'screen') && <Flag label="Controllo PC" text={SCREEN_HINT} on={cfg.screen} set={(v) => setCfg({ screen: v })} onHint={setHint} />}
        {speeds.length > 1 && <Segments
          label="Velocità" value={cfg.speed} options={speeds} onChange={(v) => setCfg({ speed: v })} onHint={show}
          off={cfg.model !== 'opus' ? { fast: 'Fast vale solo con Opus.' } : undefined}
        />}
        <label className="pick" onMouseEnter={() => show(optOf(PERMS, cfg.perm))} onMouseLeave={() => setHint(null)} onFocus={() => show(optOf(PERMS, cfg.perm))} onBlur={() => setHint(null)}>
          <span className="pick-l">Permessi</span>
          <Select value={cfg.perm} options={perms} description={optOf(PERMS, cfg.perm).hint} onHint={show} onChange={(v) => { setCfg({ perm: v }); show(optOf(PERMS, v)); }} />
        </label>
        {accounts.length > 0 && (
          <label className="pick" onMouseEnter={() => setHint({ name: 'Account', text: ACCOUNT_HINT })} onMouseLeave={() => setHint(null)}>
            <span className="pick-l">Account</span>
            <Select
              value={account?.id ?? ''} description={ACCOUNT_HINT} onChange={(v) => { if (v !== (account?.id ?? '')) void switchAccount(v); }}
              options={[{ value: '', label: 'Predefinito', hint: '' }, ...accounts.map((a) => ({ value: a.id, label: a.name, hint: '' }))]}
            />
          </label>
        )}
        <p className="hint" title={h.text}><span key={h.name}><b>{h.name}</b>{h.text}</span></p>
      </div>
    </section>
  );
}

type Hint = { name: string; text: string } | null;
/** Opzione acceso/spento, con la spiegazione nella riga sotto. */
function Flag({ label, text, on, set, onHint }: { label: string; text: string; on: boolean; set: (v: boolean) => void; onHint: (h: Hint) => void }) {
  const show = () => onHint({ name: label, text }), hide = () => onHint(null);
  return (
    <div className="pick" onMouseEnter={show} onMouseLeave={hide} onFocus={show} onBlur={hide}>
      <span className="pick-l" aria-hidden>{label}</span>
      <span className="pick-c"><Switch checked={on} onChange={set} label={label} hideLabel description={text} /><span aria-hidden>{on ? 'Attivo' : 'Spento'}</span></span>
    </div>
  );
}

// ---------- limiti del piano ----------
const WARN_AT = 70, CRIT_AT = 90; // come nella barra di stato (claude-stato)

/** "adesso", "5 min fa", "ieri", "il 07/11". */
const readAt = (ms: number) => { const a = ago(ms); return /^\d+ (min|h|g)$/.test(a) ? `${a} fa` : /^\d/.test(a) ? `il ${a}` : a; };

const resetText = (sec: number | null) => {
  if (sec == null) return '';
  const d = new Date(sec * 1000);
  const hm = d.toLocaleTimeString('it-IT', { hour: '2-digit', minute: '2-digit' });
  return d.toDateString() === new Date().toDateString() ? `si azzera ${hm}` : `si azzera ${d.toLocaleDateString('it-IT', { weekday: 'short' })} ${hm}`;
};

/** Ultima lettura per account: cambiando progetto le barre restano dove sono, si riempiono da zero solo la prima volta. */
const lastLim = new Map<string, PlanLimits | null>();

/** Perché le quote non ci sono, con che cosa fare. */
const NO_LIMITS: Record<BarWhy | 'plan', string> = {
  off: 'Limiti del piano: accendi la Barra di stato in Impostazioni',
  blocked: 'Limiti del piano non letti: la barra di stato è bloccata, vedi Impostazioni',
  hooks: 'Limiti del piano non letti: gli hook di Claude Code sono spenti, e con loro la barra di stato',
  old: 'Per i limiti del piano aggiorna Claude Code',
  plan: 'Claude Code non ha dato limiti per questo account: li dà con i piani Pro, Max e Ultra',
};

function Limits() {
  const { account, live } = useApp();
  const who = account?.id ?? '';
  const [lim, setLim] = useState<PlanLimits | null | undefined>(() => lastLim.get(who));
  const [first] = useState(lim === undefined);
  const load = useCallback(() => {
    const got = (l: PlanLimits | null) => { lastLim.set(who, l); setLim(l); };
    api.planLimits().then(got, () => got(null));
  }, [who]);
  // le quote si aggiornano mentre una sessione lavora: si rilegge anche a ogni suo cambiamento
  useEffect(load, [load, account?.id, live.list]);
  useEffect(() => {
    const t = window.setInterval(() => { if (!document.hidden) load(); }, 30000);
    window.addEventListener('focus', load);
    return () => { window.clearInterval(t); window.removeEventListener('focus', load); };
  }, [load]);

  if (lim === undefined) return <div className="limits" />;
  if (!lim) return <div className="limits"><span className="muted">Limiti del piano non letti</span></div>;
  if (lim.why || lim.at == null) return <div className="limits"><span className="muted">{lim.why ? NO_LIMITS[lim.why] : 'I limiti del piano compaiono dopo la prima risposta di una sessione'}</span></div>;
  const read = `letti ${readAt(lim.at * 1000)}`;
  const old = Date.now() / 1000 - lim.at > 600; // vecchi di oltre 10 minuti: l'ora della lettura resta sempre in vista
  return (
    <div className={first ? 'limits prima' : 'limits'} role="group" aria-label={`Quota del piano già usata, ${read}`} title={`Quota del piano già usata, ${read}`}>
      <span className="muted lim-t">Quota usata</span>
      <Meter name="5 ore" l={lim.fiveHour} first={first} />
      <Meter name="Settimana" l={lim.sevenDay} first={first} />
      <span className={old ? 'muted lim-at old' : 'muted lim-at'}>{read}</span>
    </div>
  );
}

function Meter({ name, l, first }: { name: string; l: Limit | null; first: boolean }) {
  if (!l) return <span className="lim"><span>{name}</span><span className="muted">in attesa di un nuovo dato</span></span>;
  const p = Math.max(0, Math.min(100, Math.round(l.pct)));
  const lv = p >= CRIT_AT ? ' crit' : p >= WARN_AT ? ' warn' : '';
  return (
    <span className={`lim${lv}`}>
      <span>{name}</span>
      <span className="lim-bar" role="meter" aria-label={`${name}: quota usata`} aria-valuemin={0} aria-valuemax={100} aria-valuenow={p}><i style={{ scale: `${p / 100} 1` }} /></span>
      <b><Roll text={`${p}%`} first={first} /></b>
      <span className="muted lim-r">{resetText(l.reset)}</span>
    </span>
  );
}
