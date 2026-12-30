<script lang="ts">
  import { onMount } from 'svelte'

  import { audioDevices } from '../lib/api'
  import { deviceOptions, isMissing } from '../lib/audioDevices'
  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import Select from '../lib/Select.svelte'
  import type { SettingsForm } from '../lib/settingsForm'
  import type { AudioDevice, AudioDevicesView } from '../lib/types'
  import Row from './Row.svelte'

  // The microphone recorded, and the output the app plays the clips on.
  let {
    form = $bindable(),
    saved,
  }: {
    form: SettingsForm
    /// The form as saved: a device not plugged in stays offered.
    saved: SettingsForm
  } = $props()

  /// How often the lists follow what is plugged in.
  const REFRESH_MS = 3000

  let devices = $state.raw<AudioDevicesView | null>(null)

  onMount(() => {
    let gone = false
    const read = () => {
      if (document.hidden) return
      audioDevices().then(
        (now) => {
          if (!gone && JSON.stringify(now) !== JSON.stringify(devices)) devices = now
        },
        // The choices already shown stay.
        () => {},
      )
    }
    read()
    const timer = setInterval(read, REFRESH_MS)
    return () => {
      gone = true
      clearInterval(timer)
    }
  })

  /// The device `id` of the list; one not plugged in is among `kept`.
  function find(id: string, plugged: AudioDevice[] | undefined, kept: (AudioDevice | null)[]): AudioDevice | null {
    const device = [...(plugged ?? []), ...kept].find((d) => d?.id === id)
    return device ? { id: device.id, name: device.name } : null
  }
</script>

{#snippet inputMissing()}{@render warning('audio-input-w', t('settings.recording.audio.input.missing'))}{/snippet}
{#snippet outputMissing()}{@render warning('audio-output-w', t('settings.recording.audio.output.missing'))}{/snippet}
{#snippet warning(id: string, text: string)}
  <div class="warn" {id} role="status" data-part="settings-warning"><Icon name="warn" size={14} />{text}</div>
{/snippet}

<Row
  id="audio-input" icon="mic"
  title={t('settings.recording.audio.input.title')}
  description={t('settings.recording.audio.input.description')}
  below={isMissing(devices?.inputs ?? null, form.audioInput) ? inputMissing : undefined}
>
  <Select
    id="audio-input"
    class="device"
    value={form.audioInput?.id ?? ''}
    options={deviceOptions(devices?.inputs ?? null, [form.audioInput, saved.audioInput])}
    describedby="audio-input-d audio-input-w"
    onchange={(id) => (form.audioInput = find(id, devices?.inputs, [saved.audioInput]))}
  />
</Row>

<Row
  id="audio-output" icon="speaker"
  title={t('settings.recording.audio.output.title')}
  description={t('settings.recording.audio.output.description')}
  below={isMissing(devices?.outputs ?? null, form.audioOutput) ? outputMissing : undefined}
>
  <Select
    id="audio-output"
    class="device"
    value={form.audioOutput?.id ?? ''}
    options={deviceOptions(devices?.outputs ?? null, [form.audioOutput, saved.audioOutput])}
    describedby="audio-output-d audio-output-w"
    onchange={(id) => (form.audioOutput = find(id, devices?.outputs, [saved.audioOutput]))}
  />
</Row>

<style>
  @layer windows11 {
    :global(.device) {
      width: 300px;
      max-width: 40vw;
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
  }
</style>
