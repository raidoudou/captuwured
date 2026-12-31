<script lang="ts" module>
  /// The year left out of the dates of the list.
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
  import type { Badge } from './share'
  import Thumb from './Thumb.svelte'

  // A row of the list (small thumbnail, name over date · duration · size)
  // or of the details (one column each, under the headers of `Grid`). It
  // behaves as a card: the whole row is one button, the box and « … » show
  // on hover, the keys are those of `itemKeydown`.
  let {
    item,
    showGame = false,
    details,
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
    /// Beside its name, the game it is from (one list of every game).
    showGame?: boolean
    /// One column per field (else the list).
    details: boolean
    badge: Badge | null
    selected: boolean
    tabbable: boolean
    onpick: (event: MouseEvent) => void
    ontoggle: () => void
    onfavourite: () => void
    onopen: () => void
    onmenu: (x: number, y: number) => void
    onkey: (event: KeyboardEvent) => void
  } = $props()

  let near = $state(false)
  let date = $derived(formatTakenAt(item.taken_at, details ? undefined : THIS_YEAR))
  let duration = $derived(
    item.kind === 'clip' ? (item.duration_ms !== null ? formatDuration(item.duration_ms) : 'MP4') : 'PNG',
  )
  let resolution = $derived(item.width && item.height ? formatResolution(item.width, item.height) : '')

  const keydown = (event: KeyboardEvent) => itemKeydown(event, { onopen, ontoggle, onmenu, onkey })

  function more(event: MouseEvent) {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect()
    onmenu(box.left, box.bottom + 4)
  }
</script>

<div
  class="row"
  data-part="media-row"
  class:details
  class:sel={selected}
  data-id={item.id}
  title={details ? item.name : [item.name, resolution].filter(Boolean).join(' · ')}
  use:nearScreen={(isNear) => (near = isNear)}
