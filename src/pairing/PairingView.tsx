import { useState, type SubmitEvent, type ReactNode } from 'react';
import { useCountdownNow } from '../core/clock';
import { usePairingCore, usePairingState } from '../core/context';
import { flavourNames, formatCountdown, formatShortcut, thisLaptopLabel } from '../core/format';
import { CODE_LENGTH, CODE_SPLIT } from '../core/pairing-code';
import type { JoinResult, NearbyLaptop, PairedLaptop, PairingCode } from '../core/types';
import { FlavourBar } from '../ui/FlavourBar';
import { Icon } from '../ui/Icon';
import { CodeInput } from './CodeInput';
import './pairing.css';

export type PairingStep =
  | {
      readonly name: 'start';
      /** Begins as if looking for laptops had already taken a while. Used by the gallery. */
      readonly isSlow?: boolean;
    }
  | {
      readonly name: 'enter-code';
      readonly laptop: NearbyLaptop;
      /** Begins with a failed try already on screen. Used by the gallery. */
      readonly failed?: Exclude<JoinResult, 'paired'>;
    }
  | { readonly name: 'invitation' };

interface PairingViewProps {
  step: PairingStep;
  onStep: (step: PairingStep) => void;
  onClose: () => void;
  autoFocus: boolean;
}

export function PairingView({ step, onStep, onClose, autoFocus }: PairingViewProps) {
  const { laptops, pairing } = usePairingState();
  const paired = laptops.find(({ id }) => id === pairing.completed);

  if (paired) return <Paired laptop={paired} autoFocus={autoFocus} onDone={onClose} />;

  const backToStart = () => onStep({ name: 'start' });
  switch (step.name) {
    case 'start':
      return <Start isSlow={step.isSlow ?? false} autoFocus={autoFocus} onStep={onStep} />;
    case 'enter-code':
      return (
        <EnterCode
          laptop={step.laptop}
          failed={step.failed ?? null}
          autoFocus={autoFocus}
          onBack={backToStart}
        />
      );
    case 'invitation':
      return <Invitation autoFocus={autoFocus} onBack={backToStart} />;
  }
}

interface ScreenProps {
  title: string;
  autoFocus: boolean;
  /** Null when the window's own title bar does the job of the header. */
  onBack: (() => void) | null;
  children: ReactNode;
}

function Screen({ title, autoFocus, onBack, children }: ScreenProps) {
  if (!onBack) {
    return (
      <main className="pairing pairing-untitled">
        <h1 className="visually-hidden">{title}</h1>
        {children}
      </main>
    );
  }
  return (
    <>
      <header className="pairing-header">
        <button
          type="button"
          className="icon-button"
          aria-label="Back"
          autoFocus={autoFocus}
          onClick={onBack}
        >
          <Icon name="back" />
        </button>
        <h1>{title}</h1>
      </header>
      <main className="pairing">{children}</main>
    </>
  );
}

function CodeOffer({ code }: { code: PairingCode }) {
  const core = usePairingCore();
  const { thisLaptop } = usePairingState();
  const left = code.expiresAt - useCountdownNow();

  if (code.locked || left <= 0) {
    return (
      <div className="code-offer" role="status">
        <p>
          {code.locked
            ? 'This code was typed wrong three times, so it has stopped working.'
            : 'This code has expired.'}
        </p>
        <button type="button" className="action" onClick={() => core.startPairing()}>
          Get a new code
        </button>
      </div>
    );
  }

  const { text } = code;
  return (
    <div className="code-offer">
      <p>
        On your other laptop, choose <strong>{thisLaptop.name}</strong> and type this code.
      </p>
      <p className="code" aria-label={`Code: ${text.split('').join(' ')}`}>
        <span>{text.slice(0, CODE_SPLIT)}</span>
        <span>{text.slice(CODE_SPLIT)}</span>
      </p>
      <p className="meta">Works for {formatCountdown(left)}</p>
    </div>
  );
}

interface StartProps {
  isSlow: boolean;
  autoFocus: boolean;
  onStep: (step: PairingStep) => void;
}

/** How long to look before saying what may be in the way. */
const HELP_AFTER_MS = 10_000;

