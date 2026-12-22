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

/** Why the shortcut does not open Chippy. */
export type ShortcutProblem =
  /** Another app has it. */
  | 'in-use'
  /** It types a character on this keyboard, which it would stop. */
  | 'types';

export interface Settings {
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
  /** True once it was typed wrong too often. It no longer works. */
  readonly locked: boolean;
}

export interface Pairing {
  readonly nearby: readonly NearbyLaptop[];
  /** Present while this laptop is offering a code. */
  readonly code: PairingCode | null;
  /** ID of the laptop that was just paired, until the user acknowledges it. */
  readonly completed: string | null;
}

/** What the pairing screens show. */
export interface PairingState {
  readonly platform: Platform;
  readonly thisLaptop: PairedLaptop;
  readonly laptops: readonly (PairedLaptop & { readonly id: string })[];
  readonly pairing: Pairing;
}

export interface PairedLaptop {
  readonly name: string;
  readonly flavour: Flavour;
}

export type UpdateState =
  | { readonly status: 'idle' | 'checking' | 'current' }
  | { readonly status: 'ready'; readonly version: string };

/** What the panel shows. The same as `View` in `src-tauri/src/panel.rs`. */
export interface PanelState {
  readonly platform: Platform;
  readonly thisLaptop: ThisLaptop;
  readonly laptops: readonly Laptop[];
  /** Newest first, at most six. */
  readonly clips: readonly ClipPreview[];
  readonly paused: boolean;
  readonly clipboardBlocked: boolean;
  readonly firewallBlocked: boolean;
  /** Set when a copy was over the size limit, until dismissed or replaced by a newer copy. */
  readonly showTooLarge: boolean;
  /** The keys that open Chippy from anywhere. */
  readonly shortcut: Shortcut;
  readonly shortcutProblem: ShortcutProblem | null;
  readonly update: UpdateState;
  readonly pairing: Pairing;
}

export interface Snapshot extends PanelState {
  readonly version: string;
  readonly settings: Settings;
}

/** What the shell does with the panel's window. */
export type PanelMove =
  /** On screen. `maxHeight` is what fits on this display, in CSS pixels. */
  | { readonly type: 'shown'; readonly maxHeight: number }
  /** On its way out. */
  | { readonly type: 'closing' }
  | { readonly type: 'hidden' };

/**
 * `copied` means the clip is on the clipboard but Chippy could not press the paste keys itself.
 * The installed app never asks for permission yet, because it cannot paste on a Mac.
 */
export type PasteOutcome = 'pasted' | 'copied' | 'copied-needs-permission';

export type JoinResult = 'paired' | 'wrong-code' | 'locked' | 'expired' | 'unreachable';
export type InvitationResult = 'paired' | 'invalid' | 'unreachable';
export type ShortcutResult = 'saved' | 'in-use';
export type SystemSetting = 'clipboard' | 'accessibility' | 'firewall';

/** The part of the core that pairing needs. The installed app has only this so far. */
export interface PairingCore {
  readonly getSnapshot: () => PairingState;
  readonly subscribe: (listener: () => void) => () => void;

  startPairing(): void;
  joinNearby(laptopId: string, code: string): Promise<JoinResult>;
  /**
   * Puts a one-time invitation on the clipboard, marked so that it is never recorded or
   * synced. Fails when there is no invitation on the clipboard afterwards.
   */
  copyInvitation(): Promise<void>;
  acceptInvitation(invitation: string): Promise<InvitationResult>;
}

/** The part of the core that the panel needs. The installed app has this much. */
export interface PanelCore extends PairingCore {
  readonly getSnapshot: () => PanelState;
  /** Called when the shell shows the panel, starts to close it, and has hidden it. */
  onPanelMove(listener: (move: PanelMove) => void): () => void;
  /** Tells the shell how tall the panel's content is, in CSS pixels. */
  setPanelHeight(height: number): void;
  /** Asks the shell to close the panel. It answers with `onPanelMove`. */
  hidePanel(): void;

  readClip(id: string, maxChars: number): Promise<ClipText>;
  /** Fails when the clip could not be put on the clipboard. */
  pasteClip(id: string): Promise<PasteOutcome>;
  copyClip(id: string): Promise<void>;
  removeClip(id: string): void;
  undoRemove(): void;
  setPaused(paused: boolean): void;
  dismissTooLarge(): void;
  stopPairing(): void;
  quit(): void;

  // The installed app leaves these out until it can do them.
  /** Present when adding a laptop has a window of its own, which this then opens. */
  readonly openPairing?: () => void;
  readonly openSettings?: () => void;
  readonly openSystemSettings?: (setting: SystemSetting) => void;
  readonly installUpdate?: () => void;
}

export interface Core extends PanelCore {
  readonly getSnapshot: () => Snapshot;
  openSettings(): void;
  openSystemSettings(setting: SystemSetting): void;
  installUpdate(): void;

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
