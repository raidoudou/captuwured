import { afterEach, describe, expect, it } from 'vitest'

import settingsViewFixture from './fixtures/settings_view.json'
import shareSettingsFixture from './fixtures/share_settings.json'
import {
  DISCORD_LIMITS,
  applyShareForm,
  destinationLabel,
  destinationOptions,
  discordLimitOptions,
  httpWarning,
  importSxcu,
  missingSecrets,
  previewLines,
  isShareDirty,
  publicWarning,
  rebaseShare,
  toShareForm,
  validateShare,
  type ImportDeps,
  type ShareForm,
} from './shareForm'
import sxcuPreviewFixture from './fixtures/sxcu_preview.json'
import { speak } from './testLanguage'
import type { Config, SettingsView, ShareSettingsView, SxcuPreview, UploaderView } from './types'

afterEach(() => speak('en'))

/// `Config::default()`, as `settings_get` sends it (contract fixture).
const defaults = () => structuredClone((settingsViewFixture as SettingsView).config!)

/// A config with every share value set.
function configured(): Config {
  const config = defaults()
  config.share = {
    default_destination: 'sxcu:Zipline',
    fireshare_url: 'https://clips.example.com',
    fireshare_user: 'admin',
    discord_limit_mib: 50,
    upload_limit_mbps: 2.5,
    public_ok: ['catbox.moe'],
    youtube_channel: null,
    youtube_visibility: null,
  }
  config.profile.fireshare_public = true
  return config
}

describe('toShareForm / applyShareForm', () => {
  it('give back the default config untouched', () => {
    const config = defaults()
    expect(applyShareForm(toShareForm(config), config)).toEqual(config)
  })

  it('give back a config with every share value set', () => {
    const config = configured()
    const form = toShareForm(config)
    expect(form).toEqual({
      default_destination: 'sxcu:Zipline',
      fireshare_url: 'https://clips.example.com',
      fireshare_user: 'admin',
      fireshare_public: true,
      discord_limit_mib: 50,
      upload_limit_mbps: 2.5,
    })
    expect(applyShareForm(form, config)).toEqual(config)
  })

  it('show an address and a user left out as empty fields, and write them back as none', () => {
    const config = defaults()
    const form = toShareForm(config)
    expect(form.fireshare_url).toBe('')
    expect(form.fireshare_user).toBe('')
    form.fireshare_url = '  https://clips.example.com/  '
    form.fireshare_user = ' raid '
    const share = applyShareForm(form, config).share
    expect(share.fireshare_url).toBe('https://clips.example.com/')
    expect(share.fireshare_user).toBe('raid')
    form.fireshare_url = '   '
    form.fireshare_user = ''
    expect(applyShareForm(form, config).share).toEqual(config.share)
  })

  it('write the default visibility to `[profile]` only once changed', () => {
    const config = defaults()
    const form = toShareForm(config)
    expect(form.fireshare_public).toBe(false)
    expect('fireshare_public' in applyShareForm(form, config).profile).toBe(false)
    form.fireshare_public = true
    expect(applyShareForm(form, config).profile.fireshare_public).toBe(true)
  })

  it('keep the warnings accepted, which the form does not show', () => {
    const config = configured()
    const form = toShareForm(config)
    form.discord_limit_mib = 100
    expect(applyShareForm(form, config).share.public_ok).toEqual(['catbox.moe'])
  })
})

describe('no secret in the form', () => {
  it('has no field for the token, the password or a header value', () => {
    const form = toShareForm(configured())
    for (const key of Object.keys(form)) expect(key).not.toMatch(/token|pass|secret|key|auth|hash/i)
  })

  it('does not take the secrets saved, even when the view has them', () => {
    const view = structuredClone(shareSettingsFixture as ShareSettingsView)
    const config = { ...defaults(), share: view.config }
    const text = JSON.stringify(toShareForm(config))
    expect(text).not.toMatch(/token|password|_set/i)
  })
})

describe('isShareDirty', () => {
  it('is false for the form as read', () => {
    expect(isShareDirty(toShareForm(configured()), toShareForm(configured()))).toBe(false)
  })

  it('sees a change of any field', () => {
    const saved = toShareForm(configured())
    const changes: ((f: ShareForm) => void)[] = [
      (f) => (f.default_destination = 'discord'),
      (f) => (f.fireshare_url = 'https://other.example.com'),
      (f) => (f.fireshare_user = 'raid'),
      (f) => (f.fireshare_public = false),
      (f) => (f.discord_limit_mib = 500),
      (f) => (f.upload_limit_mbps = 10),
    ]
    for (const change of changes) {
      const form = structuredClone(saved)
      change(form)
      expect(isShareDirty(form, saved)).toBe(true)
    }
  })
})

describe('rebaseShare', () => {
  it('keeps the edits and takes the rest from the settings saved meanwhile', () => {
    const before = toShareForm(defaults())
    const form = { ...before, discord_limit_mib: 100 }
    const after = { ...before, fireshare_url: 'https://clips.example.com' }
    expect(rebaseShare(form, before, after)).toEqual({
      ...before,
      discord_limit_mib: 100,
      fireshare_url: 'https://clips.example.com',
    })
  })
})

