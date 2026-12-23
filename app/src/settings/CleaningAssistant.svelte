<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'

  import { gameLabel } from '../games/tiles'
  import { cleaningFind, cleaningRemove, cleaningStop, libraryOpen } from '../lib/api'
  import { formatBytes, formatTakenAt } from '../lib/format'
  import { t, tn } from '../lib/i18n.svelte'
  import Icon from '../lib/Icon.svelte'
  import WaitingBars from '../lib/WaitingBars.svelte'
  import type { CleaningRules, CleaningSuggestion } from '../lib/types'
  import ConfirmDelete from '../library/ConfirmDelete.svelte'
  import { nearScreen } from '../library/nearScreen'
  import Thumb from '../library/Thumb.svelte'
  import { TABS, under, weightOf, without, type Tab } from './cleaning'
  import Segmented from './Segmented.svelte'

  // The cleaning assistant: what `rules` propose to remove. Nothing is
  // checked at first; what the user checks goes to the recycle bin.
  let { rules, onclose }: { rules: CleaningRules; onclose: () => void } = $props()

  let dialog: HTMLDialogElement
  let closeButton: HTMLButtonElement
  let list = $state.raw<CleaningSuggestion[] | null>(null)
  let failure = $state<string | null>(null)
  let tab = $state<Tab>('all')
  const checked = new SvelteSet<number>()
  const near = new SvelteSet<number>()
  let confirming = $state(false)
  let removing = $state(false)
  /// What the last removal did; computed when shown.
  let said = $state<{ error: boolean; text: () => string }[]>([])

  let shown = $derived(under(list ?? [], tab))
  let allChecked = $derived(shown.length > 0 && shown.every((s) => checked.has(s.item.id)))
  let weight = $derived(weightOf(list ?? [], checked))
  let tabs = $derived([
    { value: 'all' as Tab, label: t('settings.cleaning.all') },
    ...TABS.map((value) => {
      const count = under(list ?? [], value).length
      return { value: value as Tab, label: t(`settings.cleaning.tab.${value}`, { count }), disabled: !count }
    }),
  ])

  const date = (s: CleaningSuggestion['item']) => formatTakenAt(s.taken_at, new Date().getFullYear())

  async function find() {
    failure = null
    try {
      list = await cleaningFind(rules)
    } catch (e) {
      failure = String(e)
    }
  }

  onMount(() => {
    dialog.showModal()
    void find()
    return () => void cleaningStop().catch(() => {})
  })

  function toggle(id: number, on: boolean) {
    if (on) checked.add(id)
    else checked.delete(id)
  }

  function toggleAll() {
    const on = !allChecked
    for (const { item } of shown) toggle(item.id, on)
  }

  async function remove() {
    const before = list ?? []
    removing = true
    said = []
    try {
      const { deleted, kept } = await cleaningRemove([...checked])
      const gone = new Set(deleted)
      const size = weightOf(before, gone)
      const lines: typeof said = []
      if (deleted.length)
        lines.push({ error: false, text: () => tn('settings.cleaning.removed', deleted.length, { size: formatBytes(size) }) })
      if (kept.length) lines.push({ error: true, text: () => tn('settings.cleaning.kept', kept.length, { reason: kept[0].reason }) })
      said = lines
      list = without(before, gone)
      checked.clear()
      if (!under(list, tab).length) tab = 'all'
    } catch (e) {
      const text = String(e)
      said = [{ error: true, text: () => text }]
    } finally {
      removing = false
      await tick()
      closeButton?.focus()
    }
  }

  async function open(id: number) {
    try {
      await libraryOpen(id)
    } catch (e) {
      const text = String(e)
      said = [{ error: true, text: () => text }]
    }
  }
</script>

