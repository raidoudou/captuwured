import { afterEach, expect, test } from "vitest";
import { createLink, type Link } from "../src/link.ts";
import type { LinkEvent, LinkState } from "../src/protocol.ts";
import { fakeApp, until, type FakeApp } from "./fake-app.ts";

let app: FakeApp | undefined;
let link: Link | undefined;

afterEach(async () => {
  link?.stop();
  await app?.close().catch(() => {});
  app = link = undefined;
});

function connect(pipe: string, answerMs?: number) {
  const states: LinkState[] = [];
  const events: LinkEvent[] = [];
  link = createLink({ pipe, retryMs: 30, answerMs, onState: (s) => states.push(s), onEvent: (e) => events.push(e), log: () => {} });
  link.start();
  return { link, states, events };
}

test("an order gets its own answer, and a refusal its reason", async () => {
  app = await fakeApp((order) => (order.do === "clip" ? { ok: false, error: "No buffer running" } : { ok: true, recent: [] }));
  const { link, states } = connect(app.pipe);
  await until("open", () => states.at(-1) === "open");
  const [clip, recent] = await Promise.allSettled([link.request({ do: "clip" }), link.request({ do: "recent", count: 3 })]);
  expect(clip).toMatchObject({ status: "rejected", reason: { message: "No buffer running" } });
  expect(recent).toMatchObject({ status: "fulfilled", value: { recent: [] } });
});

test("a line cut anywhere is put back together, and what is not known is left out", async () => {
  app = await fakeApp(() => undefined);
  const { states, events } = connect(app.pipe);
  await until("open", () => states.at(-1) === "open");
  const bytes = Buffer.from('not json\n{"event":"later"}\n{"event":"failed","message":"Échec"}\n');
  const cut = bytes.indexOf(0xc3) + 1;
  app.raw(bytes.subarray(0, cut));
  await new Promise((done) => setTimeout(done, 30));
  app.raw(bytes.subarray(cut));
  await until("the event", () => events.length > 0);
  expect(events).toEqual([{ event: "failed", message: "Échec" }]);
});

test("the app closed fails what waits, and the link comes back with it", async () => {
  app = await fakeApp(() => undefined);
  const { link, states } = connect(app.pipe);
  await expect(link.request({ do: "clip" })).rejects.toThrow("not running");
  await until("open", () => states.at(-1) === "open");
  const waiting = link.request({ do: "clip" });
  const refused = expect(waiting).rejects.toThrow("not running");
  await app.close();
  await refused;
  await app.listen();
  await until("open again", () => states.length === 3);
  expect(states).toEqual(["open", "closed", "open"]);
});

test("another version of the link asks nothing", async () => {
  app = await fakeApp(() => ({ ok: true }), { event: "hello", protocol: 2, version: "9.0.0" });
  const { link, states } = connect(app.pipe);
  await until("known", () => states.length > 0);
  expect(states).toEqual(["unsupported"]);
  await expect(link.request({ do: "clip" })).rejects.toThrow("Update");
  expect(app.asked).toEqual([]);
});

test("no answer is a failure", async () => {
  app = await fakeApp(() => undefined);
  const { link, states } = connect(app.pipe, 40);
  await until("open", () => states.at(-1) === "open");
  await expect(link.request({ do: "clip" })).rejects.toThrow("No answer");
});
