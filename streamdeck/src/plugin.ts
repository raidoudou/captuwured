// Captuwured on a Stream Deck: ties the keys to the SDK of Elgato and to the pipe of Captuwured.
import { SingletonAction, streamDeck, type KeyDownEvent, type KeyUpEvent, type WillAppearEvent, type WillDisappearEvent } from "@elgato/streamdeck";
import { createDeck, type Kind } from "./deck.ts";
import { createLink, PIPE } from "./link.ts";

const logger = streamDeck.logger.createScope("Captuwured");
const link = createLink({
  // Another pipe, to test against a stand-in or a test build.
  pipe: process.env.CAPTUWURED_REMOTE_PIPE || PIPE,
  onState: (state) => deck.state(state),
  onEvent: (event) => deck.event(event),
  log: (text) => logger.info(text),
});
const deck = createDeck({
  request: (order) => link.request(order),
  t: (key) => streamDeck.i18n.t(key),
  log: (text) => logger.warn(text),
});

/** A message the Stream Deck did not take is not worth ending the plugin for. */
const send = (sent: Promise<void>) => void sent.catch((err: unknown) => logger.warn(String(err)));

class Key extends SingletonAction {
  override readonly manifestId: string;

  constructor(private readonly kind: Kind) {
    super();
    this.manifestId = `xyz.raidtech.captuwured.${kind}`;
  }

  override onWillAppear({ action }: WillAppearEvent) {
    if (!action.isKey()) return;
    deck.show(action.id, this.kind, { device: action.device.id, ...action.coordinates }, {
      image: (svg) => send(action.setImage(`data:image/svg+xml,${encodeURIComponent(svg)}`)),
      title: (text) => send(action.setTitle(text)),
      ok: () => send(action.showOk()),
      alert: () => send(action.showAlert()),
    });
  }

  override onWillDisappear({ action }: WillDisappearEvent) {
    deck.hide(action.id);
  }

  override onKeyDown({ action }: KeyDownEvent) {
    return deck.press(action.id);
  }

  override onKeyUp({ action }: KeyUpEvent) {
    deck.release(action.id);
  }
}

for (const kind of ["clip", "screenshot", "recording", "latest"] as const) streamDeck.actions.registerAction(new Key(kind));
await streamDeck.connect();
link.start();

// A Stream Deck that crashed leaves its plugins behind, each holding a place on the pipe.
const parent = process.ppid;
setInterval(() => {
  try {
    process.kill(parent, 0);
  } catch (err) {
    if ((err as NodeJS.ErrnoException).code === "ESRCH") process.exit(0);
  }
}, 10_000).unref();
