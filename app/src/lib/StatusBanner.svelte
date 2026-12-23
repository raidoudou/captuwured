<script lang="ts">
  import { isDesktopTarget } from '../games/tiles'
  import Icon from './Icon.svelte'
  import { formatBufferLength, formatBytes, hotkeyKeys } from './format'
  import { t } from './i18n.svelte'
  import { HOTSAMPLE_KEYS } from './settingsForm'
  import type { EngineStatus, HotkeyConfig } from './types'

  // The state banner under the page title (mockup B): green while the
  // buffer records, neutral while waiting for a game, red when the engine
  // does not run. The engine's own words (English) only come as detail.
  let { status, hotkeys }: { status: EngineStatus | null; hotkeys: HotkeyConfig | null } = $props()

  /// The engine is starting: not running yet, no error.
  let starting = $derived(!!status && !status.running && !status.error)
  let tone = $derived(!status ? null : starting ? 'idle' : !status.running ? 'danger' : status.buffer ? 'ok' : 'idle')
  /// The buffer has just started, under the eyes of the user (`motion.css`).
  let started = $state(false)
  let before: typeof tone = null
  $effect.pre(() => {
    if (tone === before) return
    started = tone === 'ok' && before !== null
    before = tone
  })
  let subject = $derived.by(() => {
    const buffer = status?.buffer
    if (!buffer) return ''
    return isDesktopTarget(buffer.target) || !status?.game ? t('app.status.desktop') : status.game
  })
  let memory = $derived(status?.buffer ? (status.buffer.bitrate_bps / 8) * status.buffer.seconds : 0)
  let keys = $derived(
    hotkeys
      ? [
          { label: t('app.status.key.clip'), keys: hotkeyKeys(hotkeys.clip) },
          { label: t('app.status.key.screenshot'), keys: hotkeyKeys(hotkeys.screenshot) },
          ...HOTSAMPLE_KEYS.map(({ key, factor }) => ({
            label: t('app.status.key.enlarged', { factor }),
            keys: hotkeyKeys(hotkeys[key]),
          })),
          { label: t('app.status.key.buffer'), keys: hotkeyKeys(hotkeys.toggle_buffer) },
          // A hotkey left empty (an enlarged screenshot) is not shown.
        ].filter((hotkey) => hotkey.keys.length > 0)
      : [],
  )
</script>

{#if status && tone}
  <div class="info {tone}" role="status" data-part="status-banner">
    <span class="dot" data-part="status-dot" data-started={started || undefined} onanimationend={() => (started = false)}
      ><Icon name={tone === 'ok' ? 'check' : tone === 'danger' ? 'x' : 'info'} size={11} weight={2} /></span
    >
    <span class="text" data-part="status-text">
      {#if starting}
        <b>{t('app.status.starting')}</b> {t('app.status.starting_text')}
      {:else if tone === 'danger'}
        <b>{t('app.status.stopped')}</b> {t('app.status.stopped_text')}
        {#if status.error}<span class="detail" data-part="status-detail">{status.error}</span>{/if}
      {:else if status.buffer}
        <b>{t('app.status.recording', { subject })}</b>
        {t('app.status.memory', { length: formatBufferLength(status.buffer.seconds), size: formatBytes(memory) })}
      {:else if status.game}
        <b>{t('app.status.detected', { game: status.game })}</b> {t('app.status.detected_text')}
      {:else}
        <b>{t('app.status.waiting')}</b> {t('app.status.waiting_text')}
      {/if}
    </span>
    {#if status.running && keys.length}
      <span class="keys" data-part="status-keys">
        {#each keys as hotkey (hotkey.label)}
          <span data-part="status-key"
            >{#each hotkey.keys as key, i (i)}{#if i > 0}<span class="plus">+</span>{/if}<span class="kc">{key}</span>{/each}
            {hotkey.label}</span
          >
        {/each}
      </span>
    {/if}
  </div>
  {#if status.pending_settings}
    <div class="info idle" role="status" data-part="status-banner">
      <span class="dot" data-part="status-dot"><Icon name="info" size={11} weight={2} /></span>
      <span class="text" data-part="status-text">{t('app.status.pending')}</span>
    </div>
  {/if}
{/if}

<style>
  @layer windows11 {
    /* On a narrow window the hotkey chips wrap under the text instead of
       squeezing it word by word: the text keeps a sensible minimum width. */
    .info {
      container-type: inline-size;
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      column-gap: 12px;
      row-gap: 6px;
      margin: 14px 32px 0;
      padding: 10px 14px;
      border: 1px solid var(--line);
      border-radius: 5px;
      font-size: 13.5px;
    }

    .info + .info {
      margin-top: 6px;
    }

    .ok {
      background: var(--ok-bg);
    }

    .idle {
      background: var(--sub);
    }

    .danger {
      background: var(--danger-bg);
    }

    .dot {
      width: 16px;
      height: 16px;
      border-radius: 50%;
      display: grid;
      place-items: center;
      flex: none;
    }

    .ok .dot {
      background: var(--ok);
      color: var(--ok-bg);
    }

    .idle .dot {
      background: var(--mut);
      color: var(--sub);
    }

    .danger .dot {
      background: var(--danger);
      color: var(--danger-bg);
    }

    .text {
      flex: 1 1 260px;
      min-width: 0;
    }

    b {
      font-weight: 600;
    }

    .detail {
      display: block;
      margin-top: 2px;
      color: var(--mut);
      font-size: 12px;
    }

    .keys {
      margin-left: auto;
      display: flex;
      flex-wrap: wrap;
      justify-content: flex-end;
      column-gap: 14px;
      row-gap: 4px;
      color: var(--mut);
      font-size: 12.5px;
    }

    .keys > span {
      white-space: nowrap;
    }

    /* Too narrow for text and chips on one line: the chips go on their own
       line, aligned under the text (past the 16 px dot and its 12 px gap). */
    @container (max-width: 760px) {
      .keys {
        flex-basis: 100%;
        margin-left: 0;
        padding-left: 28px;
        justify-content: flex-start;
      }
    }

    .plus {
      opacity: .5;
      margin: 0 1px;
    }
  }
</style>
