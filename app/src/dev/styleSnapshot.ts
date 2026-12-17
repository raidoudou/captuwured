// Development only (`main.ts` and `toast/main.ts` import it when
// `import.meta.env.DEV`): the computed style of every element of the page,
// to prove that moving CSS around changed nothing on screen.
//
// `__styleSnapshot()` returns it: key, a stable path of the element (tag
// and index among its siblings, from `<body>`; never the `data-part`, so
// naming parts keeps the keys); value, every computed property, `::before` and `::after`
// included. `__styleBaseline` keeps snapshots in IndexedDB (they are too
// large for the result of a tool) and compares a new one with the kept one:
// `record(name)`, `diff(name)` (the differences only).

type Snapshot = Record<string, Record<string, string>>

function path(element: Element): string {
  const steps: string[] = []
  // A `display: contents` wrapper (a part with no box, such as `nav-column`)
  // is left out: its child takes its place, so wrapping changes no key.
  const contents = (e: Element | null) => !!e && e !== document.body && getComputedStyle(e).display === 'contents'
  for (let e: Element | null = element; e && e !== document.body; e = e.parentElement) {
    if (contents(e)) continue
    let at: Element = e
    while (contents(at.parentElement)) at = at.parentElement!
    const index = at.parentElement ? [...at.parentElement.children].indexOf(at) : 0
    steps.push(`${e.tagName.toLowerCase()}:${index}`)
  }
  return steps.reverse().join('>')
}

function computed(element: Element, pseudo: string | null): Record<string, string> {
  const style = getComputedStyle(element, pseudo)
  const out: Record<string, string> = {}
  for (let i = 0; i < style.length; i++) {
    const name = style[i]
    out[name] = style.getPropertyValue(name)
  }
  return out
}

// A page of another origin (a reference build on another port, framed by
// the page that compares) answers a snapshot on request.
window.addEventListener('message', (event) => {
  if (event.data === 'captuwured-style-snapshot' && event.source) {
    ;(event.source as Window).postMessage({ snapshot: styleSnapshot() }, event.origin)
  }
})

export function styleSnapshot(): Snapshot {
  const snapshot: Snapshot = {}
  for (const element of document.body.querySelectorAll('*')) {
    // No box, nothing on screen (and its path is its parent's).
    if (getComputedStyle(element).display === 'contents') continue
    const key = path(element)
    snapshot[key] = computed(element, null)
    for (const pseudo of ['::before', '::after']) {
      const style = computed(element, pseudo)
      if (style.content && style.content !== 'none') snapshot[`${key}${pseudo}`] = style
    }
  }
  return snapshot
}

function database(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const open = indexedDB.open('captuwured-style-baseline', 1)
    open.onupgradeneeded = () => open.result.createObjectStore('snapshots')
    open.onsuccess = () => resolve(open.result)
    open.onerror = () => reject(open.error)
  })
}

async function store<T>(mode: IDBTransactionMode, run: (s: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const db = await database()
  return new Promise((resolve, reject) => {
    // Resolved once written: a page gone before would lose it.
    const transaction = db.transaction('snapshots', mode)
    const request = run(transaction.objectStore('snapshots'))
    transaction.oncomplete = () => resolve(request.result)
    transaction.onerror = () => reject(transaction.error)
  })
}

/// The differences between two snapshots: elements gone or new, and per
/// element the properties whose value changed (`before → after`).
export function compare(before: Snapshot, after: Snapshot, limit = 40): string[] {
  const out: string[] = []
  for (const key of Object.keys(before)) {
    if (!(key in after)) out.push(`gone: ${key}`)
  }
  for (const key of Object.keys(after)) {
    if (!(key in before)) {
      out.push(`new: ${key}`)
      continue
    }
    for (const [name, value] of Object.entries(after[key])) {
      // A token added (a shape token) is not a change on screen.
      if (name.startsWith('--') && !(name in before[key])) continue
      if (before[key][name] !== value) out.push(`${key} ${name}: ${before[key][name]} → ${value}`)
    }
  }
  return out.slice(0, limit).concat(out.length > limit ? [`… ${out.length - limit} more`] : [])
}

const baseline = {
  record: async (name: string, snapshot = styleSnapshot()) => {
    await store('readwrite', (s) => s.put(snapshot, name))
    return Object.keys(snapshot).length
  },
  diff: async (name: string, snapshot = styleSnapshot(), limit?: number) => {
    const before = (await store('readonly', (s) => s.get(name))) as Snapshot | undefined
    return before ? compare(before, snapshot, limit) : [`no baseline ${name}`]
  },
  names: () => store('readonly', (s) => s.getAllKeys()),
}

declare global {
  interface Window {
    __styleSnapshot: typeof styleSnapshot
    __styleBaseline: typeof baseline
  }
}

window.__styleSnapshot = styleSnapshot
window.__styleBaseline = baseline
