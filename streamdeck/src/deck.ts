// The keys: what each shows and does. Knows neither the pipe nor the SDK of the Stream Deck.
import { icon, picture } from "./images.ts";
import type { Answer, Capture, LinkEvent, LinkState, Order, Status } from "./protocol.ts";

export type Kind = "clip" | "screenshot" | "recording" | "latest";
export type Text = "closed" | "update" | "none";

/** `row` and `column` are missing in a multi action. */
export interface Place {
  device: string;
  row?: number;
  column?: number;
}

/** What a key can be told. */
export interface Face {
  image(svg: string): void;
  /** `undefined`: the title the user gave it. */
  title(text: string | undefined): void;
  ok(): void;
  alert(): void;
}

export interface DeckOptions {
  request(order: Order): Promise<Answer>;
  t(key: Text): string;
  log(text: string): void;
}

interface Key {
  kind: Kind;
  place: Place;
  face: Face;
  shown?: { image: string; title: string | undefined };
}

/** What Captuwured lists at most. */
const RECENT = 24;

/** The library gives the id of its last capture again once that one is deleted. */
const pictureOf = (capture: Capture) => `${capture.media} ${capture.taken_at}`;

const length = (seconds: number) => {
  if (seconds <= 60) return `${seconds} s`;
  const rest = seconds % 60;
  return rest ? `${Math.floor(seconds / 60)}:${String(rest).padStart(2, "0")}` : `${seconds / 60} min`;
};

export function createDeck({ request, t, log }: DeckOptions) {
  const keys = new Map<string, Key>();
  let link: LinkState = "closed";
  let status: Status | undefined;
  /** `undefined`: not read yet. */
  let recent: Capture[] | undefined;
  let reading = 0;
  /** `undefined`: asked, or there is none. */
  const pictures = new Map<string, string | undefined>();
  /** The keys pressed whose capture is not saved yet. */
  const pending: Record<"clip" | "screenshot", Set<string>> = { clip: new Set(), screenshot: new Set() };

  /** The first key shows the latest capture, the next one that before it… */
  function captureOf(id: string): Capture | undefined {
    const { device } = keys.get(id)!.place;
    const order = [...keys]
      .filter(([, key]) => key.kind === "latest" && key.place.device === device)
      .sort(([, a], [, b]) => (a.place.row ?? 0) - (b.place.row ?? 0) || (a.place.column ?? 0) - (b.place.column ?? 0));
    return recent?.[order.findIndex(([other]) => other === id)];
  }

  function look(id: string, { kind }: Key): { image: string; title: string | undefined } {
    const off = link !== "open";
    const title = link === "closed" ? t("closed") : link === "unsupported" ? t("update") : undefined;
    if (kind === "latest") {
      const capture = off ? undefined : captureOf(id);
      if (!capture) return { image: icon("latest", true), title: !off && recent?.length === 0 ? t("none") : title };
      const seen = pictureOf(capture);
      if (!pictures.has(seen)) askPicture(capture);
      return { image: pictures.get(seen) ?? icon("latest", false), title };
    }
    const recording = !off && status?.recording === true;
    if (kind === "recording") return { image: icon(recording ? "recording" : "start", off || !status?.running), title };
    if (kind === "clip") return { image: icon("clip", !recording), title: recording && status?.seconds ? length(status.seconds) : title };
    return { image: icon("screenshot", off), title };
  }

  function draw() {
    for (const [id, key] of keys) {
      const next = look(id, key);
      if (key.shown?.image !== next.image) key.face.image(next.image);
      if (!key.shown || key.shown.title !== next.title) key.face.title(next.title);
      key.shown = next;
    }
  }

  function askPicture(capture: Capture) {
    const seen = pictureOf(capture);
    pictures.set(seen, undefined);
    request({ do: "thumb", media: capture.media, large: false }).then(
      ({ jpeg }) => {
        if (!jpeg || !pictures.has(seen)) return;
        pictures.set(seen, picture(jpeg));
        draw();
      },
      (err) => log(`no picture: ${String(err)}`),
    );
  }

  function readRecent() {
    if (link !== "open" || ![...keys.values()].some((key) => key.kind === "latest")) return;
    const mine = ++reading;
    request({ do: "recent", count: RECENT }).then(
      (answer) => {
        if (mine !== reading) return;
        recent = Array.isArray(answer.recent) ? answer.recent : [];
        const kept = new Set(recent.map(pictureOf));
        for (const seen of pictures.keys()) if (!kept.has(seen)) pictures.delete(seen);
        draw();
      },
      (err) => log(`latest captures not read: ${String(err)}`),
    );
  }

  /** Tells the keys that wait for a capture of this kind how it ended. */
  function end(kind: "clip" | "screenshot", how: "ok" | "alert") {
    for (const id of pending[kind]) keys.get(id)?.face[how]();
    pending[kind].clear();
  }

  function orderOf(id: string, kind: Kind): Order | undefined {
    if (kind === "recording") return { do: "recording", on: !status?.recording };
    if (kind !== "latest") return { do: kind };
    const capture = captureOf(id);
    return capture && { do: "open", media: capture.media };
  }

  return {
    show(id: string, kind: Kind, place: Place, face: Face) {
      keys.set(id, { kind, place, face });
      draw();
      if (kind === "latest" && !recent) readRecent();
    },
    hide(id: string) {
      keys.delete(id);
      draw();
    },
    state(next: LinkState) {
      link = next;
      status = recent = undefined;
      reading++;
      pictures.clear();
      pending.clip.clear();
      pending.screenshot.clear();
      draw();
      readRecent();
    },
    event(event: LinkEvent) {
      if (event.event === "status") {
        status = event;
        draw();
      } else if (event.event === "saved") {
        end(event.kind, "ok");
        readRecent();
      } else if (event.event === "library") readRecent();
      else {
        // It does not say which capture failed.
        end("clip", "alert");
        end("screenshot", "alert");
      }
    },
    async press(id: string) {
      const key = keys.get(id);
      if (!key) return;
      const order = orderOf(id, key.kind);
      if (!order) return key.face.alert();
      const waits = order.do === "clip" || order.do === "screenshot" ? pending[order.do] : undefined;
      // Before the answer: the capture may be saved first.
      waits?.add(id);
      try {
        await request(order);
      } catch (err) {
        log(`${order.do}: ${String(err)}`);
        // A failure told by the app in the meantime has already warned.
        if (!waits || waits.delete(id)) key.face.alert();
      }
    },
  };
}
