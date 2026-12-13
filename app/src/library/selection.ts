// The selection of the grid and the moves of the keyboard focus, without
// the page: ids only. `order` is the order shown (folded groups left out);
// `layout` is the same, by group, each group laid out in rows of `columns`.

export type Selection = {
  ids: ReadonlySet<number>
  /// Where a Shift range starts.
  anchor: number | null
}

export const NONE: Selection = { ids: new Set(), anchor: null }

/// The ids of `order` from `a` to `b`, both included (either way round);
/// empty if one is not shown.
function range(order: readonly number[], a: number, b: number): number[] {
  const from = order.indexOf(a)
  const to = order.indexOf(b)
  if (from < 0 || to < 0) return []
  return order.slice(Math.min(from, to), Math.max(from, to) + 1)
}

/// A click on `id`: alone; Ctrl adds or takes it out; Shift selects from
/// the anchor (Ctrl+Shift adds the range).
export function pick(
  sel: Selection,
  order: readonly number[],
  id: number,
  mods: { ctrl?: boolean; shift?: boolean },
): Selection {
  if (mods.shift && sel.anchor !== null) {
    const span = range(order, sel.anchor, id)
    if (span.length) {
      const ids = new Set(mods.ctrl ? sel.ids : [])
      for (const i of span) ids.add(i)
      return { ids, anchor: sel.anchor }
    }
  }
  if (mods.ctrl) return toggle(sel, id)
  return { ids: new Set([id]), anchor: id }
}

/// The box of a card, or Space: adds or takes out `id`.
export function toggle(sel: Selection, id: number): Selection {
  const ids = new Set(sel.ids)
  if (!ids.delete(id)) ids.add(id)
  return { ids, anchor: id }
}

/// Shift + arrow: from the anchor (else from `from`, the focused media)
/// to `to`.
export function extendTo(sel: Selection, order: readonly number[], from: number, to: number): Selection {
  const anchor = sel.anchor !== null && order.includes(sel.anchor) ? sel.anchor : from
  return { ids: new Set(range(order, anchor, to)), anchor }
}

export function selectAll(order: readonly number[]): Selection {
  return { ids: new Set(order), anchor: order[0] ?? null }
}

/// The selected ids among `order`, in its order (what an action acts on).
export function selectedIn(sel: Selection, order: readonly number[]): number[] {
  return order.filter((id) => sel.ids.has(id))
}

/// `sel` without the ids no longer in `present`; the same object when
/// nothing is gone.
export function keepPresent(sel: Selection, present: ReadonlySet<number>): Selection {
  const gone = [...sel.ids].some((id) => !present.has(id)) || (sel.anchor !== null && !present.has(sel.anchor))
  if (!gone) return sel
  return {
    ids: new Set([...sel.ids].filter((id) => present.has(id))),
    anchor: sel.anchor !== null && present.has(sel.anchor) ? sel.anchor : null,
  }
}

export type MoveKey = 'ArrowLeft' | 'ArrowRight' | 'ArrowUp' | 'ArrowDown' | 'Home' | 'End'

export const MOVE_KEYS: readonly string[] = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End']

/// Where the focus goes from `from` with `key`. Left / right follow the
/// order across groups; up / down follow the column, into the next or
/// previous group at its first or last row (the column kept, or the last
/// media of a short row). No focus, or one no longer shown: the first.
export function move(
  layout: readonly (readonly number[])[],
  from: number | null,
  key: MoveKey,
  columns: number,
): number | null {
  const groups = layout.filter((g) => g.length)
  const order = groups.flat()
  if (!order.length) return null
  const at = from === null ? -1 : order.indexOf(from)
  if (at < 0) return order[0]
  const cols = Math.max(1, columns)
  switch (key) {
    case 'Home':
      return order[0]
    case 'End':
      return order[order.length - 1]
    case 'ArrowLeft':
      return order[Math.max(0, at - 1)]
    case 'ArrowRight':
      return order[Math.min(order.length - 1, at + 1)]
  }
  const g = groups.findIndex((group) => group.includes(from!))
  const group = groups[g]
  const index = group.indexOf(from!)
  const row = Math.floor(index / cols)
  const column = index % cols
  const lastRow = Math.floor((group.length - 1) / cols)
  if (key === 'ArrowDown') {
    if (row < lastRow) return group[Math.min(group.length - 1, index + cols)]
    const next = groups[g + 1]
    return next ? next[Math.min(next.length - 1, column)] : from
  }
  if (row > 0) return group[index - cols]
  const previous = groups[g - 1]
  if (!previous) return from
  const start = Math.floor((previous.length - 1) / cols) * cols
  return previous[Math.min(previous.length - 1, start + column)]
}

/// Where the focus goes once `removed` left: it stays if its media is
/// still there; else the next one still there, else the previous one.
export function nextAfterRemoval(
  order: readonly number[],
  removed: ReadonlySet<number>,
  focus: number | null,
): number | null {
  if (focus !== null && !removed.has(focus) && order.includes(focus)) return focus
  const at = focus === null ? 0 : Math.max(0, order.indexOf(focus))
  const after = order.slice(at).find((id) => !removed.has(id))
  if (after !== undefined) return after
  return [...order.slice(0, at)].reverse().find((id) => !removed.has(id)) ?? null
}
