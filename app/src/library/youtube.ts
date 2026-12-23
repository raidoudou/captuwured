// The dialog that sends a clip to YouTube, without the page: what YouTube
// takes, as the core checks it again (`VideoMeta::check` of
// `clipper-upload/src/youtube.rs`).

import type { SoundChoice, VideoMeta, YoutubeDraft, YoutubeVisibility } from '../lib/types'

/// Longest title, in UTF-16 units (an emoji counts for two).
export const MAX_TITLE = 100
/// Longest description, in bytes.
export const MAX_DESCRIPTION = 5000

/// What the fields of the dialog hold.
export interface YoutubeForm {
  title: string
  description: string
  visibility: YoutubeVisibility
  /// Empty: the copy keeps its own sound, nothing to choose.
  sounds: SoundChoice[]
  sound: SoundChoice | null
  made_for_kids: boolean
}

export const formOf = (draft: YoutubeDraft): YoutubeForm => ({
  title: draft.title,
  description: draft.description,
  visibility: draft.visibility,
  sounds: draft.sounds,
  sound: draft.sound,
  made_for_kids: false,
})

const hasSign = (text: string) => /[<>]/.test(text)

export function titleProblem(title: string): 'empty' | 'long' | 'sign' | null {
  const text = title.trim()
  if (!text) return 'empty'
  if (hasSign(text)) return 'sign'
  return text.length > MAX_TITLE ? 'long' : null
}

export function descriptionProblem(text: string): 'long' | 'sign' | null {
  if (hasSign(text)) return 'sign'
  return new TextEncoder().encode(text).length > MAX_DESCRIPTION ? 'long' : null
}

export function canSend(form: YoutubeForm): boolean {
  const heard = form.sounds.length === 0 || form.sound !== null
  return heard && titleProblem(form.title) === null && descriptionProblem(form.description) === null
}

export const metaOf = (form: YoutubeForm): VideoMeta => ({
  title: form.title.trim(),
  description: form.description,
  visibility: form.visibility,
  made_for_kids: form.made_for_kids,
})
