// @vitest-environment jsdom
/* Saving.
 *
 * The hook had one ref answering two different questions — WHAT to write and
 * WHETHER anything needs writing — so a change that did not touch the geometry
 * never reached the database. Renaming a project, adding a note, setting the
 * town: none of them saved, and the Save button and Ctrl+S both reported
 * success while doing nothing. That is the worst shape a bug can take, because
 * the interface says the work is safe.
 */

import { act, renderHook, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { EMPTY_BUILDING, type BuildingData } from '@tectora/core';

const saveProjectAction = vi.fn();
const getProjectAction = vi.fn();

vi.mock('@/lib/actions', () => ({
  saveProjectAction: (...args: unknown[]) => saveProjectAction(...args),
  getProjectAction: (...args: unknown[]) => getProjectAction(...args),
}));

const { useProject } = await import('@/lib/use-project');
const { isOwnWrite, resetOwnWrites } = await import('@/lib/own-writes');

const house = (): BuildingData => ({
  ...EMPTY_BUILDING,
  points: [
    [0, 0],
    [12, 0],
    [12, 8],
    [0, 8],
  ],
  edgeTypes: ['eave', 'eave', 'eave', 'eave'],
});

/** What the last save actually sent. */
const lastSave = () => saveProjectAction.mock.calls.at(-1)?.[0];

beforeEach(() => {
  resetOwnWrites();
  saveProjectAction.mockReset();
  saveProjectAction.mockResolvedValue({ ok: true, data: { id: 'new-id' } });
  getProjectAction.mockReset();
});

describe('a change that is not geometry', () => {
  it('renaming saves', async () => {
    const { result } = renderHook(() => useProject(null));

    act(() => result.current.setMeta((m) => ({ ...m, name: 'Dům Novák' })));
    await act(async () => {
      await result.current.writeNow();
    });

    expect(saveProjectAction).toHaveBeenCalledTimes(1);
    expect(lastSave().name).toBe('Dům Novák');
  });

  it('a note saves', async () => {
    const { result } = renderHook(() => useProject(null));

    act(() => result.current.setMeta((m) => ({ ...m, note: 'zadní strana mírnější' })));
    await act(async () => {
      await result.current.writeNow();
    });

    expect(lastSave().note).toBe('zadní strana mírnější');
  });

  it('a location saves, with its coordinates', async () => {
    const { result } = renderHook(() => useProject(null));

    act(() =>
      result.current.setMeta((m) => ({ ...m, location: 'Kuřim', lat: 49.3, lon: 16.5 })),
    );
    await act(async () => {
      await result.current.writeNow();
    });

    expect(lastSave().locationName).toBe('Kuřim');
    expect(lastSave().lat).toBeCloseTo(49.3, 5);
  });

  it('does not throw away geometry that was queued earlier', async () => {
    const { result } = renderHook(() => useProject(null));

    act(() => result.current.queue([house()], null));
    act(() => result.current.setMeta((m) => ({ ...m, name: 'Dům' })));
    await act(async () => {
      await result.current.writeNow();
    });

    expect(lastSave().data.buildings[0].points).toHaveLength(4);
    expect(lastSave().name).toBe('Dům');
  });
});

describe('when there is nothing to save', () => {
  it('saying so costs no request', async () => {
    const { result } = renderHook(() => useProject(null));

    await act(async () => {
      const ok = await result.current.writeNow();
      expect(ok).toBe(true);
    });

    expect(saveProjectAction).not.toHaveBeenCalled();
  });

  it('a second save straight after the first is a no-op', async () => {
    const { result } = renderHook(() => useProject(null));

    act(() => result.current.queue([house()], null));
    await act(async () => {
      await result.current.writeNow();
    });
    await act(async () => {
      await result.current.writeNow();
    });

    expect(saveProjectAction).toHaveBeenCalledTimes(1);
  });
});

describe('when the save fails', () => {
  it('the work stays unsaved, so the next attempt tries again', async () => {
    saveProjectAction.mockResolvedValue({ ok: false, error: 'unexpected' });
    const { result } = renderHook(() => useProject(null));

    act(() => result.current.queue([house()], null));
    await act(async () => {
      const ok = await result.current.writeNow();
      expect(ok).toBe(false);
    });
    expect(result.current.save.kind).toBe('error');

    // Second attempt: still has the work, and still sends the geometry.
    saveProjectAction.mockResolvedValue({ ok: true, data: { id: 'new-id' } });
    await act(async () => {
      await result.current.writeNow();
    });
    expect(saveProjectAction).toHaveBeenCalledTimes(2);
    expect(lastSave().data.buildings[0].points).toHaveLength(4);
  });
});

describe('a project that never had geometry', () => {
  it('still saves, with an empty building rather than nothing', async () => {
    // Someone types a name and hits Save before drawing anything. The old
    // code sent no request at all and reported success.
    const { result } = renderHook(() => useProject(null));

    act(() => result.current.setMeta((m) => ({ ...m, name: 'Zatím jen název' })));
    await act(async () => {
      await result.current.writeNow();
    });

    expect(lastSave().data.buildings).toHaveLength(1);
    expect(lastSave().data.buildings[0].points).toEqual([]);
  });

  it('keeps the id it was given, so the next save updates instead of forking', async () => {
    const { result } = renderHook(() => useProject(null));

    act(() => result.current.setMeta((m) => ({ ...m, name: 'Dům' })));
    await act(async () => {
      await result.current.writeNow();
    });
    expect(lastSave().id).toBeUndefined();

    await waitFor(() => expect(result.current.meta.id).toBe('new-id'));

    act(() => result.current.queue([house()], null));
    await act(async () => {
      await result.current.writeNow();
    });
    expect(lastSave().id).toBe('new-id');
  });
});

describe('this tab\'s own writes', () => {
  it('are marked, so the change stream does not report them back', async () => {
    /*
     * Every write is published to the project's event stream, and this tab
     * listens to it — so its own autosave came back as "someone changed this
     * project elsewhere", every two seconds, while drawing. `useLiveProject`
     * had a guard for exactly this and nothing ever set the value it checked.
     */
    const { result } = renderHook(() => useProject(null));
    expect(isOwnWrite()).toBe(false);

    act(() => result.current.queue([house()], null));
    await act(async () => {
      await result.current.writeNow();
    });

    expect(isOwnWrite()).toBe(true);
  });

  it('a failed write is marked too — the event fired either way', async () => {
    saveProjectAction.mockResolvedValue({ ok: false, error: 'unexpected' });
    const { result } = renderHook(() => useProject(null));

    act(() => result.current.queue([house()], null));
    await act(async () => {
      await result.current.writeNow();
    });

    expect(isOwnWrite()).toBe(true);
  });

  it('a save that never happened marks nothing', async () => {
    const { result } = renderHook(() => useProject(null));
    await act(async () => {
      await result.current.writeNow();
    });
    expect(isOwnWrite()).toBe(false);
  });
});
