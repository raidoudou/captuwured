// The messages of Captuwured's pipe. app/src-tauri/src/remote/messages.json holds one of each, written by the tests
// of the app: ours read that same file.

/** The version of the link this plugin speaks. */
export const PROTOCOL = 1;

/** "unsupported": this Captuwured speaks another version of the link. */
export type LinkState = "closed" | "open" | "unsupported";

export interface Status {
  /** The engine runs (it may be waiting for a game). */
  running: boolean;
  /** Why it does not. */
  error: string | null;
  game: string | null;
  recording: boolean;
  /** How many seconds are kept while it records. */
  seconds: number | null;
}

/** A clip or a screenshot of the library: an id, never a path. */
export interface Capture {
  media: number;
  kind: "clip" | "screenshot";
  game: string;
  /** Local time, "YYYY-MM-DD HH:MM:SS". */
  taken_at: string;
  duration_ms: number | null;
  favourite: boolean;
}

export type Order =
  | { do: "clip" }
  | { do: "screenshot" }
  /** Enlarged 2, 3 or 4 times: no key asks for it yet. */
  | { do: "hotsample"; factor: number }
  | { do: "recording"; on: boolean }
  | { do: "recent"; count: number }
  | { do: "thumb"; media: number; large: boolean }
  | { do: "open"; media: number };

export interface Answer {
  ok: boolean;
  error?: string;
  recent?: Capture[];
  /** Base64. */
  jpeg?: string;
}

export type LinkEvent =
  | ({ event: "status" } & Status)
  | ({ event: "saved" } & Capture)
  | { event: "failed"; message: string }
  /** The enlarged screenshot asked will be a normal one. Not listened to: see above. */
  | { event: "not_enlarged" }
  | { event: "library" };
