import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { usePanelCore, usePanelState } from '../core/context';
import { Panel } from './Panel';

type Phase = 'hidden' | 'open' | 'closing';

/**
 * Ties the panel to its window. The window is kept, hidden, between uses, so that it opens at
 * once. While hidden the panel is already drawn, up to date and invisible, and the shell
 * knows how tall it is.
 */
export function PanelWindow() {
  const core = usePanelCore();
  const state = usePanelState();
  const [phase, setPhase] = useState<Phase>('hidden');
  const [uses, setUses] = useState(0);
  const [maxHeight, setMaxHeight] = useState<number | null>(null);
  const frame = useRef<HTMLDivElement>(null);

  useEffect(
    () =>
      core.onPanelMove((move) => {
        if (move.type === 'shown') {
          setMaxHeight(move.maxHeight);
          setPhase('open');
        } else if (move.type === 'closing') {
          setPhase('closing');
        } else {
          setPhase('hidden');
          // A fresh panel for next time, with the newest clip selected.
          setUses((count) => count + 1);
        }
      }),
    [core],
  );

  // The display may be too small for the panel at its full height.
  useLayoutEffect(() => {
    if (maxHeight !== null) {
      document.documentElement.style.setProperty('--panel-fits', `${maxHeight}px`);
    }
  }, [maxHeight]);

  // Measured after every change, because a hidden window is not told about sizes.
  useLayoutEffect(() => {
    const report = () => {
      const height = frame.current?.offsetHeight ?? 0;
      if (height > 0) core.setPanelHeight(height);
    };
    report();
    if (!frame.current || typeof ResizeObserver === 'undefined') return;
    // Catches what the panel changes by itself, such as showing the full text.
    const observer = new ResizeObserver(report);
    observer.observe(frame.current);
    return () => observer.disconnect();
  }, [core, state, uses, maxHeight]);

  return (
    <div ref={frame} className="panel-frame" data-phase={phase} key={uses}>
      <Panel onClose={() => core.hidePanel()} autoFocus />
    </div>
  );
}
