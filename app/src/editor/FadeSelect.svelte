<script lang="ts">
  import { formatNumber, t } from '../lib/i18n.svelte'
  import Select from '../lib/Select.svelte'
  import type { EditState } from '../lib/types'
  import { FADES, setFades } from './edit'

  // « Fondu entrée/sortie »: one choice for both fades (picture and sound
  // together). In the sound section, or in the play bar for a clip without
  // sound (the page leaves the sound section out then).
  let { edit, oncommit }: { edit: EditState; oncommit: (next: EditState) => void } = $props()

  const uid = $props.id()

  /// None, then the lengths in seconds.
  let fades = $derived(
    FADES.map((ms) => ({
      value: ms,
      label: ms === 0 ? t('editor.fade.none') : t('editor.seconds', { value: formatNumber(ms / 1000) }),
    })),
  )
  /// Both fades have the same length (`setFades` writes them together).
  let fade = $derived(edit.fade_in_ms)
</script>

<span class="opt" data-part="fade-label" id="{uid}-fade">{t('editor.fade.label')}</span>
<Select class="fade" labelledby="{uid}-fade" value={fade} options={fades} onchange={(ms) => oncommit(setFades(edit, ms))} />

<style>
  @layer windows11 {
    .opt {
      font-size: 12.5px;
      color: var(--mut);
      white-space: nowrap;
    }

    :global(.sel.fade) {
      height: 28px;
      font-size: 12.5px;
    }
  }
</style>
