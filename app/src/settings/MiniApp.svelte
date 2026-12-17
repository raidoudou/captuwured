<script lang="ts">
  import type { Tokens } from './themeGrid'

  // A tiny window of the app in the colours `tokens` (a mode of a theme):
  // the column with its selected entry, and cards. Drawn in CSS only, from
  // the tokens given, never the page's own.
  let { tokens }: { tokens: Tokens } = $props()
</script>

<div
  class="mini"
  data-part="mini-app"
  aria-hidden="true"
  style:--m-bg={tokens['--mica']}
  style:--m-main={tokens['--main'] ?? tokens['--mica']}
  style:--m-card={tokens['--card']}
  style:--m-acc={tokens['--acc']}
  style:--m-tx={tokens['--tx']}
  style:--m-line={tokens['--card-line'] ?? tokens['--line']}
>
  <div class="side"><i class="on"></i><i></i><i></i></div>
  <div class="body"><b class="acc"></b><b></b><b></b><b></b><b></b><b></b></div>
</div>

<style>
  @layer windows11 {
    .mini {
      flex: 1;
      min-width: 0;
      height: 64px;
      display: flex;
      overflow: hidden;
      border-radius: var(--radius-ctl);
      background: var(--m-bg);
      border: 1px solid var(--m-line);
    }

    .side {
      width: 24%;
      padding: 6px 4px;
      display: flex;
      flex-direction: column;
      gap: 4px;
    }

    .side i {
      height: 3px;
      border-radius: 2px;
      background: var(--m-tx);
      opacity: 0.35;
    }

    .side i.on {
      background: var(--m-acc);
      opacity: 1;
    }

    .body {
      flex: 1;
      margin: 4px 0 0;
      padding: 5px;
      border-top-left-radius: 4px;
      background: var(--m-main);
      display: grid;
      grid-template-columns: repeat(3, 1fr);
      gap: 3px;
      align-content: start;
    }

    .body b {
      height: 16px;
      border-radius: 2px;
      background: var(--m-card);
    }

    .body b.acc {
      background: var(--m-acc);
    }
  }
</style>
