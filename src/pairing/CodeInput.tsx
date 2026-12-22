const LENGTH = 6;

interface CodeInputProps {
  value: string;
  label: string;
  invalid: boolean;
  disabled: boolean;
  autoFocus: boolean;
  onChange: (value: string) => void;
}

/**
 * One real input under six drawn digits, so paste, screen readers and undo behave as they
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
        inputMode="numeric"
        autoComplete="off"
        spellCheck={false}
        value={value}
        readOnly={disabled}
        autoFocus={autoFocus}
        onChange={(event) =>
          onChange(event.currentTarget.value.replace(/\D/g, '').slice(0, LENGTH))
        }
      />
      {Array.from({ length: LENGTH }, (_, index) => (
        <span
          key={index}
          className="code-digit"
          data-next={index === value.length || undefined}
          aria-hidden="true"
        >
          {value[index]}
        </span>
      ))}
    </div>
  );
}
