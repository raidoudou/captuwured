<script lang="ts">
  import type { Snippet } from 'svelte'

  import Icon from '../lib/Icon.svelte'

  // A setting (mockup B): a card line with the title (14 px), the
  // description (12 px) and the control on the right. The control has the
  // id `id`; it is described by `<id>-d` (description) and `<id>-e` (error),
  // and a group of controls is labelled by `<id>-t`.
  let {
    id,
    title,
    description = '',
    error = null,
    children,
    below,
  }: {
    id: string
    title: string
    description?: string
    error?: string | null
    children: Snippet
    /// Under the line, the whole width (a choice that goes with it).
    below?: Snippet
  } = $props()
</script>

<div class="row" class:invalid={!!error}>
  <div class="text">
    <label class="title" id="{id}-t" for={id}>{title}</label>
    {#if description}<div class="desc" id="{id}-d">{description}</div>{/if}
    <div class="error" id="{id}-e" aria-live="polite">
      {#if error}<Icon name="warn" size={13} />{error}{/if}
    </div>
  </div>
  <div class="control">{@render children()}</div>
  {#if below}<div class="below">{@render below()}</div>{/if}
</div>

<style>
  .row {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 4px 20px;
    align-items: center;
    min-height: 66px;
    padding: 12px 18px;
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 6px;
    margin-bottom: 3px;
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
</style>
