<script lang="ts">
  import type { Snippet } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import Select from '../lib/Select.svelte'
  import type { DatePreset, FilterState, SortKey } from '../lib/filters'
  import type { GameCount, MediaKind } from '../lib/types'

  // The command bar (mockup B): Jeu, Type, Date, Tri, and `end` on the
  // right (the count, or the actions of the selection). Each list is a
  // Windows 11 drop-down (Select).
  let {
    filters = $bindable(),
    sort = $bindable(),
    games,
    hideGame = false,
    end,
  }: {
    filters: FilterState
    sort: SortKey
    games: GameCount[]
    /// The page of one game: no menu Jeu.
    hideGame?: boolean
    end?: Snippet
  } = $props()

  const KINDS: { value: MediaKind | null; label: string }[] = [
    { value: null, label: 'Clips et screenshots' },
    { value: 'clip', label: 'Clips' },
    { value: 'screenshot', label: 'Screenshots' },
  ]
  const DATES: { value: DatePreset; label: string }[] = [
    { value: 'all', label: 'Toutes' },
    { value: 'today', label: "Aujourd'hui" },
    { value: '7d', label: '7 derniers jours' },
    { value: '30d', label: '30 derniers jours' },
    { value: 'custom', label: 'Période…' },
  ]
  const SORTS: { value: SortKey; label: string }[] = [
    { value: 'newest', label: 'Plus récents' },
    { value: 'oldest', label: 'Plus anciens' },
    { value: 'largest', label: 'Plus gros' },
    { value: 'smallest', label: 'Plus petits' },
    { value: 'longest', label: 'Plus longs' },
    { value: 'shortest', label: 'Plus courts' },
    { value: 'name', label: 'Nom (A → Z)' },
    { value: 'name-desc', label: 'Nom (Z → A)' },
  ]

  /// « Tous », then the games; the filter may name a game that has no
  /// media left.
  let gameOptions = $derived([
    { value: null as string | null, label: 'Tous' },
    ...games.map((g) => ({ value: g.game as string | null, label: `${g.game} (${g.count})` })),
    ...(filters.game && !games.some((g) => g.game === filters.game) ? [{ value: filters.game, label: `${filters.game} (0)` }] : []),
  ])
</script>

<div class="cmd">
  {#if !hideGame}
    <Select label="Jeu" bind:value={filters.game} options={gameOptions} display={filters.game ?? 'Tous'}>
      {#snippet lead()}<span class="lbl">Jeu</span>{/snippet}
    </Select>
  {/if}
  <Select label="Type" bind:value={filters.kind} options={KINDS}>
    {#snippet lead()}<span class="lbl">Type</span>{/snippet}
  </Select>
  <Select label="Date" bind:value={filters.date} options={DATES}>
    {#snippet lead()}<span class="lbl">Date</span>{/snippet}
  </Select>
  {#if filters.date === 'custom'}
    <input class="day" type="date" bind:value={filters.from} max={filters.to || undefined} aria-label="Du" />
    <span class="to">au</span>
    <input class="day" type="date" bind:value={filters.to} min={filters.from || undefined} aria-label="Au" />
  {/if}
  <Select label="Tri" bind:value={sort} options={SORTS}>
    {#snippet lead()}<Icon name="sort" size={14} />{/snippet}
  </Select>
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

  .lbl {
    color: var(--mut);
  }

  .day {
    height: 32px;
    padding: 0 8px;
    background: var(--field);
    border: 1px solid var(--line);
    border-bottom-color: var(--line-strong);
    border-radius: 4px;
    font-size: 14px;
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
