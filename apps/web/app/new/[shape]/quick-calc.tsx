'use client';

import Link from 'next/link';
import { useMemo, useState } from 'react';
import {
  calculate,
  isImplemented,
  SQUARE_FOOTPRINT,
  TEMPLATE_PARAMS,
  type RoofSpec,
  type RoofTemplateId,
} from '@tectora/core';
import { Alert, Button, Field, Input, Stepper } from '@/components/ui';
import type { RoofShape } from '@/lib/roof-shapes';
import { explainEngineError } from '@/lib/engine-errors';
import { fill, useI18n } from '@/lib/i18n';
import { canEditAsFootprint } from '@/lib/template-footprint';

type Row = { label: string; value: string };

export function QuickCalc({ shape }: { shape: RoofShape }) {
  const { t, n } = useI18n();
  const supported = isImplemented(shape.id);
  const params = supported ? TEMPLATE_PARAMS[shape.id as RoofTemplateId] : [];

  const square = (SQUARE_FOOTPRINT as readonly string[]).includes(shape.id);
  const editable = supported && canEditAsFootprint(shape.id as RoofTemplateId);

  const [length, setLength] = useState(12);
  // A square-footprint shape must not open with two different numbers — the
  // width input is disabled, so the mismatch would be unfixable and the result
  // would silently use the smaller one.
  const [width, setWidth] = useState(square ? 12 : 8);
  const [pitch, setPitch] = useState(35);
  // The engine says which parameters a template needs and where they start.
  const [extra, setExtra] = useState<Record<string, number>>(() =>
    Object.fromEntries(params.map((p) => [p.key, p.initial])),
  );

  const outcome = useMemo(() => {
    // The check is repeated inside so TypeScript narrows `shape.id` to RoofTemplateId.
    if (!isImplemented(shape.id)) return null;
    try {
      const r = calculate({
        type: shape.id,
        lengthM: length,
        widthM: width,
        pitchDeg: pitch,
        ...(extra as Partial<RoofSpec>),
      });
      const area = (v: number) => `${n(v)} ${t.units.squareMetres}`;
      const len = (v: number) => `${n(v)} ${t.units.metres}`;
      const countAndLength = (count: number, v: number) =>
        `${count} ${t.units.pieces} / ${len(v)}`;
      const rows: Row[] = [
        { label: t.results.roofArea, value: area(r.totalAreaM2) },
        { label: t.results.ridge, value: len(r.ridgeLengthM) },
        { label: t.results.hips, value: countAndLength(r.hipCount, r.hipLengthM) },
        { label: t.results.valleys, value: countAndLength(r.valleyCount, r.valleyLengthM) },
        { label: t.results.eaves, value: len(r.eavesPerimeterM) },
        { label: t.results.rakeLeft, value: len(r.rakeLeftM) },
        { label: t.results.rakeRight, value: len(r.rakeRightM) },
        { label: t.results.apexHeight, value: len(r.apexHeightM) },
        // Only some shapes have these, so they appear only when they exist.
        ...(r.breakLineM ? [{ label: t.results.breakLine, value: len(r.breakLineM) }] : []),
        ...(r.verticalFaceAreaM2
          ? [{ label: t.results.glazing, value: area(r.verticalFaceAreaM2) }]
          : []),
      ];
      return { rows, error: null as string | null };
    } catch (e) {
      // Engine messages are English and phrased in library terms, so they go
      // through the translation boundary before anyone sees them.
      return { rows: null, error: t.errors[explainEngineError(e).kind] };
    }
  }, [shape.id, length, width, pitch, extra, t, n]);

  const squareHint =
    shape.id === 'turret'
      ? t.gallery.turretHint
      : t.gallery.squareHint;

  return (
    <div style={{ minHeight: '100dvh', display: 'flex', flexDirection: 'column' }}>
      <header
        style={{
          height: 64,
          flex: 'none',
          display: 'flex',
          alignItems: 'center',
          gap: 14,
          padding: '0 22px',
          background: 'var(--surface)',
          borderBottom: '1px solid var(--line)',
        }}
      >
        <Link href="/new" className="btn btn-ghost" style={{ textDecoration: 'none', minHeight: 44 }}>
          <svg width="17" height="17" viewBox="0 0 24 24" fill="none" aria-hidden>
            <path
              d="M15 5l-7 7 7 7"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
          {t.common.back}
        </Link>
        <div style={{ width: 1, height: 22, background: 'var(--line)' }} />
        <span style={{ fontSize: 17, fontWeight: 600, color: 'var(--ink)' }}>{t.shapes[shape.id]}</span>
        <div style={{ flex: 1 }} />
        <span style={{ fontSize: 15, color: 'var(--ink3)' }}>{t.gallery.step}</span>
      </header>

      <main id="main" style={{ flex: 1, padding: '32px 28px 56px' }}>
        <div
          style={{
            maxWidth: 900,
            margin: '0 auto',
            display: 'grid',
            gridTemplateColumns: 'minmax(280px, 1fr) minmax(280px, 1fr)',
            gap: 24,
            alignItems: 'start',
          }}
          className="quick-grid"
        >
          <section className="panel panel-pad">
            <h1
              style={{
                margin: '0 0 4px',
                fontFamily: 'var(--font-brand), sans-serif',
                fontSize: 24,
                fontWeight: 600,
                color: 'var(--ink)',
              }}
            >
              {t.gallery.dimensions}
            </h1>
            <p style={{ margin: '0 0 20px', fontSize: 16, color: 'var(--ink2)' }}>
              {t.gallery.dimensionsHint}
            </p>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 18 }}>
              <Field label={t.gallery.length}>
                <Input
                  numeric
                  inputMode="decimal"
                  value={length}
                  aria-label={t.gallery.lengthMetres}
                  onChange={(e) => {
                    const v = Number.parseFloat(e.target.value.replace(',', '.'));
                    if (!Number.isNaN(v)) {
                      setLength(v);
                      if (square) setWidth(v);
                    }
                  }}
                />
              </Field>

              <Field
                label={t.gallery.width}
                hint={square ? squareHint : undefined}
              >
                <Input
                  numeric
                  inputMode="decimal"
                  value={width}
                  disabled={square}
                  aria-label={t.gallery.widthMetres}
                  onChange={(e) => {
                    const v = Number.parseFloat(e.target.value.replace(',', '.'));
                    if (!Number.isNaN(v)) setWidth(v);
                  }}
                />
              </Field>

              <Field label={t.editor.pitch}>
                <Stepper label={t.editor.pitchDegrees} value={pitch} onChange={setPitch} />
              </Field>

              {params.map((p) => {
                const meta = t.params[p.key as keyof typeof t.params];
                return (
                  <Field key={p.key} label={meta?.label ?? p.key} hint={meta?.hint}>
                    <Stepper
                      label={meta?.label ?? p.key}
                      value={extra[p.key] ?? p.initial}
                      min={p.min}
                      max={p.max}
                      step={p.step}
                      onChange={(v) =>
                        setExtra((prev) => ({
                          ...prev,
                          [p.key]: p.integer ? Math.round(v) : v,
                        }))
                      }
                    />
                  </Field>
                );
              })}
            </div>

            <div style={{ marginTop: 22, background: 'var(--surface2)', borderRadius: 10, padding: 12 }}>
              <svg width="100%" height="130" viewBox="0 0 200 172" aria-hidden
                dangerouslySetInnerHTML={{ __html: shape.svg }} />
            </div>
          </section>

          <section className="panel panel-pad">
            <h2 className="section-label">{t.editor.resultsSection}</h2>

            {!supported ? (
              <Alert tone="info" title={t.gallery.notSupported}>
                {fill(t.gallery.notSupportedBody, { name: t.shapes[shape.id] })}
              </Alert>
            ) : outcome?.error ? (
              <Alert tone="warn" title={t.editor.cannotCompute}>
                {outcome.error}
              </Alert>
            ) : (
              <>
                <dl style={{ margin: 0, display: 'flex', flexDirection: 'column', gap: 2 }}>
                  {outcome!.rows!.map((row, i) => (
                    <div
                      key={row.label}
                      style={{
                        display: 'flex',
                        justifyContent: 'space-between',
                        alignItems: 'baseline',
                        gap: 16,
                        padding: '11px 2px',
                        borderTop: i === 0 ? 'none' : '1px solid var(--line2)',
                      }}
                    >
                      <dt style={{ fontSize: 16, color: 'var(--ink2)' }}>{row.label}</dt>
                      <dd
                        className="num"
                        style={{
                          margin: 0,
                          fontSize: 17,
                          fontWeight: 600,
                          color: 'var(--ink)',
                        }}
                      >
                        {row.value}
                      </dd>
                    </div>
                  ))}
                </dl>

                <div style={{ display: 'flex', gap: 10, marginTop: 22, flexWrap: 'wrap' }}>
                  {/* Only for the shapes the drawn editor reproduces exactly.
                      Handing a mansard over as a plain hipped roof would keep
                      the picture and quietly change the numbers. */}
                  {editable ? (
                    <Link
                      href={`/editor?shape=${shape.id}&l=${length}&w=${width}&p=${pitch}`}
                      className="btn btn-secondary"
                      style={{ textDecoration: 'none' }}
                    >
                      {t.gallery.editShape}
                    </Link>
                  ) : null}
                  <Button variant="primary">{t.gallery.saveProject}</Button>
                </div>
                <p style={{ margin: '14px 0 0', fontSize: 14, color: 'var(--ink3)', lineHeight: 1.5 }}>
                  {editable ? t.gallery.editShapeHint : t.gallery.templateOnly}
                </p>
              </>
            )}
          </section>
        </div>
      </main>
    </div>
  );
}