/** Why the other laptop may not be found, once looking has taken a while. */
function NothingFound({ startSlow }: { startSlow: boolean }) {
  const core = usePairingCore();
  const { platform } = usePairingState();
  const [since] = useState(() => Date.now());
  const isSlow = useCountdownNow() - since >= HELP_AFTER_MS || startSlow;
  const { openSystemSettings } = core;

  if (!isSlow) {
    return (
      <p className="muted">
        Nothing found on this network yet. On the other laptop, open Chippy and choose “Add a
        laptop”.
      </p>
    );
  }
  return (
    <div className="nearby-help" role="status">
      <p className="muted">
        Still nothing. Both laptops need “Add a laptop” open and the same Wi-Fi.{' '}
        {platform === 'macos'
          ? 'This Mac must allow Chippy to find devices on the local network.'
          : 'A firewall must let Chippy through.'}
      </p>
      {openSystemSettings && (
        <button
          type="button"
          className="action action-quiet"
          onClick={() => openSystemSettings('firewall')}
        >
          {platform === 'macos' ? 'Open Privacy & Security' : 'Open firewall settings'}
        </button>
      )}
    </div>
  );
}

function Start({ isSlow, autoFocus, onStep }: StartProps) {
  const { pairing } = usePairingState();
  return (
    <Screen title="Add a laptop" autoFocus={autoFocus} onBack={null}>
      {pairing.code && <CodeOffer code={pairing.code} />}

      <section className="nearby">
        <h2>Or type the code from</h2>
        {pairing.nearby.length === 0 ? (
          <NothingFound startSlow={isSlow} />
        ) : (
          <ul>
            {pairing.nearby.map((laptop) => (
              <li key={laptop.id}>
                <button
                  type="button"
                  className="nearby-laptop"
                  onClick={() => onStep({ name: 'enter-code', laptop })}
                >
                  {laptop.name}
                  <Icon name="forward" />
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>

      <button
        type="button"
        className="action action-quiet pairing-other"
        onClick={() => onStep({ name: 'invitation' })}
      >
        Laptops on different networks
      </button>
    </Screen>
  );
}

function joinProblem(result: Exclude<JoinResult, 'paired'>, name: string): string {
  switch (result) {
    case 'wrong-code':
      return 'That code didn’t match. Check the other laptop and try again.';
    case 'locked':
      return `Too many tries. Get a new code on ${name}, then start again.`;
    case 'expired':
      return `That code has expired. Get a new one on ${name}.`;
    case 'unreachable':
      return `Can’t reach ${name}. Check that both laptops are on the same network.`;
  }
}

interface EnterCodeProps {
  laptop: NearbyLaptop;
  failed: Exclude<JoinResult, 'paired'> | null;
  autoFocus: boolean;
  onBack: () => void;
}

function EnterCode({ laptop, failed, autoFocus, onBack }: EnterCodeProps) {
  const core = usePairingCore();
  const [code, setCode] = useState('');
  const [checking, setChecking] = useState(false);
  const [problem, setProblem] = useState(failed);
  const locked = problem === 'locked';

  const change = async (next: string) => {
    setCode(next);
    if (next.length > 0) setProblem(null);
    if (next.length < CODE_LENGTH) return;
    setChecking(true);
    const result = await core.joinNearby(laptop.id, next);
    setChecking(false);
    if (result === 'paired') return;
    setProblem(result);
    setCode('');
  };

  return (
    <Screen title={laptop.name} autoFocus={false} onBack={onBack}>
      <p>Type the code shown on {laptop.name}.</p>
      <CodeInput
        value={code}
        label={`Code shown on ${laptop.name}`}
        invalid={problem !== null}
        disabled={checking || locked}
        autoFocus={autoFocus}
        onChange={(next) => void change(next)}
      />
      <div className="pairing-result" role="status">
        {checking && <p className="muted">Checking</p>}
        {problem && (
          <p className="problem">
            <Icon name="alert" />
            <span>{joinProblem(problem, laptop.name)}</span>
          </p>
        )}
      </div>
    </Screen>
  );
}

const copyLabels = {
  ready: 'Copy invitation',
  copying: 'Copying',
  copied: 'Invitation copied',
  failed: 'Copy invitation',
} as const;

function Invitation({ autoFocus, onBack }: { autoFocus: boolean; onBack: () => void }) {
  const core = usePairingCore();
  const [copy, setCopy] = useState<'ready' | 'copying' | 'copied' | 'failed'>('ready');
  const [text, setText] = useState('');
  const [connecting, setConnecting] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const copyInvitation = () => {
    setCopy('copying');
    core.copyInvitation().then(
      () => setCopy('copied'),
      () => setCopy('failed'),
    );
  };

  const accept = async (event: SubmitEvent) => {
    event.preventDefault();
    setProblem(null);
    setConnecting(true);
    const result = await core.acceptInvitation(text.trim());
    setConnecting(false);
    if (result === 'invalid') {
      setProblem('That invitation didn’t work. Copy a new one on the other laptop.');
    } else if (result === 'unreachable') {
      setProblem('Can’t reach the other laptop. Check that it’s awake and online.');
    }
  };

  return (
    <Screen title="Different networks" autoFocus={autoFocus} onBack={onBack}>
      <section className="invitation">
        <h2>From this laptop</h2>
        <p className="muted">
          Copy an invitation and send it to your other laptop. It works once, for 10 minutes.
          Anyone who has it can pair, so keep it private.
        </p>
        <button
          type="button"
          className="action"
          disabled={copy === 'copying'}
          onClick={copyInvitation}
        >
          {copyLabels[copy]}
        </button>
        <div role="status">
          {copy === 'failed' && (
            <p className="problem">
              <Icon name="alert" />
              <span>Couldn’t copy an invitation. Try again.</span>
            </p>
          )}
        </div>
      </section>

      <form className="invitation" onSubmit={(event) => void accept(event)}>
        <h2>
          <label htmlFor="invitation">From the other laptop</label>
        </h2>
        <div className="invitation-row">
          <input
            id="invitation"
            className="field"
            placeholder="Paste the invitation"
            autoComplete="off"
            spellCheck={false}
            value={text}
            onChange={(event) => setText(event.currentTarget.value)}
          />
          <button
            type="submit"
            className="action"
            disabled={connecting || text.trim().length === 0}
          >
            {connecting ? 'Connecting' : 'Connect'}
          </button>
        </div>
        <div role="status">
          {problem && (
            <p className="problem">
              <Icon name="alert" />
              <span>{problem}</span>
            </p>
          )}
        </div>
      </form>
    </Screen>
  );
}

interface PairedProps {
  laptop: PairedLaptop;
  autoFocus: boolean;
  onDone: () => void;
}

/** Both screens show this. It is also where people learn what the colours mean. */
function Paired({ laptop, autoFocus, onDone }: PairedProps) {
  const { platform, thisLaptop, opensWith, startsAtLogin } = usePairingState();
  return (
    <main className="pairing paired">
      <h1>Paired with {laptop.name}</h1>
      <p className="muted">
        Copy something on either laptop. Its colour shows where it came from.
      </p>
      <ul className="laptop-pair">
        <li>
          <FlavourBar flavour={thisLaptop.flavour} />
          <span>{thisLaptopLabel(platform)}</span>
          <span className="muted">{flavourNames[thisLaptop.flavour]}</span>
        </li>
        <li>
          <FlavourBar flavour={laptop.flavour} />
          <span>{laptop.name}</span>
          <span className="muted">{flavourNames[laptop.flavour]}</span>
        </li>
      </ul>
      <p className="muted paired-next">
        {opensWith
          ? `Press ${formatShortcut(opensWith, platform)} to see what you copied.`
          : `Click Chippy’s icon in the ${platform === 'macos' ? 'menu bar' : 'taskbar'} to see what you copied.`}
        {startsAtLogin && ' Chippy starts when you log in. You can change that in Settings.'}
      </p>
      <button
        type="button"
        className="action action-primary"
        autoFocus={autoFocus}
        onClick={onDone}
      >
        Done
      </button>
    </main>
  );
}
