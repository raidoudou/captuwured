<script lang="ts">
  import type { Snippet } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import Select from '../lib/Select.svelte'
  import type { DatePreset, FilterState, SortKey } from '../lib/filters'
  import { formatNumber, t } from '../lib/i18n.svelte'
  import { gameLabel } from '../games/tiles'
  import type { GameCount, MediaKind } from '../lib/types'

  // The command bar (mockup B): Jeu, Type, Date, Favoris, Tri, and `end` on the
  // right (the count, the view). While media are selected, their actions
  // (`selection`) take the place of the lists, as in the Explorer of
  // Windows: the bar keeps one line, the grid under it does not move. Each
  // list is a Windows 11 drop-down (Select).
  let {
    filters = $bindable(),
    sort = $bindable(),
    games,
    hideGame = false,
    hideLists = false,
    selection,
    end,
  }: {
    filters: FilterState
    sort: SortKey
    games: GameCount[]
    /// The page of one game: no menu Jeu.
    hideGame?: boolean
    /// The page of one session: no list at all.
    hideLists?: boolean
    /// The actions of the selection, instead of the lists (none: the lists).
    selection?: Snippet
    end?: Snippet
  } = $props()

  let kinds: { value: MediaKind | null; label: string }[] = $derived([
    { value: null, label: t('library.filter.kind.all') },
    { value: 'clip', label: t('library.filter.kind.clips') },
    { value: 'screenshot', label: t('library.filter.kind.screenshots') },
  ])
  let dates: { value: DatePreset; label: string }[] = $derived([
    { value: 'all', label: t('library.filter.date.all') },
    { value: 'today', label: t('library.filter.date.today') },
    { value: '7d', label: t('library.filter.date.7d') },
    { value: '30d', label: t('library.filter.date.30d') },
    { value: 'custom', label: t('library.filter.date.custom') },
  ])
  let sorts: { value: SortKey; label: string }[] = $derived([
    { value: 'newest', label: t('library.sort.newest') },
    { value: 'oldest', label: t('library.sort.oldest') },
    { value: 'largest', label: t('library.sort.largest') },
    { value: 'smallest', label: t('library.sort.smallest') },
    { value: 'longest', label: t('library.sort.longest') },
    { value: 'shortest', label: t('library.sort.shortest') },
    { value: 'name', label: t('library.sort.name') },
    { value: 'name-desc', label: t('library.sort.name_desc') },
  ])

  /// « All », then the games; the filter may name a game that has no
  /// media left.
  let gameOptions = $derived([
    { value: null as string | null, label: t('library.filter.game.all') },
    ...games.map((g) => ({ value: g.game as string | null, label: `${gameLabel(g.game)} (${formatNumber(g.count)})` })),
    ...(filters.game && !games.some((g) => g.game === filters.game)
      ? [{ value: filters.game, label: `${gameLabel(filters.game)} (${formatNumber(0)})` }]
      : []),
  ])
</script>

<div class="cmd" data-part="filter-bar">
  {#if selection}
  <span class="selection" data-part="filter-bar-selection">{@render selection()}</span>
  {:else if !hideLists}
  {#if !hideGame}
    <Select
      label={t('library.filter.game')}
      bind:value={filters.game}
      options={gameOptions}
      display={filters.game ? gameLabel(filters.game) : t('library.filter.game.all')}
    >
      {#snippet lead()}<span class="lbl" data-part="filter-label">{t('library.filter.game')}</span>{/snippet}
    </Select>
  {/if}
  <Select label={t('library.filter.kind')} bind:value={filters.kind} options={kinds}>
    {#snippet lead()}<span class="lbl" data-part="filter-label">{t('library.filter.kind')}</span>{/snippet}
  </Select>
  <Select label={t('library.filter.date')} bind:value={filters.date} options={dates}>
    {#snippet lead()}<span class="lbl" data-part="filter-label">{t('library.filter.date')}</span>{/snippet}
  </Select>
  {#if filters.date === 'custom'}
    <input class="day" data-part="filter-date-input" type="date" bind:value={filters.from} max={filters.to || undefined} aria-label={t('library.filter.date.from')} />
    <span class="to" data-part="filter-date-separator">{t('library.filter.date.to')}</span>
    <input class="day" data-part="filter-date-input" type="date" bind:value={filters.to} min={filters.from || undefined} aria-label={t('library.filter.date.until')} />
  {/if}
  <button
    class="btn"
    data-part="filter-favourites"
    class:on={filters.favourites}
    aria-pressed={filters.favourites}
    onclick={() => (filters.favourites = !filters.favourites)}><Icon name="star" size={14} />{t('library.filter.favourites')}</button
  >
  <Select label={t('library.sort')} bind:value={sort} options={sorts}>
    {#snippet lead()}<Icon name="sort" size={14} />{/snippet}
  </Select>
  {/if}
  <span class="end" data-part="filter-bar-end">{@render end?.()}</span>
</div>

<style>
  @layer windows11 {
    .cmd {
      display: flex;
      align-items: center;
      flex-wrap: wrap;
      gap: 8px;
      padding: 14px 32px 6px;
    }

    .lbl {
      color: var(--mut);
    }

    .btn.on {
      background: var(--sub);
    }

    .day {
      height: 32px;
      padding: 0 8px;
      background: var(--field);
      border: 1px solid var(--line);
      border-bottom-color: var(--line-strong);
      border-radius: var(--radius-ctl);
      font-size: 14px;
    }

    .to {
      color: var(--mut);
      font-size: 13px;
    }

    .selection {
      display: flex;
      align-items: center;
      gap: 8px;
      color: var(--mut);
      font-size: 13px;
    }

    .end {
      margin-left: auto;
      display: flex;
      align-items: center;
      gap: 8px;
      color: var(--mut);
      font-size: 13px;
    }
  }
</style>
