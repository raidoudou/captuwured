<script lang="ts">
  import { tick } from 'svelte'

  import ConfirmPublic from '../library/ConfirmPublic.svelte'
  import Icon from '../lib/Icon.svelte'
  import {
    pickSxcu,
    shareAcceptPublic,
    shareImportSxcu,
    sharePreviewSxcu,
    shareRemoveUploader,
    shareSetSecret,
    shareTestFireshare,
  } from '../lib/api'
  import {
    CATBOX,
    destinationOptions,
    discordLimitOptions,
    httpWarning,
    importSxcu,
    missingSecrets,
    previewLines,
    publicWarning,
    type ShareForm,
  } from '../lib/shareForm'
  import type { FireshareTest, SecretKey, ShareSettingsView, SxcuPreview, UploaderView } from '../lib/types'
  import Row from './Row.svelte'
  import SecretField from './SecretField.svelte'
  import Segmented from './Segmented.svelte'

  // Partage (mockup, section 2): the default destination, Fireshare, the
  // Discord limit, the cap while a game runs and the ShareX uploaders. The
  // fields go with « Enregistrer » of the page; the secrets, the test, the
  // import and the removal of an uploader act at once.
  let {
    form = $bindable(),
    saved,
    errors,
    view,
    viewError,
    publicOk,
    onchanged,
  }: {
    form: ShareForm
    /// The form as saved: the test uses the saved settings.
    saved: ShareForm
    errors: Record<string, string>
    /// `share_settings` (whether each secret is saved, the uploaders); `null`
    /// while read, or when it failed (`viewError`).
    view: ShareSettingsView | null
    viewError: string | null
    /// `[share] public_ok` as saved.
    publicOk: readonly string[]
    /// A secret, an uploader or a warning changed: read them again.
    onchanged: () => void
  } = $props()

  const VISIBILITY = [
    { value: 'private', label: 'Privée' },
    { value: 'public', label: 'Publique' },
  ] as const

  let uploaders = $derived(view?.uploaders ?? [])
  let destinations = $derived(destinationOptions(uploaders.map((u) => u.name), form.default_destination))
  let limits = $derived(discordLimitOptions(form.discord_limit_mib))
  /// The test reads the saved settings: not while the address or the
  /// account wait to be saved.
  let untested = $derived(
    form.fireshare_url.trim() !== saved.fireshare_url.trim() ||
      form.fireshare_user.trim() !== saved.fireshare_user.trim(),
  )

  let secretErrors = $state<Record<string, string | null>>({})
  let testing = $state(false)
  let test = $state<FireshareTest | null>(null)
  let testError = $state<string | null>(null)
  let destinationError = $state<string | null>(null)

  // The saved address or account changed (here or elsewhere): the last test
  // spoke of the other one.
  let testedWith = $derived(`${saved.fireshare_url.trim()}\n${saved.fireshare_user.trim()}`)
  let lastTested = ''
  $effect(() => {
    if (testedWith !== lastTested) {
      lastTested = testedWith
      test = null
      testError = null
    }
  })

  let importError = $state<string | null>(null)
  let importing = $state(false)
  /// A `.sxcu` picked and read, waiting for « Importer ».
  let pending = $state<{ path: string; preview: SxcuPreview; resolve: (ok: boolean) => void } | null>(null)
  /// The uploader just imported.
  let imported = $state<UploaderView | null>(null)
  let removing = $state<UploaderView | null>(null)
  let removeError = $state<string | null>(null)
  let importButton = $state<HTMLButtonElement>()

  // The « fichier public » dialog.
  let asking = $state<{ name: string; resolve: (ok: boolean) => void } | null>(null)
  const askPublic = (name: string) => new Promise<boolean>((resolve) => (asking = { name, resolve }))

  async function setSecret(key: SecretKey, value: string | null) {
    await shareSetSecret(key, value)
    // A new token or password: the last test no longer says anything.
    test = null
    onchanged()
  }

  async function runTest() {
    testing = true
    testError = null
    test = null
    try {
      test = await shareTestFireshare()
    } catch (e) {
      testError = String(e)
    } finally {
      testing = false
    }
  }

  /// A ShareX host picked as default: its warning first (it takes the
  /// automatic uploads of every game without a destination of its own).
  async function pickDestination(event: Event & { currentTarget: HTMLSelectElement }) {
    const select = event.currentTarget
    const next = select.value
    // The field shows the destination of the form until it is accepted.
    select.value = form.default_destination
    destinationError = null
    const name = publicWarning(next, true, publicOk)
    if (name) {
      if (!(await askPublic(name))) return
      try {
        await shareAcceptPublic(name)
        onchanged()
      } catch (e) {
        destinationError = String(e)
        return
      }
    }
    form.default_destination = next
  }

  /// « Importer un .sxcu… »: the file, what its import would do (read by
  /// the core, nothing written), then the import once confirmed.
  async function browse() {
    importError = null
    imported = null
    importing = true
    try {
      const outcome = await importSxcu({
        pick: () => pickSxcu('Importer un uploader ShareX (.sxcu)'),
        preview: sharePreviewSxcu,
        confirm: (preview, path) => new Promise<boolean>((resolve) => (pending = { path, preview, resolve })),
        import: shareImportSxcu,
      })
      if (outcome.kind === 'imported') {
        imported = outcome.uploader
        onchanged()
      }
    } catch (e) {
      importError = String(e)
    } finally {
      importing = false
      await tick()
      importButton?.focus()
    }
  }

  function closeImport(ok: boolean) {
    pending?.resolve(ok)
    pending = null
  }

  async function remove(uploader: UploaderView) {
    removing = null
    removeError = null
    try {
      await shareRemoveUploader(uploader.name)
      if (imported?.name === uploader.name) imported = null
      onchanged()
    } catch (e) {
      removeError = String(e)
    }
    await tick()
    importButton?.focus()
  }

  const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path

  function secretsText(uploader: UploaderView): string {
    const count = uploader.secrets.length
    if (count === 0) return 'aucun secret'
    const missing = missingSecrets(uploader)
    if (missing.length) return `${missing.length > 1 ? 'secrets' : 'secret'} à renseigner (${missing.join(', ')})`
    const names = uploader.secrets.join(', ')
    return `${count} ${count > 1 ? 'secrets enregistrés' : 'secret enregistré'} (${names})`
  }

  // A modal dialog, « Annuler » focused: Enter must not act by mistake.
  function modal(dialog: HTMLDialogElement) {
    dialog.showModal()
    dialog.querySelector<HTMLButtonElement>('[data-cancel]')?.focus()
  }
