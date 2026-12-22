import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import { usePanelCore, usePanelState } from '../core/context';
import { pasteKeys } from '../core/format';
import { PairingView, type PairingStep } from '../pairing/PairingView';
import { Icon } from '../ui/Icon';
import { ClipList } from './ClipList';
import { Footer, type FooterMessage } from './Footer';
import { FullText } from './FullText';
import { Header } from './Header';
import { readPanelKey } from './keys';
import { currentNotice, type Notice } from './notice';
import { newest, resolveSelection, type Selection } from './selection';
import { Welcome } from './Welcome';
import './panel.css';

const MESSAGE_MS = 5_000;
const SCROLL_STEP = 54;

export interface PanelStart {
  readonly pairing?: PairingStep;
  readonly menuOpen?: boolean;
  readonly previewing?: boolean;
  readonly selectedIndex?: number;
}

interface PanelProps {
  onClose: () => void;
  /** Where to begin. The gallery uses this to show states that normally need input. */
  start?: PanelStart;
  autoFocus?: boolean;
}

function NoticeStrip({ notice }: { notice: Notice }) {
  const { action } = notice;
  return (
    <div className="notice" role="status">
      <p className={notice.problem ? 'problem' : 'muted'}>
        {notice.problem && <Icon name="alert" />}
        <span>{notice.text}</span>
      </p>
      {action && (
        <button type="button" className="action" onClick={action.run}>
          {action.label}
        </button>
      )}
    </div>
  );
}

