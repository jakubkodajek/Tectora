/* Client for the web app's API.
 *
 * The single place that touches the network — timeouts, headers and turning
 * status codes into a sentence live here, not copy-pasted across the tools.
 */

import { BASE_URL, REQUEST_TIMEOUT_MS, TOKEN } from './constants.ts';

export class ApiError extends Error {
  /* The property is assigned by hand: Node runs our TypeScript by stripping
     types, and it does not support the `constructor(readonly hint)` shorthand. */

  /** What to do about it — the model receives this along with the error. */
  hint?: string;

  constructor(message: string, hint?: string) {
    super(message);
    this.hint = hint;
  }
}

export class MissingTokenError extends ApiError {
  constructor() {
    super(
      'No access token, so the project library is out of reach.',
      'Generate one in Tectora under Settings → AI access and pass it to the ' +
        'server in the TECTORA_TOKEN environment variable. The calculation ' +
        'tools work without it.',
    );
  }
}

/** Is the project library reachable? Tells you what is worth attempting. */
export const hasToken = (): boolean => Boolean(TOKEN);

export async function api<T>(
  path: string,
  init?: { method?: 'GET' | 'POST'; body?: unknown },
): Promise<T> {
  if (!TOKEN) throw new MissingTokenError();

  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);

  let res: Response;
  try {
    res = await fetch(`${BASE_URL}/api/mcp${path}`, {
      method: init?.method ?? 'GET',
      headers: {
        'content-type': 'application/json',
        authorization: `Bearer ${TOKEN}`,
      },
      body: init?.body === undefined ? undefined : JSON.stringify(init.body),
      signal: controller.signal,
    });
  } catch (e) {
    if ((e as Error).name === 'AbortError') {
      throw new ApiError(
        `Tectora did not respond within ${REQUEST_TIMEOUT_MS / 1000} seconds.`,
        `Try again, or check that the app at ${BASE_URL} is running.`,
      );
    }
    throw new ApiError(
      `Could not connect to ${BASE_URL}.`,
      'Check the TECTORA_URL variable and that the app is running.',
    );
  } finally {
    clearTimeout(timer);
  }

  if (!res.ok) throw translate(res.status);
  return (await res.json()) as T;
}

/** Turns a status code into a sentence that says what to do next. */
function translate(status: number): ApiError {
  switch (status) {
    case 401:
      return new ApiError(
        'The token is invalid or has been revoked.',
        'Generate a new one under Settings → AI access.',
      );
    case 403:
      return new ApiError(
        'You do not have permission for this project.',
        'Ask its owner to share it with you.',
      );
    case 404:
      return new ApiError(
        'No such project, or you cannot see it.',
        'Check the identifier with the tectora_list_projects tool.',
      );
    case 429:
      return new ApiError(
        'Too many requests in a row.',
        'Wait a moment and try again.',
      );
    default:
      return new ApiError(
        `Tectora responded with error ${status}.`,
        'If it keeps happening, check the application log.',
      );
  }
}
