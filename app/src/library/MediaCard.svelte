<script lang="ts" module>
  /// The year left out of the dates of the cards.
  const THIS_YEAR = new Date().getFullYear()
</script>

<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import { formatBytes, formatDuration, formatResolution, formatTakenAt, stem } from '../lib/format'
  import { t } from '../lib/i18n.svelte'
  import { gameLabel } from '../games/tiles'
  import type { MediaItem } from '../lib/types'
  import { itemKeydown } from './itemKeys'
  import { nearScreen } from './nearScreen'
  import { arrive } from './arrive'
  import type { Badge } from './share'
  import Thumb from './Thumb.svelte'

  // A card of the grid (mockup B): thumbnail with the duration (or PNG)
  // and the badge of its share (« Partagé », « Envoi… », « Échec »), name,
  // date and size. On hover: the box to
  // select it and the « … » button of its menu (mouse only: the keyboard
  // has Space and the menu key). The whole card is one button, the one
  // focus stop of the grid when `tabbable` (roving tabindex). The star of a
  // favourite always shows; the others have theirs on hover (keyboard: F).
  let {
    item,
    showGame = false,
    badge,
    selected,
    tabbable,
    onpick,
    ontoggle,
    onfavourite,
    onopen,
    onmenu,
    onkey,
  }: {
    item: MediaItem
    /// Under its name, the game it is from (one list of every game).
    showGame?: boolean
    /// Its share (`badgeFor`), if any.
    badge: Badge | null
    selected: boolean
    tabbable: boolean
    /// A click on the card, with its modifiers (Ctrl, Maj).
    onpick: (event: MouseEvent) => void
    /// The box: adds or takes it out of the selection.
    ontoggle: () => void
    /// The star: puts it in the favourites or takes it out.
    onfavourite: () => void
    onopen: () => void
    /// Its menu, at a point of the window.
    onmenu: (x: number, y: number) => void
    /// A key on the card (moves, Space, Enter, menu key…).
    onkey: (event: KeyboardEvent) => void
  } = $props()

  /// The card is near the screen (`nearScreen`).
  let near = $state(false)

  let date = $derived(formatTakenAt(item.taken_at))
  let tooltip = $derived(
    [item.name, date, item.width && item.height ? formatResolution(item.width, item.height) : null]
      .filter(Boolean)
      .join(' · '),
  )

  const keydown = (event: KeyboardEvent) => itemKeydown(event, { onopen, ontoggle, onmenu, onkey })

  function more(event: MouseEvent) {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect()
    onmenu(box.left, box.bottom + 4)
  }
</script>

