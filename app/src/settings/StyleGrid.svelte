<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import type { Style, StyleChoice } from '../lib/types'
  import MiniApp from './MiniApp.svelte'
  import type { Tokens } from './themeGrid'

  // The styles installed, as pictures: Windows 11 first (the app in the
  // colours shown now), then each style add-on with its preview. A style
  // made for another contract cannot be picked. Picking one is the page's
  // call (`onpick`): a style add-on is tried before it is kept.
  let {
    choices,
    value,
    tokens,
    onpick,
  }: {
    choices: StyleChoice[]
    /// The style shown (tried or kept).
    value: Style
    /// The colours of the Windows 11 tile.
    tokens: Tokens | null
    onpick: (style: Style) => void
  } = $props()
</script>

{#snippet check()}
  <span class="check" data-part="style-tile-check"
    ><Icon name="check" size={12} /><span class="visually-hidden">{t('settings.appearance.chosen')}</span></span
  >
{/snippet}

<div class="styles" role="radiogroup" aria-label={t('settings.appearance.style')} data-part="style-grid">
  <div class="tile" class:on={value === 'windows11'} data-part="style-tile">
    <button class="pick" role="radio" aria-checked={value === 'windows11'} data-part="style-tile-pick" onclick={() => onpick('windows11')}>
      {#if tokens}<MiniApp {tokens} />{/if}
      <span class="name" data-part="style-tile-name">{t('settings.appearance.windows11')}{#if value === 'windows11'}{@render check()}{/if}</span>
    </button>
  </div>
  {#each choices as choice (choice.id)}
    {@const setting: Style = `addon:${choice.id}`}
    {@const on = value === setting}
    <div class="tile" class:on class:off={!choice.contract_ok} data-part="style-tile">
      <button
        class="pick"
        role="radio"
        aria-checked={on}
        disabled={!choice.contract_ok}
        data-part="style-tile-pick"
        onclick={() => onpick(setting)}
      >
        {#if choice.preview}
          <img class="preview" src={choice.preview} alt="" data-part="style-tile-preview" />
        {:else}
          <span class="preview none" data-part="style-tile-preview"><Icon name="image" size={20} /></span>
        {/if}
        <span class="name" data-part="style-tile-name"
          >{choice.name}<span class="tag" data-part="style-tile-tag">{t('settings.appearance.addon')}</span>{#if on}{@render check()}{/if}</span
        >
        {#if !choice.contract_ok}<span class="needs" data-part="style-tile-needs-update">{t('settings.appearance.style_needs_update')}</span>{/if}
      </button>
    </div>
  {/each}
</div>

<style>
  @layer windows11 {
    .styles {
      display: grid;
      grid-template-columns: repeat(4, minmax(0, 1fr));
      gap: 12px;
    }

    .tile {
      padding: 8px;
      background: var(--card);
      border: 1px solid var(--card-line);
      border-radius: 6px;
    }

    .tile.on {
      border-color: var(--acc);
      box-shadow: inset 0 0 0 1px var(--acc);
    }

    .pick {
      width: 100%;
      display: flex;
      flex-direction: column;
      gap: 8px;
      padding: 0;
      border: 0;
      background: transparent;
      color: var(--tx);
      text-align: left;
      border-radius: var(--radius-ctl);
    }

    .pick:disabled {
      color: var(--dim);
    }

    .pick:focus-visible {
      outline: 2px solid var(--acc);
      outline-offset: 2px;
    }

    .preview {
      display: block;
      width: 100%;
      aspect-ratio: 16 / 10;
      object-fit: cover;
      border-radius: var(--radius-ctl);
      background: var(--sub);
    }

    .preview.none {
      display: grid;
      place-items: center;
      color: var(--dim);
    }

    .off .preview {
      opacity: 0.5;
    }

    .name {
      display: flex;
      align-items: center;
      gap: 6px;
      font-size: 13px;
      font-weight: 600;
    }

    .tag {
      font-size: 11px;
      font-weight: 400;
      color: var(--mut);
    }

    .needs {
      font-size: 12px;
      color: var(--mut);
    }

    .check {
      margin-left: auto;
      color: var(--acc);
      display: inline-flex;
    }
  }
</style>
