<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { backOut, cubicOut } from 'svelte/easing'
  import { fly, slide } from 'svelte/transition'

  import Icon from '../lib/Icon.svelte'
  import Select from '../lib/Select.svelte'
  import WindowControls from '../lib/WindowControls.svelte'
  import { engineStatus, onConfigChanged, onEngineStatus, pickFolder, settingsSave, type Unlisten } from '../lib/api'
  import { hotkeyKeys } from '../lib/format'
  import { languageOptions, t } from '../lib/i18n.svelte'
  import { toForm, withLibraryDir, type SettingsForm } from '../lib/settingsForm'
  import themeCss from '../lib/theme.css?raw'
  import type { Config, EngineStatus, HotkeyConfig, SettingsView, Theme } from '../lib/types'
  import Hotkeys from '../settings/Hotkeys.svelte'
  import Row from '../settings/Row.svelte'
  import Segmented from '../settings/Segmented.svelte'
  import ThemeGrid from '../settings/ThemeGrid.svelte'
  import Toggle from '../settings/Toggle.svelte'
  import { families } from '../settings/themeGrid'
  import { bufferChoices, finished, lengthShare, stepAfter, STEPS } from './onboarding'

  // The welcome screens, over the whole window (its title bar included:
  // they draw their own, which drags the window and keeps its buttons).
  // Five steps; every choice already holds its default, so « Next » five
  // times is enough. The language is saved as soon as it is picked (the
  // screens change language at once); the rest at the end, with
  // `onboarded`. « Skip » saves only that.
  let {
    initial,
    theme,
    onclose,
  }: {
    /// `settings_get`, read with a `config` (no welcome on a broken file).
    initial: SettingsView
    /// The theme of the window: the one picked shows at once.
    theme: { set(setting: Theme): void }
    onclose: () => void
  } = $props()

  const first = untrack(() => initial)
  /// The settings as saved now (the language may have been saved since).
  let base = $state.raw<Config>(first.config!)
  let form = $state<SettingsForm>(toForm(first.config!, first.autostart))
  const autostartSaved = first.autostart
  const libraryDir = first.library_dir

  let step = $state(0)
  /// Which way the steps move: the next one comes from the right.
  let way = $state<1 | -1>(1)
  let saving = $state(false)
  let error = $state<string | null>(null)
  let status = $state<EngineStatus | null>(null)
  let customizing = $state(false)
  let title = $state<HTMLElement>()
  let dialog = $state<HTMLDialogElement>()
  /// The area of the steps, the only one that scrolls.
  let stage = $state<HTMLElement>()
  /// Space kept above the pickers scrolled to: « Hide the shortcuts » stays
  /// in view.
  const PICKERS_MARGIN = 56

  /// The pickers just opened, scrolled into the area of the steps (not
  /// `scrollIntoView`: it would scroll the dialog itself too).
  function showPickers(pickers: HTMLElement) {
    if (!stage) return
    const top = pickers.getBoundingClientRect().top - stage.getBoundingClientRect().top + stage.scrollTop - PICKERS_MARGIN
    stage.scrollTo({ top, behavior: still ? 'auto' : 'smooth' })
  }

  const LAST = STEPS.length - 1
  const still = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches
  const themes = families(themeCss, [])
  let languages = $derived(languageOptions(form.language))
  let clipKeys = $derived(hotkeyKeys(form.hotkeys.clip))
  let shownDir = $derived(form.library_dir ?? libraryDir)
  let lengths = $derived(
    bufferChoices(form.buffer_seconds).map((s) => ({ value: s, label: t('onboarding.clips.seconds', { n: s }) })),
  )

  /// The three hotkeys the welcome shows, with what they do.
  let shortcuts = $derived(
    (['clip', 'screenshot', 'toggle_buffer'] as (keyof HotkeyConfig)[]).map((which) => ({
      which,
      keys: hotkeyKeys(form.hotkeys[which]),
      title: t(`onboarding.keys.${which}`),
      note: t(`onboarding.keys.${which}_note`, { n: form.buffer_seconds }),
    })),
  )

  // The theme picked shows at once; closed without saving, the saved one
  // comes back (the core sends it again with `config-changed`).
  $effect(() => {
    theme.set(form.theme)
  })

  onMount(() => {
    // Modal: the window behind is out of reach (Escape does not close it).
    if (!dialog?.open) dialog?.showModal()
    const subscriptions: Promise<Unlisten>[] = [
      onEngineStatus((next) => (status = next)),
      onConfigChanged((config) => {
        base = config
        // `main.ts` has just shown the saved theme: the one picked again.
        theme.set(form.theme)
      }),
    ]
    engineStatus()
      .then((next) => (status = next))
      .catch(() => {})
    return () => subscriptions.forEach((s) => void s.then((unlisten) => unlisten()))
  })

  function go(next: number) {
    if (next === step) return
    way = next > step ? 1 : -1
    step = next
    error = null
  }

  async function pickLanguage(code: string) {
    form.language = code
    if (code === base.ui.language) return
    error = null
    try {
      const next = await settingsSave({ ...base, ui: { ...base.ui, language: code } }, autostartSaved, false)
      if (next.config) base = next.config
    } catch (e) {
      error = t('onboarding.save_error', { error: String(e) })
    }
  }

  async function browse() {
    error = null
    try {
      const picked = await pickFolder(t('settings.general.library.title'), shownDir)
      if (picked) form = withLibraryDir(form, picked)
    } catch (e) {
      error = String(e)
    }
  }

  /// Saves and closes: the choices (`skipped`: none of them), and that the
  /// welcome was seen.
  async function finish(skipped: boolean) {
    if (saving) return
    saving = true
    error = null
    const edited = $state.snapshot(form)
    try {
      await settingsSave(finished(skipped ? null : edited, base), skipped ? autostartSaved : edited.autostart, false)
      if (skipped) theme.set(base.ui.theme)
      onclose()
    } catch (e) {
      error = t('onboarding.save_error', { error: String(e) })
    } finally {
      saving = false
    }
  }

  function keydown(event: KeyboardEvent) {
    // Not while a field, a list or a hotkey picker has the keys.
    const target = event.target as HTMLElement | null
    if (target?.closest('input, button, [role="listbox"], [role="radiogroup"], [data-part="setting-row"]')) return
    if (event.key === 'ArrowRight' && step < LAST) go(stepAfter(step, 1))
    else if (event.key === 'ArrowLeft' && step > 0) go(stepAfter(step, -1))
  }

  /// The title of a step takes the focus as it comes (screen readers read it).
  function focusTitle(node: HTMLElement) {
    title = node
    queueMicrotask(() => node.focus({ preventScroll: true }))
  }

  // The confetti of the last step: random, drawn once per arrival.
  const CONFETTI = 42
  const COLOURS = ['var(--logo-acc)', 'var(--acc)', 'var(--logo-arc)', 'var(--ok)', 'var(--logo)']
  function confetti() {
    return Array.from({ length: CONFETTI }, (_, i) => {
      const angle = (i / CONFETTI) * Math.PI * 2 + Math.random() * 0.4
      const reach = 110 + Math.random() * 150
      return {
        x: Math.cos(angle) * reach,
        y: Math.sin(angle) * reach * 0.7 - 40,
        r: Math.round(Math.random() * 720 - 360),
        delay: Math.round(Math.random() * 120),
        colour: COLOURS[i % COLOURS.length],
        round: i % 3 === 0,
      }
    })
  }

  // The levels of the strip of the buffer: fixed, so the strip loops.
  const LEVELS = [0.35, 0.6, 0.45, 0.8, 0.55, 0.3, 0.7, 0.9, 0.5, 0.4, 0.65, 0.85, 0.45, 0.6, 0.3, 0.75, 0.5, 0.95, 0.6, 0.4, 0.7, 0.55, 0.35, 0.8]

  const NAME = [...'Capt'].map((c) => ({ c, uwu: false })).concat(
    [...'UwU'].map((c) => ({ c, uwu: true })),
    [...'red'].map((c) => ({ c, uwu: false })),
  )
