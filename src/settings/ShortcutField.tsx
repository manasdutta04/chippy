import { useState, type KeyboardEvent } from 'react';
import { useSettingsCore, useSettingsState } from '../core/context';
import { formatShortcut } from '../core/format';
import type { Shortcut } from '../core/types';
import { readShortcut } from './shortcut';

type Problem =
  | { readonly kind: 'unusable' }
  | { readonly kind: 'in-use' | 'types'; readonly shortcut: Shortcut };

export function ShortcutField() {
  const core = useSettingsCore();
  const { platform, shortcut: current, shortcutProblem } = useSettingsState();
  const [recording, setRecording] = useState(false);
  const [tried, setTried] = useState<Problem | null>(null);
  // What is wrong with the keys just tried, or else with the ones in use.
  const problem: Problem | null =
    tried ??
    (shortcutProblem && !recording ? { kind: shortcutProblem, shortcut: current } : null);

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
      setTried({ kind: 'unusable' });
      return;
    }
    const { shortcut } = reading;
    const result = await core.setShortcut(shortcut);
    setRecording(false);
    setTried(
      result === 'saved'
        ? null
        : ({ kind: result, ...(result !== 'unusable' && { shortcut }) } as Problem),
    );
  };

  const modifiers = platform === 'macos' ? 'Control, Option or Command' : 'Ctrl or Alt';
  return (
    <span className="shortcut">
      <button
        type="button"
        className="action"
        aria-label={`Shortcut: ${formatShortcut(current, platform)}. Press to change.`}
        data-recording={recording || undefined}
        onClick={() => {
          setTried(null);
          setRecording(true);
        }}
        onBlur={() => setRecording(false)}
        onKeyDown={(event) => void onKeyDown(event)}
      >
        {recording ? 'Press the new shortcut' : formatShortcut(current, platform)}
      </button>
      <span className="meta shortcut-problem" role="status">
        {problem?.kind === 'unusable' && `Use ${modifiers} with a letter or number.`}
        {problem?.kind === 'in-use' &&
          `Another app uses ${formatShortcut(problem.shortcut, platform)}. Choose a different one.`}
        {problem?.kind === 'types' &&
          `${formatShortcut(problem.shortcut, platform)} types a character on this keyboard. Choose a different one.`}
      </span>
    </span>
  );
}
