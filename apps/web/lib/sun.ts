/* Where the sun is.
 *
 * The project already knows its town, and a town is a latitude and a
 * longitude — so the shadow on the model can be the shadow the roof will
 * actually cast, rather than a light placed wherever looked nice. That is the
 * difference between a picture and something a roofer can argue with.
 *
 * The algorithm is the standard low-precision solar position: good to about
 * a hundredth of a degree, which is far past what a shadow on a screen can
 * show. Angles are radians inside, the result is a direction vector in the
 * engine's frame — x east, y north, z up.
 */

const rad = (deg: number): number => (deg * Math.PI) / 180;

/** Days since J2000.0 (2000-01-01 12:00 UTC). */
const daysSinceJ2000 = (date: Date): number =>
  date.getTime() / 86_400_000 - 10_957.5;

export type SunPosition = {
  /** Above the horizon [rad]. Negative means the sun has set. */
  altitude: number;
  /** Clockwise from north [rad]. */
  azimuth: number;
  /** Unit vector pointing *from* the ground *towards* the sun. */
  towards: readonly [number, number, number];
};

/**
 * The sun's position for a place and a moment.
 *
 * @param latDeg  latitude, north positive
 * @param lonDeg  longitude, east positive
 */
export function sunPosition(latDeg: number, lonDeg: number, when: Date): SunPosition {
  const d = daysSinceJ2000(when);

  // Where the sun is along its yearly path.
  const meanAnomaly = rad(357.5291 + 0.98560028 * d);
  const centre =
    rad(1.9148) * Math.sin(meanAnomaly) +
    rad(0.02) * Math.sin(2 * meanAnomaly) +
    rad(0.0003) * Math.sin(3 * meanAnomaly);
  const eclipticLongitude = meanAnomaly + centre + rad(102.9372) + Math.PI;

  // …and how that maps onto the sky, given the tilt of the Earth.
  const obliquity = rad(23.4397);
  const declination = Math.asin(Math.sin(obliquity) * Math.sin(eclipticLongitude));
  const rightAscension = Math.atan2(
    Math.cos(obliquity) * Math.sin(eclipticLongitude),
    Math.cos(eclipticLongitude),
  );

  const siderealTime = rad(280.16 + 360.9856235 * d) + rad(lonDeg);
  const hourAngle = siderealTime - rightAscension;

  const lat = rad(latDeg);
  const altitude = Math.asin(
    Math.sin(lat) * Math.sin(declination) +
      Math.cos(lat) * Math.cos(declination) * Math.cos(hourAngle),
  );
  // Measured from due north, increasing to the east, the way a compass reads.
  const azimuth =
    Math.atan2(
      Math.sin(hourAngle),
      Math.cos(hourAngle) * Math.sin(lat) - Math.tan(declination) * Math.cos(lat),
    ) + Math.PI;

  return {
    altitude,
    azimuth,
    towards: [
      Math.cos(altitude) * Math.sin(azimuth),
      Math.cos(altitude) * Math.cos(azimuth),
      Math.sin(altitude),
    ],
  };
}

/**
 * The sun, or a stand-in for it.
 *
 * A project without a location, or one being drawn at night, still has to be
 * lit — an unlit model is not a truthful picture of anything, just a black
 * one. In that case the light comes from the south-west at 40°, which is
 * where the sun would be on a Central European afternoon.
 */
export function sunDirection(
  lat: number | null,
  lon: number | null,
  when: Date,
): readonly [number, number, number] {
  const FALLBACK = [-0.54, -0.54, 0.64] as const;
  if (lat === null || lon === null) return FALLBACK;

  const sun = sunPosition(lat, lon, when);
  // Below about 5° the shadows stretch to the edge of the world and the model
  // reads as a silhouette. Keep the direction, raise the sun.
  if (sun.altitude < rad(5)) {
    const horizontal = Math.hypot(sun.towards[0], sun.towards[1]) || 1;
    const k = Math.cos(rad(20)) / horizontal;
    return [sun.towards[0] * k, sun.towards[1] * k, Math.sin(rad(20))];
  }
  return sun.towards;
}
