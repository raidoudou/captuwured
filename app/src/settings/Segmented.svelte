<script lang="ts" generics="T extends string | number">
  // A segmented picker of mockup B: radio buttons (arrows move between the
  // choices), labelled by the title of its `Row` (same `id`).
  let {
    id,
    value = $bindable(),
    options,
    describedby,
  }: {
    id: string
    value: T
    options: readonly { value: T; label: string; disabled?: boolean }[]
    /// Default: `<id>-d <id>-e` (those of its `Row`).
    describedby?: string
  } = $props()
</script>

<div
  class="seg"
  role="radiogroup"
  {id}
  aria-labelledby="{id}-t"
  aria-describedby={describedby ?? `${id}-d ${id}-e`}
  data-part="segmented"
>
  {#each options as option (option.value)}
    <label class:on={value === option.value} data-part="segmented-option">
      <input class="visually-hidden" type="radio" name={id} value={option.value} disabled={option.disabled} bind:group={value} />{option.label}
    </label>
  {/each}
</div>

<style>
  @layer windows11 {
    .seg {
      display: flex;
      background: var(--sub);
      border: 1px solid var(--line);
      border-radius: 6px;
      padding: 2px;
    }

    label {
      padding: 4px 12px;
      border-radius: var(--radius-ctl);
      font-size: 13px;
      color: var(--mut);
      cursor: pointer;
      white-space: nowrap;
    }

    label:hover {
      color: var(--tx);
    }

    label.on {
      background: var(--card);
      color: var(--tx);
      box-shadow: var(--shadow);
      font-weight: 600;
    }

    label:has(input:disabled) {
      opacity: .45;
      cursor: default;
    }

    label:has(input:focus-visible) {
      outline: 2px solid var(--acc);
      outline-offset: 1px;
    }
  }
</style>
