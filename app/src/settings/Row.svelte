<script lang="ts">
  import type { Snippet } from 'svelte'

  import Icon, { type IconName } from '../lib/Icon.svelte'

  // A setting, as a card of the Windows 11 Settings: the icon, the title
  // (14 px), the description (12 px) and the control on the right. The control has the
  // id `id`; it is described by `<id>-d` (description) and `<id>-e` (error),
  // and a group of controls is labelled by `<id>-t`.
  let {
    id,
    icon,
    title,
    description = '',
    error = null,
    children,
    below,
  }: {
    id: string
    /// At the start of the card, as in Windows 11.
    icon?: IconName
    title: string
    description?: string
    error?: string | null
    children: Snippet
    /// Under the line, the whole width (a choice that goes with it).
    below?: Snippet
  } = $props()
</script>

<div class="row" class:invalid={!!error} class:with-icon={!!icon} data-part="setting-row">
  {#if icon}<span class="lead" data-part="setting-icon"><Icon name={icon} /></span>{/if}
  <div class="text" data-part="setting-text">
    <label class="title" id="{id}-t" for={id} data-part="setting-title">{title}</label>
    {#if description}<div class="desc" id="{id}-d" data-part="setting-description">{description}</div>{/if}
    <div class="error" id="{id}-e" aria-live="polite" data-part="setting-error">
      {#if error}<Icon name="warn" size={13} />{error}{/if}
    </div>
  </div>
  <div class="control" data-part="setting-control">{@render children()}</div>
  {#if below}<div class="below" data-part="setting-below">{@render below()}</div>{/if}
</div>

<style>
  @layer windows11 {
    .row {
      display: grid;
      grid-template-columns: 1fr auto;
      gap: 4px 16px;
      align-items: center;
      min-height: 68px;
      padding: 12px 16px;
      background: var(--card);
      border: 1px solid var(--card-line);
      border-radius: var(--radius-ctl);
      margin-bottom: 4px;
    }

    .row.with-icon {
      grid-template-columns: auto 1fr auto;
      column-gap: 16px;
    }

    .lead {
      display: flex;
      padding-right: 4px;
    }

    .with-icon .below {
      grid-column: 2 / -1;
    }

    .row.invalid {
      border-color: var(--danger);
    }

    .title {
      font-size: 14px;
    }

    .desc {
      color: var(--mut);
      font-size: 12px;
    }

    .error {
      display: flex;
      align-items: center;
      gap: 6px;
      color: var(--danger);
      font-size: 12.5px;
    }

    .control {
      display: flex;
      align-items: center;
      gap: 10px;
      justify-content: flex-end;
    }

    .below {
      grid-column: 1 / -1;
    }
  }
</style>
