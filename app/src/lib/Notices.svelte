<script lang="ts" module>
  /// A notice under the state banner. `danger`: something failed or is
  /// missing; `info`: something is going on.
  export type Notice = {
    key: string
    tone: 'info' | 'danger'
    /// In bold, first.
    title?: string
    text?: string
    /// Under the text, smaller (a path, an English detail).
    detail?: string
    /// One line each: `name : reason`.
    lines?: { name: string; reason: string }[]
    action?: { label: string; run: () => void }
    /// A close button.
    dismiss?: () => void
  }
</script>

<script lang="ts">
  import Icon from './Icon.svelte'
  import { t } from './i18n.svelte'

  let { notices }: { notices: Notice[] } = $props()
</script>

{#each notices as notice (notice.key)}
  <div
    class="notice"
    class:danger={notice.tone === 'danger'}
    role={notice.tone === 'danger' ? 'alert' : 'status'}
    data-part="notice"
  >
    <Icon name={notice.tone === 'danger' ? 'warn' : 'info'} />
    <div class="body" data-part="notice-body">
      {#if notice.title}<b data-part="notice-title">{notice.title}</b>{/if}
      {#if notice.text}{notice.text}{/if}
      {#if notice.detail}<span class="detail" data-part="notice-detail">{notice.detail}</span>{/if}
      {#if notice.lines?.length}
        <ul data-part="notice-lines">
          {#each notice.lines as line, i (i)}<li><span class="name">{line.name}</span> : <span class="reason">{line.reason}</span></li>{/each}
        </ul>
      {/if}
    </div>
    {#if notice.action}
      <button class="btn" onclick={notice.action.run}>{notice.action.label}</button>
    {/if}
    {#if notice.dismiss}
      <button class="btn ghost close" data-part="notice-close" aria-label={t('common.close')} onclick={notice.dismiss}><Icon name="x" size={14} /></button>
    {/if}
  </div>
{/each}

<style>
  @layer windows11 {
    .notice {
      display: flex;
      align-items: flex-start;
      gap: 12px;
      margin: 8px 32px 0;
      padding: 10px 14px;
      background: var(--sub);
      border: 1px solid var(--line);
      border-radius: 5px;
      font-size: 13.5px;
    }

    .notice > :global(.ic) {
      margin-top: 2px;
      color: var(--mut);
    }

    .notice.danger {
      background: var(--danger-bg);
    }

    .notice.danger > :global(.ic) {
      color: var(--danger);
    }

    .body {
      flex: 1;
      min-width: 0;
    }

    b {
      font-weight: 600;
      margin-right: 4px;
    }

    ul {
      margin: 6px 0 0;
      padding-left: 18px;
    }

    .name {
      font-weight: 600;
    }

    .detail,
    .reason {
      color: var(--mut);
      font-size: 12.5px;
    }

    .detail {
      display: block;
      margin-top: 2px;
      word-break: break-all;
    }

    .close {
      height: 24px;
      padding: 0 6px;
      color: var(--mut);
    }
  }
</style>