<div class="card" data-part="media-card" class:sel={selected} class:game={showGame} data-id={item.id} title={tooltip} use:nearScreen={(isNear) => (near = isNear)} in:arrive>
  <button
    class="hit"
    data-part="media-hit"
    tabindex={tabbable ? 0 : -1}
    aria-pressed={selected}
    aria-label={item.favourite ? t('library.item.favourite', { name: stem(item.name), date }) : `${stem(item.name)}, ${date}`}
    onclick={onpick}
    ondblclick={onopen}
    oncontextmenu={(e) => {
      e.preventDefault()
      onmenu(e.clientX, e.clientY)
    }}
    onkeydown={keydown}
  ></button>
  <div class="th" data-part="thumb">
    <Thumb {item} {near} />
    {#if badge}
      <span class="badge {badge.tone}" data-part="share-badge">
        {#if badge.tone === 'ok'}<Icon name="check" size={12} weight={1.8} />{:else if badge.tone === 'ko'}<Icon
            name="warn"
            size={12}
            weight={1.8}
          />{/if}{badge.label}
        {#if badge.tone === 'up'}<i class="bar" data-part="share-badge-progress"><i style:width="{Math.round((badge.progress ?? 0) * 100)}%"></i></i>{/if}
      </span>
    {/if}
    <span class="pill" data-part="media-duration">{item.kind === 'clip' && item.duration_ms !== null ? formatDuration(item.duration_ms) : item.kind === 'clip' ? 'MP4' : 'PNG'}</span>
    <button
      class="fav"
      data-part="media-favourite"
      tabindex="-1"
      aria-pressed={item.favourite}
      aria-label={item.favourite ? t('library.action.unfavourite') : t('library.action.favourite')}
      title={t('common.with_shortcut', { label: item.favourite ? t('library.action.unfavourite') : t('library.action.favourite'), shortcut: 'F' })}
      onclick={onfavourite}
      ondblclick={(e) => e.stopPropagation()}><Icon name="star" size={14} exact /></button
    >
    <button
      class="ck"
      data-part="media-check"
      tabindex="-1"
      aria-label={selected ? t('library.item.unselect') : t('library.item.select')}
      onclick={ontoggle}
      ondblclick={(e) => e.stopPropagation()}>{#if selected}<Icon name="check" size={14} weight={2.4} exact />{/if}</button
    >
    <button class="more" data-part="media-more" tabindex="-1" aria-label={t('library.item.actions')} onclick={more} ondblclick={(e) => e.stopPropagation()}><Icon name="more" /></button>
  </div>
  <div class="tx" data-part="media-text">
    <div class="n" data-part="media-name">{stem(item.name)}</div>
    {#if showGame}<div class="g" data-part="media-game">{gameLabel(item.game)}</div>{/if}
    <div class="m" data-part="media-meta"><span data-part="media-date">{formatTakenAt(item.taken_at, THIS_YEAR)}</span><span data-part="media-size">{formatBytes(item.bytes)}</span></div>
  </div>
</div>

<style>
  @layer base {
    .card {
      position: relative !important;
    }

    .hit {
      position: absolute !important;
      inset: 0 !important;
      z-index: 1 !important;
    }
  }

  @layer windows11 {
    .card {
      background: var(--card);
      border: 1px solid var(--card-line);
      border-radius: var(--radius-card);
      box-shadow: var(--shadow);
      cursor: default;
      user-select: none;
      content-visibility: auto;
      contain-intrinsic-size: auto calc(var(--card-size, 160px) * 9 / 16 + 52px);
    }

    .card.game {
      contain-intrinsic-size: auto calc(var(--card-size, 160px) * 9 / 16 + 72px);
    }

    .card:hover,
    .card:has(.hit:focus-visible) {
      background: var(--sub);
      box-shadow: var(--shadow-hover);
    }

    .card.sel {
      background: var(--acc-bg);
      border-color: var(--acc);
      box-shadow: 0 0 0 1px var(--acc);
    }

    /* The whole card is the button; the box and « … » sit above it. */
    .hit {
      border-radius: var(--radius-card);
      cursor: default;
    }

    .hit:focus-visible {
      outline: 2px solid var(--acc);
      outline-offset: 2px;
    }

    .th {
      position: relative;
      aspect-ratio: 16 / 9;
      overflow: hidden;
      border-radius: 7px 7px 0 0;
      background: var(--sub);
    }

    .pill {
      position: absolute;
      right: 6px;
      bottom: 6px;
      background: var(--scrim);
      color: var(--on-scrim);
      font-size: 11.5px;
      font-weight: 600;
      padding: 1px 6px;
      border-radius: var(--radius-ctl);
    }

    .badge {
      position: absolute;
      left: 6px;
      top: 6px;
      display: flex;
      align-items: center;
      gap: 5px;
      font-size: 11.5px;
      font-weight: 600;
      padding: 2px 7px;
      border-radius: 10px;
    }

    .badge.ok {
      background: var(--ok-bg);
      color: var(--ok);
    }

    .badge.ko {
      background: var(--danger-bg);
      color: var(--danger);
    }

    .badge.up {
      background: var(--scrim);
      color: var(--on-scrim);
    }

    .bar {
      display: block;
      width: 34px;
      height: 4px;
      border-radius: 2px;
      background: color-mix(in srgb, var(--on-scrim) 25%, transparent);
      overflow: hidden;
    }

    .bar i {
      display: block;
      height: 100%;
      background: var(--acc);
    }

    .ck,
    .more {
      position: absolute;
      z-index: 2;
      top: 6px;
      display: none;
      place-items: center;
      background: var(--card);
      color: var(--tx);
    }

    .ck {
      left: 6px;
      width: 20px;
      height: 20px;
      border-radius: var(--radius-ctl);
      border: 1px solid var(--mut);
    }

    .fav {
      position: absolute;
      z-index: 2;
      left: 6px;
      bottom: 6px;
      display: none;
      place-items: center;
      width: 22px;
      height: 22px;
      border-radius: var(--radius-ctl);
      background: var(--scrim);
      color: var(--on-scrim);
    }

    .fav[aria-pressed='true'] {
      display: grid;
      color: var(--ic-yellow-a);
    }

    .more {
      right: 6px;
      width: 28px;
      height: 28px;
      border-radius: 5px;
      box-shadow: var(--shadow-hover);
    }

    .card:hover .ck,
    .card:has(.hit:focus-visible) .ck,
    .card.sel .ck,
    .card:hover .fav,
    .card:has(.hit:focus-visible) .fav,
    .card:hover .more,
    .card:has(.hit:focus-visible) .more {
      display: grid;
    }

    .card.sel .ck {
      background: var(--acc);
      border-color: var(--acc);
      color: var(--on-acc);
    }

    /* Selected: beside the box. Under the pointer or the keyboard focus, the
       « … » button may cover it. */
    .card.sel .badge {
      left: 32px;
    }

    .card:hover .badge,
    .card:has(.hit:focus-visible) .badge {
      display: none;
    }

    .tx {
      padding: 8px 10px 9px;
    }

    .n {
      font-weight: 600;
      font-size: 13px;
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .g {
      color: var(--mut);
      font-size: 12px;
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .m {
      color: var(--mut);
      font-size: 12px;
      display: flex;
      justify-content: space-between;
      gap: 8px;
      white-space: nowrap;
    }

    .m span:first-child {
      overflow: hidden;
      text-overflow: ellipsis;
    }
  }
</style>
