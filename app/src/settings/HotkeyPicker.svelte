<script lang="ts" module>
  import { hotkeysSuspend } from '../lib/api'

  /// The hotkeys of the app are suspended while a picker listens (so that
  /// the combination in use reaches the page), in the order asked: the end
  /// of one picker never lands after the start of the next.
  let suspension: Promise<unknown> = Promise.resolve()
  function suspend(suspended: boolean): void {
    suspension = suspension.then(() => hotkeysSuspend(suspended)).catch((e) => console.warn('hotkeys_suspend:', e))
  }
</script>

<script lang="ts">
  import { onDestroy, tick } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import { hotkeysCheck } from '../lib/api'
  import { hotkeyKeys } from '../lib/format'
  import { pickerKey, sameCombo } from '../lib/hotkey'
  import { t } from '../lib/i18n.svelte'
  import { hotkeyText } from '../lib/settingsForm'
  import type { HotkeyConfig } from '../lib/types'

  type Which = keyof HotkeyConfig

  // A hotkey of the settings (mockup B): its keys and « Modifier ». While it
  // listens, the next combination pressed is checked (`hotkeys_check`) and
  // taken; one used by another hotkey can be swapped with it. Escape, Tab
  // or a click elsewhere cancel. Nothing is saved before « Enregistrer ».
  let {
    hotkeys = $bindable(),
    which,
    title,
    names,
  }: {
    hotkeys: HotkeyConfig
    which: Which
    title: string
    /// The titles of the six hotkeys.
    names: Record<Which, string>
  } = $props()

  let id = $derived(`hotkey-${which}`)
  let listening = $state(false)
  let checking = $state(false)
  /// The modifiers held, shown while the key is not pressed yet.
  let held = $state<string[]>([])
  let error = $state<{ title: string; detail?: string } | null>(null)
  let conflict = $state<{ combo: string; other: Which } | null>(null)
  /// Said once a combination is taken (screen readers).
  let announce = $state('')
  let box = $state<HTMLElement>()
  let field = $state<HTMLInputElement>()
  let edit = $state<HTMLButtonElement>()

  let shown = $derived(conflict?.combo ?? (held.length ? `${held.join('+')}+…` : ''))

  /// Each capture has its own number: an answer of `hotkeys_check` that
  /// comes back once the capture was cancelled (or another one started) is
  /// dropped, error included.
  let capture = 0

  async function start() {
    capture++
    error = null
    conflict = null
    held = []
    announce = ''
    listening = true
    suspend(true)
    await tick()
    field?.focus()
  }

  async function stop(refocus: boolean) {
    if (!listening) return
    capture++
    listening = false
    checking = false
    held = []
    error = null
    conflict = null
    suspend(false)
    if (refocus) {
      await tick()
      edit?.focus()
    }
  }

  function take(combo: string) {
    hotkeys[which] = combo
    announce = t('settings.hotkeys.taken', { title, combo })
    void stop(true)
  }

  function modifiers(e: KeyboardEvent): string[] {
    return [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Win'].filter(
      (m): m is string => !!m,
    )
  }

  async function keydown(e: KeyboardEvent) {
    const read = pickerKey(e)
    if (read && 'leave' in read) return // Tab: the focus leaves, which cancels.
    e.preventDefault()
    e.stopPropagation()
    // Escape cancels even while a combination is being checked.
    if (read && 'cancel' in read) return stop(true)
    if (e.repeat || checking) return
    if (!read) {
      held = modifiers(e)
      return
    }
    held = []
    if ('error' in read) {
      error = { title: read.error }
      conflict = null
      return
    }
    const combo = read.combo
    error = null
    conflict = null
    // The combination in use, typed again: nothing changes.
    if (sameCombo(combo, hotkeys[which])) return take(hotkeys[which])
    const other = (Object.keys(hotkeys) as Which[]).find((k) => k !== which && sameCombo(hotkeys[k], combo))
    if (other) {
      conflict = { combo, other }
      return
    }
    checking = true
    const token = capture
    let refusal: string | null = null
    try {
      await hotkeysCheck({ ...hotkeys, [which]: combo })
    } catch (reason) {
      refusal = String(reason)
    }
    // Cancelled meanwhile: the answer is for nobody.
    if (token !== capture) return
    checking = false
    if (refusal === null) take(combo)
    else error = { title: t('settings.hotkeys.refused'), detail: refusal }
  }

  /// A modifier let go: shown no more (Alt alone must not reach the window).
  function keyup(e: KeyboardEvent) {
    if (e.code === 'Tab') return
    e.preventDefault()
    held = modifiers(e)
  }

  function swap() {
    if (!conflict) return
    const { combo, other } = conflict
    hotkeys[other] = hotkeys[which]
    hotkeys[which] = combo
    announce = t('settings.hotkeys.swapped', { title, combo, other: names[other], other_combo: hotkeys[other] })
    void stop(true)
  }

  /// A click or Tab out of the picker cancels it.
  function focusout(e: FocusEvent) {
    if (!box?.contains(e.relatedTarget as Node | null)) void stop(false)
  }

  onDestroy(() => {
    // Another page, or the settings left: the hotkeys come back. The window
    // closing lifts the suspension too (core side).
    if (listening) suspend(false)
  })
</script>

