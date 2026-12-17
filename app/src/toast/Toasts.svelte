<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte'
  import { fly } from 'svelte/transition'

  import { onToastPassive, onToasts, toastDismiss, toastLayout, toastList, type Unlisten } from '../lib/api'
  import type { ShownToast } from '../lib/types'
  import ToastCard from './ToastCard.svelte'

  // The notification window (`toasts.rs`): its cards, newest at the
  // bottom, and the height they take told to the core, which sizes and
  // places the window at the bottom right of the screen in front.
  //
  // The height is told right after the DOM is updated (`tick`), never in
  // an animation frame: the window may be hidden, and a hidden window
  // draws no frame. The ResizeObserver only follows later changes (a
  // thumbnail, a card going out).
  let cards = $state<ShownToast[]>([])
  let passive = $state(false)
  let stack = $state<HTMLElement>()
  let unlisten: Unlisten[] = []
  let lastHeight = -1
  /// Bumped by every `toasts-changed`: the answer of `toastList` asked
  /// before one is older than it, and dropped.
  let version = 0

  const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)').matches

  /// Tells the core the height of the cards; `force`: even if unchanged
  /// (the cards changed, the core may have hidden the window).
  function layout(force = false) {
    const height = cards.length && stack ? Math.ceil(stack.getBoundingClientRect().height) : 0
    if (height === lastHeight && !force) return
    lastHeight = height
    toastLayout(height).catch((e) => console.warn('toast_layout:', e))
  }

  async function show(list: ShownToast[]) {
    cards = list
    await tick()
    layout(true)
  }

  function dismiss(id: number) {
    void show(cards.filter((card) => card.id !== id))
    toastDismiss(id).catch((e) => console.warn('toast_dismiss:', e))
  }

  onMount(async () => {
    const observer = new ResizeObserver(() => layout())
    if (stack) observer.observe(stack)
    unlisten.push(() => observer.disconnect())
    // Listening first: a card that comes while the list is asked is not
    // lost, and the newer of the two wins.
    const [toasts, passiveOff] = await Promise.all([
      onToasts((list) => {
        version++
        void show(list)
      }),
      onToastPassive((p) => (passive = p)),
    ])
    unlisten.push(toasts, passiveOff)
    const asked = version
    const list = await toastList().catch((e) => {
      console.warn('toast_list:', e)
      return null
    })
    if (list && asked === version) void show(list)
  })

  onDestroy(() => unlisten.forEach((u) => u()))
</script>

<div class="stack" data-part="toast-stack" bind:this={stack}>
  {#each cards as card (card.id)}
    <div class="slot" data-part="toast-slot" transition:fly={{ x: reducedMotion ? 0 : 40, duration: reducedMotion ? 0 : 180 }}>
      <ToastCard {card} {passive} ondismiss={dismiss} />
    </div>
  {/each}
</div>

<style>
  /* The window is transparent and as tall as its cards (the core measures
     the page): no style may change that. */
  @layer base {
    :global(html.toast-page),
    :global(html.toast-page body) {
      background: transparent !important;
      height: auto !important;
      overflow: hidden !important;
    }
  }

  @layer windows11 {
    /* Room for the shadow of the cards inside the window. */
    .stack {
      display: flex;
      flex-direction: column;
      gap: 8px;
      padding: 10px;
    }

    .stack:empty {
      padding: 0;
    }
  }
</style>
