import { useEffect, useState } from 'react';
import { usePairingState } from '../core/context';
import { PairingView, type PairingStep } from './PairingView';

interface PairingWindowProps {
  onClose: () => void;
  start?: PairingStep;
  autoFocus?: boolean;
}

/** The pairing screens in a window of their own. The window's title says "Add a laptop". */
export function PairingWindow({
  onClose,
  start = { name: 'start' },
  autoFocus = false,
}: PairingWindowProps) {
  const { platform } = usePairingState();
  const [step, setStep] = useState(start);

  // On the whole window, because nothing has the focus when it opens.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.isComposing) return;
      event.preventDefault();
      onClose();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [onClose]);

  return (
    <div className="pairing-window" data-platform={platform}>
      <PairingView
        step={step}
        onStep={setStep}
        onClose={onClose}
        autoFocus={autoFocus}
        ownWindow
      />
    </div>
  );
}
