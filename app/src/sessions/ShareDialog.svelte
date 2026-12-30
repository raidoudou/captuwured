<script lang="ts">
  import { onMount, tick, untrack } from 'svelte'
  import { SvelteMap, SvelteSet } from 'svelte/reactivity'

  import {
    engineStatus,
    onEngineStatus,
    onSessionRecap,
    pictureUrl,
    recapCancel,
    recapCopy,
    recapExtract,
    recapFinish,
    recapFrame,
    recapSave,
    recapSound,
    recapStart,
    recapVoices,
    sessionPictureCopy,
    sessionPictureSave,
    sessionRecapSet,
  } from '../lib/api'
  import { followOutput, type Following } from '../lib/audioDevices'
  import { formatBytes, formatDuration, formatTakenAt, formatTime } from '../lib/format'
  import { language, t, tn } from '../lib/i18n.svelte'
  import Icon from '../lib/Icon.svelte'
  import { onMinimized } from '../lib/minimized'
  import Select from '../lib/Select.svelte'
  import type { MediaItem, RecapEvent, RecapKind } from '../lib/types'
  import { nearScreen } from '../library/nearScreen'
  import Thumb from '../library/Thumb.svelte'
  import Segmented from '../settings/Segmented.svelte'
  import { drawStill, LOOK_NAMES, LOOKS, type Look } from './looks'
  import { timing, type Scene } from './looks/story'
  import { fileOf, momentOf, titleOf, underOf, type Told } from './period'
  import { PICTURE, proposed, readTheme, toggled, type Loaded } from './picture'
  import { defaultStart, FORMATS, frameCount, inTurn, kept, moving, ready, sendFrames, soundParts } from './recap'

  // « Share the evening », or the recap of a period: the session told by one of the three looks, as an
  // image, a video or a GIF. What plays here is what is made. The file is
  // made once: Copy then Save share it, until something is changed.
  let {
    session,
    look: savedLook,
    sound: savedSound,
    onclose,
  }: {
    session: Told
    /// Those of `config.toml`.
    look: Look
    sound: boolean
    onclose: () => void
  } = $props()

  type Kind = 'image' | RecapKind
  /// Of the whole work, how much is drawing; the app makes the file then.
  const DRAWING = 0.7

  let dialog: HTMLDialogElement
  let canvas = $state<HTMLCanvasElement>()
  let copyButton = $state<HTMLButtonElement>()
  let cancelButton = $state<HTMLButtonElement>()
  const small: Partial<Record<Look, HTMLCanvasElement>> = $state({})

  let look = $state<Look>((() => savedLook)())
  let sound = $state((() => savedSound)())
  /// Never kept: friends are not posted by accident.
  let voices = $state(false)
  let kind = $state<Kind>('image')
  let picks = $state.raw<number[]>((() => proposed(session.media))())
  /// Without what was deleted meanwhile.
  let chosen = $derived(kept(picks, session.media))
  let full = $state(false)
  /// Where the extracts moved by hand start, in ms.
  const starts = new SvelteMap<number, number>()
  /// The clip whose extract the slider moves.
  let picked = $state<number | null>(null)

  let gaming = $state(false)
  let busy = $state(false)
  let job = $state<{ progress: number; waiting: boolean } | null>(null)
  /// Apart: what waits for the file must not run again at each progress.
  let making = $derived(job !== null)
  /// What the last button did, or could not do; computed when shown.
  let said = $state<{ error: boolean; text: () => string } | null>(null)
  const near = new SvelteSet<number>()

  let format = $derived(kind === 'image' ? { ...PICTURE, fps: FORMATS.video.fps } : FORMATS[kind])
  let pace = $derived(kind === 'gif' ? ('gif' as const) : ('video' as const))
  let turnMs = $derived(Math.round(timing(1, pace).turn * 1000))
  let items = $derived(session.media.filter((item) => chosen.includes(item.id)))
  let clips = $derived(items.filter((item) => item.kind === 'clip'))
  let moved = $derived(clips.find((item) => item.id === picked) ?? clips[0])
  let blocked = $derived(gaming && kind !== 'image')

  const say = (e: unknown) => {
    const text = e instanceof Error ? e.message : String(e)
    said = { error: true, text: () => text }
  }

  // ── The pictures ─────────────────────────────────────────────────────────

  /// Goes up when a picture came: what stands still is drawn again.
  let came = $state(0)
  const stills = new Map<string, Loaded>()
  const loading = new Map<string, Promise<Loaded | null>>()

  /// The picture of `item`, read once.
  function load(item: MediaItem): Promise<Loaded | null> {
    const url = pictureUrl(item)
    let reading = loading.get(url)
    if (!reading) {
      const image = new Image()
      // Without it the canvas could no longer be read.
      image.crossOrigin = 'anonymous'
      image.src = url
      reading = image.decode().then(
        () => {
          const still = { source: image, width: image.naturalWidth, height: image.naturalHeight }
          stills.set(url, still)
          came++
          return still
        },
        () => {
          loading.delete(url)
          return null
        },
      )
      loading.set(url, reading)
    }
    return reading
  }

  /// Where the extract of `item` starts; `null`: by default.
  function startOf(item: MediaItem): number | null {
    const start = starts.get(item.id)
    return start === undefined ? null : Math.min(start, Math.max(0, (item.duration_ms ?? Infinity) - turnMs))
  }

  /// The app reads one clip at a time: what is no longer wanted is not asked
  /// (an arrow held on the slider, the dialog closed, a game started).
  const inOrder = inTurn()
  /// `null`: not read, no longer wanted.
  type Extract = { key: string; frames: Promise<Blob[] | null> }
  /// Those of the file being made, wanted even if the choices change.
  const needed = new Set<Extract>()
  /// Of the clips chosen; the one before plays until the new one is read.
  const extracts = new Map<number, Extract>()
  const players = new Map<number, ReturnType<typeof moving>>()
  let reading = $state(0)

  function extractOf(item: MediaItem, of: RecapKind): Extract {
    const start = startOf(item)
    const key = `${item.mtime_ms}|${start}|${of}`
    const known = extracts.get(item.id)
    if (known?.key === key) return known
    const { fps, width } = FORMATS[of]
    const length = turnMs
    const extract: Extract = {
      key,
      frames: inOrder(
        () => recapExtract(item.id, start, length, fps, width),
        () => !gaming && (extracts.get(item.id) === extract || needed.has(extract)),
      ),
    }
    extracts.set(item.id, extract)
    // Asked by an effect too, which must not follow it.
    untrack(() => reading++)
    extract.frames
      .then(
        (frames) => {
          if (extracts.get(item.id) !== extract) return
          // Read again once the game is over.
          if (!frames) return void extracts.delete(item.id)
          if (!frames.length) return
          players.get(item.id)?.close()
          players.set(item.id, moving(frames, fps))
          came++
        },
        (e) => {
          if (extracts.get(item.id) !== extract) return
          extracts.delete(item.id)
          say(e)
        },
      )
      .finally(() => reading--)
    return extract
  }

  function forget(id: number) {
    extracts.delete(id)
    players.get(id)?.close()
    players.delete(id)
  }

  // The extracts are read once a video or a GIF is asked.
  $effect(() => {
    const wanted = kind === 'image' ? [] : clips
    for (const id of [...extracts.keys()]) if (!wanted.some((item) => item.id === id)) forget(id)
    if (kind !== 'image' && !gaming) for (const item of wanted) extractOf(item, kind)
  })

  $effect(() => {
    for (const item of items) void load(item)
  })

  // ── The preview ──────────────────────────────────────────────────────────

  const calm = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches
  let playing = $state(!calm)
  /// The window is minimised: the preview waits, and its sound with it.
  let away = $state(false)
  /// Seconds of the story.
  let at = 0

  const stillsOf = (list: MediaItem[]) => list.map((item) => ({ item, image: () => stills.get(pictureUrl(item)) ?? null }))

  let scene = $derived<Scene>({
    session,
    shown: stillsOf(items).map((still) => ({
      item: still.item,
      image: () => (kind !== 'image' && players.get(still.item.id)?.image()) || still.image(),
      ready: async (when) => (kind === 'image' ? undefined : players.get(still.item.id)?.ready(when)),
    })),
    theme: readTheme(),
    pace,
    width: format.width,
    height: format.height,
  })
  let length = $derived(timing(items.length, pace).length)

  $effect(() => {
    const [told, by, end, fps] = [scene, look, length, format.fps]
    void came
    const g = canvas?.getContext('2d')
    if (!g) return
    let over = false
    const draw = (when: number) => !over && LOOKS[by](g, told, when)
    if (kind === 'image' || (!playing && !making)) {
      draw(end)
      void ready(told, end).then(() => draw(end), () => {})
      return () => (over = true)
    }
    // While the file is made, the preview waits where it is.
    if (making || away) {
      draw(at)
      return
    }
    let last = performance.now()
    let shown = -1
    let frame = requestAnimationFrame(function step(now) {
      at += Math.max(0, now - last) / 1000
      last = now
      if (at >= end) {
        if (calm) return void (playing = false)
        at %= end
      }
      const index = Math.floor((at * fps[0]) / fps[1])
      if (index !== shown) {
        shown = index
        const when = (index * fps[1]) / fps[0]
        void ready(told, when).catch(() => {})
        draw(when)
      }
      frame = requestAnimationFrame(step)
    })
    return () => {
      over = true
      cancelAnimationFrame(frame)
    }
  })

  /// Plays from `from` seconds.
  function play(from = 0) {
    at = from
    playing = true
    jumps++
  }
  /// The sound follows when the story jumps.
  let jumps = $state(0)

  // The three looks, small.
  $effect(() => {
    void came
    const told: Scene = { session, shown: stillsOf(items), theme: readTheme(), pace: 'video', width: 192, height: 108 }
    for (const name of LOOK_NAMES) {
      const g = small[name]?.getContext('2d')
      if (g) LOOKS[name](g, told, timing(items.length, 'video').length)
    }
  })

  // ── The sound ────────────────────────────────────────────────────────────

  let hearing = $state(false)
  let audio: AudioContext | null = null
  /// It plays on the output of the settings.
  let output: Following | null = null
  let track: { key: string; buffer: Promise<AudioBuffer | null> } | null = null
  let parts = $derived(soundParts(items.map((item) => ({ item, startMs: startOf(item) })), pace))
  let heard = $derived(kind === 'video' && sound && parts.length > 0)

  $effect(() => {
    void jumps
    if (!hearing || !heard || !playing || making || away) return
    const [asks, withVoices, end] = [parts, voices, length]
    const key = JSON.stringify([asks, withVoices, end])
    audio ??= new AudioContext()
    const out = audio
    output ??= followOutput(out)
    const placed = output.ready
    if (track?.key !== key) {
      const buffer = inOrder(
        () => recapSound(asks, withVoices, Math.round(end * 1000)),
        () => track?.key === key && out.state !== 'closed',
      ).then((bytes) => bytes && out.decodeAudioData(bytes))
      track = { key, buffer }
    }
    let source: AudioBufferSourceNode | null = null
    let over = false
    Promise.all([track.buffer, placed]).then(
      ([buffer]) => {
        if (over || !buffer) return
        source = out.createBufferSource()
        source.buffer = buffer
        source.loop = !calm
        source.loopEnd = end
        source.connect(out.destination)
        source.start(0, at)
      },
      (e) => {
        if (track?.key === key) track = null
        if (over) return
        hearing = false
        say(e)
      },
    )
    return () => {
      over = true
      source?.stop()
    }
  })

  /// The clips that would be silent, once known.
  let silent = $state.raw<number[]>([])
  $effect(() => {
    if (kind !== 'video') return
    let over = false
    recapVoices(clips.map((item) => item.id)).then(
      (ids) => !over && (silent = ids),
      () => {},
    )
    return () => (over = true)
  })
  let mute = $derived(clips.filter((item) => silent.includes(item.id)).length)

  // ── The choices ──────────────────────────────────────────────────────────

  function choose(id: number) {
    said = null
    const next = toggled(chosen, id)
    full = next === null
    if (!next) return
    picks = next
    if (next.includes(id)) picked = id
  }

  /// The slider or the list is on the extract of `id`: it is shown.
  function pick(id: number) {
    picked = id
    const { intro, turn } = timing(items.length, pace)
    play(intro + items.findIndex((item) => item.id === id) * turn)
  }

  /// Kept for the next time, and for the page.
  const remember = () => void sessionRecapSet(look, sound).catch(say)

  // ── The file ─────────────────────────────────────────────────────────────

  type Task = { token: string | null; cancelled: boolean; event: RecapEvent | null; over: (event: RecapEvent | null) => void }
  type Made = { key: string; token: string; bytes: number; fits: boolean }
  let task: Task | null = null
  let made: Made | null = null

  function heardOf(event: RecapEvent) {
    if (!task || event.token !== task.token) return
    if (event.phase === 'waiting' || event.phase === 'running') {
      if (job) job = { progress: Math.max(job.progress, DRAWING + (1 - DRAWING) * event.progress), waiting: event.phase === 'waiting' }
      return
    }
    task.event = event
    task.over(event)
  }

  function cancel() {
    if (!task) return
    task.cancelled = true
    if (task.token) void recapCancel(task.token).catch(() => {})
    task.over(null)
  }

  /// The file as things are now, made if it is not yet; `null`: cancelled.
  async function file(of: RecapKind): Promise<Made | null> {
    const asks = of === 'video' && sound ? parts : []
    const { id, end, seconds, clips: clipCount, screenshots } = session
    const facts = [id, end, seconds, clipCount, screenshots, titleOf(session), underOf(session), session.period?.chart, session.period?.games, language().code]
    const media = items.map((item) => [item.id, item.mtime_ms, item.kind === 'clip' ? startOf(item) : null])
    const key = JSON.stringify([look, of, media, asks, asks.length > 0 && voices, readTheme(), facts])
    if (made?.key === key) return made

    let over: Task['over'] = () => {}
    const ended = new Promise<RecapEvent | null>((resolve) => (over = resolve))
    const mine: Task = { token: null, cancelled: false, event: null, over }
    const own: ReturnType<typeof moving>[] = []
    task = mine
    job = { progress: 0, waiting: false }
    void tick().then(() => cancelButton?.focus())
    try {
      const told: Scene = { ...scene, theme: readTheme() }
      const [by, withVoices, { fps }] = [look, voices, FORMATS[of]]
      // Cancelled while the clips are read: nothing is waited for.
      const read = Promise.all(
        items.map(async (item) => {
          if (item.kind === 'clip') {
            const extract = extractOf(item, of)
            needed.add(extract)
            const frames = await extract.frames
            if (!frames) throw t('error.recap.game')
            const player = moving(frames, fps)
            own.push(player)
            return { item, ...player }
          }
          const still = await load(item)
          if (!still) throw t('error.recap.missing', { name: item.name })
          return { item, image: () => still }
        }),
      )
      await Promise.race([read, ended])
      if (mine.cancelled) return null
      told.shown = await read
      // The app drops the file made before.
      made = null
      const starting = recapStart(of, frameCount(told, fps), asks, withVoices, fileOf(session)).then((token) => {
        mine.token = token
        if (mine.cancelled) void recapCancel(token).catch(() => {})
        return token
      })
      await Promise.race([starting, ended])
      if (mine.cancelled) return null
      const token = await starting
      await sendFrames({
        look: by,
        scene: told,
        fps,
        send: (index, jpeg) => recapFrame(token, index, jpeg),
        cancelled: () => mine.cancelled || mine.event !== null,
        ended,
        progress: (done) => job && (job = { ...job, progress: DRAWING * done }),
      })
      if (!mine.cancelled && !mine.event) await recapFinish(token)
      const event = await ended
      if (!event || event.phase === 'cancelled') return null
      if (event.phase === 'failed') throw event.error
      return (made = { key, token, bytes: event.bytes ?? 0, fits: event.fits ?? true })
    } catch (e) {
      if (mine.cancelled) return null
      if (mine.token) void recapCancel(mine.token).catch(() => {})
      throw mine.event?.error ?? e
    } finally {
      for (const player of own) player.close()
      needed.clear()
      task = null
      job = null
    }
  }

  /// Runs a button; it answers what to say (`null`: nothing).
  async function run(action: () => Promise<(() => string) | null>) {
    if (busy) return
    busy = true
    said = null
    full = false
    try {
      const done = await action()
      if (done) said = { error: false, text: done }
    } catch (e) {
      say(e)
    } finally {
      busy = false
      // The button that had the focus may have been off, or gone.
      void tick().then(() => document.activeElement === document.body && copyButton?.focus())
    }
  }

  async function still(): Promise<Uint8Array> {
    const loaded = await Promise.all(items.map(load))
    const gone = items[loaded.indexOf(null)]
    if (gone) throw t('error.recap.missing', { name: gone.name })
    return drawStill(look, { ...scene, theme: readTheme(), shown: stillsOf(items) })
  }

  /// `text`, and that the file is over the limit of Discord when it is.
  const sized = (text: string, { bytes, fits }: Made) =>
    fits ? text : `${text} ${t('sessions.share.heavy', { size: formatBytes(bytes) })}`

  const copy = () =>
    run(async () => {
      if (kind === 'image') {
        await sessionPictureCopy(await still())
        return () => t('sessions.share.copied')
      }
      const done = await file(kind)
      if (!done) return null
      await gone(recapCopy(done.token))
      return () => sized(t('sessions.share.copied_file', { size: formatBytes(done.bytes) }), done)
    })

  const save = () =>
    run(async () => {
      const done = kind === 'image' ? null : await file(kind)
      if (kind !== 'image' && !done) return null
      const path = done ? await gone(recapSave(done.token)) : await sessionPictureSave(await still(), fileOf(session))
      if (path === null) return null
      const name = path.slice(path.lastIndexOf('\\') + 1)
      const text = () => t('sessions.share.saved', { name })
      return done ? () => sized(text(), done) : text
    })

  /// The file may be gone since: it is made again the next time.
  async function gone<T>(asked: Promise<T>): Promise<T> {
    try {
      return await asked
    } catch (e) {
      made = null
      throw e
    }
  }

  onMount(() => {
    dialog.showModal()
    copyButton?.focus()
    const events = onSessionRecap(heardOf)
    const minimized = onMinimized((now) => (away = now))
    const status = onEngineStatus((next) => (gaming = next.game !== null))
    engineStatus().then(
      (now) => (gaming = now.game !== null),
      () => {},
    )
    return () => {
      cancel()
      for (const id of [...extracts.keys(), ...players.keys()]) forget(id)
      output?.stop()
      void audio?.close()
      minimized()
      void events.then((stop) => stop())
      void status.then((stop) => stop())
    }
  })

  const label = (item: MediaItem) => {
    const time = momentOf(session, item)
    return item.kind === 'clip' ? t('sessions.point.clip', { time }) : t('sessions.point.screenshot', { time })
  }

  let kinds = $derived([
    { value: 'image' as Kind, label: t('sessions.share.image') },
    { value: 'video' as Kind, label: t('sessions.share.video'), disabled: gaming },
    { value: 'gif' as Kind, label: t('sessions.share.gif'), disabled: gaming },
  ])

  /// The extract under the slider, while it moves.
  let sliding = $state<number | null>(null)
  let from = $derived(moved ? (sliding ?? startOf(moved) ?? defaultStart(moved.duration_ms ?? 0, turnMs)) : 0)
