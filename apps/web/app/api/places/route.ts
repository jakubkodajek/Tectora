/* Place lookup, proxied through our own server.
 *
 * Three reasons it does not go straight from the browser to Nominatim:
 *
 *   1. **Their rules.** Nominatim asks for an identifying User-Agent and at
 *      most one request a second. A browser cannot promise either, and the
 *      penalty for breaking them is being blocked outright.
 *   2. **Our users' addresses.** Every keystroke would otherwise reveal the
 *      user's IP to a third party.
 *   3. **A shared cache.** Roofers work in the same handful of towns, so most
 *      lookups have been made before.
 */

import { NextResponse } from 'next/server';
import { auth } from '@/auth';
import { hasDatabase } from '@/db';

const NOMINATIM = 'https://nominatim.openstreetmap.org/search';

/** Nominatim asks to be told who is calling. */
const USER_AGENT = 'Tectora/0.1 (roof calculator; kontakt@tectora.cz)';

/** At most one request a second, as their policy requires. */
const MIN_GAP_MS = 1100;

/** How long a result stays fresh. Towns do not move. */
const CACHE_TTL_MS = 24 * 3600 * 1000;

const REQUEST_TIMEOUT_MS = 5000;

export type Place = {
  name: string;
  lat: number;
  lon: number;
};

type Entry = { at: number; places: Place[] };

// Module-level, so it is shared by every request this instance serves.
const cache = new Map<string, Entry>();

/**
 * The cache must not grow without bound — every distinct query is a key, and
 * a patient script could feed it garbage until the process swaps. Maps keep
 * insertion order, so the first key is the oldest.
 */
const CACHE_MAX = 5000;

function remember(key: string, entry: Entry): void {
  if (cache.size >= CACHE_MAX) {
    const oldest = cache.keys().next().value;
    if (oldest !== undefined) cache.delete(oldest);
  }
  cache.set(key, entry);
}
let lastCall = 0;
/** Serialises outbound calls so the rate limit holds under concurrency. */
let queue: Promise<unknown> = Promise.resolve();

/*
 * How many callers may be waiting in that queue.
 *
 * Each one costs at least the mandated 1.1 s gap, so a tenth caller waits
 * eleven seconds for a suggestion — long past the point where they have
 * finished typing the town by hand, and long enough to tie up a serverless
 * invocation each. Beyond this the answer is "not now" rather than a queue
 * nobody is still watching.
 */
const QUEUE_MAX = 6;
let waiting = 0;

const normalise = (q: string) => q.trim().toLowerCase().replace(/\s+/g, ' ');

async function fetchPlaces(query: string): Promise<Place[]> {
  const url = new URL(NOMINATIM);
  url.searchParams.set('q', query);
  url.searchParams.set('format', 'jsonv2');
  url.searchParams.set('limit', '6');
  url.searchParams.set('addressdetails', '0');
  // Czech and Slovak first — that is where the work is.
  url.searchParams.set('countrycodes', 'cz,sk');
  url.searchParams.set('accept-language', 'cs');

  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
  try {
    const res = await fetch(url, {
      headers: { 'user-agent': USER_AGENT, accept: 'application/json' },
      signal: controller.signal,
    });
    if (!res.ok) return [];
    const raw = (await res.json()) as { display_name?: string; lat?: string; lon?: string }[];
    return raw
      .map((r) => ({
        name: String(r.display_name ?? ''),
        lat: Number(r.lat),
        lon: Number(r.lon),
      }))
      .filter((p) => p.name && Number.isFinite(p.lat) && Number.isFinite(p.lon));
  } finally {
    clearTimeout(timer);
  }
}

export async function GET(req: Request) {
  /*
   * Signed-in users only: an open proxy is someone else's rate limit to burn
   * through, and Nominatim blocks the caller, not the abuser.
   *
   * Without a database there is no sign-in to check — and that used to mean
   * the check was skipped entirely, so a demo deployment was an open geocoding
   * proxy on the public internet. It refuses instead: the location field falls
   * back to plain text, which is what it does whenever the lookup is
   * unavailable, and a demo without a suggester still works.
   */
  if (!hasDatabase()) {
    return NextResponse.json({ places: [], unavailable: true });
  }
  const session = await auth();
  if (!session?.user?.id) {
    return NextResponse.json({ places: [] }, { status: 401 });
  }

  const q = normalise(new URL(req.url).searchParams.get('q') ?? '');
  // Two letters match half the country; it is not worth a request.
  if (q.length < 3) return NextResponse.json({ places: [] });

  const hit = cache.get(q);
  if (hit && Date.now() - hit.at < CACHE_TTL_MS) {
    return NextResponse.json({ places: hit.places, cached: true });
  }

  if (waiting >= QUEUE_MAX) {
    // The field falls back to plain text, which is what it does whenever the
    // lookup is unavailable.
    return NextResponse.json({ places: [], unavailable: true });
  }

  // Each call waits for the previous one plus the mandated gap.
  waiting += 1;
  const run = queue.then(async () => {
    const wait = Math.max(0, MIN_GAP_MS - (Date.now() - lastCall));
    if (wait > 0) await new Promise((r) => setTimeout(r, wait));
    lastCall = Date.now();
    return fetchPlaces(q);
  });
  // The queue must survive a failure, or one bad call would block every later one.
  queue = run.catch(() => undefined);

  try {
    const places = await run;
    remember(q, { at: Date.now(), places });
    return NextResponse.json({ places });
  } catch {
    // The field falls back to plain text when this happens — a roofer with no
    // signal can still type the town by hand.
    return NextResponse.json({ places: [], unavailable: true });
  } finally {
    // Whether it answered or failed, this caller has left the queue.
    waiting -= 1;
  }
}
