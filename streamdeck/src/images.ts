// What the keys show: SVGs of 144 × 144, the size of a key of a Stream Deck XL drawn twice as sharp. The titles go at
// the bottom, over them: the icons stay in the upper part.

const ICONS = {
  /** The last moments, kept: a clock turning back around a clip. */
  clip: '<path d="M4.5 8.5A8.5 8.5 0 1 1 3.5 12"/><path d="M4 4v4.5h4.5"/><path d="M10.3 9v6l4.7-3Z" fill="#fff"/>',
  screenshot:
    '<path d="M4 7.5h3.2L9 5h6l1.8 2.5H20a1 1 0 0 1 1 1V18a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V8.5a1 1 0 0 1 1-1Z"/><circle cx="12" cy="13" r="3.4"/>',
  start: '<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="3.6" fill="#fff"/>',
  recording: '<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="5" fill="#ff4b55" stroke="none"/>',
  latest: '<rect x="3" y="7" width="14" height="12" rx="1.5"/><path d="M7 4h12.5A1.5 1.5 0 0 1 21 5.5V15"/>',
};
export type Icon = keyof typeof ICONS;

const svg = (body: string) =>
  `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" fill="#17171a"/>${body}</svg>`;

/** `dim`: the key has nothing to act on now. */
export const icon = (name: Icon, dim: boolean) =>
  svg(
    `<g transform="translate(33 18) scale(3.25)" fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" opacity="${dim ? 0.4 : 1}">${ICONS[name]}</g>`,
  );

/** The picture fills the key, cut on its longer side. Explicit sizes: not every SVG renderer knows `slice`. */
export function picture(jpeg: string): string | undefined {
  const size = jpegSize(Buffer.from(jpeg, "base64"));
  if (!size) return undefined;
  const scale = 144 / Math.min(size.width, size.height);
  const [width, height] = [size.width * scale, size.height * scale].map((side) => Math.round(side * 100) / 100) as [number, number];
  const at = `x="${(144 - width) / 2}" y="${(144 - height) / 2}" width="${width}" height="${height}"`;
  return svg(`<image ${at} preserveAspectRatio="none" xlink:href="data:image/jpeg;base64,${jpeg}"/>`);
}

export function jpegSize(bytes: Buffer): { width: number; height: number } | undefined {
  if (bytes.length < 4 || bytes.readUInt16BE(0) !== 0xffd8) return undefined;
  let at = 2;
  while (at + 9 <= bytes.length && bytes[at] === 0xff) {
    const marker = bytes[at + 1]!;
    // The frame headers: C0 to CF, but for the tables C4, C8 and CC.
    if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker)) {
      const [height, width] = [bytes.readUInt16BE(at + 5), bytes.readUInt16BE(at + 7)];
      return width && height ? { width, height } : undefined;
    }
    at += 2 + bytes.readUInt16BE(at + 2);
  }
  return undefined;
}
