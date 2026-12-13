/// The tries of the thumbnail of one card. The core answers `503` while its
/// queue is full, which an `<img>` cannot tell from a real failure: a
/// thumbnail that fails is asked again after a wait, a few times.
export class ThumbRetry {
  private readonly delays: readonly number[]
  private tries = 0
  /// The version of the file the tries are counted for.
  private version: number | null = null

  /// `delays`: the waits before each new try, in ms.
  constructor(delays: readonly number[]) {
    this.delays = delays
  }

  /// The thumbnail of the version `version` of the file (its `mtime_ms`)
  /// failed: how long to wait before asking again, `null` to give up. A
  /// file that changed is another thumbnail: its tries start over.
  failed(version: number): number | null {
    if (version !== this.version) {
      this.version = version
      this.tries = 0
    }
    return this.tries < this.delays.length ? this.delays[this.tries++] : null
  }

  /// Start over (the card came back near the screen).
  reset(): void {
    this.tries = 0
  }
}
