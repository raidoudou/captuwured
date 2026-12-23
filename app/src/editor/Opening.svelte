<script lang="ts">
  import WaitingBars from '../lib/WaitingBars.svelte'
  import type { Opened } from './opening'

  // The wait before the editor: its picture and its film where they will
  // be. The thumbnail of the media stands for the picture, a light passes
  // over it; under a clip, the film is laid cell by cell and the playhead
  // runs along it. What is said comes a little later: a media ready at once
  // is not announced.
  let { opened, label }: { opened: Opened | null; label: string } = $props()

  const CELLS = 10
  let broken = $state(false)
  let film = $derived(opened?.kind !== 'screenshot')
</script>

<div class="opening" data-part="opening" role="status">
  <div class="stage" data-part="opening-stage">
    {#if opened?.picture && !broken}
      <img data-part="opening-picture" src={opened.picture} alt="" draggable="false" onerror={() => (broken = true)} />
    {/if}
    <span class="light" data-part="opening-light" aria-hidden="true"></span>
    <p class="said" data-part="opening-text"><WaitingBars />{label}</p>
  </div>
  {#if film}
    <div class="film" data-part="opening-film" aria-hidden="true">
      {#each { length: CELLS }, i (i)}
        <span class="cell" data-part="opening-cell" style:--i={i}></span>
      {/each}
      <span class="run"><span class="head" data-part="opening-head"></span></span>
    </div>
  {/if}
</div>

<style>
  @layer windows11 {
    .opening {
      flex: 1;
      min-height: 0;
      display: flex;
      flex-direction: column;
      gap: 14px;
    }

    .stage {
      position: relative;
      flex: 1;
      min-height: 0;
      display: grid;
      place-items: center;
      overflow: hidden;
      border-radius: 7px;
      background: var(--stage);
      color: var(--on-stage);
    }

    img {
      position: absolute;
      inset: 0;
      width: 100%;
      height: 100%;
      object-fit: contain;
      opacity: .45;
    }

    .light {
      position: absolute;
      inset: 0;
      background: linear-gradient(100deg, transparent 35%, var(--on-stage) 50%, transparent 65%);
      opacity: 0;
    }

    .said {
      position: relative;
      display: flex;
      align-items: center;
      gap: 12px;
      margin: 0;
      padding: 10px 16px;
      border-radius: 7px;
      background: var(--scrim);
      color: var(--on-scrim);
      font-size: 13.5px;
    }

    .film {
      position: relative;
      flex: none;
      height: 56px;
      display: flex;
      gap: 3px;
      overflow: hidden;
      border-radius: 6px;
    }

    .cell {
      flex: 1;
      background: var(--line-strong);
    }

    /* As wide as the film: the head moves by its width, without layout. */
    .run {
      position: absolute;
      inset: 0;
    }

    .head {
      position: absolute;
      left: 0;
      top: 0;
      bottom: 0;
      width: 2px;
      background: var(--acc);
    }

    @media (prefers-reduced-motion: no-preference) {
      .stage {
        animation: come 320ms ease-out backwards;
      }

      .said {
        animation: come 200ms ease-out 180ms backwards;
      }

      .light {
        animation: pass 1.8s ease-in-out infinite;
      }

      .cell {
        animation: lay 2.4s ease-in-out calc(var(--i) * 90ms) infinite backwards;
      }

      .run {
        animation: run 2.4s cubic-bezier(.4, 0, .5, 1) infinite;
      }
    }

    @keyframes come {
      from {
        opacity: 0;
      }
    }

    @keyframes pass {
      0% {
        opacity: 0;
        translate: -70%;
      }

      50% {
        opacity: .14;
      }

      100% {
        opacity: 0;
        translate: 70%;
      }
    }

    @keyframes lay {
      0% {
        opacity: .15;
        translate: 0 6px;
      }

      25%,
      70% {
        opacity: 1;
        translate: 0;
      }

      100% {
        opacity: .15;
      }
    }

    @keyframes run {
      0% {
        opacity: 0;
        translate: 0;
      }

      10%,
      80% {
        opacity: 1;
      }

      100% {
        opacity: 0;
        translate: 100%;
      }
    }
  }
</style>
