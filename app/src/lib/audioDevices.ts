// The audio devices of the settings: the choices of a list, and the sound of
// the app played on the output chosen.

import { audioDevices, audioOutputAllow, onConfigChanged, settingsGet, type Unlisten } from './api'
import { t } from './i18n.svelte'
import { deviceOf } from './settingsForm'
import type { AudioDevice, Config } from './types'

/// Whether `chosen` is known not to be plugged in (`devices`: those that
/// are; `null` while they are not read yet).
export function isMissing(devices: readonly AudioDevice[] | null, chosen: AudioDevice | null): boolean {
  return devices !== null && chosen !== null && !devices.some((d) => d.id === chosen.id)
}

/// The choices of a list of devices, by ID: the default one of Windows (`''`)
/// first, then those plugged in, then the ones of `kept` (chosen, saved) that
/// are not.
export function deviceOptions(
  devices: readonly AudioDevice[] | null,
  kept: readonly (AudioDevice | null)[],
): { value: string; label: string }[] {
  const options = [{ value: '', label: t('settings.recording.audio.default') }]
  for (const { id, name } of devices ?? []) options.push({ value: id, label: name })
  for (const device of kept) {
    if (!device || options.some((o) => o.value === device.id)) continue
    const missing = isMissing(devices, device)
    options.push({
      value: device.id,
      label: missing ? t('settings.recording.audio.missing_option', { name: device.name }) : device.name,
    })
  }
  return options
}

/// What the page knows of an output (`MediaDeviceInfo`).
type Sink = Pick<MediaDeviceInfo, 'kind' | 'deviceId' | 'label'>

/// The ID the page gives the output that Windows names `name`: the web view
/// has IDs of its own, and adds the USB IDs of a device to its name
/// (`Speakers (Yeti) (046d:0ab7)`).
export function sinkOf(sinks: readonly Sink[], name: string): string | null {
  const named = (label: string) =>
    label === name || (label.startsWith(`${name} (`) && /^ \([0-9a-f]{4}:[0-9a-f]{4}\)$/i.test(label.slice(name.length)))
  // `default` and `communications` follow Windows, whatever they are called.
  const own = sinks.filter((s) => s.kind === 'audiooutput' && s.deviceId !== 'default' && s.deviceId !== 'communications')
  return own.find((s) => named(s.label))?.deviceId ?? null
}

/// The outputs the page sees. Their names are empty until it is allowed to
/// see them, asked for then.
async function sinks(): Promise<Sink[]> {
  const seen = await navigator.mediaDevices.enumerateDevices()
  if (seen.some((s) => s.kind === 'audiooutput' && s.label)) return seen
  await audioOutputAllow()
  return navigator.mediaDevices.enumerateDevices()
}

/// `setSinkId` of an `AudioContext` is not in the DOM typing.
type SinkContext = Pick<AudioContext, 'state'> & { setSinkId?: (id: string) => Promise<void> }

/// How often the output chosen is looked for: unplugged, or back.
const LOOK_EVERY_MS = 2000

export interface Following {
  /// The first choice of output is made (never rejected).
  ready: Promise<void>
  stop(): void
}

/// Plays `context` on the output of the settings, as they change; on the
/// default one of Windows while it is not there: `told` then gets its name,
/// and `null` once it is back.
export function followOutput(context: SinkContext, told: (missing: string | null) => void = () => {}): Following {
  let stopped = false
  let chosen: AudioDevice | null = null
  let sink = ''
  let missing: string | null = null
  let timer: ReturnType<typeof setInterval> | null = null
  let turn: Promise<void> = Promise.resolve()
  let unlisten: Unlisten | null = null

  /// The output wanted now; `null`: the one chosen is not there.
  async function wanted(device: AudioDevice | null): Promise<string | null> {
    if (!device) return ''
    // By its current name: Windows lets it be renamed.
    const plugged = (await audioDevices()).outputs.find((d) => d.id === device.id)
    return plugged ? sinkOf(await sinks(), plugged.name) : null
  }

  async function look(): Promise<void> {
    if (stopped || context.state === 'closed') return
    const device = chosen
    let to: string | null = null
    try {
      to = await wanted(device)
      if (stopped || device !== chosen) return
      if ((to ?? '') !== sink) {
        await context.setSinkId?.(to ?? '')
        sink = to ?? ''
      }
    } catch (e) {
      // Unplugged meanwhile, or refused: tried again at the next look.
      console.warn('audio output:', e)
      to = null
    }
    if (stopped || device !== chosen) return
    const now = device && to === null ? device.name : null
    if (now !== missing) told((missing = now))
  }

  /// One look at a time.
  const lookAgain = () => (turn = turn.then(look))

  function follow(config: Config | null): Promise<void> {
    if (stopped) return turn
    chosen = config && deviceOf(config.audio.output, config.audio.output_name)
    if (chosen && timer === null) timer = setInterval(() => void lookAgain(), LOOK_EVERY_MS)
    if (!chosen && timer !== null) {
      clearInterval(timer)
      timer = null
    }
    return lookAgain()
  }

  void onConfigChanged((config) => void follow(config)).then(
    (stop) => {
      if (stopped) stop()
      else unlisten = stop
    },
    () => {},
  )
  return {
    ready: settingsGet().then(
      (view) => follow(view.config),
      () => {},
    ),
    stop() {
      stopped = true
      if (timer !== null) clearInterval(timer)
      unlisten?.()
    },
  }
}