describe('validateShare', () => {
  it('finds nothing wrong with the defaults, nor with no address', () => {
    expect(validateShare(toShareForm(defaults()))).toEqual({})
    expect(validateShare(toShareForm(configured()))).toEqual({})
  })

  it('takes an http(s) address with a host, a port and a path', () => {
    const form = toShareForm(defaults())
    for (const url of ['https://clips.example.com', 'HTTP://192.168.1.10:8080/', ' https://a.b/fireshare ']) {
      expect(validateShare({ ...form, fireshare_url: url })).toEqual({})
    }
  })

  it('refuses an address without http(s), without a host, with a user or with spaces', () => {
    const form = toShareForm(defaults())
    const cases: [string, string][] = [
      ['clips.example.com', 'An address starting with https:// (or http://).'],
      ['ftp://clips.example.com', 'An address starting with https:// (or http://).'],
      ['https://', 'The server name is missing after https://.'],
      ['https://admin:pass@clips.example.com', 'No user name or password in the address.'],
      ['https://clips.example.com/a b', "The address can't contain spaces."],
    ]
    for (const [url, message] of cases) {
      expect(validateShare({ ...form, fireshare_url: url })).toEqual({ fireshare_url: message })
    }
  })

  it('has the bounds of `ShareConfig::validate`', () => {
    const form = toShareForm(defaults())
    expect(validateShare({ ...form, discord_limit_mib: 1, upload_limit_mbps: 0.1 })).toEqual({})
    expect(validateShare({ ...form, discord_limit_mib: 2048, upload_limit_mbps: 1000 })).toEqual({})
    expect(validateShare({ ...form, discord_limit_mib: 0, upload_limit_mbps: 0.05 })).toEqual({
      discord_limit_mib: 'Between 1 and 2048 MiB.',
      upload_limit_mbps: 'Between 0.1 and 1000 MB/s.',
    })
    expect(
      validateShare({ ...form, discord_limit_mib: 20.5, upload_limit_mbps: null as unknown as number }),
    ).toEqual({
      discord_limit_mib: 'Between 1 and 2048 MiB.',
      upload_limit_mbps: 'Between 0.1 and 1000 MB/s.',
    })
  })
})

describe('httpWarning', () => {
  it('warns for an address in http://, whatever its case', () => {
    expect(httpWarning('http://192.168.1.10:8080')).toBe(true)
    expect(httpWarning(' HTTP://nas.local ')).toBe(true)
  })

  it('says nothing for https:// or no address', () => {
    expect(httpWarning('https://clips.example.com')).toBe(false)
    expect(httpWarning('')).toBe(false)
  })
})

describe('Discord limits', () => {
  it('are the choices of the plan, the free one first', () => {
    expect(DISCORD_LIMITS).toEqual([20, 50, 100, 950])
    expect(discordLimitOptions(50)).toEqual([
      { value: 20, label: 'Free (20 MiB)' },
      { value: 50, label: '50 MiB (Nitro Basic, boost level 2)' },
      { value: 100, label: '100 MiB (boost level 3)' },
      { value: 950, label: '950 MiB (Nitro)' },
    ])
  })

  it('add the value of the file when it is another one', () => {
    expect(discordLimitOptions(25).map((o) => o.label)).toEqual([
      'Free (20 MiB)',
      '25 MiB',
      '50 MiB (Nitro Basic, boost level 2)',
      '100 MiB (boost level 3)',
      '950 MiB (Nitro)',
    ])
  })

  it('are said in French when the app is', () => {
    speak('fr')
    expect(discordLimitOptions(25).map((o) => o.label)).toEqual([
      'Gratuit (20 Mio)',
      '25 Mio',
      '50 Mio (Nitro Basic, boost niveau 2)',
      '100 Mio (boost niveau 3)',
      '950 Mio (Nitro)',
    ])
    expect(validateShare({ ...toShareForm(defaults()), discord_limit_mib: 0, upload_limit_mbps: 0.05 })).toEqual({
      discord_limit_mib: 'Entre 1 et 2048 Mio.',
      upload_limit_mbps: 'Entre 0,1 et 1000 Mo/s.',
    })
  })
})

describe('destinations', () => {
  it('have their names', () => {
    expect(destinationLabel('fireshare')).toBe('Fireshare')
    expect(destinationLabel('discord')).toBe('Copy for Discord')
    expect(destinationLabel('sxcu:catbox.moe')).toBe('catbox.moe')
  })

  it('are Fireshare, Discord, catbox.moe, then the uploaders imported', () => {
    expect(destinationOptions(['Zipline', 'aaa'], 'fireshare')).toEqual([
      { value: 'fireshare', label: 'Fireshare' },
      { value: 'discord', label: 'Copy for Discord' },
      { value: 'sxcu:catbox.moe', label: 'catbox.moe' },
      { value: 'sxcu:Zipline', label: 'Zipline' },
      { value: 'sxcu:aaa', label: 'aaa' },
    ])
  })

  it('keep an uploader removed since, said as such', () => {
    expect(destinationOptions([], 'sxcu:Zipline').at(-1)).toEqual({
      value: 'sxcu:Zipline',
      label: 'Zipline (not found)',
    })
  })
})

