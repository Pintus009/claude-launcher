import { createRoot } from 'react-dom/client';
import App from './App';
import './styles/tokens.css';
import './styles/app.css';
import './styles/moto.css';

// menu di WebView2 (Ricarica, Salva con nome…) solo dove serve: campi e testo selezionato
window.addEventListener('contextmenu', (e) => {
  const t = e.target as HTMLElement;
  if (!t.closest?.('input, textarea') && !getSelection()?.toString()) e.preventDefault();
});

// Smussatura dei caratteri spenta in Windows (nessuna mezza tinta sui bordi): Archivo uscirebbe a gradini, Segoe UI è disegnato anche per quel caso
const g = Object.assign(document.createElement('canvas'), { width: 40, height: 40 }).getContext('2d', { willReadFrequently: true });
if (g) {
  g.font = '28px "Segoe UI"';
  g.fillText('S', 8, 30);
  if (!g.getImageData(0, 0, 40, 40).data.some((v, i) => i % 4 === 3 && v > 0 && v < 255)) document.documentElement.classList.add('netto');
}

createRoot(document.getElementById('root')!).render(<App />);
