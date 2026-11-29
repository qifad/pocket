/** `label` is for screen readers; pass `text` to also show a caption next to the track. */
export function Switch({ checked, onChange, label, text, disabled }: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label?: string;
  text?: string;
  disabled?: boolean;
}) {
  return (
    <button className={`switch ${checked ? "on" : ""}`} role="switch" aria-checked={checked} aria-label={label ?? text} disabled={disabled}
      onClick={() => onChange(!checked)}>
      <span className="track" />
      {text && <span>{text}</span>}
    </button>
  );
}