export function Panel({ onClose, start = {}, autoFocus = false }: PanelProps) {
  const core = usePanelCore();
  const snapshot = usePanelState();
  const { clips, laptops, platform } = snapshot;

  const [pairingStep, setPairingStep] = useState<PairingStep | null>(start.pairing ?? null);
  const [menuOpen, setMenuOpen] = useState(start.menuOpen ?? false);
  const [previewing, setPreviewing] = useState(start.previewing ?? false);
  const [message, setMessage] = useState<FooterMessage | null>(null);
  const [selection, setSelection] = useState<Selection>(() => {
    const index = start.selectedIndex ?? 0;
    return { id: clips[index]?.id ?? null, index };
  });

  const rootRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const fullTextRef = useRef<HTMLDivElement>(null);

  const selected = resolveSelection(clips, selection);
  const notice = currentNotice(snapshot, core);
  const showPairing = pairingStep !== null || snapshot.pairing.completed !== null;
  const showWelcome = laptops.length === 0 && clips.length === 0;
  const showClips = !showPairing && clips.length > 0;

  useEffect(() => {
    if (!autoFocus || showPairing || showWelcome) return;
    (listRef.current ?? rootRef.current)?.focus({ preventScroll: true });
  }, [autoFocus, showPairing, showWelcome, showClips]);

  useEffect(() => {
    if (!message) return;
    const timer = setTimeout(() => setMessage(null), MESSAGE_MS);
    return () => clearTimeout(timer);
  }, [message]);

  // Letting go of Space in another window never reaches us, so losing focus also ends a preview.
  useEffect(() => {
    if (!autoFocus) return;
    const stop = () => setPreviewing(false);
    window.addEventListener('blur', stop);
    return () => window.removeEventListener('blur', stop);
  }, [autoFocus]);

  const select = (id: string) =>
    setSelection({ id, index: clips.findIndex((clip) => clip.id === id) });

  const failed = () => setMessage({ text: 'Couldn’t copy that. Try again.' });

  const paste = async (id: string) => {
    const outcome = await core.pasteClip(id).catch(() => null);
    if (outcome === null) {
      failed();
      return;
    }
    if (outcome === 'pasted') {
      onClose();
      return;
    }
    const text = `Copied. Press ${pasteKeys(platform)} to paste.`;
    const { openSystemSettings } = core;
    if (outcome === 'copied' || !openSystemSettings) {
      setMessage({ text });
      return;
    }
    const run = () => openSystemSettings('accessibility');
    setMessage({ text, action: { label: 'Let Chippy paste', run } });
  };

  const copy = (id: string) =>
    core.copyClip(id).then(() => setMessage({ text: 'Copied.' }), failed);

  const remove = (id: string, index: number) => {
    const undo = () => {
      core.undoRemove();
      setSelection({ id, index });
      setMessage(null);
      listRef.current?.focus({ preventScroll: true });
    };
    setSelection({ id: clips[index + 1]?.id ?? null, index });
    core.removeClip(id);
    setMessage({ text: 'Removed.', action: { label: 'Undo', run: undo } });
  };

  const openPairing = () => {
    if (core.openPairing) {
      core.openPairing();
      return;
    }
    core.startPairing();
    setPairingStep({ name: 'start' });
  };

  const closePairing = () => {
    core.stopPairing();
    setPairingStep(null);
    setSelection(newest);
  };

  const onKeyDown = (event: KeyboardEvent) => {
    const key = readPanelKey(event.nativeEvent);
    if (!key) return;

    if (key.type === 'close') {
      event.preventDefault();
      if (previewing) setPreviewing(false);
      else if (showPairing) closePairing();
      else onClose();
      return;
    }
    if (showPairing) return;

    // A focused button keeps its own Enter and Space.
    const onButton = event.target instanceof Element && event.target.closest('button') !== null;
    if (onButton && (key.type === 'paste-selected' || key.type === 'preview')) return;

    event.preventDefault();
    switch (key.type) {
      case 'move': {
        if (previewing) {
          fullTextRef.current?.scrollBy({ top: key.by * SCROLL_STEP });
          return;
        }
        const next = clips[(selected?.index ?? 0) + key.by];
        if (next) select(next.id);
        return;
      }
      case 'paste-index': {
        const clip = clips[key.index];
        if (clip) void paste(clip.id);
        return;
      }
      case 'toggle-pause':
        if (laptops.length > 0) core.setPaused(!snapshot.paused);
        return;
      case 'undo':
        if (message?.action?.label === 'Undo') message.action.run();
        return;
    }

    if (!selected) return;
    const { clip, index } = selected;
    switch (key.type) {
      case 'paste-selected':
        void paste(clip.id);
        return;
      case 'copy':
        void copy(clip.id);
        return;
      case 'preview':
        setPreviewing(true);
        return;
      case 'remove':
        remove(clip.id, index);
    }
  };

  const onKeyUp = (event: KeyboardEvent) => {
    if (event.key === ' ') setPreviewing(false);
  };

  if (showPairing) {
    return (
      <div className="panel" data-platform={platform} onKeyDown={onKeyDown}>
        <PairingView
          step={pairingStep ?? { name: 'start' }}
          onStep={setPairingStep}
          onClose={closePairing}
          autoFocus={autoFocus}
        />
      </div>
    );
  }

  return (
    <div
      ref={rootRef}
      className="panel"
      data-platform={platform}
      data-previewing={previewing || undefined}
      tabIndex={-1}
      onKeyDown={onKeyDown}
      onKeyUp={onKeyUp}
    >
      <Header
        snapshot={snapshot}
        offlineExplained={notice?.id === 'offline'}
        menuOpen={menuOpen}
        onMenuOpenChange={setMenuOpen}
        onAddLaptop={openPairing}
      />
      {notice && <NoticeStrip key={notice.id} notice={notice} />}

      {showWelcome && (
        <Welcome snapshot={snapshot} autoFocus={autoFocus} onAddLaptop={openPairing} />
      )}
      {!showWelcome && !showClips && (
        <main className="empty">
          <p>
            <span>Copy something on either laptop.</span> <span>It will show up here.</span>
          </p>
        </main>
      )}
      {showClips && (
        <main className="panel-body">
          <ClipList
            clips={clips}
            selectedId={selected?.clip.id ?? null}
            listRef={listRef}
            onSelect={select}
            onPaste={(id) => void paste(id)}
          />
          {previewing && selected && (
            <FullText key={selected.clip.id} clip={selected.clip} scrollRef={fullTextRef} />
          )}
        </main>
      )}

      {(showClips || message) && (
        <Footer
          platform={platform}
          message={message}
          onPaste={() => selected && void paste(selected.clip.id)}
          onCopy={() => selected && void copy(selected.clip.id)}
          onPreviewChange={setPreviewing}
          onRemove={() => selected && remove(selected.clip.id, selected.index)}
        />
      )}
    </div>
  );
}
