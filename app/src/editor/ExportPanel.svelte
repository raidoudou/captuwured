<script lang="ts">
  import { onMount } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import Select from '../lib/Select.svelte'
  import type { Container, EditorView, EditState, ExportPlan, Preset, PresetFile, Quality } from '../lib/types'
  import { formatTag } from './edit'
  import { CONTAINERS, describeCopy, extension, fastGap, fastRefusal, refusal } from './exporting'
  import PresetForm from './PresetForm.svelte'

  // « Exporter… » (spec, Export): the format (from the bar), the file (MP4,
  // MKV, WebM, GIF, the sound alone), the preset of that format, Rapide |
  // Précis, the name of the copy (the one of the plan
  // until it is typed over), what the copy will be, and in fast mode how
  // much more it keeps than the cuts asked. Everything shown comes from the
  // plan of the core for the edit as it is (`plan`, `null` while it is
  // computed again). Not modal: the timeline behind shows the cuts of the
  // fast mode.
  let {
    view,
    presets: all,
    edit,
    plan,
    planError,
    busy,
    onquality,
    oncontainer,
    onpreset,
    onimport,
    onsave,
    ondelete,
    onexport,
    onclose,
  }: {
    view: EditorView
    /// Every preset: the built-in ones, then the user's own.
    presets: Preset[]
    edit: EditState
    plan: ExportPlan | null
    planError: string | null
    /// An export runs (one at a time, for the whole app).
    busy: boolean
    onquality: (quality: Quality) => void
    oncontainer: (container: Container) => void
    onpreset: (name: string) => void
    /// « Importer… » a preset file; rejects with the reason.
    onimport: () => Promise<void>
    /// « Save as a preset… », and the deletion of one of the user's; both
    /// reject with the reason.
    onsave: (file: PresetFile) => Promise<void>
    ondelete: (name: string) => Promise<void>
    /// Starts the export; `replace`: it takes the place of the original.
    /// Rejects with the reason.
    onexport: (name: string, replace: boolean) => Promise<void>
    onclose: () => void
  } = $props()

  let qualities: { value: Quality; label: string }[] = $derived([
    { value: 'fast', label: t('editor.export.quality.fast') },
    { value: 'precise', label: t('editor.export.quality.precise') },
  ])

  let panel: HTMLElement
  let name = $state('')
  /// The name was typed: the plan no longer gives it.
  let typed = $state(false)
  /// « Replace the original »: off each time the panel opens.
  let replace = $state(false)
  let starting = $state(false)
  let failure = $state<string | null>(null)
  let importing = $state(false)
  let importFailure = $state<string | null>(null)
  /// The form of a new preset is open; the preset whose deletion is asked.
  let saving = $state(false)
  let confirming = $state<string | null>(null)
  let deleting = $state(false)

  let presets = $derived(all.filter((p) => p.format === edit.format.kind))
  let preset = $derived(presets.find((p) => p.name === edit.preset) ?? presets[0])
  let quality = $derived<Quality>(plan ? plan.quality : edit.quality)
  let gap = $derived(plan ? fastGap(plan, edit) : [])
  let refused = $derived(plan && !plan.fast_allowed ? fastRefusal(edit, preset, view.codec) : null)
  /// Only an MP4 takes the place of a clip, with its name.
  let replaceable = $derived(edit.container === 'mp4')
  let replacing = $derived(replace && replaceable)
  let original = $derived(view.item.name.replace(/\.[^.]*$/, ''))
  let blank = $derived(!replacing && name.trim() === '')

  $effect(() => {
    const stem = plan?.file_stem
    if (stem && !typed) name = stem
  })

  async function start(): Promise<void> {
    if (!plan || busy || blank || starting) return
    starting = true
    failure = null
    try {
      await onexport(replacing ? original : name.trim(), replacing)
    } catch (e) {
      failure = refusal(t('editor.export.error.start'), e)
    } finally {
      starting = false
    }
  }

  async function importPreset(): Promise<void> {
    if (importing) return
    importing = true
    importFailure = null
    try {
      await onimport()
    } catch (e) {
      // Already a whole sentence of the app, with its reason.
      importFailure = String(e)
    } finally {
      importing = false
    }
  }

  async function deletePreset(name: string): Promise<void> {
    if (deleting) return
    deleting = true
    importFailure = null
    try {
      await ondelete(name)
    } catch (e) {
      importFailure = String(e)
    } finally {
      deleting = false
      confirming = null
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      event.preventDefault()
      event.stopPropagation()
      if (saving) saving = false
      else if (confirming) confirming = null
      else onclose()
    }
  }

  onMount(() => {
    panel.querySelector<HTMLElement>('input:not(:disabled), select, button:not(.x)')?.focus()
  })
</script>

