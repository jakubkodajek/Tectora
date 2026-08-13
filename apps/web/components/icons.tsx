/* Line icons, stroke width 1.8 — taken from the design (screen 26). */

type IconProps = { size?: number; className?: string };

const base = (size: number) => ({
  width: size,
  height: size,
  viewBox: '0 0 24 24',
  fill: 'none',
  'aria-hidden': true,
  focusable: false,
});

export function DrawIcon({ size = 24, className }: IconProps) {
  return (
    <svg {...base(size)} className={className}>
      <path
        d="m4 17 5-9 5 5 6-8"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function PointsIcon({ size = 24, className }: IconProps) {
  return (
    <svg {...base(size)} className={className}>
      <circle cx="6" cy="18" r="2.4" stroke="currentColor" strokeWidth="1.8" />
      <circle cx="18" cy="6" r="2.4" stroke="currentColor" strokeWidth="1.8" />
      <path d="M8 16 16 8" stroke="currentColor" strokeWidth="1.8" />
    </svg>
  );
}

export function PitchIcon({ size = 24, className }: IconProps) {
  return (
    <svg {...base(size)} className={className}>
      <path
        d="M4 20h16M4 20 18 6"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path d="M4 20v-5" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
    </svg>
  );
}

export function DormerIcon({ size = 24, className }: IconProps) {
  return (
    <svg {...base(size)} className={className}>
      <path
        d="M4 18h16M7 18v-6l5-4 5 4v6"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function ShareIcon({ size = 24, className }: IconProps) {
  return (
    <svg {...base(size)} className={className}>
      <circle cx="6" cy="12" r="2.4" stroke="currentColor" strokeWidth="1.8" />
      <circle cx="17" cy="6.5" r="2.4" stroke="currentColor" strokeWidth="1.8" />
      <circle cx="17" cy="17.5" r="2.4" stroke="currentColor" strokeWidth="1.8" />
      <path d="m8.2 10.8 6.6-3.2m0 8.8-6.6-3.2" stroke="currentColor" strokeWidth="1.8" />
    </svg>
  );
}

export function ExportIcon({ size = 24, className }: IconProps) {
  return (
    <svg {...base(size)} className={className}>
      <path d="M14 3v5h5" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round" />
      <path
        d="M14 3H6v18h12V8l-4-5Z"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function PlayIcon({ size = 15, className }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="currentColor"
      aria-hidden
      focusable="false"
      className={className}
    >
      <path d="M7 5v14l11-7z" />
    </svg>
  );
}

export function MinusIcon({ size = 16 }: IconProps) {
  return (
    <svg {...base(size)}>
      <path d="M5 12h14" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
    </svg>
  );
}

export function PlusIcon({ size = 16 }: IconProps) {
  return (
    <svg {...base(size)}>
      <path d="M12 5v14M5 12h14" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
    </svg>
  );
}

export function SearchIcon({ size = 18 }: IconProps) {
  return (
    <svg {...base(size)}>
      <circle cx="11" cy="11" r="6.5" stroke="currentColor" strokeWidth="1.8" />
      <path d="m16 16 4.5 4.5" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
    </svg>
  );
}

export function MoreIcon({ size = 20 }: IconProps) {
  return (
    <svg {...base(size)}>
      <circle cx="12" cy="5.5" r="1.6" fill="currentColor" />
      <circle cx="12" cy="12" r="1.6" fill="currentColor" />
      <circle cx="12" cy="18.5" r="1.6" fill="currentColor" />
    </svg>
  );
}

export function CheckCircleIcon({ size = 20 }: IconProps) {
  return (
    <svg {...base(size)}>
      <circle cx="12" cy="12" r="9" stroke="currentColor" strokeWidth="1.8" />
      <path
        d="m8 12.5 2.6 2.6L16 9.5"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function WarnTriangleIcon({ size = 20 }: IconProps) {
  return (
    <svg {...base(size)}>
      <path d="M12 4.5 21 19H3l9-14.5Z" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round" />
      <path d="M12 10v4" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" />
      <circle cx="12" cy="16.6" r="1.05" fill="currentColor" />
    </svg>
  );
}

export function InfoIcon({ size = 20 }: IconProps) {
  return (
    <svg {...base(size)}>
      <circle cx="12" cy="12" r="9" stroke="currentColor" strokeWidth="1.8" />
      <path d="M12 11v5.5" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" />
      <circle cx="12" cy="7.8" r="1.1" fill="currentColor" />
    </svg>
  );
}

export function GoogleIcon({ size = 20 }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden focusable="false">
      <path
        fill="#4285F4"
        d="M23 12.2c0-.8-.1-1.6-.2-2.3H12v4.4h6.1a5.3 5.3 0 0 1-2.3 3.4v2.9h3.7c2.2-2 3.5-5 3.5-8.4Z"
      />
      <path
        fill="#34A853"
        d="M12 23.5c3.1 0 5.7-1 7.5-2.8l-3.7-2.9c-1 .7-2.3 1.1-3.8 1.1a6.7 6.7 0 0 1-6.3-4.6H2v3a11.5 11.5 0 0 0 10 6.2Z"
      />
      <path fill="#FBBC05" d="M5.7 14.3a6.9 6.9 0 0 1 0-4.4v-3H2a11.5 11.5 0 0 0 0 10.4l3.7-3Z" />
      <path
        fill="#EA4335"
        d="M12 5.4c1.7 0 3.2.6 4.4 1.7l3.3-3.3A11.5 11.5 0 0 0 2 6.9l3.7 3A6.7 6.7 0 0 1 12 5.4Z"
      />
    </svg>
  );
}

/** The Tectora mark — a solid rafter. Inherits colour via currentColor. */
export function TectoraMark({ size = 34, className }: IconProps) {
  return (
    <svg
      width={size}
      height={Math.round((size * 79) / 100)}
      viewBox="0 0 100 79"
      className={className}
      aria-hidden
      focusable="false"
    >
      <g fill="currentColor">
        <rect x="0" y="0" width="100" height="15" />
        <path d="M50 23 L95 79 H74 L50 49 L26 79 H5 Z" />
      </g>
    </svg>
  );
}

/* ------------------------------------------------------------------------
 * The rest of the set.
 *
 * These replace characters that were standing in for icons — ✕, ⤢, a bare
 * "+" — and a text glyph is not an icon: it lands on whatever the system font
 * decides, it does not line up with the drawn ones beside it, and it changes
 * shape between platforms. Everything here is the same 24-unit grid, the same
 * 1.8 stroke and `currentColor`, so any of them can sit next to any other.
 * ---------------------------------------------------------------------- */

const stroke = {
  stroke: 'currentColor',
  strokeWidth: 1.8,
  strokeLinecap: 'round',
  strokeLinejoin: 'round',
} as const;

export function CloseIcon({ size = 18, className }: IconProps) {
  return (
    <svg {...base(size)} className={className}>
      <path d="M6 6l12 12M18 6L6 18" {...stroke} />
    </svg>
  );
}

/**
 * Points north by default; the caller turns it. One shape rotated four ways
 * stays consistent in a way four hand-drawn arrows would not.
 */
export function ArrowIcon({
  size = 20,
  className,
  turn = 0,
}: IconProps & { turn?: 0 | 90 | 180 | 270 }) {
  return (
    <svg {...base(size)} className={className} style={{ transform: `rotate(${turn}deg)` }}>
      <path d="M12 19V5M12 5l-5.5 5.5M12 5l5.5 5.5" {...stroke} />
    </svg>
  );
}

/** Zoom to fit: four corners pulling outward. */
export function FitIcon({ size = 18, className }: IconProps) {
  return (
    <svg {...base(size)} className={className}>
      <path
        d="M9 4H4v5M15 4h5v5M15 20h5v-5M9 20H4v-5"
        {...stroke}
      />
    </svg>
  );
}

/** The card of keyboard shortcuts. */
export function KeyboardIcon({ size = 18, className }: IconProps) {
  return (
    <svg {...base(size)} className={className}>
      <rect x="2.5" y="6" width="19" height="12" rx="2.5" {...stroke} />
      <path d="M6.5 10h.01M10 10h.01M13.5 10h.01M17 10h.01M8 14h8" {...stroke} />
    </svg>
  );
}

/** Another building on the same project — a roof beside a roof. */
export function BuildingIcon({ size = 18, className }: IconProps) {
  return (
    <svg {...base(size)} className={className}>
      <path d="M3 12l5-4 5 4" {...stroke} />
      <path d="M4.5 12v7h7v-7" {...stroke} />
      <path d="M13 15l4-3 4 3" {...stroke} />
      <path d="M14.5 15v4h5v-4" {...stroke} />
    </svg>
  );
}

/** Removing something that was added — a dormer, a share, a member. */
export function TrashIcon({ size = 18, className }: IconProps) {
  return (
    <svg {...base(size)} className={className}>
      <path d="M4 7h16M10 7V5h4v2M6.5 7l.8 12h9.4l.8-12" {...stroke} />
    </svg>
  );
}

/**
 * No signal. A cloud with a stroke through it rather than a crossed-out
 * aerial: what is unreachable is the saving, not the calculation.
 */
export function OfflineIcon({ size = 16, className }: IconProps) {
  return (
    <svg {...base(size)} className={className}>
      <path
        d="M7 18h10.5a3.5 3.5 0 0 0 .4-7 5.5 5.5 0 0 0-9.4-2.6A4.5 4.5 0 0 0 7 18Z"
        {...stroke}
      />
      <path d="M3 3l18 18" {...stroke} />
    </svg>
  );
}

/** Back online. */
export function CloudIcon({ size = 16, className }: IconProps) {
  return (
    <svg {...base(size)} className={className}>
      <path
        d="M7 18h10.5a3.5 3.5 0 0 0 .4-7 5.5 5.5 0 0 0-10.5 1A3.75 3.75 0 0 0 7 18Z"
        {...stroke}
      />
    </svg>
  );
}
