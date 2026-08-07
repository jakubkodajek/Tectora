'use client';

/* Listening for changes made to the open project by someone — or something —
 * else.
 *
 * A change made by an AI is not applied silently. The user is told, and given
 * the option to look at it or to leave what they have; overwriting the canvas
 * under someone's hands is how work gets lost.
 */

import { useEffect, useRef, useState } from 'react';

export type LiveChange = {
  viaMcp: boolean;
  at: number;
};

export function useLiveProject(projectId: string | null): {
  change: LiveChange | null;
  dismiss: () => void;
} {
  const [change, setChange] = useState<LiveChange | null>(null);
  // Writes made by this tab come back over the stream too; they are not news.
  const ownWriteUntil = useRef(0);

  useEffect(() => {
    if (!projectId) return;

    const source = new EventSource(`/api/projects/${projectId}/events`);
    source.onmessage = (e) => {
      try {
        const data = JSON.parse(e.data) as { viaMcp?: boolean; at?: number };
        if (Date.now() < ownWriteUntil.current) return;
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
