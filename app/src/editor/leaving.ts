// The editor page leaves (its last change saved, then `editor_leave`) while
// another page is shown; if the editor is shown again at once, the new page
// asks for its clip only once that leave is done: otherwise the leave of the
// old page would close the session the new one just loaded.

export class LeaveQueue {
  private last: Promise<void> = Promise.resolve()

  /// The work of a page that leaves, after the leaves before it.
  leave(work: () => Promise<unknown>): void {
    this.last = this.last.then(work).then(
      () => undefined,
      (e: unknown) => console.warn('editor_leave:', e),
    )
  }

  /// Once every leave asked is done (failed or not).
  settled(): Promise<void> {
    return this.last
  }
}

/// The one queue of the window.
export const leaving = new LeaveQueue()
