import { afterEach, describe, expect, it } from 'vitest'

import installedFixture from '../lib/fixtures/addons_installed.json'
import storeFixture from '../lib/fixtures/addons_store.json'
import previewFixture from '../lib/fixtures/addon_file_preview.json'
import { speak } from '../lib/testLanguage'
import type { FileInstallPreview, InstalledView, StoreAddon, StoreView } from '../lib/types'
import {
  STORE_TABS,
  fileDialogLines,
  fileDialogTitle,
  installedMeta,
  originTag,
  storeAction,
  storeError,
  storeTabContent,
  updateAllLabel,
} from './addons'

const installed = installedFixture as InstalledView
const store = storeFixture as StoreView
const preview = previewFixture as FileInstallPreview
const item = (id: string): StoreAddon => store.addons.find((a) => a.id === id)!

afterEach(() => speak('en'))

describe('Add-ons › Installed', () => {
  it('Update all hidden without updates', () => {
    expect(updateAllLabel(installed)).toBe('Update all (1)')
    expect(updateAllLabel({ ...installed, updates: 0 })).toBeNull()
  })

  it('says where each add-on comes from', () => {
    expect(originTag(installed.addons[0])).toEqual({ text: 'Store', warn: false })
    expect(originTag(installed.addons[1])).toEqual({ text: 'Not verified', warn: true })
  })

  it('tells the type, the version and the state', () => {
    const [sauge, discord, german] = installed.addons
    expect(installedMeta(sauge)).toBe('Theme · v1.0.0 → v1.1.0 available · in use')
    expect(installedMeta(discord)).toBe('Sharing · v1.0.0 · installed from a file, no automatic updates')
    expect(installedMeta(german)).toBe('Language · v1.0.0 · up to date · Hidden by languages\\de.json')
  })

  it('is in French when the app is', () => {
    speak('fr')
    expect(updateAllLabel(installed)).toBe('Tout mettre à jour (1)')
    expect(originTag(installed.addons[1]).text).toBe('Non vérifié')
    expect(installedMeta(installed.addons[0])).toBe('Thème · v1.0.0 → v1.1.0 disponible · utilisé')
  })
})

describe('Add-ons › Store', () => {
  it('has its tabs in order, no Themes or Styles for now, Tools to come', () => {
    expect(STORE_TABS).toEqual(['sharing', 'tool', 'language'])
    expect(storeTabContent(store, 'theme')).toEqual({
      items: [item('theme-sauge'), item('theme-nuit')],
      empty: null,
    })
    expect(storeTabContent(store, 'style')).toEqual({ items: [], empty: 'Coming later' })
    expect(storeTabContent(store, 'tool').empty).toBe('Coming later')
    expect(storeTabContent({ addons: [] }, 'sharing').empty).toBe('Nothing here yet')
  })

  it('offers what can be done with each add-on', () => {
    expect(storeAction(item('theme-nuit'))).toEqual({ label: 'Install', disabled: false, primary: true })
    expect(storeAction(item('theme-sauge'))).toEqual({ label: 'Update', disabled: false, primary: true })
    expect(storeAction(item('discord-webhook'))).toEqual({ label: 'Installed ✓', disabled: true, primary: false })
  })

  it('needs-app tile is disabled', () => {
    expect(storeAction(item('language-es'))).toEqual({
      label: 'Needs Captuwured 0.9.0',
      disabled: true,
      primary: false,
    })
  })

  it('Store shows the retry message', () => {
    expect(storeError({ code: 'addons.unreachable', message: 'x' })).toBe(
      'The store is not available right now. Check your connection, or try again later.',
    )
    expect(storeError({ code: 'addons.signature', message: 'x' })).toBe(
      "The store's list could not be verified. Nothing was installed.",
    )
    // Any other error: as the core says it.
    expect(storeError({ code: null, message: 'Disk full' })).toBe('Disk full')
    expect(storeError('Plain')).toBe('Plain')
  })
})

describe('the dialog of a file', () => {
  it('names the add-on, warns, and says what replacing it means', () => {
    expect(fileDialogTitle(preview)).toBe('Replace Sauge (from the store) with this file?')
    expect(fileDialogLines(preview)).toEqual([
      'Sauge 1.2.0, by Someone.',
      'This add-on does not come from the Captuwured store. It has not been checked by Raidtech. Install it only if you trust its author.',
      'It will no longer be updated from the store.',
    ])
    const fromFile = { ...preview, replaces: { ...preview.replaces!, origin: 'file' as const } }
    expect(fileDialogTitle(fromFile)).toBe('Replace Sauge with this file?')
    expect(fileDialogLines(fromFile)).toHaveLength(2)
    const fresh = { ...preview, replaces: null }
    expect(fileDialogTitle(fresh)).toBe('Install an add-on that is not verified?')
    expect(fileDialogLines(fresh)).toHaveLength(2)
    speak('fr')
    expect(fileDialogTitle(preview)).toBe('Remplacer Sauge (de la boutique) par ce fichier ?')
  })
})
