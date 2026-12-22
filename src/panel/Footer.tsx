import type { Platform } from '../core/types';

export interface FooterMessage {
  readonly text: string;
  readonly action?: { readonly label: string; readonly run: () => void };
}

interface FooterProps {
  platform: Platform;
  message: FooterMessage | null;
  onPaste: () => void;
  onCopy: () => void;
  onPreviewChange: (previewing: boolean) => void;
  onRemove: () => void;
}

/**
 * Key hints that also work as buttons, so everything the keyboard does is reachable with a
 * mouse. Short messages take their place, which keeps the rows from moving.
 */
export function Footer(props: FooterProps) {
  const { platform, message, onPaste, onCopy, onPreviewChange, onRemove } = props;
  const mac = platform === 'macos';

  if (message) {
    return (
      <footer className="panel-footer footer-message">
        <span role="status">{message.text}</span>
        {message.action && (
          <button type="button" className="footer-action" onClick={message.action.run}>
            {message.action.label}
          </button>
        )}
      </footer>
    );
  }

  return (
    // Clicking a hint must not take the keyboard away from the list.
    <footer className="panel-footer hints" onMouseDown={(event) => event.preventDefault()}>
      <button type="button" className="hint" tabIndex={-1} onClick={onPaste}>
        <kbd>{mac ? 'Return' : 'Enter'}</kbd> paste
      </button>
      <button type="button" className="hint" tabIndex={-1} onClick={onCopy}>
        <kbd>C</kbd> copy
      </button>
      <button
        type="button"
        className="hint"
        tabIndex={-1}
        onPointerDown={() => onPreviewChange(true)}
        onPointerUp={() => onPreviewChange(false)}
        onPointerLeave={() => onPreviewChange(false)}
        onPointerCancel={() => onPreviewChange(false)}
      >
        <kbd>Space</kbd> read
      </button>
      <button type="button" className="hint" tabIndex={-1} onClick={onRemove}>
        <kbd>{mac ? 'Delete' : 'Del'}</kbd> remove
      </button>
    </footer>
  );
}
