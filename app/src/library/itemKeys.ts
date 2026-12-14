// The keys of a card or a row (its button): Enter opens it, Space adds it
// to the selection or takes it out, the menu key (or Shift + F10) opens its
// menu; the others go to the page (moves).

export type ItemHandlers = {
  onopen: () => void
  ontoggle: () => void
  /// Its menu, at a point of the window.
  onmenu: (x: number, y: number) => void
  onkey: (event: KeyboardEvent) => void
}

export function itemKeydown(event: KeyboardEvent, on: ItemHandlers) {
  if (event.key === 'Enter') {
    event.preventDefault()
    on.onopen()
  } else if (event.key === ' ') {
    event.preventDefault()
    on.ontoggle()
  } else if (event.key === 'ContextMenu' || (event.key === 'F10' && event.shiftKey)) {
    event.preventDefault()
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect()
    on.onmenu(box.left + Math.min(box.width / 2, 160), box.top + Math.min(box.height / 2, 30))
  } else {
    on.onkey(event)
  }
}
