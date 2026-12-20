// What the pages of Add-ons show, in the language in use: the lines of
// Installed, the tabs and buttons of Store, and the warning of an add-on
// installed from a file. Call them from a `$derived`.

import { t } from '../lib/i18n.svelte'
import type {
  AddonOrigin,
  AddonType,
  FileInstallPreview,
  InstalledAddon,
  InstalledView,
  StoreAddon,
  StoreView,
} from '../lib/types'

/// The tabs of Add-ons.
export type AddonsTab = 'installed' | 'store'

/// The tabs of the store, in order. Themes and styles are left out for
/// this release (no add-on of either is published yet).
export const STORE_TABS: readonly AddonType[] = ['sharing', 'tool', 'language']

/// The types of add-on the app cannot install yet: their tab says so.
const COMING: readonly AddonType[] = ['style', 'tool']

/// « Update all (n) »; `null` (no button) without updates.
export function updateAllLabel(view: InstalledView): string | null {
  return view.updates > 0 ? t('addons.update_all', { count: view.updates }) : null
}

/// The tag after the name: Store, or Not verified (installed from a file).
export function originTag(addon: { origin: AddonOrigin }): { text: string; warn: boolean } {
  return addon.origin === 'file'
    ? { text: t('addons.origin.file'), warn: true }
    : { text: t('addons.origin.store'), warn: false }
}

export const typeName = (type: AddonType): string => t(`addons.type.${type}`)

/// The line under the name: type · version · state (· in use · note).
export function installedMeta(addon: InstalledAddon): string {
  const parts = [typeName(addon.type)]
  if (addon.update) {
    parts.push(t('addons.state.update', { from: addon.version, to: addon.update }))
  } else {
    parts.push(`v${addon.version}`)
    parts.push(addon.origin === 'file' ? t('addons.state.file') : t('addons.state.current'))
  }
  if (addon.in_use) parts.push(t('addons.state.in_use'))
  if (addon.note) parts.push(addon.note)
  return parts.join(' · ')
}

/// The add-ons of a tab of the store, or why it is empty.
export function storeTabContent(view: StoreView, tab: AddonType): { items: StoreAddon[]; empty: string | null } {
  const items = view.addons.filter((addon) => addon.type === tab)
  if (items.length) return { items, empty: null }
  return { items, empty: COMING.includes(tab) ? t('addons.store.later') : t('addons.store.empty') }
}

/// The button of a tile of the store.
export function storeAction(addon: StoreAddon): { label: string; disabled: boolean; primary: boolean } {
  switch (addon.availability) {
    case 'install':
      return { label: t('addons.install'), disabled: false, primary: true }
    case 'update':
      return { label: t('addons.update'), disabled: false, primary: true }
    case 'installed':
      return { label: t('addons.installed_ok'), disabled: true, primary: false }
    case 'needs_app':
      return { label: t('addons.needs_app', { version: addon.needs ?? '' }), disabled: true, primary: false }
  }
}

/// What the store says when it cannot be read: its two known errors in
/// words of the page, any other as the core says it.
export function storeError(error: unknown): string {
  if (typeof error === 'object' && error !== null && 'message' in error) {
    const { code, message } = error as { code?: string | null; message: string }
    if (code === 'addons.unreachable') return t('addons.store.unreachable')
    if (code === 'addons.signature') return t('addons.store.signature')
    return message
  }
  return String(error)
}

/// The text of the dialog of an add-on installed from a file.
export function fileDialogLines(preview: FileInstallPreview): string[] {
  const lines = [
    t('addons.file.what', { name: preview.name, version: preview.version, author: preview.author }),
    t('addons.file.warning'),
  ]
  // Installed from a file, it is never updated from the store again.
  if (preview.replaces?.origin === 'store') lines.push(t('addons.file.no_updates'))
  return lines
}

/// The question of the dialog: what is replaced, when something is.
export function fileDialogTitle(preview: FileInstallPreview): string {
  const replaces = preview.replaces
  if (!replaces) return t('addons.file.title')
  return replaces.origin === 'store'
    ? t('addons.file.title_replace_store', { name: replaces.name })
    : t('addons.file.title_replace', { name: replaces.name })
}
