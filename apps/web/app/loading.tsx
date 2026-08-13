/**
 * What the browser shows while a route is still coming.
 *
 * Not a spinner: a spinner says "wait" and nothing else. This is the shape of
 * the library that is about to appear, so the page does not jump when it
 * does — the header is already where it will be, and the cards are already
 * the size they will be.
 */
export default function Loading() {
  return (
    <div style={{ minHeight: '100dvh', display: 'flex', flexDirection: 'column' }}>
      <div
        style={{
          height: 64,
          flex: 'none',
          background: 'var(--surface)',
          borderBottom: '1px solid var(--line)',
        }}
      />
      <div style={{ flex: 1, padding: '32px 28px 56px' }}>
        <div style={{ maxWidth: 1180, margin: '0 auto' }}>
          <div className="skeleton" style={{ width: 220, height: 30, borderRadius: 8 }} />
          <div
            className="skeleton"
            style={{ width: 340, height: 18, borderRadius: 6, marginTop: 12 }}
          />
          <div
            style={{
              marginTop: 30,
              display: 'grid',
              gridTemplateColumns: 'repeat(auto-fill, minmax(250px, 1fr))',
              gap: 18,
            }}
          >
            {Array.from({ length: 6 }, (_, i) => (
              <div
                key={i}
                className="skeleton"
                style={{ height: 168, borderRadius: 14 }}
              />
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
