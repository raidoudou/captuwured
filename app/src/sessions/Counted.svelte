<script lang="ts">
  import { untrack } from 'svelte'
  import { cubicOut } from 'svelte/easing'
  import { prefersReducedMotion, Tween } from 'svelte/motion'

  // A figure that counts up to its value, once shown and at each new one.
  // What is read aloud is the value.
  let { value, text }: { value: number; text: (value: number) => string | null } = $props()

  const COUNT_MS = 900
  const shown = new Tween(0, { duration: COUNT_MS, easing: cubicOut })

  $effect(() => {
    const to = value
    untrack(() => void shown.set(to, { duration: prefersReducedMotion.current ? 0 : COUNT_MS }))
  })
</script>

<!-- The value keeps its room while the figure grows: nothing beside it moves. -->
<span class="counted"><span class="full">{text(value)}</span><span aria-hidden="true">{text(shown.current) ?? text(60)}</span></span>

<style>
  @layer windows11 {
    .counted {
      display: inline-grid;
      font-variant-numeric: tabular-nums;
      white-space: nowrap;
    }

    .counted > span {
      grid-area: 1 / 1;
    }

    .full {
      opacity: 0;
    }
  }
</style>
