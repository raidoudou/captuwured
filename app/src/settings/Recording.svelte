<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import { formatBufferLength, formatBytes } from '../lib/format'
  import { t } from '../lib/i18n.svelte'
  import { FPS_CHOICES, RESOLUTIONS, estimateWarning, trackTitle, type SettingsForm } from '../lib/settingsForm'
  import type { Codec } from '../lib/types'
  import Select from '../lib/Select.svelte'
  import Row from './Row.svelte'
  import Segmented from './Segmented.svelte'
  import Toggle from './Toggle.svelte'

  // Enregistrement: the default profile `[profile]`, inherited by every game.
  let {
    form = $bindable(),
    saved,
    errors,
    estimate,
  }: {
    form: SettingsForm
    /// The form as saved: a value of the file the choices do not have (fps,
    /// AV1) stays offered.
    saved: SettingsForm
    errors: Record<string, string>
    /// Bytes of memory of the buffer with these settings; `null` unknown.
    estimate: number | null
  } = $props()

  let fpsOptions = $derived(
    [...new Set([...FPS_CHOICES, saved.fps])].sort((a, b) => a - b).map((fps) => ({ value: fps, label: String(fps) })),
  )
  /// AV1 is never offered; shown only when the file has it already.
  let codecs = $derived<{ value: Codec; label: string }[]>([
    { value: 'hevc', label: 'HEVC' },
    { value: 'h264', label: 'H.264' },
    ...(saved.codec === 'av1' ? [{ value: 'av1' as const, label: 'AV1' }] : []),
  ])
  let warning = $derived(estimate === null ? null : estimateWarning(estimate))
  let estimateText = $derived(
    estimate === null
      ? t('settings.recording.buffer.in_memory')
      : t('settings.recording.buffer.estimate', { size: formatBytes(estimate) }),
  )
  let factors = [2, 3, 4].map((f) => ({ value: f, label: `×${f}` }))
</script>

<Row
  id="auto-buffer" icon="play"
  title={t('settings.recording.auto_buffer.title')}
  description={t('settings.recording.auto_buffer.description')}
>
  <Toggle id="auto-buffer" bind:checked={form.auto_buffer} />
</Row>

<Row
  id="buffer-seconds" icon="timer"
  title={t('profile.field.buffer_seconds')}
  description={estimateText}
  error={errors.buffer_seconds}
>
  {#if !errors.buffer_seconds && Number.isInteger(form.buffer_seconds)}
    <span class="note">{formatBufferLength(form.buffer_seconds)}</span>
  {/if}
  <input
    id="buffer-seconds"
    class="fld num"
    type="number"
    min="1"
    max="3600"
    step="1"
    bind:value={form.buffer_seconds}
    aria-invalid={!!errors.buffer_seconds}
    aria-describedby="buffer-seconds-d buffer-seconds-e buffer-seconds-w"
  />
  <span class="unit">s</span>
  {#snippet below()}
    {#if warning}
      <div class="warn" id="buffer-seconds-w"><Icon name="warn" size={14} />{warning}.</div>
    {/if}
  {/snippet}
</Row>

<Row
  id="resolution" icon="monitor"
  title={t('profile.field.resolution')}
  description={t('settings.recording.resolution.description')}
>
  <Select id="resolution" bind:value={form.resolution} options={RESOLUTIONS} describedby="resolution-d" />
</Row>

<Row id="fps" icon="film" title={t('profile.field.fps')} error={errors.fps}>
  <Segmented id="fps" bind:value={form.fps} options={fpsOptions} />
</Row>

<Row
  id="bitrate" icon="gauge"
  title={t('profile.field.bitrate')}
  description={form.bitrateAuto ? t('settings.recording.bitrate.auto') : t('settings.recording.bitrate.fixed')}
  error={errors.bitrate_mbps}
>
  <input
    id="bitrate-mbps"
    class="fld num"
    type="number"
    min="1"
    max="1000"
    step="1"
    aria-label={t('profile.bitrate_label')}
    disabled={form.bitrateAuto}
    bind:value={form.bitrateMbps}
    aria-invalid={!!errors.bitrate_mbps}
    aria-describedby="bitrate-d bitrate-e"
  />
  <span class="unit">Mbit/s</span>
  <label class="auto">
    <input type="checkbox" role="switch" class="tg" id="bitrate" bind:checked={form.bitrateAuto} aria-describedby="bitrate-d" />
    {t('profile.value.auto')}
  </label>
</Row>

<Row id="codec" icon="chip" title={t('profile.field.codec')} description={t('settings.recording.codec.description')}>
  <Segmented id="codec" bind:value={form.codec} options={codecs} />
</Row>

<div class="tracks" role="group" aria-labelledby="tracks-t" aria-describedby="tracks-d">
  <div class="tracks-head">
    <span class="title" id="tracks-t">{t('profile.field.tracks')}</span>
    <span class="desc" id="tracks-d">{t('settings.recording.tracks.description')}</span>
  </div>
  {#each form.tracks as track, i (track.track)}
    <div class="trk">
      <span class="no">{t('settings.recording.tracks.number', { number: i + 1 })}</span>
      <label class="name" for="track-{track.track}">{trackTitle(track.track)}</label>
      <input type="checkbox" role="switch" class="tg" id="track-{track.track}" bind:checked={track.on} />
    </div>
  {/each}
</div>

<Row id="mic" icon="mic" title={t('profile.field.mic')} description={t('settings.recording.mic.description')}>
  <Toggle id="mic" bind:checked={form.mic} />
</Row>

<Row id="voice" icon="headset" title={t('profile.field.voice')} description={t('settings.recording.voice.description')}>
  <Toggle id="voice" bind:checked={form.voice} />
</Row>

<Row
  id="hotsampling-factor" icon="cam"
  title={t('profile.field.hotsampling_factor')}
  description={t('profile.field.hotsampling_factor.description')}
  error={errors.hotsampling_factor}
>
  <Segmented id="hotsampling-factor" bind:value={form.hotsampling_factor} options={factors} />
</Row>

<style>
  .num {
    width: 88px;
    text-align: right;
  }

  .unit,
  .note {
    color: var(--mut);
    font-size: 13px;
  }

  .auto {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: 8px;
    font-size: 13.5px;
  }

  .warn {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
    padding: 8px 12px;
    background: var(--danger-bg);
    border-radius: 5px;
    font-size: 13px;
  }

  .warn :global(.ic) {
    color: var(--danger);
  }

  .tracks {
    padding: 12px 18px 6px;
    background: var(--card);
    border: 1px solid var(--card-line);
    border-radius: 6px;
    margin-bottom: 3px;
  }

  .tracks-head {
    display: flex;
    flex-direction: column;
    margin-bottom: 6px;
  }

  .title {
    font-size: 14px;
  }

  .desc {
    color: var(--mut);
    font-size: 12px;
  }

  .trk {
    display: grid;
    grid-template-columns: 70px 1fr auto;
    align-items: center;
    gap: 16px;
    min-height: 44px;
    border-top: 1px solid var(--line);
  }

  .no {
    color: var(--mut);
    font-size: 12.5px;
  }
</style>
