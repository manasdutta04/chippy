import { CODE_LENGTH, CODE_SPLIT, cleanCode } from '../core/pairing-code';

interface CodeInputProps {
  value: string;
  label: string;
  invalid: boolean;
  disabled: boolean;
  autoFocus: boolean;
  onChange: (value: string) => void;
}

/**
 * One real input under drawn characters, so paste, screen readers and undo behave as they
 * do in any text field.
 */
export function CodeInput({
  value,
  label,
  invalid,
  disabled,
  autoFocus,
  onChange,
}: CodeInputProps) {
  return (
    <div className="code-input" data-invalid={invalid || undefined}>
      <input
        aria-label={label}
        aria-invalid={invalid}
        autoCapitalize="characters"
        autoComplete="off"
        spellCheck={false}
        value={value}
        readOnly={disabled}
        autoFocus={autoFocus}
        onChange={(event) => onChange(cleanCode(event.currentTarget.value))}
      />
      {Array.from({ length: CODE_LENGTH }, (_, index) => (
        <span
          key={index}
          className="code-character"
          data-group-start={index === CODE_SPLIT || undefined}
          data-next={index === value.length || undefined}
          aria-hidden="true"
        >
          {value[index]}
        </span>
      ))}
    </div>
  );
}
