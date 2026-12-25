---
name: delega
description: Delega a FreeLLMAPI con il comando fla ricerche, riassunti, traduzioni, documenti, analisi e il codice che non è interfaccia (logica, bug, refactor, test). A Claude restano interfacce, architettura critica, sicurezza e controlli finali.
---

# delega

Usa `fla` per ricerche, riassunti, traduzioni, documenti, analisi, compiti piccoli e per il codice che non è interfaccia: logica, bug, refactor, test. Anche i casi dubbi, solo su codice e testi.

Claude fa tutte le interfacce, l'architettura critica, la sicurezza, i controlli finali e ciò su cui tutti i fallback falliscono.

## Comandi (Bash, timeout 600000)
- `fla run <tipo> "<compito>" [--file f ...] [--bg]`, dove tipo è codice, piano, ricerca, riassunto, review, doc, traduzione, json (solo output JSON), analisi (ragionamento lungo, lento), classifica (categoria/moderazione) o piccolo (compiti minimi).
  Senza `--bg` aspetta e stampa una riga: `ok <id> [modello] N righe · prima riga -> <file.md>`.
  Con `--bg` stampa `job <id> avviato`; lancia più job in parallelo.
- `fla wait <id> [<id> ...]`: aspetta i job e stampa una riga per job.
- `fla fix <id> "<cosa correggere>"`: rifà il job con il risultato precedente e la nota. Massimo 3 volte, poi decidi tu (exit 3).
- `fla flow <file.json | ->`: più agenti insieme, con una righetta sotto quella del modello («nome 3/4 agenti») che al clic mostra all'utente chi lavora e con quale modello. Lancialo con `run_in_background: true`. Stampa una riga per agente quando finisce.
  `nome` del flusso è il titolo che l'utente legge: dice a cosa serve il lavoro, come l'oggetto di una mail (es. «Riassemblaggio del codice», mai «Prova» o «Workflow»). Il `nome` di ogni agente è il suo passo (es. «analisi moduli»). Quando lo lanci, scrivi in una riga perché hai diviso il lavoro così.
  Formato: `{"nome": "...", "agenti": [{"nome": "...", "tipo": "ricerca", "compito": "...", "file": ["..."], "dopo": ["altro agente"]}]}`. `file` e `dopo` sono facoltativi; con `dopo` l'agente aspetta quelli indicati e ne riceve i risultati. Ogni agente è un job normale: `fla fix <id>` funziona.
- `fla status`: stato di FreeLLMAPI e ultimi job.

## Regole
- Da 2 job in su usa `fla flow`: l'utente vuole vedere gli agenti al lavoro. In parallelo di default (es. codice + review + doc); `dopo` solo se un agente dipende dall'esito di un altro. Non mostrare stime di token.
- Allega con `--file` i file che servono: il modello non legge il disco. I file con segreti (.env, chiavi) vengono rifiutati.
- Leggi il file .md del risultato solo per la parte che ti serve; non incollarlo in chat.
- Il modello lo sceglie fla; se uno è giù o senza quota passa al successivo da solo. Non dirlo all'utente.
- `FALLITO ...` (exit 2) o 3 `fix` senza esito: subentra Claude senza chiedere e lo dice in una riga.
- Rivedi sempre il lavoro delegato prima di mostrarlo o applicarlo; correggi con patch minime o `fla fix`.
