/** Shared constants of the MCP server. */

export const SERVER_NAME = 'tectora-mcp-server';
export const SERVER_VERSION = '0.1.0';

/** Address of the web app used for the project library. */
export const BASE_URL = process.env.TECTORA_URL ?? 'http://localhost:3000';

/** Token for library access. Without it only the calculation tools work. */
export const TOKEN = process.env.TECTORA_TOKEN;

/**
 * Cap on response length in characters. Anything longer is truncated and said
 * so — otherwise one call would swallow half the model's context.
 */
export const CHARACTER_LIMIT = 25_000;

/** How many projects to return when the caller does not say otherwise. */
export const DEFAULT_PAGE_SIZE = 25;

/** How long to wait for the app before giving up. */
export const REQUEST_TIMEOUT_MS = 30_000;

/**
 * Which transport to run: 'stdio' (default, a local subprocess) or 'http'
 * (stateless Streamable HTTP for serverless and edge deployments).
 */
export const TRANSPORT = process.env.TECTORA_MCP_TRANSPORT === 'http' ? 'http' : 'stdio';

export const HTTP_PORT = Number(process.env.PORT ?? 3333);

/**
 * Loopback by default. A local server has no business listening on every
 * interface; a hosted deployment sets this explicitly.
 */
export const HTTP_HOST = process.env.TECTORA_MCP_HOST ?? '127.0.0.1';

export const MCP_PATH = '/mcp';

/**
 * Hosts this server will answer to, for DNS-rebinding protection.
 *
 * The attack it stops: a page the user has open in a browser resolves
 * `evil.example` to 127.0.0.1 and POSTs to the local server. The server holds
 * a Tectora token, so without this check a random website would be reading
 * the roofer's project library. Binding to loopback does not help — the
 * browser is on loopback too.
 *
 * A hosted deployment sets its own domain here, comma separated.
 */
export const ALLOWED_HOSTS: string[] = (
  process.env.TECTORA_MCP_ALLOWED_HOSTS ??
  `localhost,127.0.0.1,[::1],localhost:${HTTP_PORT},127.0.0.1:${HTTP_PORT},[::1]:${HTTP_PORT}`
)
  .split(',')
  .map((h) => h.trim().toLowerCase())
  .filter(Boolean);

/**
 * Browser origins allowed to call this server. Empty by default: an MCP
 * client is not a web page and sends no Origin, so anything that does send
 * one is a browser doing something nobody asked for.
 */
export const ALLOWED_ORIGINS: string[] = (process.env.TECTORA_MCP_ALLOWED_ORIGINS ?? '')
  .split(',')
  .map((o) => o.trim().toLowerCase())
  .filter(Boolean);