</script>

<dialog data-part="dialog" bind:this={dialog} {onclose} aria-labelledby="share-title">
  <h2 data-part="dialog-title" id="share-title" class="display">{session.period ? t('sessions.period.share') : t('sessions.share.title')}</h2>
  <div class="body" data-part="session-share-body">
    <div class="left" data-part="session-share-preview">
      <div class="picture" role="img" aria-label={t('sessions.share.preview')} data-part="session-picture-frame">
        <canvas data-part="session-picture" bind:this={canvas} width={format.width} height={format.height}></canvas>
      </div>
      {#if kind !== 'image'}
        <div class="tools" data-part="session-share-tools">
          <button class="btn ghost" disabled={!!job} onclick={() => play()}><Icon name="retry" size={14} />{t('sessions.share.replay')}</button>
          {#if heard}
            <button
              class="btn ghost"
              aria-pressed={hearing}
              disabled={!!job}
              onclick={() => {
                hearing = !hearing
                if (hearing && !playing) play()
              }}><Icon name={hearing ? 'speaker' : 'muted'} size={14} />{hearing ? t('sessions.share.mute') : t('sessions.share.hear')}</button
            >
          {/if}
          {#if reading && !job}<span class="note" data-part="session-share-note">{t('sessions.share.reading')}</span>{/if}
        </div>
      {/if}
      <p class="hint" data-part="session-picture-hint" class:full role={full ? 'alert' : undefined}>
        {full ? t('sessions.share.full') : t('sessions.share.choose')}
      </p>
      <ul data-part="session-picture-media" data-near-root aria-label={t('sessions.share.media')} inert={!!job}>
        {#each session.media as item (item.id)}
          <li data-part="session-picture-item" use:nearScreen={(isNear) => isNear && near.add(item.id)}>
            <button
              class="choice"
              data-part="session-picture-choice"
              aria-pressed={chosen.includes(item.id)}
              aria-label={label(item)}
              title={label(item)}
              onclick={() => choose(item.id)}
            >
              <Thumb {item} near={near.has(item.id)} icon={18} />
              {#if chosen.includes(item.id)}<span class="mark" data-part="session-picture-mark"><Icon name="check" size={12} exact /></span>{/if}
            </button>
          </li>
        {/each}
      </ul>
    </div>

    <div class="options" data-part="session-share-options" inert={!!job}>
      <div class="looks" data-part="session-share-looks" role="radiogroup" aria-label={t('sessions.share.look')}>
        {#each LOOK_NAMES as name (name)}
          <label class="look" data-part="session-share-look">
            <input class="visually-hidden" type="radio" name="share-look" value={name} bind:group={look} onchange={remember} />
            <canvas data-part="session-share-look-picture" bind:this={small[name]} width="192" height="108" aria-hidden="true"></canvas>
            {t(`sessions.look.${name}`)}
          </label>
        {/each}
      </div>

      <div class="field" data-part="session-share-field">
        <span class="visually-hidden" id="share-kind-t">{t('sessions.share.kind')}</span>
        <Segmented id="share-kind" bind:value={kind} options={kinds} describedby="share-kind-d" />
        <p class="note" data-part="session-share-note" id="share-kind-d">
          {gaming ? t('sessions.share.game') : kind === 'gif' ? t('sessions.share.gif_note') : ''}
        </p>
      </div>

      {#if kind === 'video'}
        <div class="field" data-part="session-share-field">
          <label class="switch" data-part="session-share-switch">
            {t('sessions.share.sound')}
            <input type="checkbox" role="switch" class="tg" data-part="toggle" bind:checked={sound} onchange={remember} aria-describedby="share-sound-d" />
          </label>
          {#if sound}
            <label class="switch" data-part="session-share-switch">
              {t('sessions.share.voices')}
              <input type="checkbox" role="switch" class="tg" data-part="toggle" bind:checked={voices} aria-describedby="share-sound-d" />
            </label>
            <p class="note" data-part="session-share-note" id="share-sound-d">
              {voices ? t('sessions.share.voices_note') : t('sessions.share.voice_chat')}
              {#if mute && !voices}{tn('sessions.share.silent', mute)}{/if}
            </p>
          {/if}
        </div>
      {/if}

      {#if kind !== 'image' && moved}
        <div class="field" data-part="session-share-field">
          <div class="switch" data-part="session-share-switch">
            <span id="share-extract-t">{t('sessions.share.extract')}</span>
            <Select
              labelledby="share-extract-t"
              value={moved.id}
              options={clips.map((item) => ({ value: item.id, label: session.period ? formatTakenAt(item.taken_at, new Date().getFullYear()) : formatTime(item.taken_at) }))}
              onchange={pick}
            />
          </div>
          {#if (moved.duration_ms ?? 0) > turnMs}
            {@const span = t('sessions.times', { start: formatDuration(from), end: formatDuration(from + turnMs) })}
            <div class="slide" data-part="session-share-extract">
              <input
                data-part="session-share-slider"
                type="range"
                min="0"
                max={(moved.duration_ms ?? 0) - turnMs}
                step="100"
                value={from}
                aria-label={t('sessions.share.extract_start')}
                aria-valuetext={span}
                oninput={(e) => (sliding = Number(e.currentTarget.value))}
                onchange={(e) => {
                  starts.set(moved.id, Number(e.currentTarget.value))
                  sliding = null
                  pick(moved.id)
                }}
              />
              <span class="note" data-part="session-share-note">{span}</span>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>

  <div class="actions" data-part="dialog-actions">
    {#if job}
      <span class="said wait" data-part="session-picture-status" role="status"
        >{job.waiting ? t('sessions.share.waiting') : kind === 'gif' ? t('sessions.share.making_gif') : t('sessions.share.making_video')}</span
      >
      <progress data-part="session-share-progress" max="1" value={job.progress} aria-label={t('sessions.share.progress')}></progress>
      <button class="btn" bind:this={cancelButton} onclick={cancel}>{t('common.cancel')}</button>
    {:else}
      <p class="said" data-part="session-picture-status" class:error={said?.error} role="status">{said?.text() ?? ''}</p>
      <button class="btn pri" bind:this={copyButton} disabled={busy || blocked} aria-busy={busy} onclick={() => void copy()}
        ><Icon name="copy" size={14} />{t('sessions.share.copy')}</button
      >
      <button class="btn" disabled={busy || blocked} onclick={() => void save()}>{t('sessions.share.save')}</button>
    {/if}
    <button class="btn" onclick={() => dialog.close()}>{t('common.close')}</button>
  </div>
</dialog>

<style>
  @layer windows11 {
    dialog {
      width: min(1040px, calc(100vw - 48px));
      max-height: calc(100vh - 32px);
      padding: 20px 24px;
      overflow: auto;
      border: 1px solid var(--line);
      border-radius: var(--radius-dialog);
      background: var(--dialog);
      color: var(--tx);
      box-shadow: var(--shadow-menu);
    }

    dialog::backdrop {
      background: var(--backdrop);
    }

    h2 {
      margin: 0 0 12px;
      font-size: 20px;
      line-height: 28px;
    }

    .body {
      display: grid;
      grid-template-columns: minmax(0, 1fr) 264px;
      gap: 24px;
    }

    .picture > canvas {
      display: block;
      width: auto;
      max-width: 100%;
      height: auto;
      max-height: calc(100vh - 334px);
      margin: 0 auto;
      border: 1px solid var(--line);
      border-radius: var(--radius-card);
    }

    .tools {
      display: flex;
      align-items: center;
      gap: 4px;
      margin: 4px 0 -8px -12px;
    }

    .hint {
      margin: 12px 0 6px;
      color: var(--mut);
      font-size: 13px;
    }

    .hint.full {
      color: var(--danger);
    }

    ul {
      display: grid;
      grid-template-columns: repeat(auto-fill, minmax(88px, 1fr));
      gap: 6px;
      max-height: 116px;
      margin: 0 -4px;
      padding: 4px;
      overflow: auto;
      list-style: none;
    }

    /* One row, and the top of the next. */
    @media (max-height: 700px) {
      ul {
        max-height: 80px;
      }
    }

    .choice {
      position: relative;
      display: block;
      width: 100%;
      aspect-ratio: 16 / 9;
      padding: 0;
      overflow: hidden;
      border: 0;
      border-radius: 5px;
      background: var(--sub);
      cursor: pointer;
    }

    .choice[aria-pressed='true'] {
      outline: 2px solid var(--acc);
      outline-offset: 1px;
    }

    .choice:focus-visible {
      outline: 2px solid var(--tx);
      outline-offset: 1px;
    }

    .mark {
      position: absolute;
      top: 4px;
      right: 4px;
      display: grid;
      place-items: center;
      width: 18px;
      height: 18px;
      border-radius: 4px;
      background: var(--acc);
      color: var(--on-acc);
    }

    .options {
      display: flex;
      flex-direction: column;
      gap: 16px;
    }

    .looks {
      display: grid;
      gap: 4px;
      margin: 0 -6px;
    }

    .look {
      display: flex;
      align-items: center;
      gap: 12px;
      padding: 6px;
      border-radius: var(--radius-card);
      cursor: pointer;
    }

    .look canvas {
      width: 96px;
      height: 54px;
      border-radius: 4px;
    }

    .look:hover {
      background: var(--hover);
    }

    .look:has(input:checked) {
      background: var(--sub);
      font-weight: 600;
    }

    .look:has(input:checked) canvas {
      outline: 2px solid var(--acc);
      outline-offset: 1px;
    }

    .look:has(input:focus-visible) {
      outline: 2px solid var(--tx);
    }

    .field {
      display: grid;
      gap: 8px;
    }

    .field :global(.seg) {
      justify-self: start;
    }

    .switch {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
    }

    .note {
      margin: 0;
      color: var(--mut);
      font-size: 12.5px;
      line-height: 17px;
    }

    .note:empty {
      display: none;
    }

    .slide {
      display: flex;
      align-items: center;
      gap: 10px;
      white-space: nowrap;
    }

    .slide input {
      flex: 1;
      min-width: 0;
      accent-color: var(--acc);
    }

    .actions {
      display: flex;
      align-items: center;
      gap: 8px;
      margin-top: 16px;
    }

    .said {
      flex: 1;
      min-width: 0;
      margin: 0;
      color: var(--ok);
      font-size: 13px;
    }

    .said.wait {
      flex: none;
      color: var(--tx);
    }

    .said.error {
      color: var(--danger);
    }

    progress {
      flex: 1;
      min-width: 80px;
      height: 4px;
      appearance: none;
      border: 0;
      border-radius: 2px;
      overflow: hidden;
      background: var(--line-strong);
    }

    progress::-webkit-progress-bar {
      background: var(--line-strong);
    }

    progress::-webkit-progress-value {
      background: var(--acc);
    }
  }
</style>