// Scheda «Modelli gratuiti» della Guida: FreeLLMAPI, le chiavi fornitore per fornitore, fla. Lo stato si rilegge quando la finestra torna davanti.
import { useCallback, useEffect, useState } from 'react';
import { useApp } from '../ctx';
import { api, type Extras, type FreeLlm } from '../lib/api';
import { PROVIDERS, type Provider } from '../lib/fornitori';
import { Ph } from './Ph';
import { Btn, Wait } from './ui';

const stateOf = (s: string | undefined) => (!s ? 'Manca la chiave' : s === 'healthy' ? 'Chiave valida' : s === 'unknown' ? 'Chiave da controllare' : 'La chiave non funziona');

function Row({ p, status, known, start, onPage, onOpen }: { p: Provider; status: string | undefined; known: boolean; start: boolean; onPage: () => void; onOpen: (() => void) | null }) {
  return (
    <details className={`forn${status === 'healthy' ? ' ok' : ''}`} name="fornitori" open={start}>
      <summary>
        <span className="comp-i">{status === 'healthy' ? <i className="comp-ok"><Ph name="check" size={11} /></i> : status && status !== 'unknown' ? <span className="comp-err"><Ph name="error" size={20} /></span> : <i className="forn-o" />}</span>
        <b>{p.name}</b><span className="forn-u">{p.use}</span>
        {known && <span className="forn-s">{stateOf(status)}</span>}
        <span className="forn-c"><Ph name="caret" /></span>
      </summary>
      <div className="forn-d">
        <div>
          <ol className="steps">
            {p.steps.map((s) => <li key={s}>{s}</li>)}
            <li>In FreeLLMAPI apri “Chiavi”, poi “Fornitori”. Scegli {p.name}, incolla la chiave e premi “Aggiungi chiave”.</li>
            <li>Premi “Controlla ora”. Se va bene, i modelli qui accanto sono già accesi: non c'è altro da configurare.</li>
          </ol>
          <div className="forn-b">
            <Btn onClick={onPage} aria-label={`Prendi la chiave di ${p.name}`}>Prendi la chiave</Btn>
            {onOpen && <Btn kind="ghost" onClick={onOpen}>Apri FreeLLMAPI</Btn>}
          </div>
        </div>
        <dl>
          <dt>Modelli</dt><dd>{p.models.join(', ')}</dd>
          <dt>Limiti</dt><dd>{p.limits}</dd>
          <dt>Le tue richieste</dt><dd>{p.data}</dd>
        </dl>
      </div>
    </details>
  );
}

export function ModelsTab() {
  const { toast, go } = useApp();
  const [llm, setLlm] = useState<FreeLlm | null>(null);
  const [extras, setExtras] = useState<Extras | null>(null);
  const [busy, setBusy] = useState<'' | 'fla' | 'test'>('');
  const load = useCallback(() => {
    api.freellmState().then(setLlm, () => setLlm({ installed: false, opened: false, keys: null }));
    api.extras().then(setExtras, () => {});
  }, []);
  useEffect(() => {
    load();
    window.addEventListener('focus', load);
    return () => window.removeEventListener('focus', load);
  }, [load]);
  if (!llm) return <Wait label="Lettura…" />;

  const fail = (e: unknown) => toast(String(e), 'error');
  const open = () => { api.freellmOpen().then(() => toast('FreeLLMAPI si sta aprendo. Se non vedi la finestra, clicca la sua icona vicino all\'orologio', 'info'), fail); };
  const page = (id: string) => { api.openPage(id).catch(fail); };
  const turnOn = async () => {
    setBusy('fla');
    try { setExtras(await api.setFla(true)); toast('fla acceso: vale dalla prossima sessione'); } catch (e) { fail(e); } finally { setBusy(''); }
  };
  const test = async () => {
    setBusy('test');
    try { toast(`Funziona: ha risposto ${await api.freellmTest()}`); } catch (e) { fail(e); } finally { setBusy(''); }
  };
  const valid = PROVIDERS.filter((p) => llm.keys?.[p.id] === 'healthy').length;
  const next = PROVIDERS.find((p) => llm.keys?.[p.id] !== 'healthy')?.id;
  const flaOn = extras?.fla === 'on' || extras?.fla === 'wired';
  const missing = extras?.missing ?? [];

  return (
    <div className="models">
      <section>
        <h2>1. FreeLLMAPI</h2>
        <div className="set">
          <p>{!llm.installed ? 'Non è installato. È il programma che tiene le chiavi e sceglie il modello libero.'
            : llm.opened ? 'Installato. Sta tra le icone vicino all\'orologio e non chiede un account.' : 'Installato. Aprilo una volta: la prima volta prepara i suoi dati.'}</p>
          {llm.installed ? <Btn onClick={open}>Apri FreeLLMAPI</Btn> : <Btn kind="primary" onClick={() => go('prepare')}>Installa FreeLLMAPI</Btn>}
        </div>
      </section>
      <section>
        <h2>2. Le chiavi</h2>
        <p>Una chiave accende tutti i modelli di quel fornitore. Ne basta una per cominciare, ma con più chiavi fla ha sempre una riserva. Parti dall'alto. Non inviare testi riservati ai modelli gratuiti.</p>
        <div className="forns">
          {PROVIDERS.map((p) => <Row key={p.id} p={p} status={llm.keys?.[p.id]} known={!!llm.keys} start={p.id === next} onPage={() => page(p.id)} onOpen={llm.installed ? open : null} />)}
        </div>
        <p className="muted">Cerebras non è in elenco: non ha più un piano gratuito, solo 5 dollari di prova per 30 giorni dopo aver aggiunto un metodo di pagamento.</p>
      </section>
      <section>
        <h2>3. fla</h2>
        <div className="set">
          <p>{flaOn ? 'fla è acceso. Claude gli passa ricerche, testi e codice (non le interfacce) dalla prossima sessione.'
            : missing.length ? `Prima serve: ${missing.join('; ')}.`
              : 'Accendilo e Claude passerà ricerche, testi e codice (non le interfacce) a questi modelli.'}</p>
          {flaOn ? <Btn disabled={!!busy || !valid} className={busy === 'test' ? 'lavora' : ''} onClick={() => void test()}>{busy === 'test' ? 'Prova in corso…' : 'Fai una prova'}</Btn>
            : <Btn disabled={!!busy || !extras || missing.length > 0} onClick={() => void turnOn()}>Accendi fla</Btn>}
        </div>
      </section>
    </div>
  );
}
