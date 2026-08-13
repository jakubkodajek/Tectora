/* Verifies the MCP server against the real protocol and against the rules
 * from the guide.
 *
 * It talks over stdio exactly like any MCP client would — nothing is faked;
 * this is the path Claude will actually take.
 *
 *   node scripts/smoke.ts
 */

import { spawn } from 'node:child_process';
import { request } from 'node:http';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const server = spawn('node', [join(here, '..', 'src', 'index.ts')], {
  // stderr is discarded — the server writes diagnostics there, as it should.
  stdio: ['pipe', 'pipe', 'ignore'],
  env: { ...process.env, TECTORA_TOKEN: '' },
});

type Rpc = { id?: number; result?: Record<string, unknown> };

let buffer = '';
const waiting = new Map<number, (msg: Rpc) => void>();

server.stdout.on('data', (chunk: Buffer) => {
  buffer += chunk.toString();
  let nl: number;
  while ((nl = buffer.indexOf('\n')) >= 0) {
    const line = buffer.slice(0, nl).trim();
    buffer = buffer.slice(nl + 1);
    if (!line) continue;
    const msg = JSON.parse(line) as Rpc;
    if (typeof msg.id === 'number' && waiting.has(msg.id)) {
      waiting.get(msg.id)!(msg);
      waiting.delete(msg.id);
    }
  }
});

let nextId = 1;
function call(method: string, params: unknown = {}): Promise<Rpc> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(
      () => reject(new Error(`${method} did not respond within 10 s`)),
      10_000,
    );
    waiting.set(id, (msg) => {
      clearTimeout(timer);
      resolve(msg);
    });
    server.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`);
  });
}

const fails: string[] = [];
const check = (ok: boolean, what: string) => {
  console.log(`${ok ? '✓' : '✗'} ${what}`);
  if (!ok) fails.push(what);
};

/* --- handshake ----------------------------------------------------------- */

await call('initialize', {
  protocolVersion: '2024-11-05',
  capabilities: {},
  clientInfo: { name: 'smoke', version: '0' },
});
server.stdin.write(
  `${JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' })}\n`,
);

/* --- what the server reports about its tools ----------------------------- */

type ToolInfo = {
  name: string;
  title?: string;
  description?: string;
  inputSchema?: { properties?: Record<string, unknown>; additionalProperties?: boolean };
  outputSchema?: unknown;
  annotations?: Record<string, boolean>;
};

const listed = await call('tools/list');
const tools = (listed.result?.tools ?? []) as ToolInfo[];
console.log(`\nThe server reports ${tools.length} tools.\n`);

const EXPECTED = [
  'tectora_calculate_from_template',
  'tectora_calculate_from_footprint',
  'tectora_calculate_project',
  'tectora_dormer_kinds',
  'tectora_list_projects',
  'tectora_get_project',
  'tectora_save_project',
  'tectora_export_report',
];
const names = tools.map((t) => t.name);
for (const e of EXPECTED) check(names.includes(e), `tool ${e}`);

console.log('\n--- what the guide requires ---');

check(
  names.every((n) => n.startsWith('tectora_')),
  'every name carries the service prefix',
);
check(
  names.every((n) => /^[a-z][a-z0-9_]*$/.test(n)),
  'names are snake_case',
);
check(tools.every((t) => Boolean(t.title)), 'every tool has a title');
check(
  tools.every((t) => (t.description?.length ?? 0) > 200),
  'descriptions are detailed (over 200 characters)',
);
check(
  tools.every((t) => t.annotations && 'readOnlyHint' in t.annotations),
  'every tool has annotations',
);
check(tools.every((t) => Boolean(t.outputSchema)), 'every tool has an outputSchema');
check(
  tools.every((t) => t.inputSchema?.additionalProperties === false),
  'inputs are strict — an unknown parameter is refused',
);

// Annotations must match real behaviour, not be filled in blindly.
const write = tools.find((t) => t.name === 'tectora_save_project');
const read = tools.find((t) => t.name === 'tectora_calculate_from_template');
check(write?.annotations?.readOnlyHint === false, 'saving does not claim to be read-only');
check(write?.annotations?.destructiveHint === true, 'saving declares itself destructive');
check(read?.annotations?.readOnlyHint === true, 'calculation declares itself read-only');
check(read?.annotations?.openWorldHint === false, 'calculation reaches nowhere external');

// Pagination should be visible in the schema, not only in the response.
const listing = tools.find((t) => t.name === 'tectora_list_projects');
const props = Object.keys(listing?.inputSchema?.properties ?? {});
check(
  props.includes('limit') && props.includes('offset'),
  'the listing paginates (limit, offset)',
);
check(
  tools.every((t) =>
    Object.keys(t.inputSchema?.properties ?? {}).includes('response_format'),
  ),
  'every tool offers markdown and json',
);

/* --- an actual calculation ----------------------------------------------- */

console.log('\n--- calculation ---');

type CallResult = {
  result: {
    content: { text: string }[];
    structuredContent?: Record<string, number>;
    isError?: boolean;
  };
};

const callTool = async (name: string, args: Record<string, unknown>) =>
  (await call('tools/call', { name, arguments: args })) as unknown as CallResult;

// Gable roof 12 × 8 @ 35°: area = 12·8 / cos 35° = 117.194 m²
const template = await callTool('tectora_calculate_from_template', {
  template: 'gable',
  length_m: 12,
  width_m: 8,
  pitch_deg: 35,
});
const s = template.result.structuredContent!;
check(
  Math.abs(s.roof_area_m2 - (12 * 8) / Math.cos((35 * Math.PI) / 180)) < 0.01,
  `gable roof 12 × 8 @ 35° gives ${s.roof_area_m2} m²`,
);
check(Math.abs(s.ridge_m - 12) < 0.01, `ridge ${s.ridge_m} m`);
check(
  template.result.content[0].text.startsWith('#'),
  'the default response shape is markdown',
);

