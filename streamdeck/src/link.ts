// The link with Captuwured: the named pipe it serves for the programs of the same Windows user, one JSON object per
// line. We ask (each request has an id, its answer too), it tells what changes.
import net from "node:net";
import { StringDecoder } from "node:string_decoder";
import { PROTOCOL, type Answer, type LinkEvent, type LinkState, type Order } from "./protocol.ts";

export const PIPE = "\\\\.\\pipe\\captuwured";
/** A line longer than this is not one of Captuwured's (its largest picture is far below). */
const MAX_LINE = 16 * 1024 * 1024;
const EVENTS = new Set(["status", "saved", "failed", "library"]);

export interface LinkOptions {
  pipe: string;
  onState(state: LinkState): void;
  onEvent(event: LinkEvent): void;
  log(text: string): void;
  retryMs?: number;
  answerMs?: number;
}

interface Waiting {
  resolve(answer: Answer): void;
  reject(err: Error): void;
  timer: NodeJS.Timeout;
}

const closed = () => new Error("Captuwured is not running");

export function createLink({ pipe, onState, onEvent, log, retryMs = 3000, answerMs = 15_000 }: LinkOptions) {
  let state: LinkState = "closed";
  let socket: net.Socket | undefined;
  let retry: NodeJS.Timeout | undefined;
  let stopped = true;
  let lastId = 0;
  const waiting = new Map<number, Waiting>();

  function setState(next: LinkState) {
    if (state === next) return;
    state = next;
    onState(next);
  }

  function forget() {
    for (const { timer, reject } of waiting.values()) {
      clearTimeout(timer);
      reject(closed());
    }
    waiting.clear();
  }

  function onLine(line: string) {
    let message: Record<string, unknown>;
    try {
      message = JSON.parse(line) as Record<string, unknown>;
    } catch {
      return;
    }
    if (!message || typeof message !== "object") return;
    if (message.event === "hello") {
      log(`Captuwured ${String(message.version)}, version ${String(message.protocol)} of the link`);
      setState(message.protocol === PROTOCOL ? "open" : "unsupported");
      return;
    }
    if (state !== "open") return;
    if (typeof message.event === "string") {
      if (EVENTS.has(message.event)) onEvent(message as unknown as LinkEvent);
      return;
    }
    const asked = waiting.get(message.id as number);
    if (!asked) return;
    waiting.delete(message.id as number);
    clearTimeout(asked.timer);
    const answer = message as unknown as Answer;
    if (answer.ok) asked.resolve(answer);
    else asked.reject(new Error(answer.error || "Captuwured refused"));
  }

  function connect() {
    if (stopped || socket) return;
    const s = net.connect(pipe);
    socket = s;
    const utf8 = new StringDecoder("utf8");
    let rest = "";
    s.on("data", (chunk) => {
      if (socket !== s) return;
      const lines = (rest + utf8.write(chunk)).split("\n");
      rest = lines.pop()!;
      for (const line of lines) if (socket === s) onLine(line);
      if (rest.length > MAX_LINE) s.destroy();
    });
    // "close" follows.
    s.on("error", () => {});
    s.on("close", () => {
      if (socket !== s) return;
      socket = undefined;
      forget();
      setState("closed");
      retry = setTimeout(connect, retryMs);
    });
  }

  return {
    start() {
      if (!stopped) return;
      stopped = false;
      connect();
    },
    stop() {
      stopped = true;
      clearTimeout(retry);
      const s = socket;
      socket = undefined;
      s?.destroy();
      forget();
      state = "closed";
    },
    /** Rejects with the reason: refused by Captuwured, no link, no answer. */
    request(order: Order): Promise<Answer> {
      if (state === "unsupported") return Promise.reject(new Error("Update this plugin to use this version of Captuwured"));
      if (state !== "open" || !socket) return Promise.reject(closed());
      const id = ++lastId;
      const s = socket;
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          waiting.delete(id);
          reject(new Error("No answer from Captuwured"));
        }, answerMs);
        waiting.set(id, { resolve, reject, timer });
        s.write(JSON.stringify({ id, ...order }) + "\n");
      });
    },
  };
}

export type Link = ReturnType<typeof createLink>;
