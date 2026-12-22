<script lang="ts">
  import Select from '../lib/Select.svelte'
  import { formatBytes } from '../lib/format'
  import { t, tn } from '../lib/i18n.svelte'
  import type { CleaningRules } from '../lib/types'
  import { withValue } from './cleaning'
  import CleaningAssistant from './CleaningAssistant.svelte'
  import Row from './Row.svelte'
  import Toggle from './Toggle.svelte'

  // Cleaning: the assistant, opened with what is chosen here (saved or not),
  // and what it looks for.
  let { rules = $bindable() }: { rules: CleaningRules } = $props()

  let open = $state(false)
  let button = $state<HTMLButtonElement>()
  let nothing = $derived(!rules.duplicates && !rules.poor && !rules.old_months && !rules.large_mb)

  let ages = $derived(
    withValue([0, 3, 6, 12, 24], rules.old_months).map((value) => ({
      value,
      label: value ? tn('settings.cleaning.months', value) : t('settings.cleaning.off'),
    })),
  )
  let sizes = $derived(
    withValue([0, 250, 500, 1000, 2000], rules.large_mb).map((value) => ({
      value,
      label: value ? t('settings.cleaning.large.value', { size: formatBytes(value * 1e6) }) : t('settings.cleaning.off'),
    })),
  )
</script>

<Row
  id="cleaning-launch"
  icon="trash"
  title={t('settings.cleaning.launch.title')}
  description={t('settings.cleaning.launch.description')}
>
  <button id="cleaning-launch" class="btn pri" data-part="settings-cleaning-open" bind:this={button} disabled={nothing} onclick={() => (open = true)}
    >{t('settings.cleaning.launch.button')}</button
  >
</Row>

<Row
  id="cleaning-duplicates"
  icon="copy"
  title={t('settings.cleaning.duplicates.title')}
  description={t('settings.cleaning.duplicates.description')}
>
  <Toggle id="cleaning-duplicates" bind:checked={rules.duplicates} />
</Row>

<Row id="cleaning-old" icon="timer" title={t('settings.cleaning.old.title')} description={t('settings.cleaning.old.description')}>
  <Select id="cleaning-old" class="choice" bind:value={rules.old_months} options={ages} describedby="cleaning-old-d cleaning-old-e" />
</Row>

<Row id="cleaning-poor" icon="image" title={t('settings.cleaning.poor.title')} description={t('settings.cleaning.poor.description')}>
  <Toggle id="cleaning-poor" bind:checked={rules.poor} />
</Row>

<Row id="cleaning-large" icon="gauge" title={t('settings.cleaning.large.title')} description={t('settings.cleaning.large.description')}>
  <Select id="cleaning-large" class="choice" bind:value={rules.large_mb} options={sizes} describedby="cleaning-large-d cleaning-large-e" />
</Row>

{#if open}
  <CleaningAssistant
    rules={$state.snapshot(rules)}
    onclose={() => {
      open = false
      button?.focus()
    }}
  />
{/if}

<style>
  @layer windows11 {
    :global(.sel.choice) {
      min-width: 160px;
    }
  }
</style>