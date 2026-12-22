import { useState, type KeyboardEvent } from 'react';
import { useCore, useSnapshot } from '../core/context';
import { formatShortcut } from '../core/format';
import type { Shortcut } from '../core/types';
import { readShortcut } from './shortcut';

type Problem = { readonly kind: 'unusable' } | { readonly kind: 'in-use'; shortcut: Shortcut };

export function ShortcutField() {
  const core = useCore();
  const { platform, settings } = useSnapshot();
  const [recording, setRecording] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);

  const onKeyDown = async (event: KeyboardEvent) => {
    if (!recording || event.key === 'Tab') return;
    event.preventDefault();
    if (event.key === 'Escape') {
      setRecording(false);
      return;
    }
    const reading = readShortcut(event.nativeEvent);
    if (reading.status === 'incomplete') return;
    if (reading.status === 'unusable') {
      setProblem({ kind: 'unusable' });
      return;
    }
    const { shortcut } = reading;
    const result = await core.setShortcut(shortcut);
    setRecording(false);
    setProblem(result === 'in-use' ? { kind: 'in-use', shortcut } : null);
  };

  const modifiers = platform === 'macos' ? 'Control, Option or Command' : 'Ctrl or Alt';
  return (
    <span className="shortcut">
      <button
        type="button"
        className="action"
        aria-label={`Shortcut: ${formatShortcut(settings.shortcut, platform)}. Press to change.`}
        data-recording={recording || undefined}
        onClick={() => {
          setProblem(null);
          setRecording(true);
        }}
        onBlur={() => setRecording(false)}
        onKeyDown={(event) => void onKeyDown(event)}
      >
        {recording ? 'Press the new shortcut' : formatShortcut(settings.shortcut, platform)}
      </button>
      <span className="meta shortcut-problem" role="status">
        {problem?.kind === 'unusable' && `Use ${modifiers} with a letter or number.`}
        {problem?.kind === 'in-use' &&
          `Another app uses ${formatShortcut(problem.shortcut, platform)}. Choose a different one.`}
      </span>
    </span>
  );
}
