<script lang="ts">
  import { onMount, tick } from 'svelte'

  import {
    onYoutubeChanged,
    sharesList,
    youtubeCancel,
    youtubeConnect,
    youtubeDisconnect,
    youtubeLink,
    youtubeStatus,
  } from '../lib/api'
  import { t, tn } from '../lib/i18n.svelte'
  import type { YoutubeStatus } from '../lib/types'
  import { isOpen } from '../library/share'
  import Row from './Row.svelte'

  // Partage › YouTube: the account the clips are sent to. Everything here
  // acts at once, without « Enregistrer ». Nothing shows in a build without
  // the key of YouTube.

  let status = $state.raw<YoutubeStatus | null>(null)
  let error = $state<string | null>(null)
  let busy = $state(false)
  /// « Disconnect » asked while this many videos are not sent yet.
  let asking = $state<number | null>(null)

  onMount(() => {
    const subscription = onYoutubeChanged(async (next) => {
      const had = document.activeElement?.id === 'youtube'
      status = next
      await tick()
      if (had) keepFocus()
    })
    youtubeStatus(false)
      .then((next) => (status = next))
      .catch((e) => (error = String(e)))
    return () => void subscription.then((unlisten) => unlisten())
  })

  let description = $derived.by(() => {
    switch (status?.phase) {
      case 'waiting':
        return t('youtube.connect.waiting')
      case 'connected':
        return status.channel ? t('youtube.account.channel', { name: status.channel }) : t('youtube.account.connected')
      case 'sign_in_again':
        return t('youtube.connect.again')
      default:
        return t('youtube.account.description')
    }
  })

  async function act(action: () => Promise<YoutubeStatus>) {
    if (busy) return
    busy = true
    error = null
    try {
      status = await action()
    } catch (e) {
      error = String(e)
    } finally {
      busy = false
      await tick()
      keepFocus()
    }
  }

  /// The button used goes with its phase: the focus on the one in its place.
  function keepFocus() {
    if (document.activeElement === document.body) document.getElementById('youtube')?.focus()
  }

  /// The videos not sent yet are cancelled with the account: said first.
  async function disconnect() {
    error = null
    try {
      const open = (await sharesList(500)).filter((s) => s.destination === 'youtube' && isOpen(s.stage)).length
      if (open) asking = open
      else await act(youtubeDisconnect)
    } catch (e) {
      error = String(e)
    }
  }

  async function open(page: 'terms' | 'privacy') {
    error = null
    try {
      await youtubeLink(page)
    } catch (e) {
      error = String(e)
    }
  }

  // A modal dialog, « Annuler » focused: Enter must not act by mistake.
  function modal(dialog: HTMLDialogElement) {
    dialog.showModal()
    dialog.querySelector<HTMLButtonElement>('[data-cancel]')?.focus()
  }
</script>

{#if status && status.phase !== 'absent'}
  <h3 class="grp" data-part="settings-group-title">YouTube</h3>
  <Row id="youtube" icon="film" title={t('youtube.account.title')} {description} error={error ?? status.message}>
    {#if status.phase === 'waiting'}
      <button id="youtube" class="btn" disabled={busy} aria-describedby="youtube-d youtube-e" onclick={() => void act(youtubeCancel)}
        >{t('common.cancel')}</button
      >
    {:else if status.phase === 'connected'}
      <!-- ui-craft-detect-ignore-rule: dark-pattern/destructive-no-confirm (asks first when a video would be lost) -->
      <button id="youtube" class="btn" disabled={busy} aria-describedby="youtube-d youtube-e" onclick={() => void disconnect()}
        >{t('youtube.account.disconnect')}</button
      >
    {:else}
      <button id="youtube" class="btn" disabled={busy} aria-describedby="youtube-d youtube-e" onclick={() => void act(youtubeConnect)}
        >{t('youtube.connect.button')}</button
      >
      {#if status.phase === 'sign_in_again'}
        <!-- ui-craft-detect-ignore-rule: dark-pattern/destructive-no-confirm (asks first when a video would be lost) -->
        <button class="btn" disabled={busy} aria-describedby="youtube-d youtube-e" onclick={() => void disconnect()}
          >{t('youtube.account.disconnect')}</button
        >
      {/if}
    {/if}
    {#snippet below()}
      <p class="links" data-part="youtube-links">
        <button class="link" type="button" data-part="youtube-link" onclick={() => void open('terms')}>{t('youtube.link.terms')}</button>
        <span aria-hidden="true">·</span>
        <button class="link" type="button" data-part="youtube-link" onclick={() => void open('privacy')}>{t('youtube.link.privacy')}</button>
      </p>
    {/snippet}
  </Row>
{/if}

{#if asking !== null}
  <dialog
    use:modal
    onclose={() => (asking = null)}
    aria-labelledby="yt-out-t"
    aria-describedby="yt-out-d"
    data-part="dialog"
  >
    <h2 id="yt-out-t" class="display" data-part="dialog-title">{t('youtube.account.ask')}</h2>
    <p id="yt-out-d" data-part="dialog-text">{tn('youtube.account.ask_text', asking)}</p>
    <div class="actions" data-part="dialog-actions">
      <button
        class="btn danger"
        onclick={(e) => {
          e.currentTarget.closest('dialog')?.close()
          void act(youtubeDisconnect)
        }}>{t('youtube.account.disconnect')}</button
      >
      <button class="btn" data-cancel onclick={(e) => e.currentTarget.closest('dialog')?.close()}>{t('common.cancel')}</button>
    </div>
  </dialog>
{/if}

<style>
  @layer windows11 {
    .grp {
      margin: 16px 0 6px;
      font-size: 13.5px;
      font-weight: 600;
    }

    .links {
      display: flex;
      flex-wrap: wrap;
      gap: 6px;
      margin: 0;
      color: var(--mut);
      font-size: 12px;
    }

    .link {
      color: var(--acc);
    }

    .link:hover,
    .link:focus-visible {
      text-decoration: underline;
    }

    dialog {
      width: 440px;
      padding: 22px 24px 20px;
      border: 1px solid var(--line);
      border-radius: var(--radius-dialog);
      background: var(--dialog);
      color: var(--tx);
      box-shadow: var(--shadow-menu);
    }

    dialog::backdrop {
      background: var(--backdrop);
    }

    h2 {
      margin: 0 0 8px;
      font-size: 20px;
      line-height: 28px;
    }

    dialog p {
      margin: 0;
      color: var(--mut);
      font-size: 13.5px;
    }

    .actions {
      display: flex;
      justify-content: flex-end;
      gap: 8px;
      margin-top: 20px;
    }
  }
</style>
