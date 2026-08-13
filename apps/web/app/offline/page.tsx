'use client';

import Link from 'next/link';
import { MessageScreen, OpenOutlineArt } from '@/components/message-screen';
import { useI18n } from '@/lib/i18n';

/**
 * The page the service worker serves when a screen was never cached and there
 * is no network to fetch it. It offers the editor, because the editor is the
 * one screen that genuinely works offline — the whole calculation is local.
 */
export default function OfflinePage() {
  const { t } = useI18n();
  return (
    <MessageScreen
      art={<OpenOutlineArt />}
      title={t.offline.title}
      body={t.offline.body}
      actions={
        <Link
          href="/editor"
          className="btn btn-primary"
          style={{ textDecoration: 'none' }}
        >
          {t.notFound.toEditor}
        </Link>
      }
    />
  );
}
