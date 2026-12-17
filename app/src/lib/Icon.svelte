<script lang="ts" module>
  import { FLUENT, type FluentIcon } from './icons/fluent'

  // The icons of the Windows 11 style: the Fluent pack (icons/fluent.ts,
  // review sheet docs/design/icons/fluent.html), 20 × 20. Two forms, as in
  // Windows 11: Regular (1 px outlines) at rest, Filled in a selected
  // control (the current page, a pressed toggle, the chosen option). Both
  // are drawn in the text colour (`currentColor`). A third form, in colour
  // (`color`), is the one of the navigation column, as the Settings of
  // Windows 11 draw theirs. The former duotone pack is kept in
  // docs/design/icons/duotone.html.

  export type IconName = keyof typeof FLUENT

  /// The icons of the controls are drawn 50 % larger than the size their
  /// callers ask (12 → 18, 14 → 21, 16 → 24). The large ones (illustrations
  /// of empty pages, game tiles) and the tiny ones (in an 11 px status dot)
  /// keep their size.
  export const SCALE = 1.5
  export function shown(size: number): number {
    return size >= 12 && size <= 16 ? Math.round(size * SCALE) : size
  }
</script>

<script lang="ts">
  let {
    name,
    size = 16,
    weight = 1.4,
    color = false,
    exact = false,
  }: {
    name: IconName
    size?: number
    weight?: number
    /// The colour form, as the icons of the Windows 11 Settings column:
    /// gradients of the hues of the theme (`--ic-*`), the same selected
    /// or not.
    color?: boolean
    /// Drawn at `size` itself, not 50 % larger: an icon that must fit in a
    /// box of its own (the check of a selection box).
    exact?: boolean
  } = $props()

  const uid = $props.id()
  const icon = $derived(FLUENT[name] as FluentIcon)
  const px = $derived(exact ? size : shown(size))
  // `weight` was given for the former pack (1.4 its usual line): the Fluent
  // line is 1 unit of the 20 grid, thicker or thinner in proportion.
  const stroke = $derived(weight / 1.4)
</script>

<svg
  class="ic"
  data-part="icon"
  width={px}
  height={px}
  viewBox="0 0 20 20"
  fill="none"
  stroke="currentColor"
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if color}
    {@const hue = icon.c.hue}
    {@const hue2 = icon.c.hue2 ?? hue}
    <defs>
      <linearGradient id="{uid}-gp" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" style="stop-color: var(--ic-{hue}-a)" />
        <stop offset="1" style="stop-color: var(--ic-{hue}-b)" />
      </linearGradient>
      <linearGradient id="{uid}-gs" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" style="stop-color: var(--ic-{hue2}-a)" />
        <stop offset="1" style="stop-color: var(--ic-{hue2}-b)" />
      </linearGradient>
    </defs>
    <g
      class="c"
      stroke="none"
      style="--gp: url(#{uid}-gp); --gs: url(#{uid}-gs); --deep: var(--ic-{hue}-c)">{@html icon.c.m}</g
    >
  {:else}
    <g class="r">{@html icon.r}</g>
    <g class="f">
      <mask id="{uid}-m" maskUnits="userSpaceOnUse" x="0" y="0" width="20" height="20">
        <g fill="white" stroke="white">{@html icon.f.solid}</g>
        {#if 'cut' in icon.f}<g fill="black" stroke="black">{@html icon.f.cut}</g>{/if}
      </mask>
      <rect width="20" height="20" fill="currentColor" stroke="none" mask="url(#{uid}-m)" />
    </g>
  {/if}
</svg>

<style>
  @layer windows11 {
    .ic {
      display: inline-block;
      flex: none;
      vertical-align: middle;
    }

    .f {
      display: none;
    }

    /* The colour form: its drawings come through {@html}, hence :global. A
       detail drawn as a line (fill="none") takes the colour as its stroke. */
    .c :global(.p) {
      fill: var(--gp);
    }

    .c :global(.s) {
      fill: var(--gs);
    }

    .c :global(.d:not([fill='none'])) {
      fill: var(--deep);
    }

    .c :global(.l:not([fill='none'])) {
      fill: var(--ic-light);
    }

    .c :global(.d[fill='none']) {
      stroke: var(--deep);
    }

    .c :global(.l[fill='none']) {
      stroke: var(--ic-light);
    }

    /* In a selected control, the Filled form. */
    :global(:is([aria-current='page'], [aria-pressed='true'], [aria-checked='true'], .on)) .ic .r {
      display: none;
    }

    :global(:is([aria-current='page'], [aria-pressed='true'], [aria-checked='true'], .on)) .ic .f {
      display: inline;
    }
  }
</style>
