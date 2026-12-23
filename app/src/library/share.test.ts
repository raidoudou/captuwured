import { afterEach, describe, expect, it } from 'vitest'

import { spaces, speak } from '../lib/testLanguage'
import type {
  Config,
  ShareBatch,
  ShareDestination,
  ShareItem,
  ShareManyResult,
  ShareStage,
  ShareStartResult,
} from '../lib/types'
import {
  badgeFor,
  batchNotice,
  clearable,
  clearShares,
  defaultDestination,
  focusAfterClear,
  menuFor,
  mergeShare,
  removeShares,
  requestShare,
  requestShareMany,
  setupNotice,
  shareShortcut,
  type ShareDeps,
  shareStatus,
  splitShares,
  stageLabel,
} from './share'

const clip = (id: number) => ({ id, kind: 'clip' as const })
const shot = (id: number) => ({ id, kind: 'screenshot' as const })

const key = (k: string, mods: Partial<Record<'ctrlKey' | 'altKey' | 'metaKey' | 'shiftKey' | 'repeat', boolean>> = {}) => ({
  key: k,
  ctrlKey: false,
  altKey: false,
  metaKey: false,
  shiftKey: false,
  repeat: false,
  ...mods,
})

function share(change: Partial<ShareItem> = {}): ShareItem {
  return {
    id: 1,
    media_id: 7,
    media_name: 'Star Citizen 2026-12-13 21-04-12.mp4',
    destination: 'fireshare',
    destination_label: 'Fireshare',
    stage: 'pending',
    progress: 0,
    error: null,
    note: null,
    url: null,
    attempts: 0,
    next_try_ms: null,
    updated_ms: 1000,
    public: false,
    waits_for_game: false,
    waits_for_account: false,
    can_cancel: true,
    ...change,
  }
}

const dest = (id: string, label: string, change: Partial<ShareDestination> = {}): ShareDestination => ({
  id,
  label,
  configured: true,
  done: false,
  needs_public_ok: id.startsWith('sxcu:'),
  ...change,
})

/// `HH:MM` of `ms`, local time (as the panel shows it).
/// The time of `ms` as the language in use writes it (`9:04 PM`, `21:04`).
const hhmm = (ms: number, code = 'en') => new Intl.DateTimeFormat(code, { timeStyle: 'short' }).format(new Date(ms))

afterEach(() => speak('en'))

describe('P', () => {
  it('shares the media selected, a clip or a screenshot', () => {
    expect(shareShortcut(key('p'), [clip(4)])).toEqual([4])
    expect(shareShortcut(key('P', { shiftKey: true }), [shot(5)])).toEqual([5])
  })

  it('shares several media together, in the order of the selection', () => {
    expect(shareShortcut(key('p'), [clip(4), shot(2), clip(5)])).toEqual([4, 2, 5])
  })

  it('held down, shares once: its repeats do nothing', () => {
    expect(shareShortcut(key('p', { repeat: true }), [clip(4)])).toBeNull()
  })

  it('does nothing with nothing selected', () => {
    expect(shareShortcut(key('p'), [])).toBeNull()
  })

  it('leaves Ctrl+P, Alt+P, Meta+P and the other keys alone', () => {
    expect(shareShortcut(key('p', { ctrlKey: true }), [clip(4)])).toBeNull()
    expect(shareShortcut(key('p', { altKey: true }), [clip(4)])).toBeNull()
    expect(shareShortcut(key('p', { metaKey: true }), [clip(4)])).toBeNull()
    expect(shareShortcut(key('e'), [clip(4)])).toBeNull()
  })
})

