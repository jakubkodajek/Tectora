#!/usr/bin/env node
/* MCP server for Tectora.
 *
 * Two groups of tools:
 *
 *   CALCULATION — runs directly on `@tectora/core`. Needs neither network nor
 *                 an account, so the model can compute roofs immediately.
 *   PROJECTS    — reads and writes the library through the web app's API.
 *                 Requires a token from Settings → AI access.
 *
 * The scenario this exists for: a roofer sends Claude a technical report,
 * Claude reads the dimensions out of it, computes the quantities and saves
 * them into a project. The open page refreshes and the human just checks it.
 *
 * Two transports are available. stdio runs the server as a subprocess of the
 * client on one machine; nothing but the protocol may go to stdout, so
 * messages go to stderr. Stateless Streamable HTTP (TECTORA_MCP_TRANSPORT=http)
 * keeps no session between requests, which is what lets it run on serverless
 * and edge infrastructure.
 */

import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { hasToken } from './client.ts';
import {
  BASE_URL,
  HTTP_HOST,
  HTTP_PORT,
  MCP_PATH,
  SERVER_NAME,
  SERVER_VERSION,
  TRANSPORT,
} from './constants.ts';
import { registerCalculationTools } from './tools/calculate.ts';
import { registerProjectTools } from './tools/projects.ts';
import { startHttp, startStdio } from './transport.ts';

const server = new McpServer({ name: SERVER_NAME, version: SERVER_VERSION });

registerCalculationTools(server);
registerProjectTools(server);

async function main(): Promise<void> {
  if (TRANSPORT === 'http') {
    await startHttp(server);
  } else {
    await startStdio(server);
  }

  // Diagnostics on stderr — on stdio, stdout belongs to the protocol.
  console.error(
    TRANSPORT === 'http'
      ? `${SERVER_NAME} ${SERVER_VERSION} listening on http://${HTTP_HOST}:${HTTP_PORT}${MCP_PATH} (stateless).`
      : `${SERVER_NAME} ${SERVER_VERSION} running on stdio.`,
  );
  console.error(
    hasToken()
      ? `Project library: ${BASE_URL}`
      : 'No TECTORA_TOKEN — only the calculation tools are available.',
  );
}

main().catch((e: unknown) => {
  console.error('Failed to start the server:', e);
  process.exit(1);
});
