// The frame of the window speaks the language of the app: English by
// default, French once the app says so (rendered as the server would).

import { render } from 'svelte/server'
import { afterEach, describe, expect, it } from 'vitest'

import StatusBanner from '../lib/StatusBanner.svelte'
import { speak } from '../lib/testLanguage'
import type { EngineStatus } from '../lib/types'
import LeaveSettings from './LeaveSettings.svelte'

afterEach(() => speak('en'))

const noop = () => {}
const text = (html: string) => html.replace(/<!--[^]*?-->/g, '').replace(/&#39;/g, "'")

describe('the frame of the window', () => {
  it('asks before leaving unsaved settings, in English then in French', () => {
    const props = { onleave: noop, onclose: noop }
    const english = text(render(LeaveSettings, { props }).body)
    expect(english).toContain('Leave without saving?')
    expect(english).toContain('Your changes to the settings will be lost.')
    speak('fr')
    const french = text(render(LeaveSettings, { props }).body)
    expect(french).toContain('Quitter sans enregistrer ?')
    expect(french).toContain('Annuler')
  })

  it('says the state of the engine in the language in use', () => {
    const status: EngineStatus = {
      running: true,
      error: null,
      game: null,
      game_exe: null,
      buffer: null,
      pending_settings: false,
    }
    const props = { status, hotkeys: null }
    expect(text(render(StatusBanner, { props }).body)).toContain('Waiting for a game.')
    speak('fr')
    expect(text(render(StatusBanner, { props }).body)).toContain("En attente d'un jeu.")
  })
})