// The same thing as JSON must give the same figure.
const asJson = await callTool('tectora_calculate_from_template', {
  template: 'gable',
  length_m: 12,
  width_m: 8,
  pitch_deg: 35,
  response_format: 'json',
});
check(
  JSON.parse(asJson.result.content[0].text).roof_area_m2 === s.roof_area_m2,
  'json gives the same number as markdown',
);

// The same shape via a footprint with gables must give the same figure.
const footprint = await callTool('tectora_calculate_from_footprint', {
  footprint: [[0, 0], [12, 0], [12, 8], [0, 8]],
  pitch_deg: 35,
  edge_types: ['eave', 'gable', 'eave', 'gable'],
});
check(
  Math.abs(footprint.result.structuredContent!.roof_area_m2 - s.roof_area_m2) < 0.01,
  'the footprint gives the same area as the template',
);

/* --- what must be refused ------------------------------------------------ */

console.log('\n--- refusals ---');

const selfCrossing = await callTool('tectora_calculate_from_footprint', {
  footprint: [[0, 0], [10, 10], [10, 0], [0, 10]],
  pitch_deg: 35,
});
check(selfCrossing.result.isError === true, 'a self-intersecting outline is refused');

const mismatched = await callTool('tectora_calculate_from_footprint', {
  footprint: [[0, 0], [12, 0], [12, 8], [0, 8]],
  pitch_deg: 35,
  edge_types: ['eave', 'gable'],
});
check(
  mismatched.result.isError === true &&
    /same length/.test(mismatched.result.content[0].text),
  'a mismatched edge-type count is refused with advice',
);

const typo = await callTool('tectora_calculate_from_template', {
  template: 'gable',
  length_m: 12,
  width_m: 8,
  pitch_deg: 35,
  back_pitchh_deg: 20,
});
check(typo.result.isError === true, 'a typo in a parameter name is refused');

const noToken = await callTool('tectora_list_projects', {});
check(
  noToken.result.isError === true &&
    /TECTORA_TOKEN/.test(noToken.result.content[0].text),
  'without a token it says where to get one',
);

server.kill();

/* --- stateless HTTP transport -------------------------------------------- */

console.log('\n--- stateless HTTP ---');

const httpServer = spawn('node', [join(here, '..', 'src', 'index.ts')], {
  stdio: ['ignore', 'ignore', 'ignore'],
  env: { ...process.env, TECTORA_MCP_TRANSPORT: 'http', PORT: '3399' },
});

// Give it a moment to bind the port.
await new Promise((r) => setTimeout(r, 700));

const MCP_URL = 'http://127.0.0.1:3399/mcp';
const post = async (body: unknown) =>
  fetch(MCP_URL, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      accept: 'application/json, text/event-stream',
    },
    body: JSON.stringify(body),
  });

try {
  // A stateless server must answer a plain initialize without any session.
  const init = await post({
    jsonrpc: '2.0',
    id: 1,
    method: 'initialize',
    params: {
      protocolVersion: '2025-06-18',
      capabilities: {},
      clientInfo: { name: 'smoke-http', version: '0' },
    },
  });
  check(init.ok, `initialize over HTTP answered ${init.status}`);
  check(
    init.headers.get('mcp-session-id') === null,
    'no session id is issued — the server is stateless',
  );

  // A second, independent request must work without carrying anything over.
  // A page in a browser must not be able to reach a local server that holds
  // a token. Both of these are refused before the request is even parsed.
  // `fetch` refuses to set Host — it is a forbidden header there — so the
  // rebinding case goes through the raw client, which is what an attacker
  // would be using anyway.
  const rebindStatus = await new Promise<number>((resolve, reject) => {
    const r = request(
      {
        host: '127.0.0.1',
        port: 3399,
        path: '/mcp',
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          accept: 'application/json, text/event-stream',
          // It arrives on loopback, but claims to be somewhere else.
          host: 'evil.example',
        },
      },
      (r2) => {
        r2.resume();
        resolve(r2.statusCode ?? 0);
      },
    );
    r.on('error', reject);
    r.end(JSON.stringify({ jsonrpc: '2.0', id: 9, method: 'tools/list' }));
  });
  check(rebindStatus === 403, `a rebound Host is refused (${rebindStatus})`);

  const crossSite = await fetch(MCP_URL, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      accept: 'application/json, text/event-stream',
      origin: 'https://evil.example',
    },
    body: JSON.stringify({ jsonrpc: '2.0', id: 10, method: 'tools/list' }),
  });
  check(crossSite.status === 403, `a cross-site Origin is refused (${crossSite.status})`);

  const listed2 = await post({ jsonrpc: '2.0', id: 2, method: 'tools/list' });
  const body2 = await listed2.json();
  check(
    Array.isArray(body2?.result?.tools) && body2.result.tools.length === EXPECTED.length,
    `tools/list over HTTP returned ${body2?.result?.tools?.length} tools`,
  );

  const bad = await post({ jsonrpc: '2.0', id: 3, method: 'nonexistent/method' });
  check(bad.status < 500, `an unknown method does not crash the server (${bad.status})`);
} catch (e) {
  check(false, `HTTP transport: ${(e as Error).message}`);
} finally {
  httpServer.kill();
}

console.log(
  fails.length === 0
    ? '\n✓ both transports work'
    : `\n✗ ${fails.length} failures:\n  ${fails.join('\n  ')}`,
);
process.exit(fails.length === 0 ? 0 : 1);
