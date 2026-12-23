<script lang="ts">
  // Something is being done: five bars that move as a sound does. Mounted
  // only while it lasts, beside the words that say what is awaited. Still,
  // for who asked Windows for no animation effects.
  let { size = 16 }: { size?: number } = $props()
</script>

<span class="bars" data-part="waiting-bars" style:height="{size}px" aria-hidden="true"><i></i><i></i><i></i><i></i><i></i></span>

<style>
  @layer windows11 {
    .bars {
      display: inline-flex;
      align-items: center;
      gap: 3px;
      flex: none;
      color: var(--acc);
    }

    i {
      width: 3px;
      height: 100%;
      border-radius: 2px;
      background: currentColor;
      scale: 1 var(--rest);
    }

    i:nth-child(1) { --rest: .4; --beat: 0ms; }
    i:nth-child(2) { --rest: .7; --beat: -620ms; }
    i:nth-child(3) { --rest: 1; --beat: -240ms; }
    i:nth-child(4) { --rest: .6; --beat: -860ms; }
    i:nth-child(5) { --rest: .35; --beat: -460ms; }

    @media (prefers-reduced-motion: no-preference) {
      i {
        animation: level 1s ease-in-out var(--beat) infinite;
      }
    }

    @keyframes level {
      0%,
      100% {
        scale: 1 .25;
      }

      50% {
        scale: 1 1;
      }
    }
  }
</style>