describe('the « Partager vers… » menu', () => {
  const all = [
    dest('fireshare', 'Fireshare'),
    dest('discord', 'Discord'),
    dest('sxcu:catbox.moe', 'catbox.moe'),
    dest('sxcu:Zipline', 'Zipline'),
  ]

  it('lists every configured destination, Discord as « Copy for Discord », Fireshare public or private', () => {
    expect(menuFor(all).map((e) => [e.id, e.label, e.public])).toEqual([
      ['fireshare', 'Fireshare · public', true],
      ['fireshare', 'Fireshare · private', false],
      ['discord', 'Copy for Discord', null],
      ['sxcu:catbox.moe', 'catbox.moe', null],
      ['sxcu:Zipline', 'Zipline', null],
    ])
  })

  it('hides those not configured, except Discord and catbox.moe', () => {
    const off = all.map((d) => ({ ...d, configured: false }))
    expect(menuFor(off).map((e) => e.id)).toEqual(['discord', 'sxcu:catbox.moe'])
  })

  it('has « YouTube… » for one clip, connected or not, never as the default', () => {
    const list = [...all, dest('youtube', 'YouTube', { configured: false })]
    const youtube = (only: 'clip' | 'screenshot' | null) =>
      menuFor(list, 'fireshare', false, only).filter((e) => e.id === 'youtube')
    expect(youtube('clip')).toEqual([{ id: 'youtube', label: 'YouTube…', public: null, done: false, hint: null }])
    expect(youtube('screenshot')).toEqual([])
    expect(youtube(null)).toEqual([])
    expect(menuFor(all, null, false, 'clip').some((e) => e.id === 'youtube')).toBe(false)
  })

  it('checks the destinations already done', () => {
    const done = all.map((d) => ({ ...d, done: d.id === 'fireshare' || d.id === 'sxcu:Zipline' }))
    expect(menuFor(done).map((e) => e.done)).toEqual([true, true, false, false, true])
  })

  it('says which is the default, and that the ShareX hosts are public', () => {
    expect(menuFor(all, 'fireshare').map((e) => e.hint)).toEqual([null, 'default', null, 'public', 'public'])
    // The visibility of the default profile is the default one.
    expect(menuFor(all, 'fireshare', true).map((e) => e.hint)).toEqual(['default', null, null, 'public', 'public'])
    expect(menuFor(all, 'sxcu:catbox.moe').map((e) => e.hint)).toEqual([null, null, null, 'default', 'public'])
  })

  it('is said in French when the app is', () => {
    speak('fr')
    expect(menuFor(all, 'fireshare').map((e) => [e.label, e.hint])).toEqual([
      ['Fireshare · publique', null],
      ['Fireshare · privée', 'par défaut'],
      ['Copier pour Discord', null],
      ['catbox.moe', 'public'],
      ['Zipline', 'public'],
    ])
  })
})

describe('Fireshare visibility chosen when sharing', () => {
  it('goes to the core with the share, and again after the public warning', async () => {
    const asked: (boolean | null)[] = []
    const deps: ShareDeps = {
      start: async (_id, _destination, publicVideo) => {
        asked.push(publicVideo)
        return { kind: 'queued', share_id: 1, url: null, name: null }
      },
      acceptPublic: async () => {},
      confirmPublic: async () => true,
    }
    await requestShare(4, 'fireshare', deps, true)
    await requestShare(4, 'fireshare', deps, false)
    // « Partager »: as the profile says.
    await requestShare(4, null, deps)
    expect(asked).toEqual([true, false, null])
  })
})

