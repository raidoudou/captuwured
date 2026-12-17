<script lang="ts">
  import { onMount } from 'svelte'

  import {
    addonInspectFile,
    addonInstall,
    addonInstallFile,
    addonRemove,
    addonsInstalled,
    addonsUpdateAll,
    onAddonsChanged,
    pickAddonFile,
  } from '../lib/api'
  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import type { FileInstallPreview, InstalledAddon, InstalledView } from '../lib/types'
  import { installedMeta, originTag, storeError, typeName, updateAllLabel } from './addons'
  import AddonPreview from './AddonPreview.svelte'
  import InstallFileDialog from './InstallFileDialog.svelte'
  import RemoveDialog from './RemoveDialog.svelte'

  // Add-ons › Installed, the page Add-ons opens on: every add-on installed,
  // its updates (as the store was last read: nothing is asked of it here),
  // « Install from a file… ».
  let { onstore }: { onstore: () => void } = $props()

  let view = $state.raw<InstalledView | null>(null)
  /// The add-on being installed, updated or removed (`*`: all of them).
  let busy = $state<string | null>(null)
  let error = $state<string | null>(null)
  let filePreview = $state.raw<{ path: string; preview: FileInstallPreview } | null>(null)
  let removing = $state.raw<InstalledAddon | null>(null)
  let updateAll = $derived(view ? updateAllLabel(view) : null)

  onMount(() => {
    addonsInstalled()
      .then((read) => (view = read))
      .catch((e: unknown) => (error = storeError(e)))
    const stop = onAddonsChanged((changed) => (view = changed))
    return () => void stop.then((unlisten) => unlisten())
  })

  /// Runs `work` for `id`, one at a time; its error said on the page.
  async function run(id: string, work: () => Promise<unknown>) {
    if (busy) return
    busy = id
    error = null
    try {
      await work()
      view = await addonsInstalled()
    } catch (e) {
      error = storeError(e)
    } finally {
      busy = null
    }
  }

  async function fromFile() {
    error = null
    const path = await pickAddonFile(t('addons.install_file'))
    if (!path) return
    try {
      filePreview = { path, preview: await addonInspectFile(path) }
    } catch (e) {
      error = storeError(e)
    }
  }
  // The dialogs close before the work starts: what they were about is
  // read first (the state is cleared with them).
  function installFile() {
    const asked = filePreview
    filePreview = null
    if (asked) void run(asked.preview.id, () => addonInstallFile(asked.path, asked.preview.sha256))
  }

  function remove() {
    const addon = removing
    removing = null
    if (addon) void run(addon.id, () => addonRemove(addon.id))
  }
</script>

<div class="page" data-part="installed">
  <div class="ph" data-part="addons-header">
    <h1 class="display" data-part="addons-title">{t('addons.installed.title')}</h1>
    {#if updateAll}
      <button class="btn pri" disabled={!!busy} onclick={() => run('*', addonsUpdateAll)}>{updateAll}</button>
    {/if}
    <button class="btn" disabled={!!busy} onclick={fromFile}
      ><Icon name="import" size={14} />{t('addons.install_file')}</button
    >
  </div>
  <div class="scroll" data-part="addons-scroll">
    {#if error}<p class="error" role="alert" data-part="addons-error">{error}</p>{/if}
    {#if view && view.addons.length === 0}
      <div class="empty" data-part="addons-empty">
        <Icon name="puzzle" size={48} />
        <h2>{t('addons.empty.title')}</h2>
        <p>{t('addons.empty.text')}</p>
        <button class="btn pri" onclick={onstore}><Icon name="store" size={14} />{t('addons.empty.open_store')}</button>
      </div>
    {:else if view}
      <ul class="list" data-part="addon-list">
        {#each view.addons as addon (addon.id)}
          {@const tag = originTag(addon)}
          <li class="line" data-part="addon-row">
            <AddonPreview src={addon.preview} type={addon.type} size={40} />
            <div class="text" data-part="addon-row-text">
              <span class="title" data-part="addon-row-name"
                >{addon.name}<span class="tag" class:warn={tag.warn} data-part="addon-row-tag">{tag.text}</span><span class="visually-hidden"
                  >{typeName(addon.type)}</span
                ></span
              >
              <span class="desc" data-part="addon-row-meta">{installedMeta(addon)}</span>
            </div>
            <div class="actions" data-part="addon-row-actions">
              {#if addon.update}
                <button
                  class="btn sm pri"
                  disabled={!!busy}
                  aria-busy={busy === addon.id}
                  onclick={() => run(addon.id, () => addonInstall(addon.id))}
                  >{busy === addon.id ? t('addons.working') : t('addons.update')}</button
                >
              {/if}
              <button class="btn sm ghost" disabled={!!busy} onclick={() => (removing = addon)}
                >{t('addons.remove')}</button
              >
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>

{#if filePreview}
  <InstallFileDialog preview={filePreview.preview} oninstall={installFile} onclose={() => (filePreview = null)} />
{/if}

{#if removing}
  <RemoveDialog addon={removing} onremove={remove} onclose={() => (removing = null)} />
{/if}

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
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 22px 32px 0;
    }

    h1 {
      margin: 0;
      font-size: 28px;
      line-height: 36px;
      flex: 1;
    }

    .scroll {
      flex: 1;
      min-height: 0;
      padding: 18px 32px 32px;
    }

    .error {
      margin: 0 0 12px;
      color: var(--danger);
      font-size: 13px;
    }

    .list {
      list-style: none;
      margin: 0;
      padding: 0;
      display: flex;
      flex-direction: column;
      gap: 3px;
    }

    /* The cards of the Windows 11 Settings, as Sharing draws its uploaders. */
    .line {
      display: flex;
      align-items: center;
      gap: 16px;
      min-height: 64px;
      padding: 10px 18px;
      background: var(--card);
      border: 1px solid var(--card-line);
      border-radius: 6px;
    }

    .text {
      flex: 1;
      display: flex;
      flex-direction: column;
      min-width: 0;
    }

    .title {
      font-size: 14px;
    }

    .tag {
      margin-left: 8px;
      padding: 1px 6px;
      border-radius: var(--radius-ctl);
      background: var(--ctl);
      color: var(--mut);
      font-size: 12px;
    }

    .tag.warn {
      background: var(--danger-bg);
      color: var(--danger);
    }

    .desc {
      color: var(--mut);
      font-size: 12px;
    }

    .actions {
      display: flex;
      gap: 8px;
    }

    .empty {
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 8px;
      margin-top: 72px;
      color: var(--mut);
      text-align: center;
    }

    .empty h2 {
      margin: 8px 0 0;
      color: var(--tx);
      font-size: 20px;
      font-weight: 600;
    }

    .empty p {
      margin: 0 0 8px;
      font-size: 13.5px;
    }
  }
</style>
