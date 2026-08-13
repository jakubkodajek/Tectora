import { ImageResponse } from 'next/og';
import { cs } from '@/lib/i18n/cs';

/* The picture that shows up when someone pastes a Tectora link into a chat.
 *
 * Generated rather than drawn in a design tool, so it can never fall out of
 * step with the wording it quotes — the sentence below is the same string the
 * sign-in screen reads from.
 *
 * Satori renders this, not a browser: flexbox only, no CSS variables, no
 * external fonts unless they are fetched here. Hence the literal colours.
 */

export const alt = 'Tectora — kalkulátor střech';
export const size = { width: 1200, height: 630 };
export const contentType = 'image/png';

export default async function Image() {
  return new ImageResponse(
    (
      <div
        style={{
          width: '100%',
          height: '100%',
          display: 'flex',
          flexDirection: 'column',
          justifyContent: 'space-between',
          padding: 80,
          background: '#0e1318',
          color: '#f1f4f7',
          fontFamily: 'sans-serif',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 20 }}>
          <svg width="56" height="56" viewBox="0 0 32 32" fill="none">
            <path
              d="M4 22 L16 8 L28 22"
              stroke="#2563eb"
              strokeWidth="3.5"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
          <div style={{ fontSize: 44, fontWeight: 700, letterSpacing: 6 }}>TECTORA</div>
        </div>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 28 }}>
          <div style={{ fontSize: 56, lineHeight: 1.2, maxWidth: 900 }}>
            {cs.login.pitch}
          </div>

          {/* The legend, because the colours are the product. */}
          <div style={{ display: 'flex', gap: 36, fontSize: 26, color: '#9aa5b1' }}>
            {[
              ['#e11d48', cs.legend.ridge],
              ['#9333ea', cs.legend.hip],
              ['#0d9488', cs.legend.valley],
              ['#2563eb', cs.legend.eave],
              ['#ea580c', cs.legend.gable],
            ].map(([colour, label]) => (
              <div key={label} style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
                <div
                  style={{ width: 34, height: 5, borderRadius: 3, background: colour }}
                />
                <div>{label}</div>
              </div>
            ))}
          </div>
        </div>
      </div>
    ),
    size,
  );
}
