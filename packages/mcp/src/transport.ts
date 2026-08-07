/* Transports.
 *
 * stdio — the server runs as a subprocess of the client on one machine.
 *         Simple, no network, the default for local use.
 *
 * http  — stateless Streamable HTTP. Every request carries everything the
 *         server needs, no session is kept between them, so the process can
 *         run on serverless or edge infrastructure and scale horizontally.
 *         This is the request/response shape the MCP spec moved to; the
 *         SDK exposes it via `sessionIdGenerator: undefined` together with
 *         `enableJsonResponse: true`.
 *
 * A stateless server must build a FRESH transport for every request. Sharing
 * one would let request ids from different callers collide.
 */

import { createServer, type IncomingMessage, type ServerResponse } from 'node:http';
import type { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { StdioServerTransport } from '@modelcontextprotocol/sdk/server/stdio.js';
import { StreamableHTTPServerTransport } from '@modelcontextprotocol/sdk/server/streamableHttp.js';
import { HTTP_HOST, HTTP_PORT, MCP_PATH } from './constants.ts';

export async function startStdio(server: McpServer): Promise<void> {
  await server.connect(new StdioServerTransport());
}

/** Reads the whole request body. Requests here are small JSON-RPC messages. */
function readBody(req: IncomingMessage): Promise<unknown> {
  return new Promise((resolve, reject) => {
    const chunks: Buffer[] = [];
    let size = 0;
    req.on('data', (c: Buffer) => {
      size += c.length;
      // A JSON-RPC call is never megabytes; refuse rather than buffer forever.
      if (size > 4_000_000) {
        reject(new Error('Request body too large.'));
        req.destroy();
        return;
      }
      chunks.push(c);
    });
    req.on('end', () => {
      const raw = Buffer.concat(chunks).toString();
      try {
        resolve(raw.length === 0 ? undefined : JSON.parse(raw));
      } catch {
        reject(new Error('Body is not valid JSON.'));
      }
    });
    req.on('error', reject);
  });
}

const json = (res: ServerResponse, status: number, body: unknown): void => {
  res.writeHead(status, { 'content-type': 'application/json' });
  res.end(JSON.stringify(body));
};

export async function startHttp(server: McpServer): Promise<void> {
  const http = createServer(async (req: IncomingMessage, res: ServerResponse) => {
    if (req.url !== MCP_PATH) {
      json(res, 404, { error: `Nothing here. The endpoint is ${MCP_PATH}.` });
      return;
    }
    if (req.method !== 'POST') {
      json(res, 405, { error: 'Only POST is accepted on this endpoint.' });
      return;
    }

    try {
      const body = await readBody(req);

      // A fresh transport per request — that is what stateless means. Sharing
      // one would let request ids from different callers collide.
      const transport = new StreamableHTTPServerTransport({
        sessionIdGenerator: undefined,
        enableJsonResponse: true,
      });
      res.on('close', () => void transport.close());

      await server.connect(transport);
      await transport.handleRequest(req, res, body);
    } catch (e) {
      // The message goes to the log, not to the caller — it could leak internals.
      console.error('Error handling an MCP request:', e);
      if (!res.headersSent) json(res, 400, { error: 'Malformed request.' });
    }
  });

  await new Promise<void>((resolve) => {
    // Bound to the loopback address by default: a local server has no business
    // listening on every interface.
    http.listen(HTTP_PORT, HTTP_HOST, resolve);
  });
}
