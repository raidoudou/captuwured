<script lang="ts">
  import type { Snippet } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import type { DatePreset, FilterState, SortKey } from '../lib/filters'
  import type { GameCount, MediaKind } from '../lib/types'

  // The command bar (mockup B): Jeu, Type, Date, Tri, and `end` on the
  // right (the count, or the actions of the selection). Each list is a
  // native `<select>` laid over the drawn control: keyboard and pop-up of
  // Windows for free.
  let {
    filters = $bindable(),
    sort = $bindable(),
    games,
    end,
  }: { filters: FilterState; sort: SortKey; games: GameCount[]; end?: Snippet } = $props()

  const KINDS: [MediaKind | null, string][] = [
    [null, 'Clips et screenshots'],
    ['clip', 'Clips'],
    ['screenshot', 'Screenshots'],
  ]
  const DATES: [DatePreset, string][] = [
    ['all', 'Toutes'],
    ['today', "Aujourd'hui"],
    ['7d', '7 derniers jours'],
    ['30d', '30 derniers jours'],
    ['custom', 'Période…'],
  ]
  const SORTS: [SortKey, string][] = [
    ['newest', 'Plus récents'],
    ['oldest', 'Plus anciens'],
    ['largest', 'Plus gros'],
    ['smallest', 'Plus petits'],
    ['longest', 'Plus longs'],
    ['shortest', 'Plus courts'],
    ['name', 'Nom (A → Z)'],
    ['name-desc', 'Nom (Z → A)'],
  ]

  const labelOf = <T,>(list: [T, string][], value: T) => list.find(([v]) => v === value)?.[1] ?? ''
  /// The game filter may name a game that has no media left.
  let gameOptions = $derived(
    filters.game && !games.some((g) => g.game === filters.game) ? [...games, { game: filters.game, count: 0 }] : games,
  )
</script>

<div class="cmd">
  <label class="dd">
    <span class="lbl">Jeu</span>{filters.game ?? 'Tous'}<Icon name="chev" size={12} />
    <select bind:value={filters.game} aria-label="Jeu">
      <option value={null}>Tous</option>
      {#each gameOptions as g (g.game)}<option value={g.game}>{g.game} ({g.count})</option>{/each}
    </select>
  </label>
  <label class="dd">
    <span class="lbl">Type</span>{labelOf(KINDS, filters.kind)}<Icon name="chev" size={12} />
    <select bind:value={filters.kind} aria-label="Type">
      {#each KINDS as [value, label] (label)}<option {value}>{label}</option>{/each}
    </select>
  </label>
  <label class="dd">
    <span class="lbl">Date</span>{labelOf(DATES, filters.date)}<Icon name="chev" size={12} />
    <select bind:value={filters.date} aria-label="Date">
      {#each DATES as [value, label] (value)}<option {value}>{label}</option>{/each}
    </select>
  </label>
  {#if filters.date === 'custom'}
    <input class="day" type="date" bind:value={filters.from} max={filters.to || undefined} aria-label="Du" />
    <span class="to">au</span>
    <input class="day" type="date" bind:value={filters.to} min={filters.from || undefined} aria-label="Au" />
  {/if}
  <label class="dd">
    <Icon name="sort" size={14} />{labelOf(SORTS, sort)}<Icon name="chev" size={12} />
    <select bind:value={sort} aria-label="Tri">
      {#each SORTS as [value, label] (value)}<option {value}>{label}</option>{/each}
    </select>
  </label>
  <span class="end">{@render end?.()}</span>
</div>

<style>
  .cmd {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 14px 32px 6px;
  }

  .dd {
    position: relative;
    height: 32px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px 0 12px;
    background: var(--card);
    border: 1px solid var(--line);
    border-bottom-color: var(--line-strong);
    border-radius: 5px;
    font-size: 13.5px;
    white-space: nowrap;
  }

  .dd:hover,
  .dd:has(select:focus-visible) {
    background: var(--sub);
  }

  .dd:has(select:focus-visible) {
    outline: 2px solid var(--acc);
    outline-offset: 1px;
  }

  .dd :global(.ic),
  .lbl {
    color: var(--mut);
  }

  select {
    position: absolute;
    inset: 0;
    width: 100%;
    opacity: 0;
    cursor: pointer;
    font-size: 13.5px;
  }

  .day {
    height: 32px;
    padding: 0 8px;
    background: var(--field);
    border: 1px solid var(--line);
    border-bottom-color: var(--line-strong);
    border-radius: 5px;
    font-size: 13.5px;
  }

  .to {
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
</style>
