/* Notifying open tabs that a project changed.
 *
 * What matters: a listener only hears about its own project, unsubscribing
 * really stops it, and one broken listener does not silence the rest.
 */

import { describe, expect, it, vi } from 'vitest';
import { listenerCount, publish, subscribe } from '@/lib/project-events';

const event = (projectId: string, viaMcp = false) => ({
  projectId,
  viaMcp,
  at: 1,
});

describe('subscribing', () => {
  it('delivers a change to the listeners of that project', () => {
    const heard = vi.fn();
    const off = subscribe('a', heard);

    publish(event('a', true));
    expect(heard).toHaveBeenCalledTimes(1);
    expect(heard.mock.calls[0][0].viaMcp).toBe(true);

    off();
  });

  it('does not wake a tab watching a different project', () => {
    const mine = vi.fn();
    const theirs = vi.fn();
    const offA = subscribe('a', mine);
    const offB = subscribe('b', theirs);

    publish(event('a'));
    expect(mine).toHaveBeenCalledTimes(1);
    expect(theirs).not.toHaveBeenCalled();

    offA();
    offB();
  });

  it('reaches every tab on the same project', () => {
    const one = vi.fn();
    const two = vi.fn();
    const offs = [subscribe('a', one), subscribe('a', two)];

    publish(event('a'));
    expect(one).toHaveBeenCalledTimes(1);
    expect(two).toHaveBeenCalledTimes(1);

    offs.forEach((f) => f());
  });
});

describe('unsubscribing', () => {
  it('really stops delivery, and cleans up after itself', () => {
    const heard = vi.fn();
    const off = subscribe('a', heard);
    expect(listenerCount('a')).toBe(1);

    off();
    expect(listenerCount('a'), 'no empty set is left behind').toBe(0);

    publish(event('a'));
    expect(heard).not.toHaveBeenCalled();
  });

  it('is safe to call twice', () => {
    const off = subscribe('a', vi.fn());
    off();
    expect(() => off()).not.toThrow();
  });
});

describe('a broken listener', () => {
  it('does not stop the others hearing about it', () => {
    const broken = vi.fn(() => {
      throw new Error('this tab is in a bad way');
    });
    const fine = vi.fn();
    const offs = [subscribe('a', broken), subscribe('a', fine)];

    expect(() => publish(event('a'))).not.toThrow();
    expect(fine, 'the healthy listener still heard it').toHaveBeenCalledTimes(1);

    offs.forEach((f) => f());
  });
});

describe('publishing to nobody', () => {
  it('is harmless', () => {
    expect(() => publish(event('nobody-is-watching'))).not.toThrow();
  });
});
