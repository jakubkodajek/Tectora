'use client';

import Link from 'next/link';
import { MessageScreen, OpenOutlineArt } from '@/components/message-screen';
import { useI18n } from '@/lib/i18n';

/** Screen for a URL that leads nowhere. */
export default function NotFound() {
  const { t } = useI18n();
  return (
    <MessageScreen
      art={<OpenOutlineArt />}
      title={t.notFound.title}
      body={t.notFound.body}
      actions={
        <>
          <Link href="/" className="btn btn-primary" style={{ textDecoration: 'none' }}>
            {t.notFound.toLibrary}
          </Link>
          <Link
            href="/editor"
            className="btn btn-secondary"
            style={{ textDecoration: 'none' }}
          >
            {t.notFound.toEditor}
          </Link>
        </>
      }
    />
  );
}
