import { readFileSync } from "node:fs";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { createDeck, HOLD_MS, SAVE_MS, type Kind } from "../src/deck.ts";
import { jpegSize } from "../src/images.ts";
import type { Answer, Capture, LinkEvent, Order } from "../src/protocol.ts";

const messages = JSON.parse(readFileSync(new URL("../../app/src-tauri/src/remote/messages.json", import.meta.url), "utf8")) as {
  requests: ({ id: number } & Order)[];
  events: { event: string }[];
};
const RECORDING: LinkEvent = { event: "status", running: true, error: null, game: "Star Citizen", recording: true, seconds: 60 };
const IDLE: LinkEvent = { ...RECORDING, recording: false, seconds: null };
/** The start of a JPEG of 320 × 134. */
const JPEG = Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 11, 8, 0, 134, 1, 64, 1, 1, 0x11, 0]).toString("base64");

const capture = (media: number, taken = 0): Capture => ({
  media, kind: "clip", game: "Star Citizen", taken_at: `2026-12-23 21:04:${String(taken).padStart(2, "0")}`, duration_ms: 60_000, favourite: false,
});

let asked: Order[];
let answers: (order: Order) => Answer | Promise<Answer>;
let recent: Capture[];
let deck: ReturnType<typeof createDeck>;

afterEach(() => void vi.useRealTimers());

beforeEach(() => {
  asked = [];
  recent = [capture(9), capture(8), capture(7)];
  answers = (order) => (order.do === "recent" ? { ok: true, recent } : order.do === "thumb" ? { ok: true, jpeg: JPEG } : { ok: true });
  deck = createDeck({
    request: async (order) => {
      asked.push(order);
      return answers(order);
    },
    t: (key) => key,
    log: () => {},
  });
});

function key(id: string, kind: Kind, column: number | undefined = 0, row: number | undefined = 0, device = "deck", multi = false) {
  const seen = { images: [] as string[], titles: [] as (string | undefined)[], ok: 0, alert: 0 };
  deck.show(id, kind, multi ? { device } : { device, row, column }, {
    image: (svg) => seen.images.push(svg),
    title: (text) => seen.titles.push(text),
    ok: () => seen.ok++,
    alert: () => seen.alert++,
  });
  return seen;
}
const settled = () => new Promise((done) => setTimeout(done, 5));
const orders = (what: Order["do"]) => asked.filter((order) => order.do === what);

test("each key sends its order", async () => {
  key("c", "clip");
  key("s", "screenshot");
  key("r", "recording");
  deck.state("open");
  deck.event(IDLE);
  await Promise.all(["c", "s", "r"].map((id) => deck.press(id)));
  expect(asked).toEqual([{ do: "clip" }, { do: "screenshot" }, { do: "recording", on: true }]);
});

test("the recording stops when the key is held, not on a tap", async () => {
  vi.useFakeTimers();
  const rec = key("r", "recording");
  deck.state("open");
  deck.event(RECORDING);
  await deck.press("r");
  expect(rec.titles.at(-1)).toBe("hold");
  await vi.advanceTimersByTimeAsync(HOLD_MS / 2);
  deck.release("r");
  await vi.advanceTimersByTimeAsync(10_000);
  expect([asked.length, rec.titles.at(-1)]).toEqual([0, undefined]);
  await deck.press("r");
  await vi.advanceTimersByTimeAsync(HOLD_MS);
  expect(asked).toEqual([{ do: "recording", on: false }]);
  // Gone from the screen, or the app closed, while held.
  for (const gone of [() => deck.state("closed"), () => deck.hide("r")]) {
    deck.state("open");
    deck.event(RECORDING);
    await deck.press("r");
    gone();
    await vi.advanceTimersByTimeAsync(10_000);
  }
  expect(asked.length).toBe(1);
});

test("in a multi action, the recording stops at once and the latest capture takes no turn", async () => {
  key("multi", "latest", undefined, undefined, "deck", true);
  key("r", "recording", undefined, undefined, "deck", true);
  key("1", "latest");
  deck.state("open");
  deck.event(RECORDING);
  await settled();
  for (const id of ["multi", "1", "r"]) await deck.press(id);
  expect(asked.slice(-3)).toEqual([{ do: "open", media: 9 }, { do: "open", media: 9 }, { do: "recording", on: false }]);
});

test("a second press while the capture is under way asks nothing more", async () => {
  const shot = key("s", "screenshot");
  deck.state("open");
  await deck.press("s");
  await deck.press("s");
  deck.event({ event: "saved", ...capture(1), kind: "screenshot" });
  expect([asked.length, shot.ok, shot.alert]).toEqual([1, 1, 0]);
});

test("a capture nobody hears of again warns, and leaves the next one alone", async () => {
  vi.useFakeTimers();
  const clip = key("c", "clip");
  deck.state("open");
  await deck.press("c");
  await vi.advanceTimersByTimeAsync(SAVE_MS);
  deck.event({ event: "saved", ...capture(1) });
  expect([clip.ok, clip.alert]).toEqual([0, 1]);
});

test("a capture saved while no key showed the latest is there when one comes back", async () => {
  key("1", "latest");
  deck.state("open");
  await settled();
  deck.hide("1");
  recent = [capture(10), ...recent];
  deck.event({ event: "library" });
  key("1", "latest");
  await settled();
  await deck.press("1");
  expect(asked.at(-1)).toEqual({ do: "open", media: 10 });
});

test("a picture that failed is asked again with the next list", async () => {
  const good = answers;
  answers = (order) => (order.do === "thumb" ? Promise.reject(new Error("busy")) : good(order));
  const latest = key("1", "latest");
  deck.state("open");
  await settled();
  expect(orders("thumb").length).toBe(1);
  answers = good;
  deck.event({ event: "library" });
  await settled();
  expect(latest.images.at(-1)).toContain("data:image/jpeg;base64,");
});

