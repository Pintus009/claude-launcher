// Componenti di «Prepara questo PC». Id, dipendenze e modo di installarli sono in prepara.rs (COMPS).
import { listen } from '@tauri-apps/api/event';
import { useCallback, useEffect, useState } from 'react';
import { api, type Setup } from './api';

/** mb: quanto si scarica, misurato il 24 dicembre 2026; on: casella accesa all'inizio. */
export type Part = { id: string; name: string; desc: string; mb: number; on: boolean };
export const GROUPS: { title: string; note?: string; parts: Part[] }[] = [
  { title: 'Per iniziare', parts: [
    { id: 'claude', name: 'Claude Code', desc: 'Il programma che lavora nel terminale. Senza, il launcher non avvia niente.', mb: 320, on: true },
    { id: 'terminal', name: 'Windows Terminal', desc: 'Le sessioni si aprono qui, ognuna con il suo colore.', mb: 22, on: true },
    { id: 'git', name: 'Git', desc: 'Tiene la storia dei progetti e mostra che cosa è cambiato.', mb: 71, on: true },
    { id: 'node', name: 'Node.js', desc: 'Serve a fla e agli strumenti di design. Windows chiede il permesso.', mb: 35, on: true },
    { id: 'python', name: 'Python', desc: 'Serve a fla.', mb: 28, on: true },
  ] },
  { title: 'Modelli gratuiti', note: 'Dopo l\'installazione si aggiungono le chiavi, con la guida.', parts: [
    { id: 'freellmapi', name: 'FreeLLMAPI', desc: 'Fa svolgere ricerche, testi e codice a modelli gratuiti e risparmia la tua quota di Claude.', mb: 110, on: true },
  ] },
  { title: 'Design e animazioni', parts: [
    { id: 'openpencil', name: 'OpenPencil', desc: 'Disegna interfacce e animazioni.', mb: 18, on: true },
    { id: 'openpencil-cli', name: 'OpenPencil da riga di comando', desc: 'Lo usa Claude per disegnare. Richiede Node.js.', mb: 60, on: true },
    { id: 'phosphor', name: 'Icone Phosphor', desc: 'Tutte le icone in SVG, anche senza internet.', mb: 47, on: true },
  ] },
  { title: 'Strumenti in più', parts: [
    { id: 'vscode', name: 'Visual Studio Code', desc: 'Per aprire e modificare i file dei progetti.', mb: 249, on: false },
    { id: 'gh', name: 'GitHub CLI', desc: 'Claude lo usa per lavorare con GitHub. Windows chiede il permesso.', mb: 14, on: false },
    { id: 'rtk', name: 'rtk', desc: 'Accorcia l\'output dei comandi, così Claude consuma meno token.', mb: 7, on: false },
    { id: 'uv', name: 'uv', desc: 'Installa strumenti scritti in Python.', mb: 15, on: false },
    { id: 'skillspector', name: 'SkillSpector', desc: 'Controlla se una skill è sicura prima di usarla. Richiede uv e Git.', mb: 60, on: false },
  ] },
  { title: 'Compilare il launcher', note: 'Solo per chi ne modifica il codice.', parts: [
    { id: 'buildtools', name: 'Strumenti C++ di Visual Studio', desc: 'Alcuni GB e molti minuti. Windows chiede il permesso.', mb: 2500, on: false },
    { id: 'rust', name: 'Rust', desc: 'Il linguaggio del launcher. Richiede gli strumenti C++.', mb: 300, on: false },
  ] },
  { title: 'Configurazione di Mattia', note: 'Non è necessaria.', parts: [
    { id: 'config', name: 'Regole, hook e skill per Claude Code', desc: 'Cambia come lavora Claude su questo PC. I file che hai già restano come sono.', mb: 5, on: false },
  ] },
];
export const partName = (id: string) => GROUPS.flatMap((g) => g.parts).find((p) => p.id === id)?.name ?? id;

/** Stato dal backend: si rilegge a ogni passo dell'installazione. */
export function useSetup() {
  const [setup, setSetup] = useState<Setup | null>(null);
  const [error, setError] = useState<string | null>(null);
  const scan = useCallback(() => { setError(null); api.setupState(true).then(setSetup, (e) => setError(String(e))); }, []);
  useEffect(() => {
    let on = true, off = () => {}, last = 0;
    // conta solo la risposta all'ultima richiesta
    listen('prepara', () => { const n = ++last; api.setupState(false).then((s) => { if (on && n === last) setSetup(s); }, () => {}); }).then((f) => { if (on) off = f; else f(); }).catch(() => {});
    scan();
    return () => { on = false; off(); };
  }, [scan]);
  return { setup, setSetup, error, scan };
}