<dialog data-part="dialog" bind:this={dialog} onclose={(e) => e.target === dialog && onclose()} aria-labelledby="cleaning-title">
  <h2 data-part="dialog-title" id="cleaning-title" class="display">{t('settings.cleaning.title')}</h2>
  {#if failure}
    <div class="state" data-part="cleaning-state">
      <Icon name="warn" size={32} weight={1.2} />
      <h3 data-part="cleaning-state-title">{t('settings.cleaning.failed')}</h3>
      <p data-part="cleaning-state-text">{failure}</p>
      <button class="btn" onclick={() => void find()}>{t('common.retry')}</button>
    </div>
  {:else if !list}
    <div class="state" data-part="cleaning-state" role="status">
      <WaitingBars size={32} />
      <p data-part="cleaning-state-text">{t('settings.cleaning.searching')}</p>
    </div>
  {:else if !list.length}
    <div class="state" data-part="cleaning-state">
      <Icon name="check" size={32} weight={1.2} />
      <h3 data-part="cleaning-state-title">{t('settings.cleaning.empty.title')}</h3>
      <p data-part="cleaning-state-text">{t('settings.cleaning.empty.text')}</p>
    </div>
  {:else}
    <p class="lead" data-part="dialog-text">{t('settings.cleaning.explain')}</p>
    <div class="bar" data-part="cleaning-bar">
      <span class="visually-hidden" id="cleaning-tab-t">{t('settings.cleaning.show')}</span>
      <Segmented id="cleaning-tab" bind:value={tab} options={tabs} />
      <button class="btn ghost" data-part="cleaning-check-all" disabled={removing} onclick={toggleAll}
        >{allChecked ? t('settings.cleaning.uncheck_all') : t('settings.cleaning.check_all')}</button
      >
    </div>
    {#key tab}
      <ul data-part="cleaning-list" data-near-root aria-label={t('settings.cleaning.list')} inert={removing}>
        {#each shown as { item, reasons, same_as } (item.id)}
          <li data-part="cleaning-item" class:on={checked.has(item.id)} use:nearScreen={(isNear) => isNear && near.add(item.id)}>
            <input
              id="clean-{item.id}"
              data-part="cleaning-check"
              type="checkbox"
              checked={checked.has(item.id)}
              onchange={(e) => toggle(item.id, e.currentTarget.checked)}
            />
            <button
              class="thumb"
              data-part="cleaning-open"
              aria-label={t('settings.cleaning.open', { name: item.name })}
              title={t('settings.cleaning.open', { name: item.name })}
              onclick={() => void open(item.id)}><Thumb {item} near={near.has(item.id)} icon={18} /></button
            >
            <label class="text" data-part="cleaning-text" for="clean-{item.id}">
              <span class="name" data-part="cleaning-name">{gameLabel(item.game)} · {date(item)}</span>
              <span class="why" data-part="cleaning-why"
                >{reasons.map((reason) => t(`settings.cleaning.reason.${reason}`)).join(' · ')}{#if same_as}<span class="kept" data-part="cleaning-kept"
                    >{t('settings.cleaning.same_as', { name: gameLabel(same_as.game), date: date(same_as) })}</span
                  >{/if}</span
              >
            </label>
            <span class="size" data-part="cleaning-size">{formatBytes(item.bytes)}</span>
          </li>
        {/each}
      </ul>
    {/key}
  {/if}
  <div class="actions" data-part="dialog-actions">
    <div class="said" data-part="cleaning-status" role="status">
      {#if checked.size}
        <p data-part="cleaning-status-line">{tn('settings.cleaning.checked', checked.size, { size: formatBytes(weight) })}</p>
      {:else}
        {#each said as line, i (i)}<p class:error={line.error} data-part="cleaning-status-line">{line.text()}</p>{/each}
      {/if}
    </div>
    {#if list?.length}
      <button class="btn danger" data-part="cleaning-remove" disabled={!checked.size || removing} aria-busy={removing} onclick={() => (confirming = true)}
        ><Icon name="trash" size={14} />{checked.size ? tn('settings.cleaning.bin', checked.size) : t('settings.cleaning.bin.none')}</button
      >
    {/if}
    <button class="btn" bind:this={closeButton} onclick={() => dialog.close()}>{t('common.close')}</button>
  </div>
</dialog>

{#if confirming}
  <ConfirmDelete count={checked.size} onconfirm={() => void remove()} onclose={() => (confirming = false)} />
{/if}

<style>
  @layer windows11 {
    dialog {
      width: min(820px, calc(100vw - 48px));
      height: min(720px, calc(100vh - 48px));
      padding: 20px 24px;
      border: 1px solid var(--line);
      border-radius: var(--radius-dialog);
      background: var(--dialog);
      color: var(--tx);
      box-shadow: var(--shadow-menu);
    }

    dialog[open] {
      display: flex;
      flex-direction: column;
    }

    dialog::backdrop {
      background: var(--backdrop);
    }

    h2 {
      margin: 0;
      font-size: 20px;
      line-height: 28px;
    }

    h3 {
      margin: 0;
      color: var(--tx);
      font-size: 16px;
    }

    p {
      margin: 0;
    }

    .lead {
      margin-top: 4px;
      color: var(--mut);
      font-size: 13.5px;
    }

    .state {
      flex: 1;
      display: grid;
      place-content: center;
      justify-items: center;
      gap: 8px;
      color: var(--mut);
      font-size: 13.5px;
      text-align: center;
    }

    .bar {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      margin: 14px 0 8px;
    }

    ul {
      flex: 1;
      min-height: 0;
      margin: 0 -8px;
      padding: 0 8px;
      overflow: auto;
      list-style: none;
    }

    li {
      display: flex;
      align-items: center;
      gap: 12px;
      padding: 6px 8px;
      border-radius: var(--radius-ctl);
      content-visibility: auto;
      contain-intrinsic-size: auto 66px;
    }

    li:hover {
      background: var(--hover);
    }

    li.on {
      background: var(--sub);
    }

    li input {
      flex: none;
      width: 18px;
      height: 18px;
      margin: 0;
      accent-color: var(--acc);
    }

    .thumb {
      position: relative;
      flex: none;
      width: 96px;
      height: 54px;
      padding: 0;
      overflow: hidden;
      border: 0;
      border-radius: 5px;
      background: var(--sub);
    }

    .thumb:focus-visible {
      outline: 2px solid var(--tx);
      outline-offset: 1px;
    }

    .text {
      flex: 1;
      min-width: 0;
      display: grid;
      gap: 2px;
      align-content: center;
      align-self: stretch;
    }

    .name {
      overflow: hidden;
      font-size: 13.5px;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .why {
      color: var(--mut);
      font-size: 12.5px;
    }

    .kept {
      display: block;
    }

    .size {
      flex: none;
      color: var(--mut);
      font-size: 13px;
    }

    .actions {
      display: flex;
      align-items: center;
      gap: 8px;
      margin-top: 14px;
    }

    .said {
      flex: 1;
      min-width: 0;
      font-size: 13px;
    }

    .error {
      color: var(--danger);
    }
  }
</style>