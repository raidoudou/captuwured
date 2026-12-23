<script lang="ts">
  import { onMount, tick } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import WaitingBars from '../lib/WaitingBars.svelte'
  import Select from '../lib/Select.svelte'
  import {
    onYoutubeChanged,
    thumbUrl,
    youtubeCancel,
    youtubeConnect,
    youtubeDraft,
    youtubeLink,
    youtubeSend,
    youtubeStatus,
  } from '../lib/api'
  import { formatDuration } from '../lib/format'
  import { formatNumber, t } from '../lib/i18n.svelte'
  import type { MediaItem, ShareStartResult, SoundChoice, YoutubeDraft, YoutubeStatus, YoutubeVisibility } from '../lib/types'
  import Segmented from '../settings/Segmented.svelte'
  import { MAX_TITLE, canSend, descriptionProblem, formOf, metaOf, titleProblem, type YoutubeForm } from './youtube'

  // « Partager vers… » › YouTube…: the title, the description, who can see
  // the video and its sound, asked before anything is sent. The access is
  // asked to Google first: when it is over, the sign-in comes before the
  // title is typed, not after. A sign-in that ends meanwhile keeps the form.
  let {
    item,
    onsent,
    onclose,
  }: {
    item: MediaItem
    /// Asked: the dialog closes on its own.
    onsent: (result: ShareStartResult) => void
    /// Once the dialog is closed.
    onclose: () => void
  } = $props()

  let dialog: HTMLDialogElement
  let titleField = $state<HTMLInputElement>()
  let connectButton = $state<HTMLButtonElement>()

  let status = $state.raw<YoutubeStatus | null>(null)
  let draft = $state.raw<YoutubeDraft | null>(null)
  let form = $state<YoutubeForm | null>(null)
  /// The clip or the connection could not be read: nothing to fill in.
  let unread = $state<string | null>(null)
  let error = $state<string | null>(null)
  let busy = $state(false)

  let shown = $derived(
    unread !== null ? 'unread' : !status || !form ? 'loading' : status.phase === 'connected' ? 'form' : 'connect',
  )

  const visibilities = $derived(
    (['public', 'unlisted', 'private'] as const).map((value: YoutubeVisibility) => ({
      value,
      label: t(`youtube.visibility.${value}`),
    })),
  )
  let sounds = $derived((form?.sounds ?? []).map((value) => ({ value: value as SoundChoice | null, label: t(`youtube.sound.${value}`) })))
  let badTitle = $derived(form && titleProblem(form.title))
  let badDescription = $derived(form && descriptionProblem(form.description))

  onMount(() => {
    dialog.showModal()
    const subscription = onYoutubeChanged((next) => (status = next))
    void load()
    return () => void subscription.then((unlisten) => unlisten())
  })

  async function load() {
    try {
      const [next, start] = await Promise.all([youtubeStatus(true), youtubeDraft(item.id)])
      draft = start
      form = formOf(start)
      status = next
    } catch (e) {
      unread = String(e)
    }
  }

  // The focus follows what is shown: the title, or the button to connect.
  $effect(() => {
    if (shown === 'form') {
      void tick().then(() => {
        titleField?.focus()
        titleField?.select()
      })
    } else if (shown === 'connect') {
      void tick().then(() => connectButton?.focus())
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
    }
  }

  async function open(page: 'terms' | 'privacy') {
    try {
      await youtubeLink(page)
    } catch (e) {
      error = String(e)
    }
  }

  async function send() {
    if (!form || shown !== 'form' || busy || !canSend(form)) return
    busy = true
    error = null
    try {
      const result = await youtubeSend(item.id, metaOf(form), form.sound)
      dialog.close()
      onsent(result)
    } catch (e) {
      error = String(e)
    } finally {
      busy = false
    }
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && event.ctrlKey && !event.repeat) {
      event.preventDefault()
      void send()
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog
  data-part="dialog"
  bind:this={dialog}
  onclose={(e) => e.target === dialog && onclose()}
  onkeydown={keydown}
  aria-labelledby="yt-title"
>
  <header data-part="youtube-header">
    <h2 data-part="dialog-title" id="yt-title" class="display">{t('youtube.dialog.title')}</h2>
    {#if shown === 'form' && status?.channel}<span class="channel" data-part="youtube-channel">{status.channel}</span>{/if}
  </header>

  {#if shown === 'unread'}
    <p class="error" data-part="dialog-error" role="alert"><Icon name="warn" size={13} />{unread}</p>
    <div class="actions" data-part="dialog-actions">
      <button class="btn" onclick={() => dialog.close()}>{t('common.close')}</button>
    </div>
  {:else if shown === 'loading'}
    <p class="quiet" data-part="dialog-text" role="status"><WaitingBars /> {t('youtube.dialog.loading')}</p>
    <div class="actions" data-part="dialog-actions">
      <button class="btn" onclick={() => dialog.close()}>{t('common.cancel')}</button>
    </div>
  {:else if shown === 'connect' && status}
    {@const waiting = status.phase === 'waiting'}
    <p class="quiet" data-part="dialog-text" role="status">
      {waiting
        ? t('youtube.connect.waiting')
        : status.phase === 'sign_in_again'
          ? t('youtube.connect.again')
          : t('youtube.connect.needed')}
    </p>
    {#if error ?? status.message}
      <p class="error" data-part="dialog-error" role="alert"><Icon name="warn" size={13} />{error ?? status.message}</p>
    {/if}
    {@render links()}
    <div class="actions" data-part="dialog-actions">
      {#if waiting}
        <button class="btn" bind:this={connectButton} disabled={busy} onclick={() => void act(youtubeConnect)}>{t('youtube.connect.reopen')}</button>
        <button class="btn" onclick={() => void act(youtubeCancel).then(() => dialog.close())}>{t('common.cancel')}</button>
      {:else}
        <button class="btn pri" bind:this={connectButton} disabled={busy} onclick={() => void act(youtubeConnect)}>{t('youtube.connect.button')}</button>
        <button class="btn" onclick={() => dialog.close()}>{t('common.cancel')}</button>
      {/if}
    </div>
  {:else if form && draft}
    <form
      data-part="dialog-form"
      onsubmit={(e) => {
        e.preventDefault()
        void send()
      }}
    >
      <div class="top" data-part="youtube-top">
        <div class="thumb" data-part="youtube-thumb">
          <img src={thumbUrl(item)} alt="" draggable="false" />
          {#if item.duration_ms !== null}<span data-part="youtube-duration">{formatDuration(item.duration_ms)}</span>{/if}
        </div>
        <div class="field" data-part="youtube-field">
          <div class="head" data-part="youtube-field-head">
            <label for="yt-name">{t('youtube.field.title')}</label>
            <span class="count" class:over={badTitle === 'long'} data-part="youtube-count"
              >{formatNumber(form.title.trim().length)}/{formatNumber(MAX_TITLE)}</span
            >
          </div>
          <input
            id="yt-name"
            class="fld"
            data-part="dialog-input"
            autocomplete="off"
            bind:this={titleField}
            bind:value={form.title}
            aria-invalid={badTitle !== null}
            aria-describedby="yt-name-e"
          />
          <p class="error" id="yt-name-e" data-part="dialog-error" aria-live="polite">
            {#if badTitle}<Icon name="warn" size={13} />{t(`youtube.title.${badTitle}`)}{/if}
          </p>
        </div>
      </div>

      <div class="field" data-part="youtube-field">
        <label for="yt-text">{t('youtube.field.description')}</label>
        <textarea
          id="yt-text"
          class="fld"
          data-part="youtube-description"
          rows="4"
          bind:value={form.description}
          aria-invalid={badDescription !== null}
          aria-describedby="yt-text-e"></textarea>
        <p class="error" id="yt-text-e" data-part="dialog-error" aria-live="polite">
          {#if badDescription}<Icon name="warn" size={13} />{t(`youtube.description.${badDescription}`)}{/if}
        </p>
      </div>

      <div class="field" data-part="youtube-field">
        <span id="yt-who-t">{t('youtube.field.visibility')}</span>
        <Segmented id="yt-who" bind:value={form.visibility} options={visibilities} describedby="yt-who-d" />
        <p class="note" id="yt-who-d" data-part="dialog-hint" aria-live="polite">{t(`youtube.visibility.${form.visibility}.who`)}</p>
      </div>

      {#if form.sounds.length}
        <div class="field" data-part="youtube-field">
          <label for="yt-sound">{t('youtube.field.sound')}</label>
          <Select
            id="yt-sound"
            class="yt-sound"
            bind:value={form.sound}
            options={sounds}
            display={form.sound === null ? t('youtube.sound.choose') : undefined}
            invalid={form.sound === null}
            describedby="yt-sound-d"
          />
          <p class="note" class:bad={form.sound === null} id="yt-sound-d" data-part="dialog-hint">
            {#if draft.sound_missing}{t('youtube.sound.missing')}{:else if form.sound === 'everything'}{t('youtube.sound.everything.note')}{/if}
          </p>
        </div>
      {/if}

      <label class="check" data-part="youtube-kids">
        <input type="checkbox" bind:checked={form.made_for_kids} />
        {t('youtube.field.kids')}
      </label>

      {#if draft.long}
        <p class="note" data-part="dialog-hint">{t('youtube.dialog.long')}</p>
      {/if}
      {@render links()}
      {#if error}<p class="error" data-part="dialog-error" role="alert"><Icon name="warn" size={13} />{error}</p>{/if}
      <div class="actions" data-part="dialog-actions">
        <button
          class="btn pri"
          type="submit"
          disabled={busy || !canSend(form)}
          aria-busy={busy}
          title={t('common.with_shortcut', { label: t('youtube.dialog.send'), shortcut: `Ctrl+${t('common.key.enter')}` })}
          >{t('youtube.dialog.send')}</button
        >
        <button class="btn" type="button" onclick={() => dialog.close()}>{t('common.cancel')}</button>
      </div>
    </form>
  {/if}
</dialog>

{#snippet links()}
  <p class="links" data-part="youtube-links">
    <button class="link" type="button" data-part="youtube-link" onclick={() => void open('terms')}>{t('youtube.link.terms')}</button>
    <span aria-hidden="true">·</span>
    <button class="link" type="button" data-part="youtube-link" onclick={() => void open('privacy')}>{t('youtube.link.privacy')}</button>
  </p>
{/snippet}

<style>
  @layer windows11 {
    dialog {
      width: min(600px, calc(100vw - 32px));
      max-height: calc(100vh - 32px);
      padding: 22px 24px 20px;
      overflow: auto;
      border: 1px solid var(--line);
      border-radius: var(--radius-dialog);
      background: var(--dialog);
      color: var(--tx);
      box-shadow: var(--shadow-menu);
    }

    dialog::backdrop {
      background: var(--backdrop);
    }

    header {
      display: flex;
      align-items: baseline;
      justify-content: space-between;
      gap: 16px;
      margin-bottom: 14px;
    }

    h2 {
      margin: 0;
      font-size: 20px;
      line-height: 28px;
    }

    .channel {
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
      color: var(--mut);
      font-size: 13px;
    }

    form {
      display: flex;
      flex-direction: column;
      gap: 14px;
    }

    .top {
      display: grid;
      grid-template-columns: 160px minmax(0, 1fr);
      gap: 16px;
      align-items: start;
    }

    @media (max-width: 520px) {
      .top {
        grid-template-columns: minmax(0, 1fr);
      }

      .thumb {
        max-width: 160px;
      }
    }

    .thumb {
      position: relative;
      aspect-ratio: 16 / 9;
      overflow: hidden;
      border-radius: 5px;
      background: var(--sub);
    }

    .thumb img {
      display: block;
      width: 100%;
      height: 100%;
      object-fit: cover;
    }

    .thumb span {
      position: absolute;
      right: 5px;
      bottom: 5px;
      padding: 1px 5px;
      border-radius: 3px;
      background: var(--menu);
      font-size: 11.5px;
    }

    .field {
      display: flex;
      flex-direction: column;
      gap: 6px;
      min-width: 0;
      font-size: 13.5px;
    }

    .field :global(.seg) {
      align-self: flex-start;
      max-width: 100%;
    }

    .field :global(.sel.yt-sound) {
      width: min(320px, 100%);
    }

    .head {
      display: flex;
      justify-content: space-between;
      gap: 12px;
    }

    .count {
      color: var(--mut);
      font-size: 12px;
    }

    .count.over {
      color: var(--danger);
    }

    .fld {
      width: 100%;
    }

    textarea.fld {
      height: auto;
      min-height: 72px;
      padding: 7px 11px;
      resize: vertical;
      font: inherit;
      color: inherit;
    }

    .check {
      display: flex;
      align-items: center;
      gap: 8px;
      font-size: 13.5px;
    }

    .check input {
      width: 16px;
      height: 16px;
      margin: 0;
      accent-color: var(--acc);
    }

    .note,
    .quiet {
      margin: 0;
      color: var(--mut);
      font-size: 12.5px;
    }

    .quiet {
      font-size: 13.5px;
    }

    .note.bad {
      color: var(--danger);
    }

    .note:empty {
      display: none;
    }

    .error {
      display: flex;
      align-items: center;
      gap: 6px;
      margin: 0;
      color: var(--danger);
      font-size: 12.5px;
    }

    .quiet + .error {
      margin-top: 10px;
    }

    .error:empty {
      display: none;
    }

    .links {
      display: flex;
      flex-wrap: wrap;
      gap: 6px;
      margin: 0;
      color: var(--mut);
      font-size: 12.5px;
    }

    dialog > .links {
      margin-top: 12px;
    }

    .link {
      color: var(--acc);
    }

    .link:hover,
    .link:focus-visible {
      text-decoration: underline;
    }

    .actions {
      display: flex;
      justify-content: flex-end;
      gap: 8px;
      margin-top: 6px;
    }

    dialog > .actions {
      margin-top: 20px;
    }
  }
</style>
