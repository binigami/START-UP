import {
  createContext,
  useContext,
  useId,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import { motion, type HTMLMotionProps } from "motion/react";
import { Icon, type IconName } from "./Icon";

export const QuietContext = createContext(false);
export const useQuiet = () => useContext(QuietContext);
export function GlassButton({
  children,
  className = "",
  ...props
}: HTMLMotionProps<"button">) {
  const quiet = useQuiet();
  return (
    <motion.button
      type="button"
      {...props}
      className={"glass-button " + className}
      whileHover={quiet ? undefined : { y: -1 }}
      whileTap={quiet ? undefined : { scale: 0.97 }}
      transition={{ type: "spring", stiffness: 500, damping: 30 }}
      onPointerMove={(e) => {
        if (!quiet) {
          const r = e.currentTarget.getBoundingClientRect();
          e.currentTarget.style.setProperty("--gx", e.clientX - r.left + "px");
          e.currentTarget.style.setProperty("--gy", e.clientY - r.top + "px");
        }
        props.onPointerMove?.(e);
      }}
      onClick={(e) => {
        if (!quiet) {
          const b = e.currentTarget,
            r = b.getBoundingClientRect(),
            ripple = document.createElement("i");
          ripple.className = "glass-ripple";
          ripple.setAttribute("aria-hidden", "true");
          ripple.style.left =
            (e.detail ? e.clientX - r.left : r.width / 2) + "px";
          ripple.style.top =
            (e.detail ? e.clientY - r.top : r.height / 2) + "px";
          b.appendChild(ripple);
          const anim = ripple.animate(
            [
              { opacity: 0.5, transform: "translate(-50%,-50%) scale(.1)" },
              { opacity: 0, transform: "translate(-50%,-50%) scale(3.6)" },
            ],
            { duration: 420, easing: "ease-out" },
          );
          anim.onfinish = () => ripple.remove();
          anim.oncancel = () => ripple.remove();
        }
        props.onClick?.(e);
      }}
    >
      {children}
    </motion.button>
  );
}
export function SpotlightCard({
  index,
  title,
  hint,
  icon,
  children,
}: {
  index: string;
  title: string;
  hint: string;
  icon: IconName;
  children: ReactNode;
}) {
  const quiet = useQuiet();
  return (
    <motion.section
      className="v-card"
      variants={{
        hide: { opacity: 0, y: quiet ? 0 : 5 },
        show: { opacity: 1, y: 0 },
      }}
      onPointerMove={(e) => {
        if (quiet) return;
        const r = e.currentTarget.getBoundingClientRect();
        e.currentTarget.style.setProperty("--gx", e.clientX - r.left + "px");
        e.currentTarget.style.setProperty("--gy", e.clientY - r.top + "px");
      }}
    >
      <header className="v-card-head">
        <span className="v-icon">
          <Icon name={icon} />
        </span>
        <div>
          <span className="v-num">{index}</span>
          <h2>{title}</h2>
          <p>{hint}</p>
        </div>
      </header>
      <div className="v-card-body">{children}</div>
    </motion.section>
  );
}
export function GlassToggle({
  label,
  hint,
  on,
  change,
  disabled = false,
}: {
  label: string;
  hint: string;
  on: boolean;
  change: (b: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <GlassButton
      role="switch"
      aria-checked={on}
      aria-label={label}
      disabled={disabled}
      className={"v-toggle" + (on ? " on" : "")}
      onClick={() => change(!on)}
    >
      <span className="v-toggle-text">
        <b>{label}</b>
        <small>{hint}</small>
      </span>
      <i className="v-switch">
        <i />
      </i>
    </GlassButton>
  );
}
export interface Option<T extends string> {
  id: T;
  label: string;
  hint?: string;
  icon?: IconName;
  color?: string;
  art?: ReactNode;
}
export function SegmentedPill<T extends string>({
  label,
  options,
  value,
  change,
  kind = "segment",
}: {
  label: string;
  options: readonly Option<T>[];
  value: T;
  change: (v: T) => void;
  kind?:
    | "segment"
    | "swatches"
    | "cards"
    | "surface-grid"
    | "pet-grid"
    | "skin-grid"
    | "accent-grid";
}) {
  const id = useId(),
    ref = useRef<HTMLDivElement>(null),
    quiet = useQuiet();
  return (
    <div className="v-field">
      <strong id={id}>{label}</strong>
      <div
        ref={ref}
        className={"choices " + kind}
        role="radiogroup"
        aria-labelledby={id}
        onKeyDown={(e) => {
          const at = options.findIndex((o) => o.id === value),
            key = e.key;
          const next =
            key === "Home"
              ? 0
              : key === "End"
                ? options.length - 1
                : ["ArrowRight", "ArrowDown"].includes(key)
                  ? (at + 1) % options.length
                  : ["ArrowLeft", "ArrowUp"].includes(key)
                    ? (at + options.length - 1) % options.length
                    : -1;
          if (next < 0) return;
          e.preventDefault();
          change(options[next].id);
          ref.current?.querySelectorAll("button")[next]?.focus();
        }}
      >
        {options.map((o) => {
          const sel = o.id === value;
          return (
            <GlassButton
              key={o.id}
              role="radio"
              aria-label={o.label}
              aria-checked={sel}
              tabIndex={sel || !options.some((n) => n.id === value) ? 0 : -1}
              onClick={() => change(o.id)}
              className={"choice" + (sel ? " selected" : "")}
            >
              {sel && (
                <motion.i
                  className="v-selected"
                  layoutId={quiet ? undefined : id + "active"}
                  transition={{ type: "spring", stiffness: 490, damping: 36 }}
                />
              )}
              {o.art}
              {o.color && (
                <i
                  className="color-chip"
                  style={{ backgroundColor: o.color }}
                />
              )}
              {o.icon && <Icon name={o.icon} size={16} />}
              <span>
                <b>{o.label}</b>
                {o.hint && <small>{o.hint}</small>}
              </span>
            </GlassButton>
          );
        })}
      </div>
    </div>
  );
}
export function PrecisionSlider({
  label,
  hint,
  value,
  min,
  max,
  unit = "",
  format,
  change,
  ticks,
}: {
  label: string;
  hint?: string;
  value: number;
  min: number;
  max: number;
  unit?: string;
  format?: (n: number) => string;
  change: (v: number) => void;
  ticks?: readonly number[];
}) {
  const id = useId(),
    [hold, setHold] = useState(false),
    quietSlider=useQuiet(),
    fmt = (n: number) => (format ? format(n) : n + unit);
  return (
    <div className="v-field v-slider">
      <div className="slider-label">
        <label htmlFor={id}>{label}</label>
        <output htmlFor={id} className={"value-tag" + (hold ? " holding" : "")}>
          <motion.span key={fmt(value)} initial={quietSlider?false:{opacity:.65}} animate={{opacity:1}} transition={{duration:.1}}>{fmt(value)}</motion.span>
        </output>
      </div>
      {hint && <small>{hint}</small>}
      <div
        className="range-wrap"
        style={
          {
            "--fill": ((value - min) / (max - min)) * 100 + "%",
          } as CSSProperties
        }
      >
        <div className="range-rail">
          <i className="range-fill" />
          <i className={"range-thumb" + (hold ? " drag" : "")} />
          {hold && <b className="thumb-value">{fmt(value)}</b>}
        </div>
        <input
          type="range"
          id={id}
          min={min}
          max={max}
          step={1}
          value={value}
          aria-valuetext={fmt(value)}
          onChange={(e) => change(+e.currentTarget.value)}
          onPointerDown={() => setHold(true)}
          onPointerUp={() => setHold(false)}
          onLostPointerCapture={() => setHold(false)}
          onPointerCancel={() => setHold(false)}
          onBlur={() => setHold(false)}
        />
      </div>
      <div className="scale">
        {(ticks ?? [min, max]).map((n) => (
          <span key={n}>{fmt(n)}</span>
        ))}
      </div>
    </div>
  );
}
export function ToolButton({
  children,
  icon,
  onClick,
  disabled = false,
  className = "",
}: {
  children: ReactNode;
  icon: IconName;
  onClick: () => void;
  disabled?: boolean;
  className?: string;
}) {
  return (
    <GlassButton
      disabled={disabled}
      className={"v-tool " + className + (icon === "reset" ? " spin-icon" : "")}
      onClick={(e) => {
        if (icon === "reset" && !e.currentTarget.closest('[data-quiet="true"]'))
          e.currentTarget
            .querySelector("svg")
            ?.animate(
              [{ transform: "rotate(-170deg)" }, { transform: "rotate(0)" }],
              { duration: 440, easing: "ease-out" },
            );
        onClick();
      }}
    >
      <Icon name={icon} size={15} />
      <span>{children}</span>
    </GlassButton>
  );
}
