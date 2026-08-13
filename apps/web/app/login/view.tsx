'use client';

import Link from 'next/link';
import { GoogleIcon, TectoraMark } from '@/components/icons';
import { useI18n } from '@/lib/i18n';

const SIGN_IN: React.CSSProperties = {
  marginTop: 36,
  minHeight: 52,
  alignSelf: 'flex-start',
  display: 'flex',
  alignItems: 'center',
  gap: 12,
  padding: '0 22px',
  border: '1px solid var(--line)',
  borderRadius: 10,
  background: 'var(--surface)',
  fontSize: 17,
  fontWeight: 600,
  color: 'var(--ink)',
  boxShadow: 'var(--shadow1)',
  cursor: 'pointer',
};

/** Screen 01 in the design. A single button, no form.
 *
 * The sign-in itself is a server action, handed down as a prop — it cannot be
 * defined here, and the words around it cannot be defined there. */
export function LoginView({
  signIn,
  configured,
}: {
  signIn: () => Promise<void>;
  configured: boolean;
}) {
  const { t } = useI18n();
  return (
    <main id="main" style={{ minHeight: '100dvh', display: 'flex', background: 'var(--surface)' }}>
      <div
        style={{
          flex: 1,
          minWidth: 0,
          display: 'flex',
          flexDirection: 'column',
          justifyContent: 'center',
          padding: '48px clamp(24px, 6vw, 80px)',
        }}
      >
        <TectoraMark size={34} className="brand-mark" />
        <div
          style={{
            fontFamily: 'var(--font-brand), sans-serif',
            fontWeight: 600,
            fontSize: 38,
            letterSpacing: '.08em',
            color: 'var(--ink)',
            marginTop: 18,
          }}
        >
          TECTORA
        </div>
        <p
          style={{
            margin: '16px 0 0',
            fontSize: 19,
            lineHeight: 1.55,
            color: 'var(--ink2)',
            maxWidth: 400,
            textWrap: 'pretty',
          }}
        >
          {t.login.pitch}
        </p>

        {/* With Google unconfigured this just walks through, so the UI can be reviewed. */}
        {configured ? (
          <form action={signIn}>
            <button type="submit" style={SIGN_IN}>
              <GoogleIcon />
              {t.login.google}
            </button>
          </form>
        ) : (
          <Link href="/" style={{ ...SIGN_IN, textDecoration: 'none' }}>
            <GoogleIcon />
            {t.login.browse}
          </Link>
        )}

        <div
          style={{
            marginTop: 22,
            fontSize: 14,
            color: 'var(--ink3)',
            maxWidth: 380,
            lineHeight: 1.5,
          }}
        >
          {t.login.noPassword}
        </div>
      </div>

      <div
        aria-hidden
        style={{
          width: '46%',
          flex: 'none',
          background: 'var(--surface2)',
          borderLeft: '1px solid var(--line2)',
          position: 'relative',
          overflow: 'hidden',
        }}
        className="login-art"
      >
        <svg width="100%" height="100%" viewBox="0 0 640 760" preserveAspectRatio="xMidYMid slice">
          <g stroke="var(--grid1)" strokeWidth="1">
            <path d="M0 60h640M0 120h640M0 180h640M0 240h640M0 300h640M0 360h640M0 420h640M0 480h640M0 540h640M0 600h640M0 660h640M0 720h640" />
            <path d="M40 0v760M100 0v760M160 0v760M220 0v760M280 0v760M340 0v760M400 0v760M460 0v760M520 0v760M580 0v760" />
          </g>
          <g transform="translate(90 170)">
            <polygon points="230,0 460,130 230,260 0,130" fill="none" stroke="var(--eave)" strokeWidth="2.5" />
            <line x1="115" y1="65" x2="345" y2="65" stroke="var(--ridge)" strokeWidth="3" />
            <line x1="0" y1="130" x2="115" y2="65" stroke="var(--hip)" strokeWidth="2.5" />
            <line x1="230" y1="0" x2="115" y2="65" stroke="var(--hip)" strokeWidth="2.5" />
            <line x1="460" y1="130" x2="345" y2="65" stroke="var(--hip)" strokeWidth="2.5" />
            <line x1="230" y1="260" x2="345" y2="65" stroke="var(--valley)" strokeWidth="2.5" />
            <circle cx="115" cy="65" r="5" fill="var(--canvas)" stroke="var(--ridge)" strokeWidth="2.5" />
            <circle cx="345" cy="65" r="5" fill="var(--canvas)" stroke="var(--ridge)" strokeWidth="2.5" />
          </g>
          <g transform="translate(150 490)" opacity=".45">
            <polygon points="0,80 170,0 340,80 170,160" fill="none" stroke="var(--gable)" strokeWidth="2" />
            <line x1="85" y1="40" x2="255" y2="120" stroke="var(--ridge)" strokeWidth="2" />
          </g>
        </svg>
      </div>
    </main>
  );
}
