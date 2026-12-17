<script lang="ts">
  import Icon, { type IconName } from '../lib/Icon.svelte'
  import type { AddonType } from '../lib/types'

  // The picture of an add-on: its `preview.png` (`thumb` protocol), else,
  // or when it cannot be read (offline store), the icon of its type.
  let {
    src,
    type,
    size = null,
  }: {
    src: string | null
    type: AddonType
    /// A square of `size` px; `null`: the width of its box, 16 : 10.
    size?: number | null
  } = $props()

  const ICONS: Record<AddonType, IconName> = {
    theme: 'palette',
    sharing: 'share',
    language: 'globe',
    style: 'tiles',
    tool: 'chip',
  }

  let failed = $state<string | null>(null)
  let shown = $derived(src !== null && failed !== src)
</script>

<div class="pv" data-part="addon-preview" class:square={size !== null} style:width={size ? `${size}px` : undefined} style:height={size ? `${size}px` : undefined}>
  {#if shown}
    <img {src} alt="" loading="lazy" onerror={() => (failed = src)} />
  {:else}
    <Icon name={ICONS[type]} size={size !== null && size < 48 ? 16 : 32} color />
  {/if}
</div>

<style>
  @layer windows11 {
    .pv {
      flex: none;
      display: grid;
      place-items: center;
      overflow: hidden;
      border-radius: var(--radius-ctl);
      background: var(--sub);
      border: 1px solid var(--line);
    }

    .pv:not(.square) {
      width: 100%;
      aspect-ratio: 16 / 10;
    }

    img {
      width: 100%;
      height: 100%;
      object-fit: cover;
    }
  }
</style>
