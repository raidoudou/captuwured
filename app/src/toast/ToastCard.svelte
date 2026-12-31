<script lang="ts">
  import { onDestroy, onMount } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import { editorOpen, libraryOpen, libraryReveal, libraryShow, sessionShow, thumbUrl } from '../lib/api'
  import type { ShownToast } from '../lib/types'
  import { saveExclusion } from '../games/exclusion'
  import GameIcon from '../games/GameIcon.svelte'

  // One card of the notification window: title, game, text, the media it
  // announces with its actions, and the time it has left (a bar). Its time
  // stops while the mouse is over it; it never runs out under the mouse.
  let {
    card,
    passive,
    ondismiss,
  }: {
    card: ShownToast
    /// The mouse is held by a game: the clicks go through the window.
    passive: boolean
    ondismiss: (id: number) => void
  } = $props()

  // How long the card stays, in ms: given by the core (`toasts.rs`,
  // `lifetime`: 5 s, 7 s with a media, 10 s for an error), which removes
  // it itself some time after. A card keeps its lifetime: read once.
  const lifetime = (() => card.lifetime_ms)()

  let left = lifetime
  let since = performance.now()
  let hovered = $state(false)
  let timer: ReturnType<typeof setTimeout> | undefined
  /// The bar: its width runs from 100 % to 0 over what is left.
  let bar = $state<HTMLElement>()

  function run() {
    since = performance.now()
    timer = setTimeout(() => ondismiss(card.id), left)
    if (bar) {
      bar.style.transition = 'none'
      bar.style.transform = `scaleX(${left / lifetime})`
      void bar.offsetWidth
      bar.style.transition = `transform ${left}ms linear`
      bar.style.transform = 'scaleX(0)'
    }
  }

  function hold() {
    clearTimeout(timer)
    left = Math.max(0, left - (performance.now() - since))
    if (bar) {
      bar.style.transition = 'none'
      bar.style.transform = `scaleX(${left / lifetime})`
    }
  }

  function enter() {
    if (passive || hovered) return
    hovered = true
    hold()
  }

  function leave() {
    if (!hovered) return
    hovered = false
    left = Math.max(left, 1500)
    run()
  }

  // Passive, the window no longer gets the mouse: a card held stays not.
  $effect(() => {
    if (passive) leave()
  })

  onMount(run)
  onDestroy(() => clearTimeout(timer))

  /// An action of the card, then the card goes.
  function act(action: () => Promise<unknown>) {
    action().catch((e) => console.warn('toast action:', e))
    ondismiss(card.id)
  }

  /// What became of « Not a game »: said in the card, which stays its time.
  let answer = $state('')
  let answering = $state(false)

  async function notGame(exe: string) {
    answering = true
    try {
      await saveExclusion(exe, true)
      answer = t('app.toast.excluded', { exe })
    } catch (error) {
      answer = t('games.error.exclude', { error: String(error) })
    }
    answering = false
  }

  /// The text of the card. A file is named after its game, already told
  /// above it: the date is enough (the tooltip has the whole name).
  let body = $derived.by(() => {
    const prefix = card.media && card.game ? `${card.game.name} ` : ''
    return card.body.startsWith(prefix) ? card.body.slice(prefix.length) : card.body
  })

  let item = $derived(card.item)
  let icon = $derived<'warn' | 'cam' | 'clip' | 'sessions' | 'info'>(
    card.error ? 'warn' : item?.kind === 'screenshot' ? 'cam' : card.media ? 'clip' : card.session ? 'sessions' : 'info',
  )
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<article
  class="card"
  data-part="toast"
  class:error={card.error}
  class:passive
  onmouseenter={enter}
  onmouseleave={leave}
  aria-live={card.error ? 'assertive' : 'polite'}
