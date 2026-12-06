// The findings panel's reads and acts (fix-b1 K6, TEST-004): only the
// newest answer is shown, a refused act is said and the check read again,
// and after a failed read nothing the panel no longer vouches for stays in
// the plan or the banner.
import { describe, expect, it } from "vitest";
import { createCheckFlow, rereadAtExpiry, vouched } from "./checkflow";

/** A promise the test resolves or rejects by hand. */
function held<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function harness() {
  const reads: ReturnType<typeof held<string>>[] = [];
  const log: string[] = [];
  const flow = createCheckFlow<string>({
    read: () => {
      const h = held<string>();
      reads.push(h);
      return h.promise;
    },
    alive: () => true,
    show: (s) => log.push(`show ${s}`),
    failed: (e) => log.push(`failed ${String(e)}`),
    refused: (e) => log.push(`refused ${String(e)}`),
    busy: (b) => log.push(`busy ${b}`),
  });
  return { flow, reads, log };
}

const settle = () => new Promise((r) => setTimeout(r, 0));

describe("check reads and acts (fix-b1 TEST-004)", () => {
  it("shows only the newest read's answer", async () => {
    const { flow, reads, log } = harness();
    const a = flow.read();
    const b = flow.read();
    reads[1].resolve("new");
    reads[0].resolve("old");
    await Promise.all([a, b]);
    expect(log).toEqual(["show new"]);
  });

  it("never lets an older read replace the answer of the user's act", async () => {
    const { flow, reads, log } = harness();
    const r = flow.read();
    await flow.act(async () => "after the act");
    reads[0].resolve("before the act");
    await r;
    expect(log.filter((l) => l.startsWith("show"))).toEqual(["show after the act"]);
  });

  it("says a refused act and reads the check again", async () => {
    const { flow, reads, log } = harness();
    await flow.act(async () => {
      throw "no_such_finding";
    });
    expect(log).toContain("refused no_such_finding");
    expect(reads.length).toBe(1);
    reads[0].resolve("read again");
    await settle();
    expect(log).toContain("show read again");
  });

  it("runs one act at a time", async () => {
    const { flow, log } = harness();
    const h = held<string>();
    const first = flow.act(() => h.promise);
    let second = false;
    await flow.act(async () => {
      second = true;
      return "x";
    });
    expect(second).toBe(false);
    h.resolve("one");
    await first;
    expect(log).toEqual(["busy true", "show one", "busy false"]);
  });

  it("says a failed newest read", async () => {
    const { flow, reads, log } = harness();
    const r = flow.read();
    reads[0].reject("io");
    await r;
    expect(log).toEqual(["failed io"]);
  });
});

describe("what a failed read leaves in the plan and the banner (fix-b1 K6, ARCH-003, UI-005)", () => {
  it("is nothing: the marks and the findings line follow the panel", () => {
    expect(vouched("state", null)).toBe("state");
    expect(vouched("state", { code: "io" })).toBe(null);
    expect(vouched(null, null)).toBe(null);
  });
});

describe("the panel reads the check again when it expires (fix-m1 ERR-002)", () => {
  const open = (expires_ms: number) => ({ open: { expires_ms } });
  it("waits until a second after the open check's expiry", () => {
    expect(rereadAtExpiry(open(10_000), 4_000)).toBe(7_000);
  });
  it("reads again soon when the expiry is past, and never for no open check", () => {
    expect(rereadAtExpiry(open(1_000), 9_000)).toBe(1_000);
    expect(rereadAtExpiry({ open: null }, 0)).toBeNull();
    expect(rereadAtExpiry(null, 0)).toBeNull();
    expect(rereadAtExpiry(open(Number.NaN), 0)).toBeNull();
  });
  it("keeps a far expiry within what a timer can wait", () => {
    expect(rereadAtExpiry(open(Number.MAX_SAFE_INTEGER), 0)).toBe(2 ** 31 - 1);
  });
});
