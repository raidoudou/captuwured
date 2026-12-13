<script lang="ts">
  import Icon from '../lib/Icon.svelte'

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

<section class="state" aria-labelledby="config-error-t" aria-busy={busy}>
  <Icon name="warn" size={32} weight={1.2} />
  <h2 class="display" id="config-error-t" tabindex="-1">config.toml n'est pas lisible</h2>
  <p>
    Les réglages ne peuvent être ni affichés ni enregistrés tant que le fichier contient cette erreur. Corrigez-la puis
    cliquez sur Recharger, ou réinitialisez le fichier.
  </p>
  <pre aria-label="Erreur de config.toml">{error}</pre>
  <span class="file">{configFile}</span>
  <div class="actions">
    <button class="btn pri" disabled={busy} onclick={onopen}><Icon name="open" size={14} />Ouvrir le fichier</button>
    <button class="btn" disabled={busy} onclick={onreload}>Recharger</button>
    <button class="btn" disabled={busy} onclick={onreset} aria-describedby="config-reset-d">Réinitialiser</button>
  </div>
  <p class="note" id="config-reset-d">
    Réinitialiser met le fichier actuel de côté (config.toml.bak-AAAAMMJJ-HHMMSS, à côté de lui) et le remplace par les
    valeurs par défaut.
  </p>
</section>

<style>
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
    overflow: auto;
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
    overflow: auto;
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
</style>
