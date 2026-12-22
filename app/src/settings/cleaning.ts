// The cleaning assistant: what is shown under each of its tabs.

import type { CleaningReason, CleaningSuggestion } from '../lib/types'

export type Tab = 'all' | 'duplicates' | 'old' | 'poor' | 'large'

/// In the order they are shown, after « All ».
export const TABS = ['duplicates', 'old', 'poor', 'large'] as const

const TAB_OF: Record<CleaningReason, Exclude<Tab, 'all'>> = {
  same_file: 'duplicates',
  same_moment: 'duplicates',
  alike: 'duplicates',
  old: 'old',
  tiny: 'poor',
  short: 'poor',
  blank: 'poor',
  large: 'large',
}

/// Those of `list` under `tab`.
export const under = (list: CleaningSuggestion[], tab: Tab): CleaningSuggestion[] =>
  tab === 'all' ? list : list.filter((s) => s.reasons.some((reason) => TAB_OF[reason] === tab))

/// `list` once `gone` is removed: a media whose twin is gone is no longer a
/// duplicate, and stays for its other reasons only.
export const without = (list: CleaningSuggestion[], gone: Set<number>): CleaningSuggestion[] =>
  list
    .filter((s) => !gone.has(s.item.id))
    .map((s) =>
      s.same_as && gone.has(s.same_as.id)
        ? { ...s, same_as: null, reasons: s.reasons.filter((reason) => TAB_OF[reason] !== 'duplicates') }
        : s,
    )
    .filter((s) => s.reasons.length)

/// How heavy those of `list` with one of `ids` are.
export const weightOf = (list: CleaningSuggestion[], ids: { has(id: number): boolean }): number =>
  list.reduce((sum, { item }) => (ids.has(item.id) ? sum + item.bytes : sum), 0)

/// `choices`, with `value` when `config.toml` holds another one.
export const withValue = (choices: number[], value: number): number[] =>
  choices.includes(value) ? choices : [...choices, value].sort((a, b) => a - b)