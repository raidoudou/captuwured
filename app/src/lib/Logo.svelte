<script lang="ts">
  // The logo of the app: 003 « Anneau tranché » (docs/design/logo/). It
  // follows the theme: drawn in currentColor, in the accent of the theme
  // unless the parent sets another color. Under 48 px it drops the thin
  // inner arc, which would vanish (the small cut of the app icon).
  let { size = 16, label }: { size?: number; label?: string } = $props()

  const detail = $derived(size >= 48)
</script>

<svg
  class="logo"
  width={size}
  height={size}
  viewBox="24 16 208 208"
  fill="currentColor"
  role={label ? 'img' : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : 'true'}
>
  <path d="M78 213.67A92 92 0 0 1 170 54.33L153 83.77A58 58 0 0 0 95 184.23Z" />
  {#if detail}
    <path d="M87.23 164.85A48 48 0 0 1 132.34 86.73L130.95 94.61A40 40 0 0 0 93.36 159.71Z" />
  {/if}
  <path transform="translate(9 -16)" d="M170 54.33A92 92 0 0 1 78 213.67L95 184.23A58 58 0 0 0 153 83.77Z" />
</svg>

<style>
  .logo {
    display: block;
    flex: none;
    color: var(--logo, var(--acc));
  }
</style>
