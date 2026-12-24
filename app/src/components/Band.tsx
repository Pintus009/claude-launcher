// Fascia: l'insegna della pagina, sempre nello stesso posto. Colore del progetto; neutra in Impostazioni e Guida.
import { useLayoutEffect, useRef } from 'react';
import { passTrain, useRoll } from '../lib/motion';

/** bg: colore della fascia; from: quello da cui parte all'apertura del launcher. Quando cambia, il nuovo lo porta il treno (non se cambia il tema di Windows). */
export function Band({ title, code, bg, from, dark }: { title: string; code?: string; bg: string; from: string; dark: boolean }) {
  const ref = useRef<HTMLElement>(null);
  const was = useRef<{ bg: string; dark: boolean } | null>(null);
  useLayoutEffect(() => {
    const old = was.current;
    was.current = { bg, dark };
    if (ref.current && (!old || (old.dark === dark && old.bg !== bg))) passTrain(ref.current, old?.bg ?? from, !old);
  }, [bg, dark]); // eslint-disable-line react-hooks/exhaustive-deps
  const name = useRoll<HTMLHeadingElement>(title, { first: true, step: 18, delay: 60 });
  return (
    <header className="band" ref={ref}>
      {code && <span key={code} className="band-code" aria-hidden>{code}</span>}
      <h1 ref={name} className="ellipsis" title={title}>{title}</h1>
    </header>
  );
}
