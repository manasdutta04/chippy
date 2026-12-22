/**
 * The contract between the UI and the Rust core.
 *
 * The UI only ever holds previews and IDs. Full clip text is requested on demand
 * through `Core.readClip` and dropped as soon as the preview closes.
 */

export type Platform = 'macos' | 'windows';

export const FLAVOURS = ['sea-salt', 'paprika', 'vinegar', 'mustard'] as const;
export type Flavour = (typeof FLAVOURS)[number];

export type ClipKind = 'text' | 'link' | 'code' | 'colour' | 'secret';

export interface ClipOrigin {
  readonly name: string;
  readonly flavour: Flavour;
  readonly isThisLaptop: boolean;
}

export interface ClipPreview {
  readonly id: string;
  readonly kind: ClipKind;
  /** One line, whitespace collapsed by the core. Null for secrets: the core never sends them unasked. */
  readonly preview: string | null;
  readonly origin: ClipOrigin;
  /** Epoch milliseconds on this laptop's clock, worked out by the core from the clip's age. */
  readonly copiedAt: number;
  /** True when the clip was over the size limit and stayed on this laptop. */
  readonly tooLarge: boolean;
}

export interface ClipText {
  readonly text: string;
  /** Length of the whole clip, which can be more than `text` holds. */
  readonly totalChars: number;
}

export type Connection = 'connected' | 'connecting' | 'offline';

export interface Laptop {
  readonly id: string;
  readonly name: string;
  readonly flavour: Flavour;
  readonly connection: Connection;
}

export interface ThisLaptop {
  readonly name: string;
  readonly flavour: Flavour;
}

export type Modifier = 'ctrl' | 'alt' | 'shift' | 'meta';

export interface Shortcut {
  readonly modifiers: readonly Modifier[];
  /** A `KeyboardEvent.code` value, such as `KeyV`. */
  readonly code: string;
}

export type ThemePreference = 'system' | 'light' | 'dark';

export interface ExcludedApp {
  readonly id: string;
  readonly name: string;
}

export interface Settings {
  readonly shortcut: Shortcut;
  readonly startAtLogin: boolean;
  readonly theme: ThemePreference;
  readonly excludedApps: readonly ExcludedApp[];
}

export interface NearbyLaptop {
  readonly id: string;
  readonly name: string;
}

export interface PairingCode {
  /** Seven letters and digits, as described in `pairing-code.ts`. */
  readonly text: string;
  readonly expiresAt: number;
}

export interface Pairing {
  readonly nearby: readonly NearbyLaptop[];
  /** Present while this laptop is offering a code. */
  readonly code: PairingCode | null;
  /** ID of the laptop that was just paired, until the user acknowledges it. */
  readonly completed: string | null;
}

export type UpdateState =
  | { readonly status: 'idle' | 'checking' | 'current' }
  | { readonly status: 'ready'; readonly version: string };

export interface Snapshot {
  readonly platform: Platform;
  readonly version: string;
  readonly thisLaptop: ThisLaptop;
  readonly laptops: readonly Laptop[];
  /** Newest first, at most six. */
  readonly clips: readonly ClipPreview[];
  readonly paused: boolean;
  readonly clipboardBlocked: boolean;
  readonly firewallBlocked: boolean;
  /** Set when a copy was over the size limit, until dismissed or replaced by a newer copy. */
  readonly showTooLarge: boolean;
  readonly update: UpdateState;
  readonly pairing: Pairing;
  readonly settings: Settings;
}

/** `copied` means the clip is on the clipboard but Chippy could not press the paste keys itself. */
export type PasteOutcome = 'pasted' | 'copied' | 'copied-needs-permission';

export type JoinResult = 'paired' | 'wrong-code' | 'locked' | 'expired' | 'unreachable';
export type InvitationResult = 'paired' | 'invalid' | 'unreachable';
export type ShortcutResult = 'saved' | 'in-use';
export type SystemSetting = 'clipboard' | 'accessibility' | 'firewall';

export interface Core {
  readonly getSnapshot: () => Snapshot;
  readonly subscribe: (listener: () => void) => () => void;
  /** Called each time the shell shows the panel. */
  onPanelShown(listener: () => void): () => void;

  readClip(id: string, maxChars: number): Promise<ClipText>;
  pasteClip(id: string): Promise<PasteOutcome>;
  copyClip(id: string): Promise<void>;
  removeClip(id: string): void;
  undoRemove(): void;
  setPaused(paused: boolean): void;
  dismissTooLarge(): void;

  hidePanel(): void;
  openSettings(): void;
  openSystemSettings(setting: SystemSetting): void;
  installUpdate(): void;
  quit(): void;

  startPairing(): void;
  stopPairing(): void;
  joinNearby(laptopId: string, code: string): Promise<JoinResult>;
  /** Puts a one-time invitation on the clipboard, marked so that it is never recorded or synced. */
  copyInvitation(): Promise<void>;
  acceptInvitation(invitation: string): Promise<InvitationResult>;

  renameLaptop(laptopId: string | null, name: string): void;
  setFlavour(laptopId: string | null, flavour: Flavour): void;
  removeLaptop(laptopId: string): void;
  setShortcut(shortcut: Shortcut): Promise<ShortcutResult>;
  chooseExcludedApp(): Promise<void>;
  removeExcludedApp(appId: string): void;
  clearHistory(): void;
  setStartAtLogin(enabled: boolean): void;
  setTheme(theme: ThemePreference): void;
  checkForUpdates(): void;
  copyDiagnostics(): Promise<void>;
}
