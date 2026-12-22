import type { ClipPreview } from '../core/types';

export interface Selection {
  readonly id: string | null;
  /** Where the clip was, so the selection stays put when that clip goes away. */
  readonly index: number;
}

export const newest: Selection = { id: null, index: 0 };

/**
 * Finds the selected clip. A selection follows its clip when new ones arrive above it, so
 * Enter never pastes something the user did not choose.
 */
export function resolveSelection(
  clips: readonly ClipPreview[],
  selection: Selection,
): { clip: ClipPreview; index: number } | null {
  const found = clips.findIndex((clip) => clip.id === selection.id);
  const index = found === -1 ? Math.min(selection.index, clips.length - 1) : found;
  const clip = clips[index];
  return clip ? { clip, index } : null;
}