</script>

<svelte:window onkeydown={keydown} />

<dialog
  bind:this={dialog}
  class="ob"
  class:still
  aria-labelledby="ob-title"
  oncancel={(e) => e.preventDefault()}
  data-part="onboarding"
>
  <div class="glow" aria-hidden="true"><span class="blob a"></span><span class="blob b"></span><span class="blob c"></span></div>

  <header class="tb" data-tauri-drag-region data-part="onboarding-bar">
    <span class="count" data-tauri-drag-region>{t('onboarding.step', { n: step + 1, total: STEPS.length })}</span>
    {#if step < LAST}
      <button class="skip" onclick={() => finish(true)} disabled={saving} data-part="onboarding-skip">{t('onboarding.skip')}</button>
    {/if}
    <WindowControls />
  </header>

  <div class="stage" bind:this={stage}>
    {#key step}
      <section
        class="step {STEPS[step]}"
        in:fly={{ x: still ? 0 : 56 * way, duration: still ? 0 : 460, delay: still ? 0 : 120, easing: cubicOut }}
        out:fly={{ x: still ? 0 : -40 * way, duration: still ? 0 : 160 }}
        data-part="onboarding-step"
      >
        {#if STEPS[step] === 'welcome'}
          <div class="art hero" aria-hidden="true">
            <svg class="mark" viewBox="24 22 208 208" width="150" height="150">
              <path class="left" d="M78 213.67A92 92 0 0 1 170 54.33L153 83.77A58 58 0 0 0 95 184.23Z" />
              <path class="arc" d="M87.23 164.85A48 48 0 0 1 132.34 86.73L130.95 94.61A40 40 0 0 0 93.36 159.71Z" />
              <g class="lift"><path d="M170 54.33A92 92 0 0 1 78 213.67L95 184.23A58 58 0 0 0 153 83.77Z" /></g>
            </svg>
            <span class="spark k1">✦</span><span class="spark k2">✦</span><span class="spark k3">✧</span>
          </div>
          <h1 id="ob-title" tabindex="-1" use:focusTitle aria-label={t('onboarding.welcome.title', { name: 'CaptUwUred' })}>
            <span class="hello" aria-hidden="true">{t('onboarding.welcome.hello')}</span>
            <span class="name" aria-hidden="true">
              {#each NAME as letter, i (i)}<span class="letter" class:uwu={letter.uwu} style:--i={i}>{letter.c}</span>{/each}
            </span>
          </h1>
          <p class="lede">{t('onboarding.welcome.text', { n: form.buffer_seconds })}</p>
          <div class="language" data-part="onboarding-language">
            <Icon name="globe" size={14} />
            <span id="ob-language-l">{t('onboarding.welcome.language')}</span>
            <Select value={form.language} options={languages} labelledby="ob-language-l" onchange={(code) => void pickLanguage(code)} />
          </div>
        {:else if STEPS[step] === 'keys'}
          <div class="art keysart" aria-hidden="true">
            <div class="strip">
              <div class="bars">
                {#each [...LEVELS, ...LEVELS] as level, i (i)}<span style:--h={level} style:--i={i}></span>{/each}
              </div>
              <span class="kept"></span>
            </div>
            <div class="press">
              {#each clipKeys as key, i (i)}{#if i}<span class="plus">+</span>{/if}<kbd style:--i={i}>{key}</kbd>{/each}
            </div>
            <div class="clipcard"><Icon name="film" size={14} /><span>clip.mp4</span></div>
          </div>
          <h1 id="ob-title" tabindex="-1" use:focusTitle>{t('onboarding.keys.title')}</h1>
          <p class="lede">{t('onboarding.keys.text')}</p>
          <ul class="shortcuts">
            {#each shortcuts as s, i (s.which)}
              <li in:fly={{ y: still ? 0 : 12, duration: still ? 0 : 360, delay: still ? 0 : 260 + i * 90, easing: cubicOut }}>
                <span class="keys">{#each s.keys as key, k (k)}<kbd>{key}</kbd>{/each}</span>
                <span class="what"><strong>{s.title}</strong><small>{s.note}</small></span>
              </li>
            {/each}
          </ul>
          <button class="btn ghost more" onclick={() => (customizing = !customizing)} aria-expanded={customizing}>
            <Icon name="kbd" size={14} />{customizing ? t('onboarding.keys.hide') : t('onboarding.keys.customize')}
          </button>
          {#if customizing}
            <div
              class="pickers"
              transition:slide={{ duration: still ? 0 : 220 }}
              onintroend={(e) => showPickers(e.currentTarget)}
            >
              <Hotkeys bind:hotkeys={form.hotkeys} />
            </div>
          {/if}
        {:else if STEPS[step] === 'clips'}
          <div class="art folderart" aria-hidden="true">
            <div class="folder">
              <span class="back"></span>
              <span class="card c1"><Icon name="vid" size={14} /></span>
              <span class="card c2"><Icon name="image" size={14} /></span>
              <span class="card c3"><Icon name="vid" size={14} /></span>
              <span class="front"><Icon name="game" size={16} /></span>
            </div>
          </div>
          <h1 id="ob-title" tabindex="-1" use:focusTitle>{t('onboarding.clips.title')}</h1>
          <p class="lede">{t('onboarding.clips.text')}</p>
          <div class="rows">
            <Row id="ob-folder" icon="folder" title={t('settings.general.library.title')} description={shownDir}>
              <button id="ob-folder" class="btn" onclick={browse}><Icon name="folder" size={14} />{t('settings.general.library.browse')}</button>
            </Row>
            <Row id="ob-length" icon="timer" title={t('onboarding.clips.length')} description={t('onboarding.clips.length_note')}>
              <Segmented id="ob-length" bind:value={form.buffer_seconds} options={lengths} />
              {#snippet below()}
                <div class="length" aria-hidden="true">
                  <span class="fill" style:--share={lengthShare(form.buffer_seconds)}></span>
                  <span class="mark-at" style:--share={lengthShare(form.buffer_seconds)}>
                    <span class="tip">{t('onboarding.clips.seconds', { n: form.buffer_seconds })}</span>
                  </span>
                </div>
              {/snippet}
            </Row>
          </div>
        {:else if STEPS[step] === 'comfort'}
          <h1 id="ob-title" tabindex="-1" use:focusTitle>{t('onboarding.comfort.title')}</h1>
          <p class="lede">{t('onboarding.comfort.text')}</p>
          <div class="rows">
            <Row id="ob-autostart" icon="power" title={t('settings.general.autostart.title')} description={t('settings.general.autostart.description')}>
              <Toggle id="ob-autostart" bind:checked={form.autostart} />
            </Row>
            <Row id="ob-sound" icon="speaker" title={t('settings.general.sound.title')} description={t('settings.general.sound.description')}>
              <Toggle id="ob-sound" bind:checked={form.feedback_sound} />
            </Row>
          </div>
          <h2 class="group">{t('settings.appearance.theme')}</h2>
          <div class="themes"><ThemeGrid list={themes} bind:value={form.theme} /></div>
        {:else}
          <div class="art done" aria-hidden="true">
            {#each confetti() as bit, i (i)}
              <span
                class="bit"
                class:round={bit.round}
                style:--x="{bit.x}px"
                style:--y="{bit.y}px"
                style:--r="{bit.r}deg"
                style:--d="{bit.delay}ms"
                style:background={bit.colour}
              ></span>
            {/each}
            <span class="pulse"></span>
            <svg class="tick" viewBox="0 0 96 96" width="96" height="96">
              <circle cx="48" cy="48" r="44" />
              <path d="M28 50 L42 64 L69 34" />
            </svg>
          </div>
          <h1 id="ob-title" tabindex="-1" use:focusTitle>{t('onboarding.ready.title')}</h1>
          <p class="lede">{t('onboarding.ready.text')}</p>
          <p class="tip-line">
            {t('onboarding.ready.tip_before')}
            <span class="keys">{#each clipKeys as key, k (k)}<kbd>{key}</kbd>{/each}</span>
            {t('onboarding.ready.tip_after')}
          </p>
          {#if status?.error}
            <p class="engine" role="status" data-part="onboarding-engine">
              <Icon name="warn" size={14} />{t('onboarding.ready.engine_error', { error: status.error })}
            </p>
          {/if}
        {/if}
      </section>
    {/key}
  </div>

  <footer data-part="onboarding-footer">
    <div class="side">
      {#if step > 0}
        <button class="btn ghost" onclick={() => go(stepAfter(step, -1))} disabled={saving}>
          <Icon name="back" size={14} />{t('onboarding.back')}
        </button>
      {/if}
    </div>
    <div class="dots" role="group" aria-label={t('onboarding.steps')}>
      {#each STEPS as name, i (name)}
        <button
          class="dot"
          class:on={i === step}
          class:seen={i < step}
          aria-label={t('onboarding.step', { n: i + 1, total: STEPS.length })}
          aria-current={i === step ? 'step' : undefined}
          onclick={() => go(i)}
        ></button>
      {/each}
    </div>
    <div class="side end">
      {#if step < LAST}
        <button class="btn pri next" onclick={() => go(stepAfter(step, 1))}>
          {step === 0 ? t('onboarding.start') : t('onboarding.next')}<Icon name="chevr" size={12} />
        </button>
      {:else}
        <button class="btn pri next go" onclick={() => finish(false)} disabled={saving} data-part="onboarding-finish">
          {t('onboarding.finish')}
        </button>
      {/if}
    </div>
    {#if error}
      <p class="error" role="alert" transition:fly={{ y: 8, duration: still ? 0 : 200 }}>
        <Icon name="warn" size={13} />{error}
        {#if !saving}<button class="btn ghost" onclick={onclose}>{t('onboarding.close_anyway')}</button>{/if}
      </p>
    {/if}
  </footer>
</dialog>

<style>
  @layer windows11 {
    .ob {
      position: fixed;
      inset: 0;
      width: 100%;
      height: 100%;
      max-width: none;
      max-height: none;
      margin: 0;
      padding: 0;
      border: 0;
      display: flex;
      flex-direction: column;
      background: var(--main);
      color: var(--tx);
      /* Not `hidden`: a script could still scroll it, and the bar and the
         footer would slide out of the window. */
      overflow: clip;
      animation: ob-in 360ms ease-out backwards;
    }

    .ob::backdrop {
      background: transparent;
    }

    @keyframes ob-in {
      from {
        opacity: 0;
        transform: scale(1.015);
      }
    }

    /* Three soft blobs drifting behind everything. */
    .glow {
      position: absolute;
      inset: 0;
      pointer-events: none;
      filter: blur(70px);
      opacity: 0.55;
    }

    .blob {
      position: absolute;
      width: 46vmax;
      height: 46vmax;
      border-radius: 50%;
      opacity: 0.35;
      animation: drift 22s ease-in-out infinite alternate;
    }

    .blob.a {
      background: var(--logo-acc);
      top: -22vmax;
      left: -14vmax;
    }

    .blob.b {
      background: var(--acc);
      bottom: -26vmax;
      right: -16vmax;
      animation-duration: 28s;
      animation-delay: -6s;
    }

    .blob.c {
      background: var(--logo-arc);
      top: 30%;
      left: 55%;
      width: 26vmax;
      height: 26vmax;
      opacity: 0.18;
      animation-duration: 34s;
    }

    @keyframes drift {
      to {
        transform: translate(6vmax, 4vmax) scale(1.12);
      }
    }

    .tb {
      position: relative;
      display: flex;
      align-items: center;
      gap: 12px;
      height: 48px;
      padding-left: 20px;
      flex: none;
    }

    .count {
      flex: 1;
      color: var(--mut);
      font-size: 12px;
      user-select: none;
    }

    .skip {
      border: 0;
      background: transparent;
      color: var(--mut);
      font-size: 13px;
      padding: 6px 10px;
      border-radius: var(--radius-ctl);
      cursor: pointer;
    }

    .skip:hover {
      background: var(--hover);
      color: var(--tx);
    }

    .stage {
      position: relative;
      flex: 1;
      min-height: 0;
      display: grid;
      overflow-x: hidden;
      overflow-y: auto;
    }

    /* The step leaving and the one coming share the cell. */
    .step {
      grid-area: 1 / 1;
      width: min(680px, calc(100% - 48px));
      margin: auto;
      padding: 8px 0 24px;
      display: flex;
      flex-direction: column;
      align-items: center;
      text-align: center;
    }

    h1 {
      margin: 8px 0 6px;
      font-family: var(--font-display);
      font-size: 30px;
      font-weight: 700;
      letter-spacing: -0.01em;
    }

    /* Focused by the step as it comes, for screen readers: no ring then. */
    h1:focus:not(:focus-visible) {
      outline: none;
    }

    .lede {
      margin: 0 0 20px;
      max-width: 520px;
      color: var(--mut);
      font-size: 15px;
      line-height: 1.5;
    }

    .group {
      align-self: stretch;
      text-align: left;
      margin: 20px 0 10px;
      font-size: 13px;
      font-weight: 600;
    }

    .rows,
    .themes {
      align-self: stretch;
      text-align: left;
    }

    .art {
      position: relative;
      height: 190px;
      width: 100%;
      display: grid;
      place-items: center;
      margin-bottom: 8px;
    }

    kbd {
      display: inline-grid;
      place-items: center;
      min-width: 30px;
      height: 30px;
      padding: 0 8px;
      border-radius: 6px;
      background: var(--card);
      border: 1px solid var(--line-strong);
      border-bottom-width: 3px;
      font-family: inherit;
      font-size: 13px;
      font-weight: 600;
      color: var(--tx);
    }

    .keys {
      display: inline-flex;
      gap: 4px;
      vertical-align: middle;
    }

    /* ---------- Welcome: the mark puts itself together. ---------- */
    .mark {
      position: relative;
      overflow: visible;
      filter: drop-shadow(0 10px 24px color-mix(in srgb, var(--logo) 18%, transparent));
    }

    .mark .left {
      fill: var(--logo);
      transform-box: fill-box;
      transform-origin: 100% 0%;
      animation: left-in 800ms cubic-bezier(0.2, 0.9, 0.3, 1.2) 200ms both;
    }

    .mark .arc {
      fill: var(--logo-arc);
      transform-box: fill-box;
      transform-origin: 100% 0%;
      animation: arc-in 600ms cubic-bezier(0.3, 1.5, 0.5, 1) 750ms both;
    }

    .mark .lift {
      fill: var(--logo-acc);
      transform-box: fill-box;
      transform-origin: 50% 50%;
      transform: translate(9px, -16px);
      animation:
        lift-in 900ms cubic-bezier(0.25, 1.4, 0.45, 1) 450ms both,
        hover 3.2s ease-in-out 1.6s infinite;
    }

    @keyframes left-in {
      from {
        opacity: 0;
        transform: translate(-50px, 30px) rotate(-40deg);
      }
    }

    @keyframes arc-in {
      from {
        opacity: 0;
        transform: scale(0.2);
      }
    }

    @keyframes lift-in {
      from {
        opacity: 0;
        transform: translate(70px, -110px) rotate(35deg);
      }
      to {
        transform: translate(9px, -16px);
      }
    }

    @keyframes hover {
      0%,
      100% {
        transform: translate(9px, -16px);
      }
      50% {
        transform: translate(12px, -22px) rotate(2deg);
      }
    }

    /* The pulse behind the tick of the last step. */
    @keyframes ring {
      0% {
        opacity: 0.45;
        transform: scale(0.85);
      }
      100% {
        opacity: 0;
        transform: scale(1.7);
      }
    }

    .spark {
      position: absolute;
      color: var(--logo-acc);
      font-size: 15px;
      opacity: 0;
      animation: twinkle 2.4s ease-in-out infinite;
    }

    .spark.k1 {
      top: 18%;
      left: calc(50% + 92px);
      animation-delay: 1.3s;
    }

    .spark.k2 {
      bottom: 16%;
      left: calc(50% - 110px);
      font-size: 13px;
      animation-delay: 1.9s;
    }

    .spark.k3 {
      top: 8%;
      left: calc(50% - 70px);
      font-size: 12px;
      color: var(--acc);
      animation-delay: 2.6s;
    }

    @keyframes twinkle {
      0%,
      100% {
        opacity: 0;
        transform: scale(0.4) rotate(0deg);
      }
      50% {
        opacity: 1;
        transform: scale(1) rotate(90deg);
      }
    }

    .hero {
      height: 230px;
    }

    .welcome h1 {
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 6px;
      margin-bottom: 14px;
    }

    .hello {
      display: block;
      font-family: var(--font-body, inherit);
      font-size: 15px;
      font-weight: 400;
      color: var(--mut);
      animation: rise 500ms ease-out 900ms backwards;
    }

    .name {
      display: inline-flex;
      line-height: 1.05;
      font-size: 44px;
      color: var(--logo);
    }

    .letter {
      display: inline-block;
      animation: letter 520ms cubic-bezier(0.3, 1.6, 0.5, 1) both;
      animation-delay: calc(1000ms + var(--i) * 55ms);
    }

    .letter.uwu {
      color: var(--logo-acc);
      animation:
        letter 520ms cubic-bezier(0.3, 1.6, 0.5, 1) calc(1000ms + var(--i) * 55ms) both,
        wave 2.6s ease-in-out calc(2200ms + var(--i) * 120ms) infinite;
    }

    @keyframes letter {
      from {
        opacity: 0;
        transform: translateY(18px) scale(0.6);
      }
    }

    @keyframes wave {
      0%,
      60%,
      100% {
        transform: translateY(0);
      }
      30% {
        transform: translateY(-7px);
      }
    }

    @keyframes rise {
      from {
        opacity: 0;
        transform: translateY(8px);
      }
    }

    .welcome .lede {
      animation: rise 500ms ease-out 1500ms backwards;
    }

    .language {
      display: flex;
      align-items: center;
      gap: 10px;
      color: var(--mut);
      font-size: 13px;
      animation: rise 500ms ease-out 1700ms backwards;
    }

    /* ---------- Keys: the buffer rolls, the keys are pressed, a clip pops. ---------- */
    .keysart {
      --loop: 4s;
    }

    .strip {
      position: absolute;
      top: 34px;
      left: 50%;
      width: 360px;
      height: 64px;
      margin-left: -180px;
      border-radius: 10px;
      background: var(--card);
      border: 1px solid var(--card-line);
      box-shadow: var(--shadow-hover);
      overflow: hidden;
    }

    .bars {
      position: absolute;
      inset: 10px 0;
      display: flex;
      align-items: center;
      gap: 5px;
      width: max-content;
      animation: roll 6s linear infinite;
    }

    .bars span {
      width: 10px;
      height: calc(var(--h) * 100%);
      border-radius: 3px;
      background: var(--line-strong);
      animation: level 1.2s ease-in-out infinite alternate;
      animation-delay: calc(var(--i) * -90ms);
    }

    @keyframes roll {
      to {
        transform: translateX(-50%);
      }
    }

    @keyframes level {
      to {
        transform: scaleY(0.55);
      }
    }

    /* The seconds kept: the right part of the strip, lit when saved. */
    .kept {
      position: absolute;
      inset: 0 0 0 38%;
      border-left: 2px dashed var(--logo-acc);
      background: color-mix(in srgb, var(--logo-acc) 12%, transparent);
      animation: kept var(--loop) ease-in-out infinite;
    }

    @keyframes kept {
      0%,
      44%,
      70%,
      100% {
        background: color-mix(in srgb, var(--logo-acc) 12%, transparent);
      }
      50% {
        background: color-mix(in srgb, var(--logo-acc) 45%, transparent);
      }
    }

    .press {
      position: absolute;
      bottom: 22px;
      display: flex;
      align-items: center;
      gap: 6px;
    }

    .press kbd {
      height: 40px;
      min-width: 44px;
      font-size: 15px;
      animation: press var(--loop) ease-in-out infinite;
      animation-delay: calc(var(--i) * 70ms);
    }

    .plus {
      color: var(--mut);
      font-weight: 600;
    }

    @keyframes press {
      0%,
      38%,
      56%,
      100% {
        transform: translateY(0);
        border-bottom-width: 3px;
        background: var(--card);
        color: var(--tx);
      }
      44%,
      50% {
        transform: translateY(2px);
        border-bottom-width: 1px;
        background: var(--acc);
        color: var(--on-acc);
      }
    }

    .clipcard {
      position: absolute;
      top: 46px;
      left: calc(50% + 40px);
      display: flex;
      align-items: center;
      gap: 6px;
      padding: 6px 10px;
      border-radius: 8px;
      background: var(--logo-acc);
      color: var(--on-acc);
      font-size: 12px;
      font-weight: 600;
      box-shadow: var(--shadow-menu);
      opacity: 0;
      animation: pop var(--loop) cubic-bezier(0.3, 1.4, 0.5, 1) infinite;
    }

    @keyframes pop {
      0%,
      48% {
        opacity: 0;
        transform: translate(0, 0) scale(0.4);
      }
      58% {
        opacity: 1;
        transform: translate(30px, -42px) scale(1) rotate(-6deg);
      }
      84% {
        opacity: 1;
        transform: translate(70px, -38px) scale(1) rotate(4deg);
      }
      100% {
        opacity: 0;
        transform: translate(96px, -10px) scale(0.8) rotate(10deg);
      }
    }

    .shortcuts {
      list-style: none;
      margin: 0;
      padding: 0;
      align-self: stretch;
      display: grid;
      gap: 6px;
    }

    .shortcuts li {
      display: grid;
      grid-template-columns: 170px 1fr;
      align-items: center;
      gap: 16px;
      padding: 10px 16px;
      background: var(--card);
      border: 1px solid var(--card-line);
      border-radius: var(--radius-ctl);
      text-align: left;
      transition:
        transform 160ms ease,
        box-shadow 160ms ease;
    }

    .shortcuts li:hover {
      transform: translateX(4px);
      box-shadow: var(--shadow-hover);
    }

    .shortcuts .keys {
      justify-content: flex-end;
    }

    .what {
      display: flex;
      flex-direction: column;
    }

    .what small {
      color: var(--mut);
      font-size: 12px;
    }

    .more {
      margin-top: 12px;
    }

    .pickers {
      align-self: stretch;
      text-align: left;
      margin-top: 8px;
    }

    /* ---------- Clips: media drop into the folder of a game. ---------- */
    .folder {
      position: relative;
      width: 150px;
      height: 112px;
      margin-top: 30px;
    }

    .folder .back,
    .folder .front {
      position: absolute;
      left: 0;
      right: 0;
      border-radius: 10px;
    }

    .folder .back {
      top: 0;
      bottom: 0;
      background: color-mix(in srgb, var(--logo-acc) 55%, var(--card));
    }

    .folder .back::before {
      content: '';
      position: absolute;
      top: -12px;
      left: 0;
      width: 58px;
      height: 20px;
      border-radius: 8px 8px 0 0;
      background: inherit;
    }

    .folder .front {
      bottom: 0;
      height: 78%;
      display: grid;
      place-items: center;
      background: var(--logo-acc);
      color: var(--on-acc);
      box-shadow: var(--shadow-hover);
      transform-origin: bottom;
      animation: lid 3.6s ease-in-out infinite;
    }

    .card {
      position: absolute;
      left: 50%;
      top: 10px;
      width: 60px;
      height: 42px;
      margin-left: -30px;
      display: grid;
      place-items: center;
      border-radius: 6px;
      background: var(--card);
      border: 1px solid var(--line-strong);
      color: var(--mut);
      animation: drop 3.6s cubic-bezier(0.5, 0, 0.6, 1.4) infinite;
    }

    .card.c2 {
      animation-delay: 1.2s;
    }

    .card.c3 {
      animation-delay: 2.4s;
    }

    @keyframes drop {
      0% {
        opacity: 0;
        transform: translate(var(--from, -60px), -110px) rotate(-18deg);
      }
      15% {
        opacity: 1;
      }
      45%,
      100% {
        opacity: 1;
        transform: translate(0, 18px) rotate(0deg);
      }
    }

    .card.c2 {
      --from: 70px;
    }

    .card.c3 {
      --from: 10px;
    }

    @keyframes lid {
      0%,
      30%,
      100% {
        transform: perspective(300px) rotateX(0deg);
      }
      12% {
        transform: perspective(300px) rotateX(-18deg);
      }
    }

    .length {
      position: relative;
      height: 10px;
      margin: 10px 0 18px;
      border-radius: 5px;
      background: var(--sub);
      border: 1px solid var(--line);
    }

    .length .fill {
      position: absolute;
      inset: 0;
      border-radius: 5px;
      background: linear-gradient(90deg, var(--acc), var(--logo-acc));
      transform: scaleX(var(--share));
      transform-origin: left;
      transition: transform 520ms cubic-bezier(0.3, 1.4, 0.5, 1);
    }

    /* As wide as the bar, moved by the share: its left edge is the end of the fill. */
    .length .mark-at {
      position: absolute;
      inset: 0;
      transform: translateX(calc(var(--share) * 100%));
      transition: transform 520ms cubic-bezier(0.3, 1.4, 0.5, 1);
      pointer-events: none;
    }

    .length .tip {
      position: absolute;
      left: 0;
      top: 14px;
      transform: translateX(-50%);
      font-size: 12px;
      font-weight: 600;
      color: var(--mut);
      white-space: nowrap;
    }

    /* ---------- Ready: a tick draws itself, confetti burst. ---------- */
    .done .tick {
      position: relative;
      z-index: 1;
      overflow: visible;
      animation: tick-pop 600ms cubic-bezier(0.3, 1.6, 0.5, 1) 100ms both;
    }

    .tick circle {
      fill: var(--logo-acc);
    }

    .tick path {
      fill: none;
      stroke: var(--on-acc);
      stroke-width: 8;
      stroke-linecap: round;
      stroke-linejoin: round;
      stroke-dasharray: 70;
      stroke-dashoffset: 70;
      animation: draw 450ms ease-out 550ms forwards;
    }

    @keyframes tick-pop {
      from {
        transform: scale(0);
      }
    }

    @keyframes draw {
      to {
        stroke-dashoffset: 0;
      }
    }

    .pulse {
      position: absolute;
      width: 96px;
      height: 96px;
      border-radius: 50%;
      background: var(--logo-acc);
      opacity: 0;
      animation: ring 2.2s ease-out 600ms infinite;
    }

    .bit {
      position: absolute;
      width: 9px;
      height: 14px;
      border-radius: 2px;
      opacity: 0;
      animation: burst 1300ms cubic-bezier(0.15, 0.7, 0.3, 1) calc(250ms + var(--d)) both;
    }

    .bit.round {
      width: 9px;
      height: 9px;
      border-radius: 50%;
    }

    @keyframes burst {
      0% {
        opacity: 1;
        transform: translate(0, 0) rotate(0deg) scale(0.4);
      }
      70% {
        opacity: 1;
      }
      100% {
        opacity: 0;
        transform: translate(var(--x), calc(var(--y) + 60px)) rotate(var(--r)) scale(1);
      }
    }

    .tip-line {
      display: flex;
      align-items: center;
      gap: 8px;
      flex-wrap: wrap;
      justify-content: center;
      margin: 0;
      font-size: 13px;
    }

    .engine {
      display: flex;
      align-items: center;
      gap: 8px;
      margin: 16px 0 0;
      padding: 10px 14px;
      border-radius: var(--radius-ctl);
      background: var(--danger-bg);
      color: var(--danger);
      font-size: 13px;
      text-align: left;
    }

    /* ---------- Footer ---------- */
    footer {
      position: relative;
      display: grid;
      grid-template-columns: 1fr auto 1fr;
      align-items: center;
      gap: 16px;
      padding: 14px 28px 22px;
      flex: none;
    }

    .side {
      display: flex;
    }

    .side.end {
      justify-content: flex-end;
    }

    .next {
      min-width: 132px;
      gap: 6px;
    }

    .go {
      animation: glow 2s ease-in-out 1.2s infinite;
    }

    @keyframes glow {
      0%,
      100% {
        box-shadow: 0 0 0 0 color-mix(in srgb, var(--acc) 50%, transparent);
      }
      50% {
        box-shadow: 0 0 0 8px color-mix(in srgb, var(--acc) 0%, transparent);
      }
    }

    .dots {
      display: flex;
      gap: 8px;
    }

    .dot {
      width: 8px;
      height: 8px;
      padding: 0;
      border: 0;
      border-radius: 4px;
      background: var(--line-strong);
      cursor: pointer;
      transition:
        width 320ms cubic-bezier(0.3, 1.4, 0.5, 1),
        background 200ms ease;
    }

    .dot.seen {
      background: color-mix(in srgb, var(--acc) 55%, var(--line-strong));
    }

    .dot.on {
      width: 28px;
      background: var(--acc);
    }

    .dot:focus-visible {
      outline: 2px solid var(--acc);
      outline-offset: 2px;
    }

    .error {
      grid-column: 1 / -1;
      display: flex;
      align-items: center;
      justify-content: center;
      gap: 8px;
      margin: 0;
      color: var(--danger);
      font-size: 13px;
    }

    /* Reduced motion: everything in place, nothing loops. */
    .still,
    .still :global(*) {
      animation-duration: 0s !important;
      animation-delay: 0s !important;
      animation-iteration-count: 1 !important;
      transition-duration: 0s !important;
    }

    .still .clipcard,
    .still .bit,
    .still .pulse,
    .still .spark {
      display: none;
    }

    .still .tick path {
      stroke-dashoffset: 0;
    }
  }
</style>
