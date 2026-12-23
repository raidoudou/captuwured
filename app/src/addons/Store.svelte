<script lang="ts">
  import { onMount } from 'svelte'

  import { addonInstall, addonsStore } from '../lib/api'
  import Icon from '../lib/Icon.svelte'
  import WaitingBars from '../lib/WaitingBars.svelte'
  import { t } from '../lib/i18n.svelte'
  import type { AddonType, StoreView } from '../lib/types'
  import { STORE_TABS, storeAction, storeError, storeTabContent, typeName } from './addons'
  import AddonPreview from './AddonPreview.svelte'

  // Add-ons › Store: the list of the store, read when the page opens (the
  // only moment it is, with the daily check of updates), by tab. Offline or
  // a list that does not check: said, with « Retry ».
  let view = $state.raw<StoreView | null>(null)
  let loading = $state(true)
  /// Why the store cannot be shown.
  let failure = $state<string | null>(null)
  /// Why an install failed (the store still shown).
  let error = $state<string | null>(null)
  let tab = $state<AddonType>(STORE_TABS[0])
  let busy = $state<string | null>(null)
  let content = $derived(view ? storeTabContent(view, tab) : null)

  async function load() {
    loading = true
    failure = null
    try {
      view = await addonsStore()
    } catch (e) {
      failure = storeError(e)
    } finally {
      loading = false
    }
  }

  onMount(() => void load())

  async function install(id: string) {
    if (busy || !view) return
    busy = id
    error = null
    try {
      await addonInstall(id)
      view = {
        addons: view.addons.map((addon) =>
          addon.id === id ? { ...addon, availability: 'installed' as const } : addon,
        ),
      }
    } catch (e) {
      error = storeError(e)
    } finally {
      busy = null
    }
  }

  function keydown(event: KeyboardEvent) {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return
    event.preventDefault()
    const index = STORE_TABS.indexOf(tab)
    tab = STORE_TABS[(index + (event.key === 'ArrowRight' ? 1 : STORE_TABS.length - 1)) % STORE_TABS.length]
    document.getElementById(`store-tab-${tab}`)?.focus()
  }
</script>

<div class="page" data-part="store">
  <div class="ph" data-part="addons-header">
    <h1 class="display" data-part="addons-title">{t('addons.store.title')}</h1>
    <div class="tabs" role="tablist" aria-label={t('addons.store.title')} tabindex="-1" onkeydown={keydown} data-part="store-tabs">
      {#each STORE_TABS as type (type)}
        <button
          id="store-tab-{type}"
          role="tab"
          class="tab"
          data-part="store-tab"
          class:on={tab === type}
          aria-selected={tab === type}
          aria-controls="store-panel"
          tabindex={tab === type ? 0 : -1}
          onclick={() => (tab = type)}>{t(`addons.tab.${type}`)}</button
        >
      {/each}
    </div>
  </div>
  <div class="scroll" id="store-panel" role="tabpanel" aria-labelledby="store-tab-{tab}" data-part="addons-scroll">
    {#if loading}
      <div class="state" role="status" data-part="addons-state"><WaitingBars size={24} />{t('addons.store.loading')}</div>
    {:else if failure}
      <div class="state failed" role="alert" data-part="addons-state">
        <Icon name="cloud" size={48} />
        <p>{failure}</p>
        <button class="btn" onclick={load}><Icon name="retry" size={14} />{t('addons.store.retry')}</button>
      </div>
    {:else if content}
      {#if error}<p class="error" role="alert" data-part="addons-error">{error}</p>{/if}
      {#if content.empty}
        <p class="state" data-part="addons-state">{content.empty}</p>
      {:else}
        <ul class="grid" data-part="store-grid">
          {#each content.items as addon (addon.id)}
            {@const action = storeAction(addon)}
            <li class="tile" data-part="store-tile">
              <AddonPreview src={addon.preview} type={addon.type} />
              <span class="title" data-part="store-tile-name">{addon.name}</span>
              <span class="meta" data-part="store-tile-meta">{typeName(addon.type)} · v{addon.version} · {addon.author}</span>
              <span class="desc" data-part="store-tile-description">{addon.description}</span>
              <button
                class="btn sm"
                data-part="store-tile-action"
                class:pri={action.primary}
                disabled={action.disabled || (!!busy && busy !== addon.id)}
                aria-busy={busy === addon.id}
                onclick={() => void install(addon.id)}
                >{busy === addon.id ? t('addons.working') : action.label}</button
              >
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </div>
</div>

<style>
  @layer base {
    .scroll {
      overflow: auto !important;
    }
  }

  @layer windows11 {
    .page {
      flex: 1;
      min-height: 0;
      display: flex;
      flex-direction: column;
    }

    .ph {
      padding: 22px 32px 0;
    }

    h1 {
      margin: 0;
      font-size: 28px;
      line-height: 36px;
    }

    .tabs {
      display: flex;
      gap: 4px;
      margin-top: 14px;
      border-bottom: 1px solid var(--line);
    }

    .tab {
      position: relative;
      display: inline-flex;
      align-items: center;
      height: 36px;
      padding: 0 14px;
      border: 0;
      background: transparent;
      color: var(--mut);
      font-size: 13.5px;
    }

    .tab:hover {
      color: var(--tx);
    }

    .tab.on {
      color: var(--tx);
      font-weight: 600;
    }

    .tab.on::after {
      content: '';
      position: absolute;
      left: 14px;
      right: 14px;
      bottom: -1px;
      height: 3px;
      border-radius: 2px;
      background: var(--acc);
    }

    .tab:focus-visible {
      outline: 2px solid var(--acc);
      outline-offset: -2px;
      border-radius: var(--radius-ctl);
    }

    .scroll {
      flex: 1;
      min-height: 0;
      padding: 18px 32px 32px;
    }

    .state {
      margin: 48px 0 0;
      color: var(--mut);
      font-size: 13.5px;
      text-align: center;
    }

    .state.failed,
    .state[role='status'] {
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 12px;
    }

    .state.failed p {
      margin: 0;
      max-width: 420px;
      color: var(--tx);
    }

    .error {
      margin: 0 0 12px;
      color: var(--danger);
      font-size: 13px;
    }

    .grid {
      list-style: none;
      margin: 0;
      padding: 0;
      display: grid;
      grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
      gap: 12px;
    }

    .tile {
      display: flex;
      flex-direction: column;
      gap: 4px;
      padding: 12px;
      background: var(--card);
      border: 1px solid var(--card-line);
      border-radius: 6px;
    }

    .title {
      margin-top: 6px;
      font-size: 14px;
      font-weight: 600;
    }

    .meta,
    .desc {
      color: var(--mut);
      font-size: 12px;
    }

    .desc {
      flex: 1;
      margin-bottom: 8px;
    }

    .tile .btn {
      align-self: flex-start;
    }
  }
</style>
