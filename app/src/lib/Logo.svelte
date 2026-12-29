<script lang="ts">
  import { appName } from './i18n.svelte'

  // The logo of the app: 003 « Anneau tranché » (docs/design/logo/). It
  // follows the theme, in the three colours of its palette: --logo (left
  // half), --logo-arc (inner arc), --logo-acc (lifted half). The base
  // themes give the three the ink: Mono in light, Mono inversé in dark.
  //
  // variant « title » (logo-title, docs/design/logo/logo-title.svg): the
  // mark followed by the name in --logo, « UwU » in --logo-acc (« UuU »
  // with « Anti-UwU »). `size` is
  // then the height of the mark; the name is sized from it.
  let {
    size = 16,
    label,
    variant = 'mark',
  }: { size?: number; label?: string; variant?: 'mark' | 'title' } = $props()

  let name = $derived(appName())
</script>

{#snippet mark(aria: boolean)}
  <svg
    class="logo"
    data-part="logo"
    width={size}
    height={size}
    viewBox="24 22 208 208"
    fill="currentColor"
    role={aria && label ? 'img' : undefined}
    aria-label={aria ? label : undefined}
    aria-hidden={aria && label ? undefined : 'true'}
  >
    <path d="M78 213.67A92 92 0 0 1 170 54.33L153 83.77A58 58 0 0 0 95 184.23Z" />
    <path class="arc" d="M87.23 164.85A48 48 0 0 1 132.34 86.73L130.95 94.61A40 40 0 0 0 93.36 159.71Z" />
    <path
      class="lift"
      transform="translate(9 -16)"
      d="M170 54.33A92 92 0 0 1 78 213.67L95 184.23A58 58 0 0 0 153 83.77Z"
    />
  </svg>
{/snippet}

{#if variant === 'title'}
  <!-- The name is real text: it is what reads the logo aloud. -->
  <span class="logo-title" style:font-size="{size * 0.56}px" data-part="logo-title">
    {@render mark(false)}<span class="name" data-part="logo-name">{name[0]}<span class="uwu">{name[1]}</span>{name[2]}</span>
  </span>
{:else}
  {@render mark(true)}
{/if}

<style>
  @layer windows11 {
    .logo {
      display: block;
      flex: none;
      color: var(--logo);
    }

    /* Lockup n°13 (docs/design/logos/gen7.py): the cap height of the name is
       ~0.39 of the ring, the gap ~0.17 of it. */
    .logo-title {
      display: inline-flex;
      align-items: center;
      gap: 0.32em;
      color: var(--logo);
      font-family: var(--font-display);
      font-weight: 700;
      letter-spacing: -0.01em;
      line-height: 1;
      white-space: nowrap;
    }

    .arc {
      fill: var(--logo-arc);
    }

    .lift {
      fill: var(--logo-acc);
    }

    .uwu {
      color: var(--logo-acc);
    }
  }
</style>
