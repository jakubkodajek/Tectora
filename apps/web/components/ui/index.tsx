'use client';

import type {
  ButtonHTMLAttributes,
  InputHTMLAttributes,
  ReactNode,
  TextareaHTMLAttributes,
} from 'react';
import {
  CheckCircleIcon,
  InfoIcon,
  MinusIcon,
  PlusIcon,
  WarnTriangleIcon,
} from '@/components/icons';

/* ---------------------------------------------------------------- Button */

type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger';

export function Button({
  variant = 'primary',
  className = '',
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: ButtonVariant }) {
  return (
    <button className={`btn btn-${variant} ${className}`} {...rest}>
      {children}
    </button>
  );
}

/* ----------------------------------------------------------------- Field */

export function Field({
  label,
  error,
  hint,
  children,
}: {
  label: string;
  error?: string;
  hint?: string;
  children: ReactNode;
}) {
  return (
    <div>
      <label className="field-label">{label}</label>
      {children}
      {error ? <div className="field-error">{error}</div> : null}
      {!error && hint ? <div className="field-hint">{hint}</div> : null}
    </div>
  );
}

export function Input({
  invalid,
  numeric,
  className = '',
  ...rest
}: InputHTMLAttributes<HTMLInputElement> & { invalid?: boolean; numeric?: boolean }) {
  return (
    <input
      className={`input ${invalid ? 'input-invalid' : ''} ${
        numeric ? 'input-numeric' : ''
      } ${className}`}
      aria-invalid={invalid || undefined}
      {...rest}
    />
  );
}

export function Textarea({
  className = '',
  ...rest
}: TextareaHTMLAttributes<HTMLTextAreaElement>) {
  return <textarea className={`textarea ${className}`} {...rest} />;
}

/* --------------------------------------------------------------- Stepper */

export function Stepper({
  value,
  onChange,
  min = 1,
  max = 89,
  step = 1,
  suffix,
  label,
}: {
  value: number;
  onChange: (next: number) => void;
  min?: number;
  max?: number;
  step?: number;
  suffix?: string;
  label: string;
}) {
  const clamp = (n: number) => Math.min(max, Math.max(min, n));
  return (
    <div className="stepper">
      <button
        type="button"
        className="stepper-btn"
        onClick={() => onChange(clamp(value - step))}
        disabled={value <= min}
        aria-label={`${label} −${step}`}
      >
        <MinusIcon />
      </button>
      <Input
        numeric
        inputMode="decimal"
        aria-label={label}
        value={suffix ? `${value}${suffix}` : value}
        onChange={(e) => {
          const parsed = Number.parseFloat(e.target.value.replace(',', '.'));
          if (!Number.isNaN(parsed)) onChange(clamp(parsed));
        }}
      />
      <button
        type="button"
        className="stepper-btn"
        onClick={() => onChange(clamp(value + step))}
        disabled={value >= max}
        aria-label={`${label} +${step}`}
      >
        <PlusIcon />
      </button>
    </div>
  );
}

/* ------------------------------------------------------------- Segmented */

export function Segmented<T extends string>({
  options,
  value,
  onChange,
  label,
}: {
  options: readonly { value: T; label: string }[];
  value: T;
  onChange: (next: T) => void;
  label: string;
}) {
  return (
    <div className="segmented" role="group" aria-label={label}>
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          className="segmented-btn"
          aria-pressed={o.value === value}
          onClick={() => onChange(o.value)}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

/* ----------------------------------------------------------------- Badge */

export function Badge({
  tone = 'neutral',
  children,
}: {
  tone?: 'accent' | 'ok' | 'warn' | 'neutral';
  children: ReactNode;
}) {
  return <span className={`badge badge-${tone}`}>{children}</span>;
}

/* ----------------------------------------------------------------- Alert */

const ALERT_ICON = {
  ok: CheckCircleIcon,
  warn: WarnTriangleIcon,
  info: InfoIcon,
  danger: WarnTriangleIcon,
} as const;

const ALERT_COLOR = {
  ok: 'var(--ok)',
  warn: 'var(--warn)',
  info: 'var(--accent)',
  danger: 'var(--danger)',
} as const;

export function Alert({
  tone = 'info',
  title,
  children,
}: {
  tone?: 'ok' | 'warn' | 'info' | 'danger';
  title: string;
  children?: ReactNode;
}) {
  const Icon = ALERT_ICON[tone];
  return (
    <div
      className={`alert alert-${tone}`}
      role={tone === 'danger' || tone === 'warn' ? 'alert' : 'status'}
    >
      <span className="alert-icon" style={{ color: ALERT_COLOR[tone] }}>
        <Icon />
      </span>
      <div>
        <div className="alert-title">{title}</div>
        {children ? <div className="alert-body">{children}</div> : null}
      </div>
    </div>
  );
}

/* ----------------------------------------------------------------- Panel */

export function Panel({
  label,
  pad = true,
  className = '',
  children,
}: {
  label?: string;
  pad?: boolean;
  className?: string;
  children: ReactNode;
}) {
  return (
    <section className={`panel ${pad ? 'panel-pad' : ''} ${className}`}>
      {label ? <h2 className="section-label">{label}</h2> : null}
      {children}
    </section>
  );
}

/* -------------------------------------------------------------- Skeleton */

export function Skeleton({
  width = '100%',
  height = 14,
  radius = 8,
}: {
  width?: number | string;
  height?: number | string;
  radius?: number;
}) {
  return (
    <div
      className="skeleton"
      style={{ width, height, borderRadius: radius }}
      aria-hidden
    />
  );
}