>
  <button
    class="hit"
    data-part="media-hit"
    tabindex={tabbable ? 0 : -1}
    aria-pressed={selected}
    aria-label={item.favourite
      ? t('library.item.favourite', { name: stem(item.name), date: formatTakenAt(item.taken_at) })
      : `${stem(item.name)}, ${formatTakenAt(item.taken_at)}`}
    onclick={onpick}
    ondblclick={onopen}
    oncontextmenu={(e) => {
      e.preventDefault()
      onmenu(e.clientX, e.clientY)
    }}
    onkeydown={keydown}
  ></button>
  <span class="cell box" data-part="media-check-cell">
    <button
      class="ck"
      data-part="media-check"
      tabindex="-1"
      aria-label={selected ? t('library.item.unselect') : t('library.item.select')}
      onclick={ontoggle}
      ondblclick={(e) => e.stopPropagation()}>{#if selected}<Icon name="check" size={12} weight={2.4} exact />{/if}</button
    >
  </span>
  <span class="th" data-part="thumb"><Thumb {item} {near} icon={details ? 14 : 18} /></span>
  {#if details}
    <span class="cell n" data-part="media-name">{stem(item.name)}{#if showGame}<span class="g" data-part="media-game">{gameLabel(item.game)}</span>{/if}</span>
    <span class="cell m" data-part="media-date">{date}</span>
    <span class="cell m num" data-part="media-duration">{duration}</span>
    <span class="cell m num opt" data-part="media-resolution">{resolution}</span>
    <span class="cell m num" data-part="media-size">{formatBytes(item.bytes)}</span>
    <span class="cell share opt" data-part="media-share-cell">{#if badge}<span class="badge {badge.tone}" data-part="share-badge">{badge.label}</span>{/if}</span>
  {:else}
    <span class="cell tx" data-part="media-text">
      <span class="n" data-part="media-name">{stem(item.name)}</span>
      <span class="m" data-part="media-meta">{#if showGame}{gameLabel(item.game)} · {/if}{date} · {duration} · {formatBytes(item.bytes)}</span>
    </span>
    <span class="cell share" data-part="media-share-cell">{#if badge}<span class="badge {badge.tone}" data-part="share-badge">{badge.label}</span>{/if}</span>
  {/if}
  <span class="cell end" data-part="media-favourite-cell">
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
  </span>
  <span class="cell end" data-part="media-more-cell">
    <button class="more" data-part="media-more" tabindex="-1" aria-label={t('library.item.actions')} onclick={more} ondblclick={(e) => e.stopPropagation()}
      ><Icon name="more" /></button
    >
  </span>
</div>

<style>
  @layer base {
    .row {
      position: relative !important;
    }

    .hit {
      position: absolute !important;
      inset: 0 !important;
      z-index: 1 !important;
    }
  }

  @layer windows11 {
    .row {
      display: grid;
      grid-template-columns: 28px 72px minmax(0, 1fr) auto 28px 36px;
      align-items: center;
      gap: 0 10px;
      height: 52px;
      padding: 0 4px 0 6px;
      border-radius: 6px;
      cursor: default;
      user-select: none;
      content-visibility: auto;
      contain-intrinsic-size: auto 52px;
    }

    .row.details {
      grid-template-columns: var(--details-columns);
      height: 36px;
      contain-intrinsic-size: auto 36px;
    }

    .row:hover,
    .row:has(.hit:focus-visible) {
      background: var(--hover);
    }

    .row.sel {
      background: var(--acc-bg);
      box-shadow: inset 0 0 0 1px var(--acc);
    }

    .hit {
      border-radius: 6px;
      cursor: default;
    }

    .hit:focus-visible {
      outline: 2px solid var(--acc);
      outline-offset: -2px;
    }

    .cell {
      min-width: 0;
      overflow: hidden;
    }

    .th {
      position: relative;
      aspect-ratio: 16 / 9;
      width: 100%;
      overflow: hidden;
      border-radius: var(--radius-ctl);
      background: var(--sub);
    }

    .box,
    .end {
      display: grid;
      place-items: center;
    }

    .ck,
    .fav,
    .more {
      position: relative;
      z-index: 2;
      visibility: hidden;
      display: grid;
      place-items: center;
      color: var(--tx);
    }

    .ck {
      width: 18px;
      height: 18px;
      border-radius: var(--radius-ctl);
      border: 1px solid var(--mut);
      background: var(--card);
    }

    .fav,
    .more {
      width: 28px;
      height: 28px;
      border-radius: 5px;
    }

    .fav[aria-pressed='true'] {
      visibility: visible;
      color: var(--ic-yellow-b);
    }

    .fav:hover,
    .more:hover {
      background: var(--sub);
    }

    .row:hover .ck,
    .row:has(.hit:focus-visible) .ck,
    .row.sel .ck,
    .row:hover .fav,
    .row:has(.hit:focus-visible) .fav,
    .row:hover .more,
    .row:has(.hit:focus-visible) .more {
      visibility: visible;
    }

    .row.sel .ck {
      background: var(--acc);
      border-color: var(--acc);
      color: var(--on-acc);
    }

    .tx {
      display: flex;
      flex-direction: column;
      gap: 2px;
    }

    .n,
    .m {
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .n {
      font-weight: 600;
      font-size: 13px;
    }

    .m {
      color: var(--mut);
      font-size: 12px;
    }

    .details .n {
      font-weight: 400;
    }

    .g {
      margin-left: 10px;
      color: var(--mut);
      font-size: 12px;
    }

    .details .m {
      font-size: 12.5px;
    }

    .num {
      font-variant-numeric: tabular-nums;
    }

    .badge {
      display: inline-block;
      font-size: 11.5px;
      font-weight: 600;
      padding: 1px 7px;
      border-radius: 10px;
      white-space: nowrap;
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
      background: var(--sub);
      color: var(--tx);
    }
  }
</style>