<!-- Not modal (`open`, not `showModal`): the timeline stays visible and usable. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog class="panel" data-part="export-panel" open bind:this={panel} aria-labelledby="export-t" onkeydown={onKey}>
  <header data-part="export-panel-header">
    <h2 id="export-t" class="display" data-part="export-panel-title">{t('editor.export.title')}</h2>
    <button class="btn ghost x" data-part="export-panel-close" aria-label={t('editor.export.close')} onclick={onclose}><Icon name="x" size={14} /></button>
  </header>

  <dl data-part="export-fields">
    <dt>{t('editor.export.format')}</dt>
    <dd>{formatTag(edit.format, view.width, view.height)}</dd>

    <dt><label for="export-container">{t('editor.export.file')}</label></dt>
    <dd>
      <Select
        id="export-container"
        value={edit.container}
        options={CONTAINERS}
        onchange={oncontainer}
      />
    </dd>

    <dt><label for="export-preset">{t('editor.export.preset')}</label></dt>
    <dd>
      <div class="preset">
        {#if presets.length > 1}
          <Select
            id="export-preset"
            value={preset?.name}
            options={presets.map((p) => ({ value: p.name as string | undefined, label: p.name }))}
            onchange={(name) => name && onpreset(name)}
          />
        {:else}
          <span id="export-preset" class="one">{preset?.name ?? '—'}</span>
        {/if}
        <button
          class="btn sm"
          disabled={importing}
          title={t('editor.export.import_hint')}
          onclick={() => void importPreset()}
        >
          {importing ? t('editor.export.importing') : t('editor.export.import')}
        </button>
        {#if preset?.own}
          {@const own = preset.name}
          <button
            class="btn sm"
            data-part="preset-delete"
            aria-label={t('editor.look.delete', { name: own })}
            title={t('editor.look.delete', { name: own })}
            onclick={() => (confirming = own)}><Icon name="trash" size={12} /></button
          >
        {/if}
      </div>
      {#if confirming && confirming === preset?.name}
        {@const own = confirming}
        <div class="confirm" data-part="preset-delete-confirm" role="group" aria-labelledby="preset-del-t">
          <p id="preset-del-t">{t('editor.export.preset.delete_ask', { name: own })}</p>
          <button class="btn sm danger" disabled={deleting} onclick={() => void deletePreset(own)}>{t('editor.export.preset.delete')}</button>
          <button class="btn sm" onclick={() => (confirming = null)}>{t('editor.look.delete_keep')}</button>
        </div>
      {/if}
      {#if saving && preset}
        <PresetForm from={preset} {onsave} onclose={() => (saving = false)} />
      {:else if preset}
        <button class="btn sm new" data-part="preset-new" onclick={() => (saving = true)}>{t('editor.export.preset.new')}</button>
      {/if}
      {#if preset?.max_size_mb}
        <p class="note" data-part="export-max-size">{t('editor.export.max_size', { max: preset.max_size_mb })}</p>
      {/if}
      {#if importFailure}
        <p class="error" role="alert">{importFailure}</p>
      {/if}
    </dd>

    <dt id="quality-t">{t('editor.export.quality')}</dt>
    <dd>
      <div class="seg" data-part="quality-picker" role="radiogroup" aria-labelledby="quality-t">
        {#each qualities as option (option.value)}
          {@const off = option.value === 'fast' && !!refused}
          <label data-part="quality-option" class:on={quality === option.value} class:off title={off ? (refused ?? '') : undefined}>
            <input
              class="visually-hidden"
              type="radio"
              name="quality"
              value={option.value}
              checked={quality === option.value}
              disabled={off}
              onchange={() => onquality(option.value)}
            />{option.label}
          </label>
        {/each}
      </div>
      <p class="note">
        {#if refused}
          {refused}
        {:else if quality === 'fast'}
          {t('editor.export.quality.fast_note')}
        {:else}
          {t('editor.export.quality.precise_note')}
        {/if}
      </p>
    </dd>

    <dt><label for="export-replace">{t('editor.export.replace')}</label></dt>
    <dd>
      <input
        id="export-replace"
        type="checkbox"
        role="switch"
        class="tg"
        data-part="toggle"
        disabled={!replaceable}
        bind:checked={() => replacing, (on) => (replace = on)}
        aria-describedby="export-replace-d"
      />
      <p class="note" id="export-replace-d">
        {#if !replaceable}{t('editor.export.replace_mp4')}{:else if replacing}{t('editor.export.replace_note')}{:else}{t('editor.export.replace_off')}{/if}
      </p>
    </dd>

    <dt><label for="export-name">{t('editor.export.name')}</label></dt>
    <dd>
      <div class="name">
        <input
          id="export-name"
          class="fld"
          type="text"
          spellcheck="false"
          disabled={replacing}
          bind:value={() => (replacing ? original : name), (text) => (name = text)}
          oninput={() => (typed = true)}
          onkeydown={(e) => e.key === 'Enter' && void start()}
          aria-invalid={blank && !!plan}
          aria-describedby="export-where"
        />
        <span class="ext">.{extension(plan?.container ?? edit.container)}</span>
      </div>
      <p class="note" id="export-where">
        {#if blank && plan}{t('editor.export.name_missing')}{:else}{t('editor.export.where', { folder: view.item.game })}{/if}
      </p>
    </dd>

    <dt>{t('editor.export.copy')}</dt>
    <dd>
      {#if plan}
        {describeCopy(plan, view.fps)}
      {:else if !planError}
        <span class="muted">{t('editor.export.computing')}</span>
      {:else}
        —
      {/if}
    </dd>

    {#if gap.length > 0}
      <dt>{t('editor.export.gap')}</dt>
      <dd>
        {#each gap as line (line)}<span class="gap">{line}</span>{/each}
      </dd>
    {/if}
  </dl>

  {#if plan && plan.warnings.length > 0}
    <ul class="warn" data-part="export-warnings">
      {#each plan.warnings as warning (warning)}<li><Icon name="warn" size={14} />{warning}</li>{/each}
    </ul>
  {/if}
  {#if planError}
    <p class="error" role="alert">{refusal(t('editor.export.error.plan'), planError)}</p>
  {/if}
  {#if failure}
    <p class="error" role="alert">{failure}</p>
  {/if}
  {#if busy}
    <p class="note">{t('editor.export.busy')}</p>
  {/if}

  <button class="btn pri go" data-part="export-start" disabled={!plan || busy || blank || starting} onclick={start}>
    {starting ? t('editor.export.starting') : replacing ? t('editor.export.replace_go') : t('editor.export.title')}
  </button>
</dialog>

<style>
  @layer windows11 {
    .panel {
      position: static;
      margin: 0;
      width: 440px;
      padding: 14px 16px 16px;
      background: var(--menu);
      color: var(--tx);
      border: 1px solid var(--line);
      border-radius: var(--radius-card);
      box-shadow: var(--shadow-menu);
      display: flex;
      flex-direction: column;
      gap: 10px;
      font-size: 13px;
    }

    .panel:focus {
      outline: none;
    }

    header {
      display: flex;
      align-items: center;
      justify-content: space-between;
    }

    h2 {
      margin: 0;
      font-size: 16px;
    }

    .x {
      height: 26px;
      padding: 0 6px;
      color: var(--mut);
    }

    dl {
      margin: 0;
      display: grid;
      grid-template-columns: 82px 1fr;
      gap: 10px 10px;
      align-items: baseline;
    }

    dt {
      color: var(--mut);
      font-size: 12.5px;
    }

    dd {
      margin: 0;
      min-width: 0;
    }

    .note {
      margin: 4px 0 0;
      font-size: 12px;
      color: var(--dim);
    }

    .seg {
      display: inline-flex;
      background: var(--sub);
      border: 1px solid var(--line);
      border-radius: 6px;
      padding: 2px;
    }

    .seg label {
      padding: 3px 14px;
      border-radius: var(--radius-ctl);
      font-size: 12.5px;
      color: var(--mut);
      cursor: pointer;
    }

    .seg label:hover,
    .seg label:has(input:focus-visible) {
      color: var(--tx);
    }

    .seg label.on {
      background: var(--card);
      color: var(--tx);
      box-shadow: var(--shadow);
      font-weight: 600;
    }

    .seg label.off {
      opacity: 0.45;
      cursor: default;
    }

    .seg label.off:hover {
      color: var(--mut);
    }

    .seg label:has(input:focus-visible) {
      outline: 2px solid var(--acc);
      outline-offset: 1px;
    }

    .preset {
      display: flex;
      align-items: center;
      gap: 6px;
    }

    .preset :global(.sel),
    .preset .one {
      flex: 1;
      min-width: 0;
    }

    .preset + .error {
      margin-top: 4px;
    }

    .new {
      margin-top: 6px;
    }

    .confirm {
      display: flex;
      flex-wrap: wrap;
      gap: 6px;
      margin-top: 6px;
    }

    .confirm p {
      flex-basis: 100%;
      margin: 0;
      font-size: 12.5px;
    }

    .name {
      display: flex;
      align-items: center;
      gap: 6px;
    }

    .name .fld {
      flex: 1;
      min-width: 0;
    }

    .ext {
      color: var(--mut);
    }

    .gap {
      display: block;
    }

    .muted {
      color: var(--mut);
    }

    .warn {
      margin: 0;
      padding: 0;
      list-style: none;
      font-size: 12.5px;
      color: var(--mut);
    }

    .warn li {
      display: flex;
      gap: 8px;
      align-items: flex-start;
    }

    .warn :global(.ic) {
      margin-top: 2px;
    }

    .error {
      margin: 0;
      font-size: 12.5px;
      color: var(--danger);
      word-break: break-word;
    }

    .go {
      justify-content: center;
      margin-top: 2px;
    }
  }
</style>
