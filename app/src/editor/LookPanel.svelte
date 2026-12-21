<script lang="ts">
  import { tick } from 'svelte'

  import { errorText } from '../lib/api'
  import Icon from '../lib/Icon.svelte'
  import { formatNumber, t } from '../lib/i18n.svelte'
  import type { LookLeftOut, LookValues, LookView } from '../lib/types'
  import { SLIDERS, moveSlider, pickLook, type SliderMeta } from './look'

  // The look panel, on the side of the image as in Photos of Windows 11: the
  // looks first (the built-in ones, then the user's), then the eight
  // sliders, each with its value and a reset. While a slider moves only the
  // preview follows (`onlive`); the change is given when it is let go
  // (`onchange`), the steps of an arrow key merged. « Enregistrer comme
  // look… » asks a name; its refusals are written under the field.
  // Shared with the screenshot editor.
  let {
    values,
    lookName,
    looks,
    onchange,
    onlive,
    onsave,
    onimport,
    ondelete,
    leftOut = [],
    ondeletefile,
  }: {
    values: LookValues
    lookName: string | null
    looks: LookView[]
    /// `merge`: the steps of an arrow key on one slider make one change.
    onchange: (values: LookValues, lookName: string | null, merge?: string) => void
    /// The values shown while a slider moves; `null` once let go.
    onlive?: (values: LookValues | null) => void
    /// Rejects with the reason (name empty, taken…).
    onsave: (name: string) => Promise<void>
    onimport: () => Promise<void>
    ondelete: (name: string) => Promise<void>
    /// The files of the looks folder that are no look, with the reason.
    leftOut?: LookLeftOut[]
    /// Deletes one of them, by its file name (to the Recycle Bin).
    ondeletefile?: (file: string) => Promise<void>
  } = $props()

  /// The value of a slider being moved.
  let sliding = $state<{ key: keyof LookValues; value: number } | null>(null)
  /// The last slider moved by the keyboard (its `change` comes at each step).
  let keyed: keyof LookValues | null = null
  /// The user look whose deletion is being asked.
  let confirming = $state<string | null>(null)
  let naming = $state(false)
  let name = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)
  let field = $state<HTMLInputElement>()

  let builtins = $derived(looks.filter((l) => l.builtin))
  let own = $derived(looks.filter((l) => !l.builtin))
  let chosen = $derived(looks.find((l) => l.name === lookName) ?? null)
  /// The label of both steps of the deletion (to the recycle bin).
  const dropLabel = (look: LookView) => t('editor.look.delete', { name: look.label })

  const signed = (n: number, options?: Intl.NumberFormatOptions) =>
    formatNumber(n, { signDisplay: 'exceptZero', ...options })

  /// `+0.5 EV`, `6 500 K`, `+15 %` as the language writes them.
  function valueText(meta: SliderMeta, value: number): string {
    switch (meta.key) {
      case 'exposure':
        return t('editor.look.ev', { value: signed(value, { maximumFractionDigits: 2 }) })
      case 'temperature':
        return t('editor.look.kelvin', { value: formatNumber(value) })
      case 'contrast':
      case 'saturation':
      case 'vibrance':
        return signed(value, { style: 'percent' })
      default:
        return formatNumber(value, { style: 'percent' })
    }
  }

  function valueOf(key: keyof LookValues): number {
    return sliding?.key === key ? sliding.value : values[key]
  }

  /// Where the thumb is, in % of the track (for the filled part).
  const fill = (meta: SliderMeta, value: number) => ((value - meta.min) / (meta.max - meta.min)) * 100
  /// Sliders around 0 fill from their neutral value, as a balance.
  const from = (meta: SliderMeta) => (meta.min < meta.neutral ? fill(meta, meta.neutral) : 0)

  function slide(key: keyof LookValues, value: number): void {
    sliding = { key, value }
    onlive?.(moveSlider(values, lookName, key, value, looks).values)
  }

  function letGo(key: keyof LookValues, value: number): void {
    sliding = null
    onlive?.(null)
    const next = moveSlider(values, lookName, key, value, looks)
    onchange(next.values, next.name, keyed === key ? `look-${key}` : undefined)
  }

  function reset(meta: SliderMeta): void {
    const next = moveSlider(values, lookName, meta.key, meta.neutral, looks)
    onchange(next.values, next.name)
  }

  function choose(look: LookView): void {
    const next = pickLook(look)
    onchange(next.values, next.name)
  }

  async function run(action: () => Promise<void>): Promise<boolean> {
    busy = true
    error = null
    try {
      await action()
      return true
    } catch (e) {
      error = errorText(e)
      return false
    } finally {
      busy = false
    }
  }

  async function openNaming(): Promise<void> {
    naming = true
    name = ''
    error = null
    await tick()
    field?.focus()
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault()
    if (await run(() => onsave(name.trim()))) {
      naming = false
      name = ''
    }
  }
