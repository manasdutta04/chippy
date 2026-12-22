import { useEffect, useRef, useState } from 'react';
import { useCore } from '../core/context';
import { Panel } from './Panel';

const CLOSE_MS = 80;

/** Ties the panel to its window: a fresh panel each time it is shown, and a short exit. */
export function PanelWindow() {
  const core = useCore();
  const [opened, setOpened] = useState(0);
  const [closing, setClosing] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);

  useEffect(() => {
    const stop = core.onPanelShown(() => {
      clearTimeout(timer.current);
      setClosing(false);
      setOpened((count) => count + 1);
    });
    return () => {
      stop();
      clearTimeout(timer.current);
    };
  }, [core]);

  const close = () => {
    setClosing(true);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => core.hidePanel(), CLOSE_MS);
  };

  return (
    <div className="panel-motion" data-closing={closing || undefined} key={opened}>
      <Panel onClose={close} autoFocus />
    </div>
  );
}
