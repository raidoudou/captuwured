<script lang="ts" module>
  /// Waits before asking a thumbnail again (see `ThumbRetry`).
  const RETRY_MS = [2000, 6000]
</script>

<script lang="ts">
  import { untrack } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import { thumbUrl } from '../lib/api'
  import type { MediaItem } from '../lib/types'
  import { ThumbRetry } from './thumbRetry'

  // The thumbnail of a card or a row, filling its box. It is asked for once
  // the card or the row came `near` the screen (`nearScreen` watches them:
  // their content may be skipped by `content-visibility`), asked again
  // after a failure, then the icon of the type.
  let { item, near, icon = 28 }: { item: MediaItem; near: boolean; icon?: number } = $props()

  /// Near the screen once: the thumbnail is asked for.
  let asked = $state(false)
  /// Version of the URL: a retry asks again under a new one.
  let attempt = $state(0)
  /// Failures of this version of the file (`mtime_ms`) since the last time
  /// it came near the screen.
  const retry = new ThumbRetry(RETRY_MS)
  /// The picture is there: it fades in (`motion.css`).
  let loaded = $state(false)
  let timer: ReturnType<typeof setTimeout> | undefined
  /// The thumbnail of this `mtime_ms` could not be had: the icon of the
  /// type instead (a new file, a new try).
  let failedFor = $state<number | null>(null)
  let failed = $derived(failedFor === item.mtime_ms)
  let source = $derived(thumbUrl(item) + (attempt ? `?r=${attempt}` : ''))

  // Only when `near` turns true: a failure while near stays one.
  $effect.pre(() => {
    if (!near) return
    untrack(() => {
      asked = true
      if (failedFor !== null) {
        // Back near the screen after a failure: one more round.
        failedFor = null
        retry.reset()
        attempt++
      }
    })
  })

  function thumbFailed() {
    clearTimeout(timer)
    const wait = retry.failed(item.mtime_ms)
    if (wait === null) failedFor = item.mtime_ms
    else timer = setTimeout(() => attempt++, wait)
  }

  $effect(() => () => clearTimeout(timer))
</script>

{#if failed}
  <span class="fallback" data-part="thumb-fallback"><Icon name={item.kind === 'clip' ? 'clip' : 'cam'} size={icon} weight={1.2} /></span>
{:else if asked}
  <img data-part="thumb-image" src={source} alt="" loading="lazy" decoding="async" draggable="false" data-loaded={loaded || undefined} onload={() => (loaded = true)} onerror={thumbFailed} />
{/if}

<style>
  @layer windows11 {
    img {
      width: 100%;
      height: 100%;
      object-fit: cover;
      display: block;
    }

    .fallback {
      position: absolute;
      inset: 0;
      display: grid;
      place-items: center;
      color: var(--dim);
    }
  }
</style>
