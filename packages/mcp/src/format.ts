/* Response formatting — shared by every tool so nothing is duplicated.
 *
 * Each tool can return the same content in two shapes:
 *   markdown — for a human, and for a model that just reads
 *   json     — for programmatic processing
 *
 * Structured data always goes along in `structuredContent`, so a client never
 * has to parse the text.
 */

import { z } from 'zod';
import { CHARACTER_LIMIT } from './constants.ts';

export const ResponseFormat = z.enum(['markdown', 'json']);
export type ResponseFormat = z.infer<typeof ResponseFormat>;

export const responseFormatField = ResponseFormat.default('markdown').describe(
  "Response shape: 'markdown' to read, 'json' for programmatic processing.",
);

/** Rounds to millimetres. More digits are just noise on a building site. */
export const mm = (n: number): number => Math.round(n * 1000) / 1000;

/** A number in Czech notation, with a decimal comma. */
export const cz = (n: number, d = 2): string => n.toFixed(d).replace('.', ',');

export type ToolResult = {
  content: { type: 'text'; text: string }[];
  structuredContent?: Record<string, unknown>;
  isError?: boolean;
};

/**
 * Assembles a response. When the text exceeds the cap it is truncated and an
 * explanation is appended — a silently cut response is worse than none.
 */
export function reply(
  data: Record<string, unknown>,
  markdown: string,
  format: ResponseFormat,
): ToolResult {
  let text = format === 'json' ? JSON.stringify(data, null, 2) : markdown;

  if (text.length > CHARACTER_LIMIT) {
    text =
      text.slice(0, CHARACTER_LIMIT) +
      `\n\n… The response was truncated from ${text.length} to ${CHARACTER_LIMIT} ` +
      'characters. Narrow the query, or ask for a smaller page with `limit`.';
  }

  return { content: [{ type: 'text', text }], structuredContent: data };
}

/** A tool error. Returned inside the result, not as a protocol error. */
export function fail(message: string, hint?: string): ToolResult {
  return {
    content: [{ type: 'text', text: hint ? `${message}\n\n${hint}` : message }],
    isError: true,
  };
}

/** A "label: value" table for the markdown shape of the quantities. */
export function table(rows: [string, string][]): string {
  return rows.map(([k, v]) => `- **${k}**: ${v}`).join('\n');
}