>
  <header data-part="toast-header">
    <span class="ic" class:of-game={card.game} data-part="toast-icon">
      {#if card.game}
        <!-- `(monitor 2)`: the screen recorded, not a word of the name. -->
        <GameIcon icon={card.game.icon} name={card.game.name.replace(/ \(monitor \d+\)$/, '')} size={40} />
      {:else}
        <Icon name={icon} size={16} />
      {/if}
    </span>
    <div class="text" data-part="toast-text">
      <strong data-part="toast-title">{card.title}</strong>
      {#if card.game}<span class="game" data-part="toast-game" title={card.game.name}>{card.game.name}</span>{/if}
      <span class="body" data-part="toast-body" title={answer || card.body}>{answer || body}</span>
    </div>
    <button class="close" data-part="toast-close" aria-label={t('app.toast.close')} onclick={() => ondismiss(card.id)}>
      <Icon name="x" size={12} />
    </button>
  </header>

  {#if card.media}
    <div class="media" data-part="toast-media">
      {#if item}
        <button class="thumb" data-part="toast-thumb" aria-label={t('shares.show_in_library')} onclick={() => act(() => libraryShow(item.id))}>
          <img src={thumbUrl(item)} alt="" />
        </button>
        <div class="actions" data-part="toast-actions">
          <button aria-label={t('library.action.open')} title={t('library.action.open')} onclick={() => act(() => libraryOpen(item.id))}>
            <Icon name="open" size={16} />
          </button>
          <!-- A clip opens in the clip editor, a screenshot in the screenshot editor. -->
          <button aria-label={t('library.action.edit')} title={t('library.action.edit')} onclick={() => act(() => editorOpen(item.id))}>
            <Icon name="scissors" size={16} />
          </button>
          <button
            aria-label={t('shares.show_in_library')}
            title={t('shares.show_in_library')}
            onclick={() => act(() => libraryShow(item.id))}
          >
            <Icon name="lib" size={16} />
          </button>
          <button
            aria-label={t('app.toast.reveal')}
            title={t('app.toast.reveal')}
            onclick={() => act(() => libraryReveal(item.id))}
          >
            <Icon name="folder" size={16} />
          </button>
        </div>
      {:else}
        <div class="thumb pending" data-part="toast-thumb-pending"></div>
      {/if}
    </div>
  {/if}

  {#if card.session}
    {@const session = card.session}
    <button class="session" data-part="toast-session" onclick={() => act(() => sessionShow(session))}>{t('app.toast.session')}</button>
  {/if}

  {#if card.not_game && !answer}
    {@const exe = card.not_game}
    <button class="session" data-part="toast-not-game" title={t('games.page.exclude_hint', { exe })} disabled={answering} onclick={() => notGame(exe)}
      >{t('app.toast.not_game')}</button
    >
  {/if}

  <div class="time" data-part="toast-timer"><div class="bar" data-part="toast-timer-bar" bind:this={bar}></div></div>
</article>

<style>
  /* The script runs the bar down with `scaleX`, from its left end. */
  @layer base {
    .bar {
      transform-origin: left !important;
    }
  }

  @layer windows11 {
    .card {
      position: relative;
      overflow: hidden;
      background: var(--card);
      color: var(--tx);
      border: 1px solid var(--line-strong);
      border-radius: var(--radius-card);
      box-shadow: var(--shadow-menu);
    }

    .card.error {
      border-color: var(--danger);
    }

    header {
      display: flex;
      align-items: flex-start;
      gap: 10px;
      padding: 11px 10px 10px 14px;
    }

    .ic {
      margin-top: 2px;
      color: var(--acc);
    }

    .error .ic {
      color: var(--danger);
    }

    .ic.of-game {
      flex: none;
      align-self: center;
      margin-top: 0;
    }

    .game {
      font-size: 13.5px;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .text {
      flex: 1;
      min-width: 0;
      display: flex;
      flex-direction: column;
    }

    strong {
      font-weight: 600;
      font-size: 14px;
    }

    .body {
      color: var(--mut);
      font-size: 12.5px;
      overflow: hidden;
      display: -webkit-box;
      -webkit-line-clamp: 3;
      line-clamp: 3;
      -webkit-box-orient: vertical;
      overflow-wrap: anywhere;
    }

    button {
      font: inherit;
      color: inherit;
      cursor: pointer;
    }

    .close {
      flex: none;
      display: grid;
      place-items: center;
      width: 26px;
      height: 26px;
      border: 0;
      border-radius: 5px;
      background: transparent;
      color: var(--mut);
    }

    .close:hover {
      background: var(--hover);
      color: var(--tx);
    }

    .media {
      position: relative;
      margin: 0 10px 12px;
      border-radius: 6px;
      overflow: hidden;
      background: var(--stage);
      aspect-ratio: 16 / 9;
    }

    .thumb {
      display: block;
      width: 100%;
      height: 100%;
      padding: 0;
      border: 0;
      background: var(--stage);
    }

    .thumb img {
      display: block;
      width: 100%;
      height: 100%;
      object-fit: cover;
    }

    .thumb.pending {
      animation: pulse 1.2s ease-in-out infinite alternate;
    }

    @keyframes pulse {
      to {
        opacity: .6;
      }
    }

    .actions {
      position: absolute;
      left: 0;
      right: 0;
      bottom: 0;
      display: flex;
      justify-content: center;
      gap: 8px;
      padding: 10px;
      background: linear-gradient(to top, var(--scrim), transparent);
    }

    .actions button {
      display: grid;
      place-items: center;
      width: 40px;
      height: 36px;
      border: 1px solid var(--line-strong);
      border-radius: 7px;
      background: var(--scrim);
      color: var(--on-scrim);
    }

    .actions button:hover {
      background: var(--acc);
      color: var(--on-acc);
      border-color: var(--acc);
    }

    .session {
      display: block;
      width: calc(100% - 20px);
      height: 32px;
      margin: 0 10px 12px;
      border: 1px solid var(--ctl-line);
      border-top-color: var(--ctl-top);
      border-bottom-color: var(--ctl-bottom);
      border-radius: var(--radius-ctl);
      background: var(--ctl);
      font-size: 13px;
    }

    .session:hover {
      background: var(--ctl-hover);
    }

    button:focus-visible {
      outline: 2px solid var(--acc);
      outline-offset: 1px;
    }

    /* The mouse is held by a game: nothing can be clicked, so nothing
       looks clickable. */
    .passive .actions,
    .passive .session,
    .passive .close {
      opacity: 0;
    }

    .time {
      position: absolute;
      left: 0;
      right: 0;
      bottom: 0;
      height: 3px;
    }

    .bar {
      height: 100%;
      background: var(--acc);
    }

    .error .bar {
      background: var(--danger);
    }

    @media (prefers-reduced-motion: reduce) {
      .thumb.pending {
        animation: none;
      }
    }
  }
</style>
