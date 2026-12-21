// The exports of screenshots going on, by media. An export goes on when its
// editor is mounted again (« Edit » on the same screenshot): the new page
// finds it here and follows it to its end, instead of forgetting it.

const running = new Map<number, Promise<unknown>>()

/// Notes `work` as the export of the media `id` until it settles; answers
/// `work` itself.
export function trackImageExport<T>(id: number, work: Promise<T>): Promise<T> {
  running.set(id, work)
  const done = () => {
    // A later export of the same media is left alone.
    if (running.get(id) === work) running.delete(id)
  }
  work.then(done, done)
  return work
}

/// The export of the media `id` going on, if any.
export function imageExportOf<T>(id: number): Promise<T> | undefined {
  return running.get(id) as Promise<T> | undefined
}