describe('« Partager » to a destination not configured', () => {
  it('names it and points at the share settings', () => {
    expect(setupNotice('Fireshare')).toBe("The destination “Fireshare” isn't set up: add it in the share settings")
    expect(setupNotice(null)).toMatch(/^The share destination isn't set up/)
    speak('fr')
    expect(setupNotice('Fireshare')).toBe(
      'Destination « Fireshare » non configurée : renseignez-la dans les réglages de partage',
    )
  })
})

describe('the default destination (a hint of the menu)', () => {
  const config = (share_destination: string | undefined) =>
    ({
      profile: share_destination ? { share_destination } : {},
      share: { default_destination: 'fireshare', public_ok: [] },
    }) as unknown as Config

  it('that of the default profile, else the one of [share]', () => {
    expect(defaultDestination(config('discord'))).toBe('discord')
    expect(defaultDestination(config(undefined))).toBe('fireshare')
    expect(defaultDestination(null)).toBeNull()
  })
})

describe('« Partager » and the public warning', () => {
  const result = (kind: ShareStartResult['kind'], change: Partial<ShareStartResult> = {}): ShareStartResult => ({
    kind,
    share_id: null,
    url: null,
    name: null,
    ...change,
  })

  /// The core refuses until `catbox.moe` is accepted; the user answers `answer`.
  function fake(answer: boolean) {
    const calls: string[] = []
    let accepted = false
    const deps: ShareDeps = {
      start: async (id, destination) => {
        calls.push(`start ${id} ${destination}`)
        return accepted ? result('queued', { share_id: 9 }) : result('needs_public_ok', { name: 'catbox.moe' })
      },
      acceptPublic: async (name) => {
        calls.push(`accept ${name}`)
        accepted = true
      },
      confirmPublic: async (name) => {
        calls.push(`confirm ${name}`)
        return answer
      },
    }
    return { calls, deps }
  }

  it('refused by the core: the dialog names the host, then accepted and asked again', async () => {
    const { calls, deps } = fake(true)
    expect(await requestShare(4, null, deps)).toEqual(result('queued', { share_id: 9 }))
    expect(calls).toEqual(['start 4 null', 'confirm catbox.moe', 'accept catbox.moe', 'start 4 null'])
  })

  it('declined: nothing accepted, nothing asked again', async () => {
    const { calls, deps } = fake(false)
    expect(await requestShare(4, 'sxcu:catbox.moe', deps)).toBeNull()
    expect(calls).toEqual(['start 4 sxcu:catbox.moe', 'confirm catbox.moe'])
  })

  it('the core decides: no dialog when it does not refuse', async () => {
    const calls: string[] = []
    const deps: ShareDeps = {
      start: async () => result('already_done', { url: 'https://x' }),
      acceptPublic: async () => void calls.push('accept'),
      confirmPublic: async () => (calls.push('confirm'), true),
    }
    expect((await requestShare(4, 'sxcu:catbox.moe', deps))?.kind).toBe('already_done')
    expect(calls).toEqual([])
  })

  it('a failure to accept stops there', async () => {
    const { deps } = fake(true)
    deps.acceptPublic = async () => Promise.reject("Les réglages n'ont pas été enregistrés")
    await expect(requestShare(4, null, deps)).rejects.toBe("Les réglages n'ont pas été enregistrés")
  })
})

describe('the badge of a card', () => {
  const media = (upload_status: 'none' | 'queued' | 'uploading' | 'done' | 'failed') => ({ id: 7, upload_status })

  it('none: no badge', () => {
    expect(badgeFor(media('none'), [])).toBeNull()
  })

  it('queued or uploading: « Uploading… »', () => {
    expect(badgeFor(media('queued'), [])).toEqual({ tone: 'up', label: 'Uploading…', progress: null })
    expect(badgeFor(media('uploading'), [])).toEqual({ tone: 'up', label: 'Uploading…', progress: null })
  })

  it('with the progress of its upload in the list', () => {
    const list = [share({ stage: 'uploading', progress: 0.42 }), share({ id: 2, media_id: 8, stage: 'uploading', progress: 0.9 })]
    expect(badgeFor(media('uploading'), list)).toEqual({ tone: 'up', label: 'Uploading…', progress: 0.42 })
    // Not uploading yet: no progress.
    expect(badgeFor(media('queued'), [share({ stage: 'copying', progress: 0.5 })])).toEqual({
      tone: 'up',
      label: 'Uploading…',
      progress: null,
    })
  })

  it('waiting for the game to end: « Waiting », no progress', () => {
    const held = [share({ stage: 'uploading', progress: 0, waits_for_game: true })]
    expect(badgeFor(media('queued'), held)).toEqual({ tone: 'up', label: 'Waiting', progress: null })
  })

  it('a share just asked shows before the media is updated', () => {
    expect(badgeFor(media('none'), [share({ stage: 'pending' })])?.label).toBe('Uploading…')
    expect(badgeFor(media('done'), [share({ stage: 'uploading', progress: 0.1 })])?.tone).toBe('up')
  })

  it('done: « Shared »; failed: « Failed »', () => {
    expect(badgeFor(media('done'), [])).toEqual({ tone: 'ok', label: 'Shared', progress: null })
    expect(badgeFor(media('failed'), [])).toEqual({ tone: 'ko', label: 'Failed', progress: null })
    // A share over does not change what the media says.
    expect(badgeFor(media('done'), [share({ stage: 'cancelled' })])?.tone).toBe('ok')
  })
})

describe('stages', () => {
  it('each stage has its label', () => {
    const labels: Record<ShareStage, string> = {
      pending: 'Waiting',
      copying: 'Preparing',
      uploading: 'Uploading',
      linking: 'Getting link…',
      publishing: 'Making public',
      done: 'Shared',
      failed: 'Failed',
      cancelled: 'Canceled',
    }
    for (const [stage, label] of Object.entries(labels)) expect(stageLabel(stage as ShareStage)).toBe(label)
  })

  it('each stage has its French label when the app speaks French', () => {
    speak('fr')
    const labels: Record<ShareStage, string> = {
      pending: 'En attente',
      copying: 'Préparation',
      uploading: 'Envoi',
      linking: 'Lien…',
      publishing: 'Mise en publique',
      done: 'Partagé',
      failed: 'Échec',
      cancelled: 'Annulé',
    }
    for (const [stage, label] of Object.entries(labels)) expect(stageLabel(stage as ShareStage)).toBe(label)
  })
})

describe('a line of the « Partages » panel', () => {
  it('in progress: the stage, with the percentage while copying or sending', () => {
    expect(shareStatus(share({ stage: 'pending' }))).toEqual({ tone: null, text: 'Waiting' })
    expect(shareStatus(share({ stage: 'copying', progress: 0.304 }))).toEqual({ tone: null, text: 'Preparing 30%' })
    expect(shareStatus(share({ stage: 'uploading', progress: 0.42 }))).toEqual({ tone: null, text: 'Uploading 42%' })
    expect(shareStatus(share({ stage: 'linking' }))).toEqual({ tone: null, text: 'Getting link…' })
  })

  it('in French: the percentage written the French way', () => {
    speak('fr')
    expect(spaces(shareStatus(share({ stage: 'uploading', progress: 0.42 })).text)).toBe('Envoi 42 %')
    expect(shareStatus(share({ stage: 'pending' }))).toEqual({ tone: null, text: 'En attente' })
  })

  it('waiting for the YouTube account: said, before anything else', () => {
    const held = share({ destination: 'youtube', stage: 'uploading', waits_for_account: true, error: 'x', next_try_ms: 5 })
    expect(shareStatus(held)).toEqual({ tone: null, text: 'Waiting for your sign-in' })
    expect(badgeFor({ id: 7, upload_status: 'uploading' }, [held])).toEqual({ tone: 'up', label: 'Waiting', progress: null })
    speak('fr')
    expect(shareStatus(held).text).toBe('Reconnectez-vous')
  })

  it('waiting for the game to end: said, never « Uploading 0% »', () => {
    expect(shareStatus(share({ stage: 'uploading', waits_for_game: true }))).toEqual({
      tone: null,
      text: 'Waiting for the game to end',
    })
  })

  it('waiting for another try: why, when, and which try', () => {
    const at = new Date(2026, 11, 13, 21, 42).getTime()
    const line = shareStatus(share({ stage: 'uploading', error: 'Serveur injoignable', next_try_ms: at, attempts: 3 }))
    expect(line).toEqual({ tone: null, text: `Serveur injoignable · retrying at ${hhmm(at)} (3/8)` })
    speak('fr')
    expect(shareStatus(share({ stage: 'uploading', error: 'Serveur injoignable', next_try_ms: at, attempts: 3 }))).toEqual({
      tone: null,
      text: `Serveur injoignable · nouvel essai à ${hhmm(at, 'fr')} (3/8)`,
    })
  })

  it('done: the note or the time; Discord is ready to paste', () => {
    const at = new Date(2026, 11, 13, 21, 7).getTime()
    expect(shareStatus(share({ stage: 'done', updated_ms: at, url: 'https://x' }))).toEqual({
      tone: 'ok',
      text: `Shared · ${hhmm(at)}`,
    })
    expect(shareStatus(share({ stage: 'done', updated_ms: at, note: 'la vidéo est restée privée (2FA)' }))).toEqual({
      tone: 'ok',
      text: `Shared · la vidéo est restée privée (2FA) · ${hhmm(at)}`,
    })
    expect(shareStatus(share({ stage: 'done', destination: 'discord' }))).toEqual({ tone: 'ok', text: 'Ready to paste' })
  })

  it('done public: said so', () => {
    const at = new Date(2026, 11, 13, 21, 7).getTime()
    expect(shareStatus(share({ stage: 'done', updated_ms: at, url: 'https://x', public: true }))).toEqual({
      tone: 'ok',
      text: `Shared · public · ${hhmm(at)}`,
    })
  })

  it('failed with its reason; cancelled', () => {
    expect(shareStatus(share({ stage: 'failed', error: "votre Fireshare n'accepte pas les images" }))).toEqual({
      tone: 'ko',
      text: "Failed: votre Fireshare n'accepte pas les images",
    })
    expect(shareStatus(share({ stage: 'failed' }))).toEqual({ tone: 'ko', text: 'Failed' })
    expect(shareStatus(share({ stage: 'cancelled' }))).toEqual({ tone: null, text: 'Canceled' })
  })
})

describe('the list of the panel', () => {
  it('a change replaces its share and comes first; a new one is added; the oldest leave past the limit', () => {
    const list = [share({ id: 1, updated_ms: 30 }), share({ id: 2, updated_ms: 20 }), share({ id: 3, updated_ms: 10 })]
    expect(mergeShare(list, share({ id: 3, updated_ms: 40, stage: 'uploading' }), 50).map((s) => [s.id, s.stage])).toEqual([
      [3, 'uploading'],
      [1, 'pending'],
      [2, 'pending'],
    ])
    expect(mergeShare(list, share({ id: 4, updated_ms: 50 }), 3).map((s) => s.id)).toEqual([4, 1, 2])
  })

  it('an older event does not overwrite a newer state', () => {
    const list = [share({ id: 1, updated_ms: 30, stage: 'done' })]
    expect(mergeShare(list, share({ id: 1, updated_ms: 20, stage: 'uploading' }), 50)[0].stage).toBe('done')
  })

  it('in progress first, then the recent ones', () => {
    const list = [
      share({ id: 1, stage: 'done' }),
      share({ id: 2, stage: 'uploading' }),
      share({ id: 3, stage: 'failed' }),
      share({ id: 4, stage: 'pending' }),
    ]
    const { open, recent } = splitShares(list)
    expect(open.map((s) => s.id)).toEqual([2, 4])
    expect(recent.map((s) => s.id)).toEqual([1, 3])
  })
})

describe('clearing the panel', () => {
  const list = [
    share({ id: 1, stage: 'done' }),
    share({ id: 2, stage: 'uploading' }),
    share({ id: 3, stage: 'failed' }),
    share({ id: 4, stage: 'pending' }),
    share({ id: 5, stage: 'cancelled' }),
    share({ id: 6, stage: 'linking' }),
  ]

  it('history counts every share over; unavailable, the failed and cancelled ones', () => {
    expect(clearable(list)).toEqual({ history: 3, unavailable: 2 })
    expect(clearable([share({ stage: 'publishing' })])).toEqual({ history: 0, unavailable: 0 })
    expect(clearable([])).toEqual({ history: 0, unavailable: 0 })
  })

  it('removes only the ids given, the order kept', () => {
    expect(removeShares(list, [3, 5, 99]).map((s) => s.id)).toEqual([1, 2, 4, 6])
    expect(removeShares(list, []).map((s) => s.id)).toEqual([1, 2, 3, 4, 5, 6])
  })
})

describe('after a clear of the panel', () => {
  it('reads the list again once the shares are cleared, so those beyond the first shown come up', async () => {
    const steps: string[] = []
    const n = await clearShares(
      async () => {
        steps.push('clear')
        return [3, 5]
      },
      (ids) => steps.push(`drop ${ids.join(',')}`),
      async () => {
        steps.push('reload')
      },
    )
    expect(n).toBe(2)
    expect(steps).toEqual(['clear', 'drop 3,5', 'reload'])
  })

  it('reads the list again even when nothing went (another window may have cleared)', async () => {
    const steps: string[] = []
    const n = await clearShares(
      async () => [],
      () => steps.push('drop'),
      async () => {
        steps.push('reload')
      },
    )
    expect(n).toBe(0)
    expect(steps).toEqual(['drop', 'reload'])
  })

  it('does not read the list again when the clear failed, and says why', async () => {
    let reloaded = false
    const failing = clearShares(
      async () => Promise.reject('Les partages n’ont pas pu être effacés'),
      () => {},
      async () => {
        reloaded = true
      },
    )
    await expect(failing).rejects.toBe('Les partages n’ont pas pu être effacés')
    expect(reloaded).toBe(false)
  })

  const button = (name: string, disabled = false, isConnected = true) => ({ name, disabled, isConnected })
  const heading = { name: 'heading' }

  it('keeps the focus on the button used while it is still there and enabled', () => {
    const used = button('unavailable')
    expect(focusAfterClear([used, button('history')], heading)).toBe(used)
  })

  it('moves the focus to the button that stays when the one used went disabled', () => {
    const stays = button('history')
    expect(focusAfterClear([button('unavailable', true), stays], heading)).toBe(stays)
    // « Effacer » confirmed: the confirmation is gone, « Effacer l'historique » is back.
    const history = button('history')
    expect(focusAfterClear([undefined, history, button('unavailable')], heading)).toBe(history)
  })

  it('falls back on the panel heading when no button is left to take it', () => {
    expect(focusAfterClear([button('unavailable', true), button('history', true)], heading)).toBe(heading)
    expect(focusAfterClear([button('history', false, false), undefined], heading)).toBe(heading)
  })
})

describe('« Partager (n) »', () => {
  const started: ShareManyResult = { kind: 'queued', batch: 3, count: 2, name: null }

  it('asks the core once for them all', async () => {
    const calls: unknown[] = []
    const result = await requestShareMany([4, 5], 'discord', {
      start: async (...args) => (calls.push(args), started),
      acceptPublic: async () => {},
      confirmPublic: async () => true,
    })
    expect(result).toEqual(started)
    expect(calls).toEqual([[[4, 5], 'discord', null]])
  })

  it('asks the « fichier public » warning once, then asks again', async () => {
    const answers: ShareManyResult[] = [{ kind: 'needs_public_ok', batch: null, count: 0, name: 'catbox.moe' }, started]
    const accepted: string[] = []
    const result = await requestShareMany([4, 5], 'sxcu:catbox.moe', {
      start: async () => answers.shift()!,
      acceptPublic: async (name) => void accepted.push(name),
      confirmPublic: async () => true,
    })
    expect(result).toEqual(started)
    expect(accepted).toEqual(['catbox.moe'])
  })

  it('declined: nothing asked again', async () => {
    let starts = 0
    const result = await requestShareMany([4, 5], 'sxcu:catbox.moe', {
      start: async () => (starts++, { kind: 'needs_public_ok', batch: null, count: 0, name: 'catbox.moe' }),
      acceptPublic: async () => {},
      confirmPublic: async () => false,
    })
    expect(result).toBeNull()
    expect(starts).toBe(1)
  })
})

describe('the notice of a batch over', () => {
  const batch = (change: Partial<ShareBatch> = {}): ShareBatch => ({
    batch: 1,
    done: 2,
    failed: 0,
    links: ['https://clips.example.com/w/1', 'https://clips.example.com/w/2'],
    files: 0,
    files_copied: 0,
    album: false,
    album_url: null,
    ...change,
  })

  it('says the links copied, and the failures', () => {
    expect(batchNotice(batch())).toEqual({ text: '2 links copied, one per line', action: null, label: null })
    expect(batchNotice(batch({ failed: 1 })).text).toBe('2 links copied, one per line · 1 failed (see Shares)')
    expect(batchNotice(batch({ done: 0, failed: 2, links: [] })).text).toBe('None of the shares went through (see Shares)')
  })

  it('offers a catbox.moe album, then gives its link', () => {
    expect(batchNotice(batch({ album: true }))).toMatchObject({ action: 'album', label: 'Create a catbox.moe album' })
    const made = batchNotice(batch({ album: true, album_url: 'https://catbox.moe/c/x1' }))
    expect(made).toEqual({ text: 'Album link copied: https://catbox.moe/c/x1', action: null, label: null })
  })

  it('copies the Discord files ten at a time', () => {
    const three = batchNotice(batch({ links: [], done: 3, files: 3, files_copied: 3 }))
    expect(three).toEqual({ text: '3 files copied: paste them in one Discord message', action: null, label: null })
    const first = batchNotice(batch({ links: [], done: 23, files: 23, files_copied: 10 }))
    expect(first).toEqual({
      text: 'Files 1–10 of 23 copied: paste them in one Discord message',
      action: 'next',
      label: 'Copy files 11–20 of 23',
    })
    const last = batchNotice(batch({ links: [], done: 23, files: 23, files_copied: 23 }))
    expect(last).toMatchObject({ text: 'Files 14–23 of 23 copied: paste them in one Discord message', action: null })
  })

  it('links and files together: the links copied, the files on demand', () => {
    const mixed = batchNotice(batch({ done: 3, files: 1, files_copied: 0 }))
    expect(mixed).toEqual({ text: '2 links copied, one per line', action: 'next', label: 'Copy the files for Discord' })
  })

  it('is said in French when the app is', () => {
    speak('fr')
    expect(batchNotice(batch({ failed: 1, album: true }))).toEqual({
      text: '2 liens copiés, un par ligne · 1 échec (voir Partages)',
      action: 'album',
      label: 'Créer un album catbox.moe',
    })
  })
})