{#snippet keys(combo: string)}
  {#each hotkeyKeys(combo) as key, i (i)}{#if i > 0}<span class="plus">+</span>{/if}<span class="kc">{key}</span>{/each}
{/snippet}

{#if listening}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="picker" class:invalid={!!error || !!conflict} bind:this={box} onfocusout={focusout} data-part="hotkey-picker">
    <div data-part="hotkey-picker-text">
      <label class="title" for={id} data-part="hotkey-title">{title}</label>
      <div class="desc" data-part="hotkey-picker-hint">{t('settings.hotkeys.current', { combo: hotkeyText(hotkeys, which) })}</div>
      <div class="desc" data-part="hotkey-picker-hint">{t('settings.hotkeys.numpad')}</div>
    </div>
    <div class="capture-wrap" data-part="hotkey-capture">
      <input
        bind:this={field}
        {id}
        class="capture"
        data-part="hotkey-capture-field"
        readonly
        value={shown}
        placeholder={t('settings.hotkeys.placeholder')}
        aria-describedby="{id}-hint {id}-msg"
        aria-invalid={!!error || !!conflict}
        onkeydown={keydown}
        onkeyup={keyup}
      />
      <span class="hint" id="{id}-hint" data-part="hotkey-capture-hint">{t('settings.hotkeys.escape')}</span>
    </div>
    <div class="msg" id="{id}-msg" role="alert" data-part="hotkey-message">
      {#if conflict}
        <Icon name="warn" size={15} />{t('settings.hotkeys.conflict', { combo: conflict.combo, name: names[conflict.other] })}
      {:else if error}
        <Icon name="warn" size={15} /><span
          >{error.title}{#if error.detail}<span class="detail">{error.detail}</span>{/if}</span
        >
      {:else if checking}
        {t('settings.hotkeys.checking')}
      {/if}
    </div>
    {#if conflict}
      <div class="actions" data-part="hotkey-conflict-actions">
        {#if hotkeys[which].trim()}
          <button class="btn pri" onclick={swap}>{t('settings.hotkeys.swap')}</button>
          <button class="btn" onclick={() => stop(true)}>{t('common.cancel')}</button>
          <span class="note">{t('settings.hotkeys.swap_note', { name: names[conflict.other], combo: hotkeys[which] })}</span>
        {:else}
          <!-- No combination to give the other hotkey in exchange. -->
          <button class="btn" onclick={() => stop(true)}>{t('common.cancel')}</button>
          <span class="note">{t('settings.hotkeys.other')}</span>
        {/if}
      </div>
    {/if}
  </div>
{:else}
  <div class="row" data-part="hotkey-row">
    <span class="lead" data-part="hotkey-icon"><Icon name={which === 'clip' ? 'clip' : which === 'toggle_buffer' ? 'vid' : 'cam'} /></span>
    <span class="title" data-part="hotkey-title">{title}</span>
    <span class="current" data-part="hotkey-keys">{#if hotkeys[which].trim()}{@render keys(hotkeys[which])}{:else}<span class="none">{t('settings.hotkeys.none')}</span>{/if}</span>
    <button class="btn ghost" bind:this={edit} data-part="hotkey-edit" aria-label={t('settings.hotkeys.edit_label', { title })} onclick={start}
      >{t('settings.hotkeys.edit')}</button
    >
  </div>
{/if}
<div class="visually-hidden" aria-live="polite">{announce}</div>

<style>
  @layer base {
    .capture-wrap {
      position: relative !important;
    }

    .hint {
      position: absolute !important;
      pointer-events: none !important;
    }
  }

  @layer windows11 {
    .row {
      display: flex;
      align-items: center;
      gap: 10px;
      min-height: 68px;
      padding: 12px 16px;
      background: var(--card);
      border: 1px solid var(--card-line);
      border-radius: var(--radius-ctl);
      margin-bottom: 4px;
    }

    .row {
      gap: 16px;
    }

    .lead {
      display: flex;
      padding-right: 4px;
    }

    .row .title {
      flex: 1;
    }

    .title {
      font-size: 14px;
    }

    .desc,
    .note {
      color: var(--mut);
      font-size: 12px;
    }

    .note {
      font-size: 13px;
    }

    .picker {
      display: grid;
      grid-template-columns: 1fr auto;
      gap: 8px 20px;
      align-items: center;
      padding: 14px 18px;
      background: var(--card);
      border: 1px solid var(--acc);
      border-radius: 6px;
      margin-bottom: 3px;
    }

    .picker.invalid {
      background: var(--danger-bg);
      border-color: var(--danger);
    }

    .capture-wrap {
      display: flex;
      align-items: center;
      min-width: 340px;
    }

    .capture {
      width: 100%;
      height: 44px;
      padding: 0 150px 0 14px;
      background: var(--field);
      border: 1px solid var(--line-strong);
      border-bottom: 2px solid var(--acc);
      border-radius: 5px;
      font-weight: 600;
      font-size: 14px;
      caret-color: transparent;
    }

    .capture:focus-visible {
      outline: 0;
    }

    .invalid .capture {
      border-color: var(--danger);
    }

    .capture::placeholder {
      color: var(--mut);
      font-weight: 400;
    }

    .hint {
      right: 14px;
      color: var(--dim);
      font-size: 12.5px;
    }

    .msg {
      grid-column: 2;
      display: flex;
      align-items: flex-start;
      gap: 8px;
      color: var(--danger);
      font-size: 13.5px;
    }

    .msg :global(.ic) {
      margin-top: 2px;
    }

    .detail {
      display: block;
      color: var(--mut);
      font-size: 12px;
    }

    .actions {
      grid-column: 2;
      display: flex;
      align-items: center;
      gap: 10px;
    }

    .plus {
      opacity: .5;
      margin: 0 2px;
    }

    .current {
      white-space: nowrap;
    }

    .none {
      color: var(--mut);
      font-size: 13px;
    }

    .current .kc {
      font-size: 13px;
      padding: 5px 9px;
    }
  }
</style>
