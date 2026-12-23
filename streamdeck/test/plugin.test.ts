// The packed plugin itself, between a stand-in for the Stream Deck and one for Captuwured.
import { spawn, type ChildProcess } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import type { AddressInfo } from "node:net";
import { fileURLToPath } from "node:url";
import { afterEach, expect, test } from "vitest";
import { WebSocketServer, type WebSocket } from "ws";
import { fakeApp, until, type FakeApp } from "./fake-app.ts";

const dir = fileURLToPath(new URL("../xyz.raidtech.captuwured.sdPlugin", import.meta.url));
const manifest = JSON.parse(readFileSync(`${dir}/manifest.json`, "utf8")) as {
  UUID: string;
  Icon: string;
  CategoryIcon: string;
  Actions: { UUID: string; Name: string; Icon: string; States: { Image: string }[] }[];
};
type Message = { event: string; context?: string; uuid?: string; payload?: { image?: string; title?: string } };

let app: FakeApp | undefined;
let plugin: ChildProcess | undefined;
let server: WebSocketServer | undefined;

afterEach(async () => {
  plugin?.kill();
  server?.close();
  await app?.close();
});

test("the keys of a Stream Deck drive Captuwured", { timeout: 20_000 }, async () => {
  const capture = { media: 42, kind: "clip", game: "Roblox", taken_at: "2026-12-23 21:04:33", duration_ms: 60_000, favourite: false };
  app = await fakeApp(
    (order) => (order.do === "recent" ? { ok: true, recent: [capture] } : order.do === "thumb" ? { ok: false, error: "none" } : { ok: true }),
    { event: "hello", protocol: 1, version: "0.1.3" },
    { event: "status", running: true, error: null, game: "Roblox", recording: true, seconds: 30 },
  );
  const got: Message[] = [];
  let deck: WebSocket | undefined;
  server = new WebSocketServer({ port: 0, host: "127.0.0.1" });
  server.on("connection", (socket) => {
    deck = socket;
    socket.on("message", (data) => got.push(JSON.parse(data.toString()) as Message));
  });
  await new Promise((done) => server!.once("listening", done));

  const info = {
    application: { font: "Arial", language: "fr", platform: "windows", platformVersion: "11", version: "7.6.1.23033" },
    colors: {},
    devicePixelRatio: 2,
    devices: [{ id: "XL", name: "Stream Deck XL", size: { columns: 8, rows: 4 }, type: 2 }],
    plugin: { uuid: manifest.UUID, version: "0.1.0.0" },
  };
  const args = ["-port", String((server.address() as AddressInfo).port), "-pluginUUID", "me", "-registerEvent", "registerPlugin", "-info", JSON.stringify(info)];
  let errors = "";
  plugin = spawn(process.execPath, ["bin/plugin.js", ...args], { cwd: dir, env: { ...process.env, CAPTUWURED_REMOTE_PIPE: app.pipe } });
  plugin.stderr!.on("data", (chunk) => (errors += String(chunk)));
  await until(`registered ${errors}`, () => got.some((message) => message.event === "registerPlugin" && message.uuid === "me"));

  const tell = (event: string, context: string, kind: string, column: number) =>
    deck!.send(JSON.stringify({
      event, context, action: `${manifest.UUID}.${kind}`, device: "XL",
      payload: { controller: "Keypad", coordinates: { column, row: 0 }, isInMultiAction: false, settings: {}, resources: {}, state: 0 },
    }));
  const last = (event: string, context: string) => got.findLast((message) => message.event === event && message.context === context);
  ["clip", "screenshot", "recording", "latest"].forEach((kind, column) => tell("willAppear", kind, kind, column));

  await until("the buffer on the key", () => last("setTitle", "clip")?.payload?.title === "30 s");
  expect(last("setImage", "clip")?.payload?.image).toMatch(/^data:image\/svg\+xml,%3Csvg/);

  for (const [kind, asked] of [["clip", { do: "clip" }], ["recording", { do: "recording", on: false }], ["latest", { do: "open", media: 42 }]] as const) {
    tell("keyDown", kind, kind, 0);
    await until(`asked ${kind}`, () => app!.asked.some((order) => order.do === asked.do));
    expect(app.asked.at(-1)).toMatchObject(asked);
  }
  app.tell({ event: "saved", ...capture });
  await until("done", () => last("showOk", "clip") !== undefined);

  await app.close();
  await until("closed, in the language of the Stream Deck", () => last("setTitle", "clip")?.payload?.title === "App\nfermée");
  expect(plugin.exitCode).toBeNull();
});

test("every image of the manifest is there, and every text has its French", () => {
  const images = [manifest.Icon, manifest.CategoryIcon, ...manifest.Actions.flatMap((action) => [action.Icon, ...action.States.map((state) => state.Image)])];
  for (const image of images) expect(["svg", "png"].some((kind) => existsSync(`${dir}/${image}.${kind}`)), image).toBe(true);
  const [en, fr] = ["en", "fr"].map((code) => JSON.parse(readFileSync(`${dir}/${code}.json`, "utf8")) as Record<string, Record<string, string>>);
  for (const action of manifest.Actions) expect(fr![action.UUID]!.Name, action.UUID).toBeTruthy();
  expect(Object.keys(fr!.Localization!)).toEqual(Object.keys(en!.Localization!));
});
