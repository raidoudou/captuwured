<script lang="ts">
  import { exeIconUrl } from '../lib/api'
  import type { ExeIcon } from '../lib/types'
  import { nameInitials } from './tiles'

  // The icon of a game's .exe, else its initials (no icon extracted: a
  // protected process, an executable not found).
  let { icon, name, size }: { icon: ExeIcon | null; name: string; size: number } = $props()

  /// The icon did not load (removed from the cache since): the initials.
  let broken = $state(false)
  let url = $derived(icon ? exeIconUrl(icon) : null)
  $effect(() => {
    void url
    broken = false
  })
</script>

{#if url && !broken}
  <img class="gi" data-part="game-icon" src={url} alt="" width={size} height={size} decoding="async" onerror={() => (broken = true)} />
{:else}
  <span class="gi ini" data-part="game-icon" aria-hidden="true" style:width="{size}px" style:height="{size}px" style:font-size="{Math.round(size * 0.36)}px"
    >{nameInitials(name)}</span
  >
{/if}

<style>
  @layer windows11 {
    .gi {
      flex: none;
      display: block;
    }

    .ini {
      display: grid;
      place-items: center;
      border-radius: 18%;
      font-weight: 700;
      background: var(--acc-bg);
      color: var(--acc);
    }
  }
</style>
