<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'

  // `config.toml` cannot be read: no form (saving it would replace the
  // user's settings with the defaults), the reason with its line and
  // column, and the ways out.
  let {
    error,
    configFile,
    busy,
    onopen,
    onreload,
    onreset,
  }: {
    error: string
    configFile: string
    /// An action is running: the buttons wait.
    busy: boolean
    onopen: () => void
    onreload: () => void
    onreset: () => void
  } = $props()
</script>

<section class="state" aria-labelledby="config-error-t" aria-busy={busy} data-part="config-error">
  <Icon name="warn" size={32} weight={1.2} />
  <h2 class="display" id="config-error-t" tabindex="-1" data-part="config-error-title">{t('settings.config_error.title')}</h2>
  <p>{t('settings.config_error.text')}</p>
  <pre aria-label={t('settings.config_error.label')} data-part="config-error-detail">{error}</pre>
  <span class="file" data-part="config-error-file">{configFile}</span>
  <div class="actions" data-part="config-error-actions">
    <button class="btn pri" disabled={busy} onclick={onopen}
      ><Icon name="open" size={14} />{t('settings.config_error.open')}</button
    >
    <button class="btn" disabled={busy} onclick={onreload}>{t('settings.notice.reload')}</button>
    <button class="btn" disabled={busy} onclick={onreset} aria-describedby="config-reset-d"
      >{t('settings.config_error.reset')}</button
    >
  </div>
  <p class="note" id="config-reset-d">{t('settings.config_error.reset_note')}</p>
</section>

<style>
  @layer base {
    .state {
      overflow: auto !important;
    }

    pre {
      overflow: auto !important;
    }
  }

  @layer windows11 {
    .state {
      flex: 1;
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 8px;
      padding: 32px;
      text-align: center;
      color: var(--mut);
    }

    .state > :global(.ic) {
      color: var(--danger);
    }

    h2 {
      margin: 6px 0 0;
      font-size: 20px;
      line-height: 28px;
      color: var(--tx);
    }

    h2:focus {
      outline: 0;
    }

    p {
      margin: 0;
      max-width: 62ch;
    }

    pre {
      margin: 8px 0 0;
      max-width: min(720px, 100%);
      padding: 12px 14px;
      background: var(--danger-bg);
      border: 1px solid var(--line);
      border-radius: 5px;
      color: var(--tx);
      font: 12.5px/1.5 Consolas, "Cascadia Mono", monospace;
      text-align: left;
      white-space: pre-wrap;
    }

    .file {
      font-size: 12px;
      word-break: break-all;
    }

    .actions {
      display: flex;
      gap: 8px;
      margin-top: 10px;
    }

    .note {
      font-size: 12px;
    }
  }
</style>