</script>

{#if viewError}
  <div class="msg danger" role="alert">
    <Icon name="warn" size={14} />
    <span class="grow"><b>Les secrets et les uploaders ne sont pas disponibles.</b> <span class="detail">{viewError}</span></span>
    <button class="btn" onclick={onchanged}>Réessayer</button>
  </div>
{/if}

<Row
  id="share-dest"
  title="Destination par défaut"
  description="Utilisée par « Partager » et l'envoi automatique ; chaque jeu peut la changer."
  error={destinationError}
>
  <select id="share-dest" class="fld dest" value={form.default_destination} onchange={pickDestination} aria-describedby="share-dest-d share-dest-e">
    {#each destinations as option (option.value)}<option value={option.value}>{option.label}</option>{/each}
  </select>
</Row>

<h3 class="grp">Fireshare</h3>
<Row id="share-url" title="Adresse du serveur" description="Exemple : https://clips.exemple.fr" error={errors.fireshare_url}>
  <input
    id="share-url"
    class="fld url"
    type="url"
    inputmode="url"
    spellcheck="false"
    autocomplete="off"
    placeholder="https://clips.exemple.fr"
    bind:value={form.fireshare_url}
    aria-invalid={!!errors.fireshare_url}
    aria-describedby="share-url-d share-url-e{httpWarning(form.fireshare_url) ? ' share-url-w' : ''}"
  />
  {#snippet below()}
    {#if httpWarning(form.fireshare_url)}
      <div class="warn" id="share-url-w">
        <Icon name="warn" size={13} />
        Adresse en http:// : le jeton et le mot de passe passeront en clair sur le réseau. À réserver à un réseau local.
      </div>
    {/if}
  {/snippet}
</Row>

<Row
  id="share-token"
  title="Jeton d'envoi"
  description="Dans Fireshare : Settings › Security › Upload Tokens."
  error={secretErrors.token}
>
  <SecretField
    id="share-token"
    describedby="share-token-d share-token-e"
    set={view?.fireshare_token_set ?? false}
    onsave={(value) => setSecret('fireshare/token', value)}
    onclear={() => setSecret('fireshare/token', null)}
    onerror={(message) => (secretErrors.token = message)}
  />
</Row>

<Row
  id="share-user"
  title="Compte (pour rendre les vidéos publiques)"
  description="Facultatif. Sans compte, les vidéos restent privées : le lien marche quand même."
  error={secretErrors.password}
>
  <input
    id="share-user"
    class="fld user"
    spellcheck="false"
    autocomplete="off"
    placeholder="Identifiant"
    bind:value={form.fireshare_user}
    aria-describedby="share-user-d share-user-e"
  />
  <SecretField
    id="share-password"
    describedby="share-user-d share-user-e"
    label="Mot de passe Fireshare"
    set={view?.fireshare_password_set ?? false}
    savedLabel="Mot de passe enregistré"
    onsave={(value) => setSecret('fireshare/password', value)}
    onclear={() => setSecret('fireshare/password', null)}
    onerror={(message) => (secretErrors.password = message)}
  />
</Row>

<Row
  id="share-public"
  title="Visibilité par défaut"
  description="Privée : absente de la page d'accueil de votre Fireshare, visible avec le lien."
>
  <Segmented
    id="share-public"
    bind:value={() => (form.fireshare_public ? 'public' : 'private'), (v) => (form.fireshare_public = v === 'public')}
    options={VISIBILITY}
  />
</Row>

<Row
  id="share-test"
  title="Tester la connexion"
  description={untested
    ? "Enregistrez d'abord l'adresse et le compte : le test utilise les réglages enregistrés."
    : 'Vérifie le jeton, puis la connexion du compte, avec les réglages enregistrés.'}
  error={testError}
>
  <button id="share-test" class="btn" disabled={testing || untested} aria-busy={testing} aria-describedby="share-test-d share-test-e share-test-r" onclick={runTest}>
    {testing ? 'Test…' : 'Tester'}
  </button>
  {#snippet below()}
    <div class="test" id="share-test-r" aria-live="polite">
      {#if test}
        {#if test.token.status === 'ok'}
          <span class="ok">
            <Icon name="check" size={13} />Jeton accepté (utilisateur {test.token.username}) · {test.token.images_enabled
              ? 'images acceptées'
              : 'images refusées : les captures ne partiront pas vers Fireshare'}
          </span>
        {:else}
          <span class="ko"><Icon name="warn" size={13} />{test.token.message}</span>
        {/if}
        {#if test.login === 'ok'}
          <span class="ok"><Icon name="check" size={13} />Connexion du compte réussie</span>
        {:else if test.login === 'mfa'}
          <span class="ko">
            <Icon name="warn" size={13} />Double authentification active : les vidéos resteront privées.{#if test.message}
              {' '}{test.message}{/if}
          </span>
        {:else if test.login === 'bad'}
          <span class="ko"><Icon name="warn" size={13} />Connexion du compte refusée{test.message ? ` : ${test.message}` : ''}</span>
        {:else if test.login === 'error'}
          <span class="ko"><Icon name="warn" size={13} />{test.message ?? 'La connexion du compte a échoué'}</span>
        {:else}
          <span>Pas de compte ni de mot de passe enregistrés : les vidéos resteront privées.</span>
        {/if}
      {/if}
    </div>
  {/snippet}
</Row>

<h3 class="grp">Copier pour Discord</h3>
<Row
  id="share-discord"
  title="Taille maximale d'un fichier"
  description="Suivant votre compte Discord ou le boost du serveur."
  error={errors.discord_limit_mib}
>
  <select id="share-discord" class="fld limit" bind:value={form.discord_limit_mib} aria-describedby="share-discord-d share-discord-e">
    {#each limits as option (option.value)}<option value={option.value}>{option.label}</option>{/each}
  </select>
</Row>

<h3 class="grp">Pendant que vous jouez</h3>
<Row
  id="share-cap"
  title="Débit maximal des envois"
  description="Pour les jeux réglés sur « Débit limité ». Hors jeu, l'envoi va à pleine vitesse."
  error={errors.upload_limit_mbps}
>
  <input
    id="share-cap"
    class="fld num"
    type="number"
    min="0.1"
    max="1000"
    step="0.1"
    bind:value={form.upload_limit_mbps}
    aria-invalid={!!errors.upload_limit_mbps}
    aria-describedby="share-cap-d share-cap-e"
  />
  <span class="unit">Mo/s</span>
</Row>

<h3 class="grp">Autres hébergeurs (format ShareX)</h3>
<div class="line">
  <div class="text">
    <span class="title">catbox.moe</span>
    <span class="desc">Intégré · envoi anonyme, fichier public · 200 Mo au plus</span>
  </div>
  <span class="note">{publicOk.includes(CATBOX.slice(5)) ? 'Avertissement accepté' : 'Avertissement au premier envoi'}</span>
</div>
{#each uploaders as uploader, u (uploader.name)}
  {@const missing = missingSecrets(uploader).length > 0}
  <div class="line" class:missing>
    <div class="text">
      <span class="title">{uploader.name}</span>
      <span class="desc">{uploader.url} · {secretsText(uploader)}</span>
    </div>
    <button class="btn sm ghost" aria-label="Supprimer l'uploader {uploader.name}" onclick={() => (removing = uploader)}>
      Supprimer
    </button>
    {#if uploader.secrets.length}
      <div class="secrets">
        {#each uploader.secrets as field, f (field)}
          {@const key = `uploader/${uploader.name}/${field}` as const}
          {@const fid = `up-${u}-${f}`}
          <div class="secret-line">
            <span class="field" id="{fid}-n">{field}</span>
            <SecretField
              id={fid}
              label="{field} de {uploader.name}"
              describedby="{fid}-n {fid}-e"
              set={uploader.secrets_saved.includes(field)}
              onsave={(value) => setSecret(key, value)}
              onerror={(message) => (secretErrors[key] = message)}
            />
          </div>
          <p class="err" id="{fid}-e" aria-live="polite">
            {#if secretErrors[key]}<Icon name="warn" size={13} />{secretErrors[key]}{/if}
          </p>
        {/each}
      </div>
    {/if}
  </div>
{/each}
<Row id="share-import" title="Importer un uploader" description="Importer un fichier .sxcu exporté de ShareX ou fourni par l'hébergeur." error={importError ?? removeError}>
  <button id="share-import" class="btn" bind:this={importButton} disabled={importing} aria-busy={importing} onclick={browse}>
    {importing ? 'Import…' : 'Importer un .sxcu…'}
  </button>
  {#snippet below()}
    {#if imported}
      <div class="done" role="status">
        <Icon name="check" size={13} />
        <span>
          {imported.name} importé · {imported.url} · {secretsText(imported)}. Il est proposé parmi les destinations.
        </span>
      </div>
    {/if}
  {/snippet}
</Row>

{#if pending}
  {@const { path, preview } = pending}
  {@const lines = previewLines(preview)}
  <dialog
    use:modal
    oncancel={(e) => {
      e.preventDefault()
      closeImport(false)
    }}
    aria-labelledby="sxcu-t"
    aria-describedby="sxcu-d"
  >
    <h2 id="sxcu-t" class="display">
      {preview.builtin ? `${fileName(path)} ne peut pas être importé` : `Importer ${preview.name} ?`}
    </h2>
    <div id="sxcu-d">
      <p class="path">{path}</p>
      <dl>
        <dt>Envoi</dt>
        <dd>{lines.where}</dd>
        <dt>Secrets</dt>
        <dd>{lines.secrets}</dd>
      </dl>
      {#if lines.warning}
        <p class="dwarn"><Icon name="warn" size={13} />{lines.warning}</p>
      {/if}
      {#if !preview.builtin}
        <p>L'hébergeur devient une destination de partage. Ses fichiers seront publics : l'avertissement sera demandé au premier envoi.</p>
      {/if}
    </div>
    <div class="actions">
      {#if preview.builtin}
        <button class="btn" data-cancel onclick={() => closeImport(false)}>Fermer</button>
      {:else}
        <button class="btn pri" onclick={() => closeImport(true)}>Importer {preview.name}</button>
        <button class="btn" data-cancel onclick={() => closeImport(false)}>Annuler</button>
      {/if}
    </div>
  </dialog>
{/if}

{#if removing}
  {@const target = removing}
  <dialog
    use:modal
    oncancel={(e) => {
      e.preventDefault()
      removing = null
    }}
    aria-labelledby="sxcu-del-t"
    aria-describedby="sxcu-del-d"
  >
    <h2 id="sxcu-del-t" class="display">Supprimer l'uploader {target.name} ?</h2>
    <p id="sxcu-del-d">
      Son fichier et ses secrets sont effacés. Les partages déjà faits gardent leur lien ; pour l'utiliser de nouveau, il
      faudra importer le .sxcu une autre fois.
    </p>
    <div class="actions">
      <!-- ui-craft-detect-ignore-rule: dark-pattern/destructive-no-confirm (this is the confirmation dialog) -->
      <button class="btn danger" onclick={() => remove(target)}>Supprimer {target.name}</button>
      <button class="btn" data-cancel onclick={() => (removing = null)}>Annuler</button>
    </div>
  </dialog>
{/if}

{#if asking}
  {@const ask = asking}
  <ConfirmPublic
    name={ask.name}
    title="Envoyer vers {ask.name} ?"
    confirmLabel="J'ai compris, utiliser {ask.name}"
    note="Chaque jeu sans destination à lui partagera là-bas, envoi automatique compris."
    onconfirm={() => ask.resolve(true)}
    onclose={() => {
      ask.resolve(false)
      asking = null
    }}
  />
{/if}

<style>
  .grp {
    margin: 16px 0 6px;
    font-size: 13.5px;
    font-weight: 600;
  }

  .dest {
    width: 220px;
  }

  .url {
    width: 320px;
  }

  .user {
    width: 150px;
  }

  .limit {
    width: 260px;
  }

  .num {
    width: 90px;
    text-align: right;
  }

  .unit {
    color: var(--mut);
    font-size: 13px;
  }

  .warn,
  .done {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin-top: 6px;
    padding: 7px 10px;
    border-radius: 5px;
    font-size: 12px;
  }

  .warn {
    background: var(--danger-bg);
    color: var(--danger);
  }

  .done {
    background: var(--ok-bg);
    color: var(--tx);
  }

  .warn :global(.ic),
  .done :global(.ic) {
    margin-top: 1px;
  }

  .done :global(.ic) {
    color: var(--ok);
  }

  .test {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 12px;
    color: var(--mut);
  }

  .test:empty {
    display: none;
  }

  .test span {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .test .ok {
    color: var(--ok);
  }

  .test .ko {
    color: var(--danger);
  }

  .line {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 4px 20px;
    align-items: center;
    min-height: 58px;
    padding: 10px 18px;
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 6px;
    margin-bottom: 3px;
  }

  .line.missing {
    border-color: var(--danger);
  }

  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title {
    font-size: 14px;
  }

  .desc {
    color: var(--mut);
    font-size: 12px;
    overflow-wrap: anywhere;
  }

  .note {
    color: var(--dim);
    font-size: 12px;
  }

  .secrets {
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .secret-line {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 10px;
  }

  .field {
    flex: 1;
    font-size: 12.5px;
    color: var(--mut);
  }

  .err:empty {
    display: none;
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 12px;
    margin: 0 0 10px;
    font-size: 13px;
  }

  dt {
    color: var(--mut);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .dwarn {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin-bottom: 8px;
    color: var(--danger);
  }

  .err {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--danger);
    font-size: 12.5px;
  }

  .sm {
    height: 26px;
    padding: 0 9px;
    font-size: 12px;
  }

  .msg {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    margin-bottom: 8px;
    padding: 10px 14px;
    background: var(--danger-bg);
    border: 1px solid var(--line);
    border-radius: 5px;
    font-size: 13.5px;
  }

  .msg > :global(.ic) {
    margin-top: 3px;
    color: var(--danger);
  }

  .grow {
    flex: 1;
    min-width: 0;
  }

  .detail {
    color: var(--mut);
    font-size: 12.5px;
  }

  dialog {
    width: 460px;
    padding: 22px 24px 20px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--main);
    color: var(--tx);
    box-shadow: var(--shadow-menu);
  }

  dialog::backdrop {
    background: var(--backdrop);
  }

  dialog h2 {
    margin: 0 0 8px;
    font-size: 20px;
    line-height: 28px;
  }

  dialog p {
    margin: 0;
    color: var(--mut);
    font-size: 13.5px;
  }

  dialog .path {
    margin-bottom: 8px;
    color: var(--tx);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 20px;
  }
</style>
