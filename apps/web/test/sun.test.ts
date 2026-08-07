import { describe, expect, it } from 'vitest';
import { sunDirection, sunPosition } from '@/lib/sun';

/* The sun over Brno.
 *
 * 49.20 N, 16.61 E. The checks are against what the sky actually does rather
 * than against the formula's own output: a solstice noon is high, a
 * midwinter noon is low, and noon is due south. Getting the sign of the
 * longitude wrong would pass a self-consistency check and put the shadow on
 * the wrong side of the house.
 */

const BRNO = { lat: 49.2, lon: 16.61 };
const deg = (rad: number): number => (rad * 180) / Math.PI;

describe('the sun', () => {
  it('stands high at midsummer noon', () => {
    // Solar noon at 16.61 E falls near 10:53 UTC — an hour and six minutes
    // ahead of Greenwich. Summer altitude there is 90 - 49.2 + 23.44 ≈ 64°.
    const s = sunPosition(BRNO.lat, BRNO.lon, new Date('2026-06-21T10:53:00Z'));
    expect(deg(s.altitude)).toBeGreaterThan(60);
    expect(deg(s.altitude)).toBeLessThan(66);
  });

  it('barely gets up at midwinter noon', () => {
    // 90 - 49.2 - 23.44 ≈ 17°.
    const s = sunPosition(BRNO.lat, BRNO.lon, new Date('2026-12-21T10:53:00Z'));
    expect(deg(s.altitude)).toBeGreaterThan(14);
    expect(deg(s.altitude)).toBeLessThan(21);
  });

  it('is due south at noon', () => {
    const s = sunPosition(BRNO.lat, BRNO.lon, new Date('2026-06-21T10:53:00Z'));
    expect(deg(s.azimuth)).toBeGreaterThan(170);
    expect(deg(s.azimuth)).toBeLessThan(190);
  });

  it('is below the horizon in the middle of the night', () => {
    const s = sunPosition(BRNO.lat, BRNO.lon, new Date('2026-01-15T23:30:00Z'));
    expect(s.altitude).toBeLessThan(0);
  });

  it('points somewhere, always', () => {
    const s = sunPosition(BRNO.lat, BRNO.lon, new Date('2026-04-02T08:00:00Z'));
    const [x, y, z] = s.towards;
    expect(Math.hypot(x, y, z)).toBeCloseTo(1, 6);
  });

  it('rises in the east and sets in the west', () => {
    const morning = sunPosition(BRNO.lat, BRNO.lon, new Date('2026-06-21T05:00:00Z'));
    const evening = sunPosition(BRNO.lat, BRNO.lon, new Date('2026-06-21T18:00:00Z'));
    // x is east: positive in the morning, negative in the evening.
    expect(morning.towards[0]).toBeGreaterThan(0);
    expect(evening.towards[0]).toBeLessThan(0);
  });
});

describe('the light in the view', () => {
  it('falls back to an afternoon sun without a location', () => {
    const d = sunDirection(null, null, new Date('2026-06-21T10:53:00Z'));
    expect(d[2]).toBeGreaterThan(0);
    expect(Math.hypot(d[0], d[1], d[2])).toBeCloseTo(1, 2);
  });

  it('lifts the sun off the horizon at night', () => {
    // Otherwise the shadows run to the edge of the world and the model reads
    // as a silhouette — or, at true midnight, as nothing at all.
    const d = sunDirection(BRNO.lat, BRNO.lon, new Date('2026-01-15T23:30:00Z'));
    expect(d[2]).toBeGreaterThan(0.3);
  });

  it('keeps the real direction when the sun is properly up', () => {
    const when = new Date('2026-06-21T14:00:00Z');
    const d = sunDirection(BRNO.lat, BRNO.lon, when);
    expect(d).toEqual(sunPosition(BRNO.lat, BRNO.lon, when).towards);
  });
});
