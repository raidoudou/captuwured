// The frames of an extract as `recap_extract` sends them: their count, then
// each one as its length and its JPEG (the numbers on 4 bytes, little-endian).

export function framesOf(body: ArrayBuffer): Blob[] {
  const view = new DataView(body)
  let at = 0
  const next = () => {
    const value = view.getUint32(at, true)
    at += 4
    return value
  }
  const count = next()
  const frames: Blob[] = []
  for (let i = 0; i < count; i++) {
    const length = next()
    if (at + length > body.byteLength) throw new RangeError('extract cut short')
    frames.push(new Blob([body.slice(at, at + length)], { type: 'image/jpeg' }))
    at += length
  }
  if (at !== body.byteLength) throw new RangeError('extract with something left')
  return frames
}

/// The same the other way: for the fake backend and the tests.
export function packed(frames: Uint8Array[]): ArrayBuffer {
  const body = new Uint8Array(4 + frames.reduce((sum, frame) => sum + 4 + frame.length, 0))
  const view = new DataView(body.buffer)
  view.setUint32(0, frames.length, true)
  let at = 4
  for (const frame of frames) {
    view.setUint32(at, frame.length, true)
    body.set(frame, at + 4)
    at += 4 + frame.length
  }
  return body.buffer
}