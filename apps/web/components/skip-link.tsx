'use client';

import { useI18n } from '@/lib/i18n';

/**
 * The first thing a keyboard reaches, and invisible until it is reached.
 *
 * Without it, tabbing into the library means walking the whole header before
 * the first project. The styling is in `ui.css` under `.skip-link`, because a
 * `:focus` rule cannot be written inline.
 */
export function SkipLink() {
  const { t } = useI18n();
  return (
    <a href="#main" className="skip-link">
      {t.a11y.skipToContent}
    </a>
  );
}
