'use client';

/* Listening for changes made to the open project by someone — or something —
 * else.
 *
 * A change made by an AI is not applied silently. The user is told, and given
 * the option to look at it or to leave what they have; overwriting the canvas
 * under someone's hands is how work gets lost.
 */

import { useEffect, useState } from 'react';
import { isOwnWrite } from '@/lib/own-writes';

export type LiveChange = {
  viaMcp: boolean;
  at: number;
};

export function useLiveProject(projectId: string | null): {
  change: LiveChange | null;
  dismiss: () => void;
} {
  const [change, setChange] = useState<LiveChange | null>(null);

  useEffect(() => {
    if (!projectId) return;

    const source = new EventSource(`/api/projects/${projectId}/events`);
    source.onmessage = (e) => {
      try {
        const data = JSON.parse(e.data) as { viaMcp?: boolean; at?: number };
        // This tab's own autosave comes back over the stream too, and it is
        // not news. `lib/own-writes.ts` is what the two hooks agree through.
        if (isOwnWrite()) return;
        setChange({ viaMcp: Boolean(data.viaMcp), at: data.at ?? Date.now() });
      } catch {
        // A malformed frame is not worth disturbing the user over.
      }
    };
    // EventSource reconnects by itself; there is nothing useful to do on error.
    source.onerror = () => {};

    return () => source.close();
  }, [projectId]);

  return { change, dismiss: () => setChange(null) };
}
