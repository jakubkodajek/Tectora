// @vitest-environment jsdom
/* Undo and redo.
 *
 * The behaviour that matters is not "undo goes back one" but "one *what*".
 * Dragging a point across the canvas has to collapse into a single step, or
 * Ctrl+Z is useless. That is what most of this file checks.
 */

import { act, renderHook } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { useHistory } from '@/lib/use-history';

describe('undo and redo', () => {
  it('starts with nothing to undo', () => {
    const { result } = renderHook(() => useHistory('a'));
    expect(result.current.state).toBe('a');
    expect(result.current.canUndo).toBe(false);
    expect(result.current.canRedo).toBe(false);
  });

  it('walks back and forward through committed steps', () => {
    const { result } = renderHook(() => useHistory('a'));

    act(() => result.current.commit('b'));
    act(() => result.current.commit('c'));
    expect(result.current.state).toBe('c');

    act(() => result.current.undo());
    expect(result.current.state).toBe('b');
    act(() => result.current.undo());
    expect(result.current.state).toBe('a');
    expect(result.current.canUndo).toBe(false);

    act(() => result.current.redo());
    expect(result.current.state).toBe('b');
    act(() => result.current.redo());
    expect(result.current.state).toBe('c');
    expect(result.current.canRedo).toBe(false);
  });

  it('does nothing at the ends instead of breaking', () => {
    const { result } = renderHook(() => useHistory('a'));
    act(() => result.current.undo());
    act(() => result.current.undo());
    expect(result.current.state).toBe('a');
    act(() => result.current.redo());
    expect(result.current.state).toBe('a');
  });
});

describe('a drag is one step', () => {
  it('collapses a hundred movements into a single undo', () => {
    const { result } = renderHook(() => useHistory(0));

    // The first movement opens the step, the rest overwrite it.
    act(() => result.current.commit(1));
    for (let i = 2; i <= 100; i++) {
      act(() => result.current.replace(i));
    }
    expect(result.current.state).toBe(100);

    act(() => result.current.undo());
    expect(result.current.state, 'one undo returns to before the drag').toBe(0);
  });

  it('replace alone never creates a step', () => {
    const { result } = renderHook(() => useHistory('a'));
    act(() => result.current.replace('b'));
    act(() => result.current.replace('c'));
    expect(result.current.state).toBe('c');
    expect(result.current.canUndo, 'nothing was committed').toBe(false);
  });
});

describe('a new change abandons the redo branch', () => {
  it('drops what was undone', () => {
    const { result } = renderHook(() => useHistory('a'));
    act(() => result.current.commit('b'));
    act(() => result.current.undo());
    expect(result.current.canRedo).toBe(true);

    act(() => result.current.commit('different'));
    expect(result.current.canRedo, 'the old branch is gone').toBe(false);
    expect(result.current.state).toBe('different');

    act(() => result.current.undo());
    expect(result.current.state).toBe('a');
  });
});

describe('reset', () => {
  it('clears the history so an old project cannot be undone into a new one', () => {
    const { result } = renderHook(() => useHistory('a'));
    act(() => result.current.commit('b'));
    act(() => result.current.commit('c'));

    act(() => result.current.reset('loaded project'));
    expect(result.current.state).toBe('loaded project');
    expect(result.current.canUndo, 'the previous project is not reachable').toBe(false);
    expect(result.current.canRedo).toBe(false);
  });
});

describe('the history is bounded', () => {
  it('keeps the recent past and forgets the distant one', () => {
    const { result } = renderHook(() => useHistory(0));
    for (let i = 1; i <= 150; i++) {
      act(() => result.current.commit(i));
    }
    expect(result.current.state).toBe(150);

    // Walk all the way back; it stops at the oldest kept step rather than 0.
    for (let i = 0; i < 200; i++) act(() => result.current.undo());
    expect(result.current.canUndo).toBe(false);
    expect(result.current.state).toBeGreaterThan(0);
  });
});
