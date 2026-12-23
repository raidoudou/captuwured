// Captuwured's side of the pipe, for the tests.
import { randomUUID } from "node:crypto";
import net from "node:net";
import type { Order } from "../src/protocol.ts";

type Asked = { id: number } & Order;

export async function fakeApp(answer: (order: Asked) => object | undefined, ...greeting: object[]) {
  /** What a client is told first. */
  if (!greeting.length) greeting = [{ event: "hello", protocol: 1, version: "0.1.3" }];
  const pipe = `\\\\.\\pipe\\captuwured-test-${randomUUID()}`;
  const clients = new Set<net.Socket>();
  const asked: Asked[] = [];
  const server = net.createServer((client) => {
    clients.add(client);
    client.on("close", () => clients.delete(client));
    client.on("error", () => {});
    greeting.forEach((event) => client.write(JSON.stringify(event) + "\n"));
    let rest = "";
    client.on("data", (chunk) => {
      const lines = (rest + chunk.toString()).split("\n");
      rest = lines.pop()!;
      for (const line of lines) {
        const order = JSON.parse(line) as Asked;
        asked.push(order);
        const reply = answer(order);
        if (reply) client.write(JSON.stringify({ id: order.id, ...reply }) + "\n");
      }
    });
  });
  const listen = () => new Promise<void>((done) => server.listen(pipe, done));
  await listen();
  return {
    pipe,
    asked,
    listen,
    tell: (...events: object[]) => clients.forEach((client) => client.write(events.map((event) => JSON.stringify(event) + "\n").join(""))),
    raw: (bytes: Buffer) => clients.forEach((client) => client.write(bytes)),
    close: () =>
      new Promise<void>((done) => {
        server.close(() => done());
        clients.forEach((client) => client.destroy());
      }),
  };
}

export type FakeApp = Awaited<ReturnType<typeof fakeApp>>;

export async function until(what: string, holds: () => boolean, ms = 5000) {
  const end = Date.now() + ms;
  while (!holds()) {
    if (Date.now() > end) throw new Error(`never happened: ${what}`);
    await new Promise((done) => setTimeout(done, 10));
  }
}
