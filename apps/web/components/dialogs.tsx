'use client';

import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Button, Field, Input } from '@/components/ui';
import { useI18n } from '@/lib/i18n';

/* Modal dialogs.
 *
 * Built on the native <dialog>, so focus trapping, Esc and the backdrop come
 * from the browser rather than from hand-written key handlers that are always
 * subtly wrong.
 */

function Modal({
  title,
  children,
  onClose,
}: {
  title: string;
  children: ReactNode;
  onClose: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const el = ref.current;
    if (el && !el.open) el.showModal();
  }, []);

  return (
    <dialog
      ref={ref}
      onClose={onClose}
      // A click on the backdrop lands on the dialog element itself, never on
      // its content — that is how the target tells the two apart.
      onClick={(e) => {
        if (e.target === ref.current) ref.current?.close();
      }}
      style={{
        border: '1px solid var(--line)', borderRadius: 14, padding: 0,
        background: 'var(--surface)', color: 'var(--ink)', maxWidth: 420, width: '90vw',
        boxShadow: 'var(--shadow2)',
      }}
    >
      <div style={{ padding: 20, display: 'flex', flexDirection: 'column', gap: 16 }}>
        <h2 style={{ margin: 0, fontSize: 18, fontWeight: 600 }}>{title}</h2>
        {children}
      </div>
    </dialog>
  );
}

export function ConfirmDialog({
  title,
  body,
  confirmLabel,
  onConfirm,
  onCancel,
}: {
  title: string;
  body: string;
  confirmLabel: string;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const { t } = useI18n();
  return (
    <Modal title={title} onClose={onCancel}>
      <p style={{ margin: 0, fontSize: 15, color: 'var(--ink2)', lineHeight: 1.55 }}>
        {body}
      </p>
      <div style={{ display: 'flex', gap: 10, justifyContent: 'flex-end' }}>
        <Button variant="ghost" onClick={onCancel}>
          {t.common.cancel}
        </Button>
        {/* The destructive action is not the default — Enter must not delete. */}
        <Button variant="danger" onClick={onConfirm}>
          {confirmLabel}
        </Button>
      </div>
    </Modal>
  );
}

export function RenameDialog({
  current,
  onConfirm,
  onCancel,
}: {
  current: string;
  onConfirm: (name: string) => void;
  onCancel: () => void;
}) {
  const { t } = useI18n();
  const [name, setName] = useState(current);
  const trimmed = name.trim();

  return (
    <Modal title={t.library.renameTitle} onClose={onCancel}>
      <form
        style={{ display: 'flex', flexDirection: 'column', gap: 16 }}
        onSubmit={(e) => {
          e.preventDefault();
          if (trimmed) onConfirm(trimmed);
        }}
      >
        <Field label={t.editor.name}>
          <Input
            value={name}
            autoFocus
            onChange={(e) => setName(e.target.value)}
            onFocus={(e) => e.currentTarget.select()}
          />
        </Field>
        <div style={{ display: 'flex', gap: 10, justifyContent: 'flex-end' }}>
          <Button variant="ghost" type="button" onClick={onCancel}>
            {t.common.cancel}
          </Button>
          <Button variant="primary" type="submit" disabled={!trimmed}>
            {t.common.rename}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
