// Guida "Passo per passo". I testi citano i nomi veri di pulsanti e schede: se cambiano là, vanno cambiati qui.
const SECTIONS: { title: string; steps: string[] }[] = [
  { title: 'Avviare una sessione', steps: [
    'Scegli un progetto nella barra a sinistra. La fascia in alto prende il suo colore e il suo nome.',
    'Clicca “Nuova sessione” oppure premi Ctrl+Invio.',
    'Claude Code si apre in Windows Terminal, nella cartella del progetto. La scheda ha lo stesso colore e lo stesso nome.',
  ] },
  { title: 'Riprendere una sessione', steps: [
    '“Riprendi” in alto riapre l\'ultima sessione. Accanto vedi titolo, data e contesto, per esempio 141K.',
    'Per una più vecchia usa “Riprendi” sulla sua riga nella scheda Sessioni, oppure fai doppio clic sulla riga.',
    'Se il contesto è molto grande, di base da 150K in su, il launcher chiede conferma, perché riprenderla rilegge tutto alla prima risposta. La soglia si cambia in Impostazioni.',
    'Se è già aperta puoi andare alla sua finestra o aprirne una copia. Aprirla due volte può far perdere messaggi.',
  ] },
  { title: 'Tenere d\'occhio le sessioni aperte', steps: [
    '“Aperte adesso”, sopra i progetti, mostra le sessioni in corso. Vedi quali lavorano, quali ti aspettano e quali hanno finito.',
    'Un clic porta davanti la finestra, se l\'hai avviata da qui.',
    'Con il launcher aperto, Windows ti avvisa quando una sessione finisce o ti aspetta. Si spegne in Impostazioni, alla voce Avvisi.',
  ] },
  { title: 'Leggere i limiti del piano', steps: [
    'Sopra i pulsanti di avvio trovi la quota già usata nelle 5 ore e nella settimana, con l\'ora in cui si azzera.',
    'I valori arrivano dall\'ultima sessione che ha risposto. Se hanno più di 10 minuti, accanto leggi di quando sono.',
    'La barra diventa gialla dal 70% e rossa dal 90%.',
    'Gli stessi numeri sono nella barra sotto Claude, in ogni terminale. Si spegne in Impostazioni, Barra di stato.',
  ] },
  { title: 'Scegliere modello, sforzo e permessi', steps: [
    'Passa il mouse su un valore, o raggiungilo con la tastiera, e la riga lì sotto spiega cosa cambia e quanto consuma.',
    'Sforzo va da Basso a Massimo. Più sforzo significa più ragionamento e più token per risposta.',
    'Ultracode fa lavorare più agenti insieme sui compiti importanti e consuma molta più quota.',
    'Velocità Fast usa crediti extra e compare solo se l\'Opus in uso la offre. Opus 5.6 per ora non ce l\'ha: nella sessione scrivi /model claude-opus-5-5 e poi /fast.',
    'Permessi va da “Chiedi sempre” a “Bypass”, che non chiede conferme. I permessi non cambiano il consumo di token.',
    'Ogni scelta viene ricordata per quel progetto.',
    'Una modalità che il tuo piano o la tua versione di Claude Code non offre non compare, e torna da sola quando è disponibile. L\'elenco con i motivi è in Impostazioni, alla voce Claude Code.',
  ] },
  { title: 'Lasciare che Claude usi il PC', steps: [
    'Accendi “Controllo PC” tra le opzioni di avvio e chiedi a Claude che cosa fare. È spento di suo e si ricorda per progetto. Non è il computer use di Anthropic, che su Windows c\'è solo nell\'app Claude: è uno strumento del launcher.',
    'La prima volta che gli serve un\'app, Windows ti mostra una richiesta con il motivo. Il permesso vale solo per quella sessione, e viene chiesto anche con i permessi Bypass.',
    'I browser si possono solo guardare. Nei terminali e negli editor di codice Claude può cliccare e scorrere, non scrivere. Non può mai usare questo launcher, i gestori di password e le app aperte come amministratore.',
    'Negli screenshot le app che non hai consentito sono coperte di grigio. Le immagini vanno ad Anthropic come il resto della conversazione, e Claude Code ne tiene una copia sul PC insieme alla sessione.',
    'Mentre lavora vedi in alto “Claude sta usando il PC”. Premi Esc in qualsiasi finestra per fermarlo: i permessi si azzerano. Se davanti c\'è un programma aperto come amministratore, Claude si ferma da solo.',
    'Gli screenshot consumano molta quota. Se basta un file o un comando, Claude fa prima senza.',
  ] },
  { title: 'Cercare nelle sessioni vecchie', steps: [
    'Scrivi nel filtro della scheda Sessioni e l\'elenco si restringe subito per titolo e primo messaggio.',
    'Premi Invio, o “Cerca nei tuoi messaggi”, per cercare in ciò che hai scritto a Claude. Le sue risposte non contano. Ogni risultato mostra un estratto.',
    'Si vedono le prime 10 sessioni. “Mostra altre” apre il resto, “Mostra archiviate” aggiunge quelle archiviate nell\'app Claude.',
  ] },
  { title: 'Ridurre i token all\'avvio', steps: [
    'La scheda “All\'avvio” stima quanti token legge ogni sessione prima del tuo primo messaggio, e che cosa pesa di più.',
    'Spegni ciò che non serve tra file CLAUDE.md, memoria automatica, hook, plugin, skill e server MCP.',
    'Vale solo per le sessioni avviate da qui, la configurazione di Claude Code non cambia. “Riattiva tutto” rimette tutto com\'era.',
    'Sono stime. I valori esatti li dà /context dentro la sessione.',
  ] },
  { title: 'Lanciare un comando', steps: [
    'La scheda “Comandi” elenca le skill e i comandi disponibili nel progetto.',
    '“Avvia” apre una sessione nuova con “/nome” come primo messaggio e consuma token come un messaggio normale.',
  ] },
  { title: 'Organizzare i progetti', steps: [
    '“Nuovo progetto”, in basso a sinistra, crea una cartella con un NOTE.md iniziale nella cartella dei progetti. Il progetto parte con Opus, sforzo Alto, Ultracode attivo e permessi Bypass, cioè senza conferme: puoi cambiarli nella sua pagina.',
    'Il pulsante con i tre punti, o il tasto destro, permette di fissare un progetto in alto, aprirne la cartella, nasconderlo o cambiarne il colore.',
    'I prossimi passi arrivano da STATE.md o NOTE.md del progetto.',
  ] },
  { title: 'Usare più account', steps: [
    'In Impostazioni, alla voce Account, clicca “Aggiungi account”. Puoi copiare la configurazione di quello predefinito.',
    '“Accedi” entra con quell\'account, “Usa” lo rende attivo.',
    'Con più account, tra le opzioni di avvio compare anche Account.',
  ] },
];

const KEYS: [string, string][] = [
  ['Ctrl+Invio', 'Nuova sessione nel progetto aperto'],
  ['Ctrl+F', 'Cerca tra i progetti; Invio apre il primo'],
  ['Tab', 'Passa da un gruppo all\'altro, ogni elenco è una sola fermata'],
  ['Freccia su e giù', 'Scorre progetti, sessioni e comandi'],
  ['Freccia sinistra e destra', 'Cambia scheda, modello o sforzo; sul bordo della barra ne cambia la larghezza'],
  ['Maiusc+F10', 'Menu del progetto o della sessione con il fuoco'],
  ['Ctrl e + o −', 'Ingrandisce o rimpicciolisce; Ctrl+0 torna normale'],
];

export function GuideTab() {
  return (
    <div className="guide">
      {SECTIONS.map((s) => (
        <section key={s.title}>
          <h2>{s.title}</h2>
          <ol>{s.steps.map((t) => <li key={t}>{t}</li>)}</ol>
        </section>
      ))}
      <section>
        <h2>Tasti</h2>
        <dl className="keys">{KEYS.map(([k, t]) => <div key={k}><dt>{k}</dt><dd>{t}</dd></div>)}</dl>
      </section>
    </div>
  );
}
