<script lang="ts">
  import { onMount, untrack } from 'svelte'

  import { t } from '../lib/i18n.svelte'
  import Select from '../lib/Select.svelte'
  import type { Preset, PresetCodec, PresetFile } from '../lib/types'
  import { presetFile, type PresetLimit } from './presetFile'

  // « New preset… » of the export panel: a preset file made from the one
  // shown (`from`), which gives what is not asked here (size of a vertical
  // copy, longest duration). The core checks the values and gives the
  // reason of a refusal.
  let {
    from,
    onsave,
    onclose,
  }: {
    from: Preset
    /// Rejects with the reason.
    onsave: (file: PresetFile) => Promise<void>
    onclose: () => void
  } = $props()

  // The form keeps what it was opened with.
  const base = untrack(() => from)
  let name = $state('')
  let codec = $state<PresetCodec>(base.codec)
  let limit = $state<PresetLimit>(base.max_size_mb ? 'size' : base.video_bitrate_bps ? 'bitrate' : 'none')
  let size = $state<number | null>(base.max_size_mb ?? 50)
  let bitrate = $state<number | null>(base.video_bitrate_bps ? Math.round(base.video_bitrate_bps / 1e6) : 12)
  let audio = $state<'mix' | 'all'>(base.audio === 'all_tracks' ? 'all' : 'mix')
  let busy = $state(false)
  let failure = $state<string | null>(null)
  let field: HTMLInputElement

  let codecs: { value: PresetCodec; label: string }[] = $derived([
    { value: 'same', label: t('editor.export.preset.codec.same') },
    { value: 'h264', label: 'H.264' },
    { value: 'hevc', label: 'HEVC' },
  ])
  let limits: { value: PresetLimit; label: string }[] = $derived([
    { value: 'none', label: t('editor.export.preset.limit.none') },
    { value: 'size', label: t('editor.export.preset.limit.size') },
    { value: 'bitrate', label: t('editor.export.preset.limit.bitrate') },
  ])
  let audios: { value: 'mix' | 'all'; label: string }[] = $derived([
    { value: 'all', label: t('editor.export.preset.audio.all') },
    { value: 'mix', label: t('editor.export.preset.audio.mix') },
  ])
  let file = $derived(presetFile(base, { name, codec, limit, size, bitrate, audio }))

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault()
    if (!file || busy) return
    busy = true
    failure = null
    try {
      await onsave(file)
      onclose()
    } catch (e) {
      failure = String(e)
    } finally {
      busy = false
    }
  }

  onMount(() => field.focus())
</script>

<form class="form" data-part="preset-form" novalidate onsubmit={save}>
  <label for="preset-name">{t('editor.export.preset.name')}</label>
  <input id="preset-name" class="fld" type="text" maxlength="64" autocomplete="off" spellcheck="false" bind:this={field} bind:value={name} />

  <label for="preset-codec">{t('editor.export.preset.codec')}</label>
  <Select id="preset-codec" bind:value={codec} options={codecs} />

  <label for="preset-limit">{t('editor.export.preset.limit')}</label>
  <Select id="preset-limit" bind:value={limit} options={limits} />

  {#if limit === 'size'}
    <label for="preset-size">{t('editor.export.preset.size')}</label>
    <input id="preset-size" class="fld" type="number" min="1" step="1" bind:value={size} />
  {:else if limit === 'bitrate'}
    <label for="preset-bitrate">{t('editor.export.preset.bitrate')}</label>
    <input id="preset-bitrate" class="fld" type="number" min="1" step="1" bind:value={bitrate} />
  {/if}

  {#if base.format === 'original'}
    <label for="preset-audio">{t('editor.export.preset.audio')}</label>
    <Select id="preset-audio" bind:value={audio} options={audios} />
  {/if}

  {#if failure}<p class="error" role="alert">{failure}</p>{/if}
  <div class="row">
    <button class="btn sm pri" type="submit" disabled={!file || busy}>{t('editor.export.preset.save')}</button>
    <button class="btn sm" type="button" onclick={onclose}>{t('common.cancel')}</button>
  </div>
</form>

<style>
  @layer windows11 {
    .form {
      display: grid;
      grid-template-columns: auto 1fr;
      gap: 6px 10px;
      align-items: center;
      margin-top: 8px;
      padding: 10px;
      border: 1px solid var(--line);
      border-radius: var(--radius-card);
      background: var(--sub);
    }

    label {
      font-size: 12.5px;
      color: var(--mut);
    }

    .fld {
      min-width: 0;
      width: 100%;
    }

    .row,
    .error {
      grid-column: 1 / -1;
    }

    .row {
      display: flex;
      gap: 6px;
      margin-top: 2px;
    }

    .error {
      margin: 0;
      font-size: 12.5px;
      color: var(--danger);
      word-break: break-word;
    }
  }
</style>
