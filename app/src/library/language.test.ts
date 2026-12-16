// The pages of the library speak the language of the app: English by
// default, French once the app says so (rendered as the server would).

import { render } from 'svelte/server'
import { afterEach, describe, expect, it } from 'vitest'

import { speak } from '../lib/testLanguage'
import GamePage from '../games/GamePage.svelte'
import ConfirmDelete from './ConfirmDelete.svelte'
import SharesPanel from './SharesPanel.svelte'

afterEach(() => speak('en'))

const noop = () => {}
const text = (html: string) => html.replace(/<!--[^]*?-->/g, '').replace(/&#39;/g, "'")

describe('the dialogs and panels of the library', () => {
  it('ask before the recycle bin, in English then in French', () => {
    const props = { count: 2, onconfirm: noop, onclose: noop }
    expect(text(render(ConfirmDelete, { props }).body)).toContain('Move 2 items to the Recycle Bin?')
    speak('fr')
    const french = text(render(ConfirmDelete, { props }).body)
    expect(french).toContain('Mettre 2 éléments à la corbeille ?')
    expect(french).toContain('Annuler')
  })

  it('say the French singular for one item', () => {
    speak('fr')
    expect(text(render(ConfirmDelete, { props: { count: 1, onconfirm: noop, onclose: noop } }).body)).toContain(
      'Mettre 1 élément à la corbeille ?',
    )
  })

  it('show an empty « Shares » panel in the language in use', () => {
    const props = {
      shares: [],
      media: new Map(),
      oncancel: noop,
      onretry: noop,
      oncopy: noop,
      onshow: noop,
      onclear: async () => 0,
      onclose: noop,
    }
    expect(text(render(SharesPanel, { props }).body)).toContain('No shares yet.')
    speak('fr')
    const french = text(render(SharesPanel, { props }).body)
    expect(french).toContain("Aucun partage pour l'instant.")
    expect(french).toContain("Effacer l'historique")
  })
})

describe('the page of a game', () => {
  const tile = { game: 'Bureau', count: 1200, bytes: 12_300_000, exe: null, icon: null, cover: null, latest: null }

  it('names the desktop and counts its media in the language in use', () => {
    const props = { tile, tab: 'media' as const, ontab: noop, onback: noop }
    const english = text(render(GamePage, { props }).body)
    expect(english).toContain('Desktop')
    expect(english).toContain('1,200 items · 12.3 MB')
    speak('fr')
    const french = text(render(GamePage, { props }).body)
    expect(french).toContain('Bureau')
    expect(french.replace(/\s/g, ' ')).toContain('1 200 éléments · 12,3 Mo')
    expect(french).toContain('Médias')
  })
})