describe('publicWarning', () => {
  it('names a ShareX host whose warning is not accepted, for an automatic upload', () => {
    expect(publicWarning('sxcu:catbox.moe', true, [])).toBe('catbox.moe')
    expect(publicWarning('sxcu:Zipline', true, ['catbox.moe'])).toBe('Zipline')
  })

  it('says nothing once accepted, without an automatic upload, or for Fireshare and Discord', () => {
    expect(publicWarning('sxcu:catbox.moe', true, ['catbox.moe'])).toBeNull()
    expect(publicWarning('sxcu:catbox.moe', false, [])).toBeNull()
    expect(publicWarning('fireshare', true, [])).toBeNull()
    expect(publicWarning('discord', true, [])).toBeNull()
    expect(publicWarning(undefined, true, [])).toBeNull()
  })
})

describe('missingSecrets', () => {
  it('lists the secret fields not saved, field by field', () => {
    expect(missingSecrets({ secrets: ['Authorization', 'apikey'], secrets_saved: ['apikey'] })).toEqual(['Authorization'])
    expect(missingSecrets({ secrets: ['Authorization'], secrets_saved: ['Authorization'] })).toEqual([])
  })
})

describe('previewLines', () => {
  const preview = (): SxcuPreview => structuredClone(sxcuPreviewFixture as SxcuPreview)

  it('say where it sends and which secrets go to Windows, by name', () => {
    expect(previewLines(preview())).toEqual({
      where: 'POST https://zipline.example.com · form (multipart)',
      secrets: '1 secret (Authorization) will go to Windows Credential Manager, never to a file.',
      warning: null,
    })
    expect(previewLines({ ...preview(), secrets: ['a', 'b'] }).secrets).toBe(
      '2 secrets (a, b) will go to Windows Credential Manager, never to a file.',
    )
  })

  it('are said in French when the app is', () => {
    speak('fr')
    expect(previewLines(preview())).toEqual({
      where: 'POST https://zipline.example.com · formulaire (multipart)',
      secrets:
        "1 secret (Authorization) ira dans le Gestionnaire d'identification de Windows, jamais dans un fichier.",
      warning: null,
    })
  })

  it('warn of a replacement, and refuse the name of catbox.moe', () => {
    expect(previewLines({ ...preview(), replaces: true }).warning).toBe(
      'The uploader Zipline, already imported, will be replaced along with its secrets.',
    )
    expect(previewLines({ ...preview(), name: 'catbox.moe', builtin: true }).warning).toMatch(
      /^catbox\.moe is already built into the app/,
    )
    expect(previewLines({ ...preview(), secrets: [], body: 'binary', method: 'PUT' })).toMatchObject({
      where: 'PUT https://zipline.example.com · raw file',
      secrets: 'No secrets.',
    })
  })
})

describe('importSxcu', () => {
  const uploader: UploaderView = {
    name: 'Zipline',
    url: 'https://zipline.example.com/api/upload',
    secrets: ['Authorization'],
    secrets_saved: ['Authorization'],
    addon: null,
  }

  function deps(answer: boolean, preview: SxcuPreview = structuredClone(sxcuPreviewFixture as SxcuPreview)) {
    const calls: string[] = []
    const d: ImportDeps = {
      pick: async () => (calls.push('pick'), 'D:\\Zipline.sxcu'),
      preview: async (path: string) => (calls.push(`preview ${path}`), preview),
      confirm: async (shown: SxcuPreview) => (calls.push(`confirm ${shown.name}`), answer),
      import: async (path: string) => (calls.push(`import ${path}`), uploader),
    }
    return { calls, deps: d }
  }

  it('shows the preview, then imports once confirmed', async () => {
    const { calls, deps: d } = deps(true)
    expect(await importSxcu(d)).toEqual({ kind: 'imported', uploader })
    expect(calls).toEqual(['pick', 'preview D:\\Zipline.sxcu', 'confirm Zipline', 'import D:\\Zipline.sxcu'])
  })

  it('imports nothing when cancelled, at the picker or in the dialog', async () => {
    const declined = deps(false)
    expect(await importSxcu(declined.deps)).toEqual({ kind: 'cancelled' })
    expect(declined.calls).not.toContain('import D:\\Zipline.sxcu')

    const none = deps(true)
    none.deps.pick = async () => null
    expect(await importSxcu(none.deps)).toEqual({ kind: 'cancelled' })
    expect(none.calls).toEqual([])
  })

  it('never imports a file named like catbox.moe', async () => {
    const preview = { ...(sxcuPreviewFixture as SxcuPreview), name: 'catbox.moe', builtin: true }
    const { calls, deps: d } = deps(true, preview)
    expect(await importSxcu(d)).toEqual({ kind: 'refused', preview })
    expect(calls.some((c) => c.startsWith('import'))).toBe(false)
  })
})