import { type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { parseNumber, plain } from "../format";
import { Icon, type IconName } from "./icons";

export function Button(props: {
  icon?: IconName;
  label: string;
  /** The accessible name, when the label is too short to say what the button does. */
  name?: string;
  /** Show only the icon; the label is the accessible name and tooltip. */
  bare?: boolean;
  keys?: string;
  onClick: () => void;
  disabled?: boolean;
  primary?: boolean;
  /** Reserve the width of this other label, or these, so that a button that changes its text does not move its neighbours. */
  alternative?: string | string[];
}) {
  const { icon, label, bare, keys, primary, alternative = [] } = props;
  return (
    <button
      type="button"
      className={`button${bare ? " bare" : ""}${primary ? " primary" : ""}`}
      disabled={props.disabled}
      onClick={props.onClick}
      aria-label={props.name ?? (bare ? label : undefined)}
      title={keys || bare ? `${label}${keys ? ` (${keys})` : ""}` : undefined}
      aria-keyshortcuts={keys?.replace("Ctrl", "Control").replaceAll(" ", "")}
    >
      {icon && <Icon name={icon} />}
      {!bare && (
        <span className="text">
          {label}
          {[alternative].flat().map((a) => <span key={a} className="ghost" aria-hidden="true">{a}</span>)}
        </span>
      )}
    </button>
  );
}

export interface MenuItem {
  label: string;
  /** Shown at the right, e.g. a shortcut or a date. */
  detail?: string;
  onSelect?: () => void;
  /** A link instead of a command. */
  href?: string;
  /** A second line. */
  about?: string;
  disabled?: boolean;
  checked?: boolean;
  /** Drawn before a layer's name, as in the picture. */
  sample?: ReactNode;
}
export interface MenuGroup {
  heading?: string;
  items: MenuItem[];
}

/** A button that opens a list of commands. Arrow keys move, Escape closes. */
export function Menu(props: {
  label: string;
  icon?: IconName;
  bare?: boolean;
  className?: string;
  groups: MenuGroup[];
  align?: "left" | "right";
  /** Keep the menu open after a choice, for check marks. */
  stay?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [place, setPlace] = useState<{ left: number; top: number; maxHeight: number } | null>(null);
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const id = useId();
  /** Where the keyboard was: on this button, or, after a click, still on the signal. */
  const before = useRef<HTMLElement | null>(null);

  const close = (focus = true) => {
    setOpen(false);
    setPlace(null);
    if (focus) before.current?.focus({ preventScroll: true });
  };

  useLayoutEffect(() => {
    if (!open || !list.current || !button.current) return;
    const b = button.current.getBoundingClientRect();
    const m = list.current.getBoundingClientRect();
    const gap = 4;
    const left = props.align === "right" ? b.right - m.width : b.left;
    const below = innerHeight - b.bottom - 2 * gap;
    const above = b.top - 2 * gap;
    const up = m.height > below && above > below;
    const maxHeight = Math.max(80, up ? above : below);
    setPlace({
      left: Math.max(gap, Math.min(left, innerWidth - m.width - gap)),
      top: up ? Math.max(gap, b.top - gap - Math.min(m.height, maxHeight)) : b.bottom + gap,
      maxHeight,
    });
  }, [open, props.align]);

  // Until it has its place the list is hidden, and hidden elements cannot take the focus.
  const placed = place !== null;
  useLayoutEffect(() => {
    if (placed) list.current?.querySelector<HTMLElement>("button:not(:disabled), a")?.focus({ preventScroll: true });
  }, [placed]);

  useEffect(() => {
    if (!open) return;
    const outside = (e: Event) => {
      if (!list.current?.contains(e.target as Node) && !button.current?.contains(e.target as Node)) close(false);
    };
    const away = () => close(false);
    addEventListener("pointerdown", outside, true);
    addEventListener("resize", away);
    return () => {
      removeEventListener("pointerdown", outside, true);
      removeEventListener("resize", away);
    };
  }, [open]);

  const onKeyDown = (e: React.KeyboardEvent) => {
    const items = [...list.current!.querySelectorAll<HTMLElement>("button:not(:disabled), a")];
    const i = items.indexOf(document.activeElement as HTMLElement);
    const go = { ArrowDown: i + 1, ArrowUp: i - 1 + items.length, Home: 0, End: items.length - 1 }[e.key];
    if (go !== undefined) items[go % items.length]?.focus();
    else if (e.key === "Escape") close();
    else if (e.key === "Tab") return close(false);
    else return e.stopPropagation();
    e.preventDefault();
    e.stopPropagation();
  };

  return (
    <>
      <button
        ref={button}
        type="button"
        className={`button menu-button${props.bare ? " bare" : ""} ${props.className ?? ""}`}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        aria-label={props.bare ? props.label : undefined}
        title={props.bare ? props.label : undefined}
        onClick={() => {
          if (open) return close();
          before.current = document.activeElement as HTMLElement | null;
          setOpen(true);
        }}
      >
        {props.icon && <Icon name={props.icon} />}
        {!props.bare && <span className="text">{props.label}</span>}
        {!props.bare && <Icon name="down" />}
      </button>
      {open && (
        <div
          ref={list}
          id={id}
          role="menu"
          aria-label={props.label}
          className="menu"
          style={place ? place : { visibility: "hidden", left: 0, top: 0 }}
          onKeyDown={onKeyDown}
        >
          {props.groups.map((g, k) => (
            <div key={k} role="group" aria-label={g.heading}>
              {g.heading && <div className="menu-heading">{g.heading}</div>}
              {g.items.map((item) => item.href ? (
                <a key={item.label} role="menuitem" href={item.href}>{item.label}</a>
              ) : (
                <button
                  key={item.label}
                  type="button"
                  role={item.checked === undefined ? "menuitem" : "menuitemcheckbox"}
                  aria-checked={item.checked}
                  disabled={item.disabled}
                  onClick={() => {
                    if (!props.stay) close();
                    item.onSelect?.();
                  }}
                >
                  {item.checked !== undefined && <span className="check">{item.checked ? "✓" : ""}</span>}
                  {item.sample}
                  <span className="text">
                    {item.label}
                    {item.about && <span className="about">{item.about}</span>}
                  </span>
                  {item.detail && <span className="detail">{item.detail}</span>}
                </button>
              ))}
            </div>
          ))}
        </div>
      )}
    </>
  );
}

interface NumberProps {
  value: number | null;
  /** Called with a valid number after a short pause in typing, or on Enter or leaving the field. */
  onChange: (v: number | null) => void;
  /** The field is left or Enter is pressed. */
  onDone?: () => void;
  min?: number;
  max?: number;
  /** Zero itself is not allowed. */
  positive?: boolean;
  integer?: boolean;
  /** Shown for null; the field may then be empty. */
  empty?: string;
  digits?: number;
  label?: string;
  id?: string;
}

const PAUSE = 400;

/** A number that applies without a button. A number out of range is marked and not applied. */
export function NumberInput(p: NumberProps) {
  const [draft, setDraft] = useState<string | null>(null);
  const shown = p.value === null ? "" : p.digits === undefined ? plain(p.value) : p.value.toFixed(p.digits);
  const check = (text: string): number | null | undefined => {
    if (!text.trim() && p.empty !== undefined) return null;
    const v = parseNumber(text);
    if (v === null || (p.positive && v <= 0) || (p.integer && !Number.isInteger(v))) return undefined;
    if ((p.min !== undefined && v < p.min) || (p.max !== undefined && v > p.max)) return undefined;
    return v;
  };
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const apply = (text: string) => {
    clearTimeout(timer.current);
    const v = check(text);
    if (v !== undefined && v !== p.value) p.onChange(v);
  };
  const latest = useRef(apply);
  latest.current = apply;
  useEffect(() => () => clearTimeout(timer.current), []);
  const done = () => {
    if (draft !== null) apply(draft);
    setDraft(null);
    p.onDone?.();
  };
  return (
    <input
      id={p.id}
      className="number"
      inputMode="decimal"
      autoComplete="off"
      aria-label={p.label}
      title={p.label}
      value={draft ?? shown}
      placeholder={p.empty}
      data-draft={draft === null ? undefined : ""}
      aria-invalid={draft !== null && check(draft) === undefined}
      onFocus={(e) => e.target.select()}
      onChange={(e) => {
        const text = e.target.value;
        setDraft(text);
        clearTimeout(timer.current);
        timer.current = setTimeout(() => latest.current(text), PAUSE);
      }}
      onBlur={done}
      onKeyDown={(e) => {
        if (e.key === "Enter") done();
        else if (e.key === "Escape") {
          clearTimeout(timer.current);
          setDraft(null);
          e.stopPropagation();
        }
      }}
    />
  );
}

export function Field(p: { label: string; unit?: string; children: (id: string) => ReactNode }) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{p.label}</label>
      {p.children(id)}
      <span className="unit">{p.unit}</span>
    </div>
  );
}

/** A value and the button that applies it. */
export function Operation({ unit, initial, min, max, action, apply, disabled }: {
  unit: string;
  initial: number;
  min?: number;
  max?: number;
  action: string;
  apply: (v: number) => void;
  disabled?: boolean;
}) {
  const [value, setValue] = useState(initial);
  return (
    <div className="operation">
      <NumberInput label={`${action}${unit && ", "}${unit === "st" ? "semitones" : unit === "×" ? "factor" : unit}`} value={value} min={min} max={max} onChange={(v) => setValue(v!)} />
      <span className="unit">{unit}</span>
      <Button label={action} disabled={disabled} onClick={() => apply(value)} />
    </div>
  );
}
