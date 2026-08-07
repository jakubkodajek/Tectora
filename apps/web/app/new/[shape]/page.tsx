import { notFound } from 'next/navigation';
import { findShape, ROOF_SHAPES } from '@/lib/roof-shapes';
import { cs } from '@/lib/i18n/cs';
import { QuickCalc } from './quick-calc';

export function generateStaticParams() {
  return ROOF_SHAPES.map((s) => ({ shape: s.id }));
}

export async function generateMetadata({
  params,
}: {
  params: Promise<{ shape: string }>;
}) {
  const { shape } = await params;
  const found = findShape(shape);
  // The tab title is rendered on the server, before the browser tells us which
  // language was chosen, so it is always the default one.
  return { title: found ? `${cs.shapes[found.id]} — Tectora` : 'Tectora' };
}

/** Screen 05 — a quick calculation from a template. Three numbers and a result. */
export default async function QuickCalcPage({
  params,
}: {
  params: Promise<{ shape: string }>;
}) {
  const { shape } = await params;
  const found = findShape(shape);
  if (!found) notFound();
  return <QuickCalc shape={found} />;
}
