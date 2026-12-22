import { parseHexColour, splitLink } from '../core/format';
import type { ClipPreview } from '../core/types';

/** The one-line preview of a clip, drawn according to its kind. */
export function ClipPreviewText({ clip }: { clip: ClipPreview }) {
  const { kind, preview } = clip;

  if (kind === 'secret' || preview === null) {
    return (
      <span className="chip-preview">
        <span aria-hidden="true" className="chip-mask">
          ••••••••••••
        </span>
        <span className="visually-hidden">Hidden, looks like a password or key</span>
      </span>
    );
  }

  if (kind === 'link') {
    const parts = splitLink(preview);
    if (parts) {
      return (
        <span className="chip-preview" dir="ltr">
          <span className="muted">{parts.before}</span>
          <span className="chip-host">{parts.host}</span>
          <span className="muted">{parts.after}</span>
        </span>
      );
    }
  }

  if (kind === 'colour') {
    const colour = parseHexColour(preview);
    if (colour) {
      return (
        <span className="chip-preview chip-preview-colour">
          <span
            className="chip-swatch"
            style={{ backgroundColor: colour }}
            aria-hidden="true"
          />
          <span className="chip-code">{colour}</span>
        </span>
      );
    }
  }

  return (
    <span className={kind === 'code' ? 'chip-preview chip-code' : 'chip-preview'} dir="auto">
      {preview}
    </span>
  );
}