test("a key says it is done once the capture is saved, not before", async () => {
  const clip = key("c", "clip");
  const shot = key("s", "screenshot");
  deck.state("open");
  deck.event(RECORDING);
  await deck.press("c");
  expect(clip.ok).toBe(0);
  deck.event({ event: "saved", ...capture(1) });
  deck.event({ event: "saved", ...capture(2) });
  expect([clip.ok, clip.alert, shot.ok]).toEqual([1, 0, 0]);
});

test("a refusal, and a capture that fails later, both warn, once", async () => {
  const clip = key("c", "clip");
  deck.state("open");
  answers = () => Promise.reject(new Error("No buffer running"));
  await deck.press("c");
  expect(clip.alert).toBe(1);
  deck.event({ event: "failed", message: "" });
  expect(clip.alert).toBe(1);
  answers = () => ({ ok: true });
  await deck.press("c");
  deck.event({ event: "failed", message: "" });
  expect([clip.ok, clip.alert]).toEqual([0, 2]);
});

test("the app closed shows on every key, and a capture under way is forgotten", async () => {
  const clip = key("c", "clip");
  expect(clip.titles).toEqual(["closed"]);
  deck.state("open");
  deck.event(RECORDING);
  expect(clip.titles.at(-1)).toBe("60 s");
  await deck.press("c");
  deck.state("closed");
  expect(clip.titles.at(-1)).toBe("closed");
  deck.state("open");
  deck.event({ event: "saved", ...capture(1) });
  expect(clip.ok).toBe(0);
  deck.state("unsupported");
  expect(clip.titles.at(-1)).toBe("update");
});

test("long buffers are told in minutes", () => {
  const clip = key("c", "clip");
  deck.state("open");
  for (const [seconds, text] of [[90, "1:30"], [600, "10 min"]] as const) {
    deck.event({ ...RECORDING, seconds });
    expect(clip.titles.at(-1)).toBe(text);
  }
});

test("a key is only drawn again when it changes", () => {
  const rec = key("r", "recording");
  deck.state("open");
  deck.event(IDLE);
  const drawn = rec.images.length;
  deck.event({ ...IDLE, game: "Roblox" });
  expect(rec.images.length).toBe(drawn);
  deck.event(RECORDING);
  expect(rec.images.length).toBe(drawn + 1);
});

test("the keys of the latest captures follow each other, row by row, on each device", async () => {
  const third = key("3", "latest", 0, 1);
  const second = key("2", "latest", 3);
  key("1", "latest", 1);
  key("other", "latest", 4, 2, "pedal");
  deck.state("open");
  await settled();
  for (const id of ["1", "2", "3", "other"]) await deck.press(id);
  expect(orders("open").map((order) => "media" in order && order.media)).toEqual([9, 8, 7, 9]);
  expect(third.images.at(-1)).toContain("data:image/jpeg;base64,");
  expect(second.titles.at(-1)).toBeUndefined();
  expect(orders("thumb").length).toBe(3);
  deck.hide("1");
  await deck.press("2");
  expect(asked.at(-1)).toEqual({ do: "open", media: 9 });
});

test("a new capture moves the others along, and one deleted never lends its picture", async () => {
  key("1", "latest");
  deck.state("open");
  await settled();
  // The library gives the id of its last capture again once that one is deleted.
  recent = [capture(9, 30)];
  deck.event({ event: "library" });
  await settled();
  expect(orders("thumb").length).toBe(2);
});

test("an older list never replaces a newer one", async () => {
  key("1", "latest");
  const late: ((answer: Answer) => void)[] = [];
  answers = (order) => (order.do === "recent" ? new Promise((done) => late.push(done)) : { ok: true, jpeg: JPEG });
  deck.state("open");
  deck.event({ event: "library" });
  late[1]!({ ok: true, recent: [capture(2)] });
  await settled();
  late[0]!({ ok: true, recent: [capture(1)] });
  await settled();
  await deck.press("1");
  expect(asked.at(-1)).toEqual({ do: "open", media: 2 });
});

test("an empty library says so and opens nothing", async () => {
  recent = [];
  const latest = key("1", "latest");
  deck.state("open");
  await settled();
  expect(latest.titles.at(-1)).toBe("none");
  await deck.press("1");
  expect([latest.alert, orders("open").length]).toEqual([1, 0]);
});

test("without a picture the key still opens its capture", async () => {
  answers = (order) => (order.do === "recent" ? { ok: true, recent } : order.do === "thumb" ? Promise.reject(new Error("gone")) : { ok: true });
  const latest = key("1", "latest");
  deck.state("open");
  await settled();
  expect(latest.images.at(-1)).toContain("<svg");
  await deck.press("1");
  expect(asked.at(-1)).toEqual({ do: "open", media: 9 });
});

test("the size of a JPEG is read from its header", () => {
  expect(jpegSize(Buffer.from(JPEG, "base64"))).toEqual({ width: 320, height: 134 });
  for (const bad of ["", "/9j/", "AAAA"]) expect(jpegSize(Buffer.from(bad, "base64"))).toBeUndefined();
});

test("the messages are those of the app", () => {
  const known: Record<Order["do"], true> = { clip: true, screenshot: true, hotsample: true, recording: true, recent: true, thumb: true, open: true };
  expect(new Set(messages.requests.map((request) => request.do))).toEqual(new Set(Object.keys(known)));
  expect(new Set(messages.events.map((event) => event.event))).toEqual(new Set(["hello", "status", "saved", "failed", "not_enlarged", "library"]));
});