</script>

<aside class="panel" data-part="look-panel" aria-labelledby="look-t">
  <h2 id="look-t" class="lbl" data-part="look-panel-title">{t('editor.look.title')}</h2>

  <div class="chips" data-part="look-chips" role="group" aria-label={t('editor.look.looks')}>
    {#each [...builtins, ...own] as look (look.name)}
      <button class="chip" data-part="look-chip" class:on={look.name === lookName} aria-pressed={look.name === lookName} onclick={() => choose(look)}>
        {look.label}
      </button>
    {/each}
  </div>
  <div class="row">
    <button class="btn sm" disabled={busy} onclick={() => void run(onimport)}>
      <Icon name="import" size={14} />{t('editor.look.import')}
    </button>
    {#if chosen && !chosen.builtin && confirming !== chosen.name}
      {@const look = chosen}
      <button class="btn sm" disabled={busy} onclick={() => (confirming = look.name)}>
        <Icon name="trash" size={14} />{dropLabel(look)}
      </button>
    {/if}
  </div>
  {#if chosen && !chosen.builtin && confirming === chosen.name}
    {@const look = chosen}
    <div class="confirm" data-part="look-delete-confirm" role="group" aria-labelledby="look-del-t">
      <p id="look-del-t">{t('editor.look.delete_ask', { name: look.label })}</p>
      <div class="row">
        <button
          class="btn sm danger"
          disabled={busy}
          onclick={() => void run(() => ondelete(look.name)).then(() => (confirming = null))}
        >
          {dropLabel(look)}
        </button>
        <button class="btn sm" onclick={() => (confirming = null)}>{t('editor.look.delete_keep')}</button>
      </div>
    </div>
  {/if}
  {#if leftOut.length > 0}
    <div class="left-out" data-part="look-left-out" role="group" aria-labelledby="look-out-t">
      <h3 id="look-out-t" class="lbl">{t('editor.look.left_out')}</h3>
      <ul>
        {#each leftOut as left (left.file)}
          {@const drop = t('editor.look.left_out.delete', { file: left.file })}
          <li data-part="look-left-out-file">
            <span class="file">{left.file}</span>
            {#if ondeletefile}
              <button class="reset" disabled={busy} aria-label={drop} title={drop} onclick={() => void run(() => ondeletefile(left.file))}>
                <Icon name="trash" size={12} />
              </button>
            {/if}
            <span class="why">{left.reason}</span>
          </li>
        {/each}
      </ul>
    </div>
  {/if}

  <div class="sliders" data-part="look-sliders">
    {#each SLIDERS as meta (meta.key)}
      {@const value = valueOf(meta.key)}
      {@const label = t(`editor.look.slider.${meta.key}`)}
      <div class="slider" data-part="look-slider">
        <label class="name" data-part="look-slider-name" for="look-{meta.key}">{label}</label>
        <span class="val" data-part="look-slider-value">{valueText(meta, value)}</span>
        <button
          class="reset"
          data-part="look-slider-reset"
          disabled={value === meta.neutral}
          aria-label={t('editor.look.reset', { name: label })}
          title={t('editor.look.reset', { name: label })}
          onclick={() => reset(meta)}
        >
          <Icon name="undo" size={12} />
        </button>
        <input
          id="look-{meta.key}"
          class="range"
          data-part="look-slider-range"
          type="range"
          min={meta.min}
          max={meta.max}
          step={meta.step}
          {value}
          style:--a="{Math.min(from(meta), fill(meta, value))}%"
          style:--b="{Math.max(from(meta), fill(meta, value))}%"
          aria-valuetext={valueText(meta, value)}
          onkeydown={() => (keyed = meta.key)}
          onpointerdown={() => (keyed = null)}
          oninput={(e) => slide(meta.key, Number(e.currentTarget.value))}
          onchange={(e) => letGo(meta.key, Number(e.currentTarget.value))}
        />
      </div>
    {/each}
  </div>

  {#if naming}
    <form class="save" data-part="look-save" onsubmit={save}>
      <label class="name" for="look-name">{t('editor.look.save_name')}</label>
      <input
        id="look-name"
        class="fld"
        bind:this={field}
        bind:value={name}
        maxlength="64"
        autocomplete="off"
        aria-invalid={error !== null}
        aria-describedby={error ? 'look-error' : undefined}
      />
      <div class="row">
        <button class="btn sm pri" type="submit" disabled={busy || name.trim() === ''}>{t('editor.look.save_ok')}</button>
        <button
          class="btn sm"
          type="button"
          onclick={() => {
            naming = false
            error = null
          }}>{t('common.cancel')}</button
        >
      </div>
    </form>
  {:else}
    <button class="btn sm save-open" onclick={() => void openNaming()}>{t('editor.look.save')}</button>
  {/if}
  {#if error}<p class="error" id="look-error" role="alert">{error}</p>{/if}
</aside>

<style>
  /* The panel scrolls when taller than the image. */
  @layer base {
    .panel {
      overflow-y: auto !important;
    }
  }

  @layer windows11 {
    .panel {
      width: 280px;
      flex: none;
      display: flex;
      flex-direction: column;
      gap: 10px;
      padding: 12px 14px;
      border-radius: 7px;
      background: var(--card);
      border: 1px solid var(--card-line);
      min-height: 0;
    }

    .lbl {
      margin: 0;
      font-size: 11.5px;
      font-weight: 600;
      letter-spacing: 0.01em;
      color: var(--dim);
      text-transform: uppercase;
    }

    .chips {
      display: flex;
      flex-wrap: wrap;
      gap: 6px;
    }

    .chip {
      height: 28px;
      padding: 0 12px;
      border-radius: 14px;
      background: var(--sub);
      border: 1px solid var(--line);
      font-size: 12.5px;
      white-space: nowrap;
    }

    .chip:hover {
      background: var(--hover);
    }

    .chip.on {
      background: var(--acc);
      border-color: transparent;
      color: var(--on-acc);
      font-weight: 600;
    }

    .row {
      display: flex;
      flex-wrap: wrap;
      gap: 6px;
    }

    .btn.sm {
      height: 28px;
      padding: 0 10px;
      gap: 6px;
      font-size: 12.5px;
    }

    .save-open {
      align-self: flex-start;
    }

    .sliders {
      display: flex;
      flex-direction: column;
      gap: 6px;
      padding-top: 4px;
      border-top: 1px solid var(--line);
    }

    .slider {
      display: grid;
      grid-template-columns: 1fr auto 22px;
      align-items: center;
      gap: 0 6px;
      padding-top: 4px;
    }

    .name {
      font-size: 12.5px;
    }

    .val {
      font-size: 11.5px;
      color: var(--mut);
      white-space: nowrap;
    }

    .reset {
      width: 22px;
      height: 22px;
      border-radius: var(--radius-ctl);
      display: grid;
      place-items: center;
      color: var(--mut);
    }

    .reset:hover:not(:disabled) {
      background: var(--hover);
      color: var(--tx);
    }

    .reset:disabled {
      opacity: 0.35;
      cursor: default;
    }

    .range {
      grid-column: 1 / -1;
      appearance: none;
      width: 100%;
      height: 16px;
      margin: 0;
      background: transparent;
      cursor: pointer;
    }

    .range::-webkit-slider-runnable-track {
      height: 4px;
      border-radius: 2px;
      background: linear-gradient(
        to right,
        var(--line-strong) var(--a),
        var(--acc) var(--a) var(--b),
        var(--line-strong) var(--b)
      );
    }

    .range::-webkit-slider-thumb {
      appearance: none;
      width: 16px;
      height: 16px;
      margin-top: -6px;
      border-radius: 50%;
      background: var(--acc);
      border: 4px solid var(--card);
      box-shadow: 0 0 0 1px var(--line-strong);
    }

    .range:focus-visible {
      outline-offset: 2px;
    }

    .left-out ul {
      margin: 4px 0 0;
      padding: 0;
      list-style: none;
      display: flex;
      flex-direction: column;
      gap: 4px;
    }

    .left-out li {
      display: grid;
      grid-template-columns: 1fr 22px;
      align-items: center;
      gap: 0 6px;
      font-size: 12.5px;
    }

    .left-out .file {
      overflow-wrap: anywhere;
    }

    .left-out .why {
      grid-column: 1 / -1;
      font-size: 11.5px;
      color: var(--mut);
      overflow-wrap: anywhere;
    }

    .confirm p {
      margin: 0 0 6px;
      font-size: 12.5px;
    }

    .save {
      display: flex;
      flex-direction: column;
      gap: 6px;
    }

    .save .fld {
      height: 30px;
      font-size: 13px;
    }

    .error {
      margin: 0;
      font-size: 12px;
      color: var(--danger);
    }
  }
</style>
