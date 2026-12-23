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
  import { t, tn } from '../lib/i18n.svelte'
  import type { FireshareTest, SecretKey, ShareSettingsView, SxcuPreview, UploaderView } from '../lib/types'
  import Select from '../lib/Select.svelte'
  import Row from './Row.svelte'
  import SecretField from './SecretField.svelte'
  import Segmented from './Segmented.svelte'
  import YoutubeAccount from './YoutubeAccount.svelte'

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

  let visibility = $derived([
    { value: 'private', label: t('profile.value.private') },
    { value: 'public', label: t('profile.value.public') },
  ] as const)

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
  /// The field shows the destination of the form until it is accepted.
  async function pickDestination(next: string) {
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
        pick: () => pickSxcu(t('settings.sharing.import.pick')),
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
    if (count === 0) return t('settings.sharing.secrets.none')
    const missing = missingSecrets(uploader)
    if (missing.length) return tn('settings.sharing.secrets.missing', missing.length, { names: missing.join(', ') })
    return tn('settings.sharing.secrets.saved', count, { names: uploader.secrets.join(', ') })
  }

  // A modal dialog, « Annuler » focused: Enter must not act by mistake.
  function modal(dialog: HTMLDialogElement) {
    dialog.showModal()
    dialog.querySelector<HTMLButtonElement>('[data-cancel]')?.focus()
  }
</script>

{#if viewError}
  <div class="msg danger" role="alert" data-part="settings-message">
    <Icon name="warn" size={14} />
    <span class="grow"><b>{t('settings.sharing.unavailable')}</b> <span class="detail">{viewError}</span></span>
    <button class="btn" onclick={onchanged}>{t('common.retry')}</button>
  </div>
{/if}

<Row
  id="share-dest" icon="share"
  title={t('settings.sharing.destination.title')}
  description={t('settings.sharing.destination.description')}
  error={destinationError}
>
  <Select
    id="share-dest"
    class="dest"
    value={form.default_destination}
    options={destinations}
    onchange={pickDestination}
    describedby="share-dest-d share-dest-e"
  />
</Row>

<h3 class="grp" data-part="settings-group-title">Fireshare</h3>
<Row
  id="share-url" icon="globe"
  title={t('settings.sharing.url.title')}
  description={t('settings.sharing.url.description')}
  error={errors.fireshare_url}
>
  <input
    id="share-url"
    class="fld url"
    type="url"
    inputmode="url"
    spellcheck="false"
    autocomplete="off"
    placeholder={t('settings.sharing.url.placeholder')}
    bind:value={form.fireshare_url}
    aria-invalid={!!errors.fireshare_url}
    aria-describedby="share-url-d share-url-e{httpWarning(form.fireshare_url) ? ' share-url-w' : ''}"
  />
  {#snippet below()}
    {#if httpWarning(form.fireshare_url)}
      <div class="warn" id="share-url-w" data-part="settings-warning">
        <Icon name="warn" size={13} />
        {t('settings.sharing.url.http_warning')}
      </div>
    {/if}
  {/snippet}
</Row>

<Row
  id="share-token" icon="key"
  title={t('settings.sharing.token.title')}
  description={t('settings.sharing.token.description')}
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
  id="share-user" icon="person"
  title={t('settings.sharing.account.title')}
  description={t('settings.sharing.account.description')}
  error={secretErrors.password}
>
  <input
    id="share-user"
    class="fld user"
    spellcheck="false"
    autocomplete="off"
    placeholder={t('settings.sharing.account.user')}
    bind:value={form.fireshare_user}
    aria-describedby="share-user-d share-user-e"
  />
  <SecretField
    id="share-password"
    describedby="share-user-d share-user-e"
    label={t('settings.sharing.account.password')}
    set={view?.fireshare_password_set ?? false}
    savedLabel={t('settings.sharing.account.password_saved')}
    onsave={(value) => setSecret('fireshare/password', value)}
    onclear={() => setSecret('fireshare/password', null)}
    onerror={(message) => (secretErrors.password = message)}
  />
</Row>

<Row
  id="share-public" icon="eye"
  title={t('settings.sharing.visibility.title')}
  description={t('settings.sharing.visibility.description')}
>
  <Segmented
    id="share-public"
    bind:value={() => (form.fireshare_public ? 'public' : 'private'), (v) => (form.fireshare_public = v === 'public')}
    options={visibility}
  />
</Row>

<Row
  id="share-test" icon="plug"
  title={t('settings.sharing.test.title')}
  description={untested ? t('settings.sharing.test.untested') : t('settings.sharing.test.description')}
  error={testError}
>
  <button id="share-test" class="btn" disabled={testing || untested} aria-busy={testing} aria-describedby="share-test-d share-test-e share-test-r" onclick={runTest}>
    {testing ? t('settings.sharing.test.testing') : t('settings.sharing.test.button')}
  </button>
  {#snippet below()}
    <div class="test" id="share-test-r" aria-live="polite" data-part="share-test-result">
      {#if test}
        {#if test.token.status === 'ok'}
          <span class="ok">
            <Icon name="check" size={13} />{t('settings.sharing.test.token_ok', { user: test.token.username })} · {test.token
              .images_enabled
              ? t('settings.sharing.test.images_on')
              : t('settings.sharing.test.images_off')}
          </span>
        {:else}
          <span class="ko"><Icon name="warn" size={13} />{test.token.message}</span>
        {/if}
        {#if test.login === 'ok'}
          <span class="ok"><Icon name="check" size={13} />{t('settings.sharing.test.login_ok')}</span>
        {:else if test.login === 'mfa'}
          <span class="ko">
            <Icon name="warn" size={13} />{t('settings.sharing.test.login_mfa')}{#if test.message}
              {' '}{test.message}{/if}
          </span>
        {:else if test.login === 'bad'}
          <span class="ko"
            ><Icon name="warn" size={13} />{test.message
              ? t('settings.sharing.test.login_bad_why', { message: test.message })
              : t('settings.sharing.test.login_bad')}</span
          >
        {:else if test.login === 'error'}
          <span class="ko"><Icon name="warn" size={13} />{test.message ?? t('settings.sharing.test.login_error')}</span>
        {:else}
          <span>{t('settings.sharing.test.no_account')}</span>
        {/if}
      {/if}
    </div>
  {/snippet}
</Row>

<h3 class="grp" data-part="settings-group-title">{t('shares.destination.discord')}</h3>
<Row
  id="share-discord" icon="file"
  title={t('settings.sharing.discord.title')}
  description={t('settings.sharing.discord.description')}
  error={errors.discord_limit_mib}
>
  <Select
    id="share-discord"
    class="limit"
    bind:value={form.discord_limit_mib}
    options={limits}
    invalid={!!errors.discord_limit_mib}
    describedby="share-discord-d share-discord-e"
  />
</Row>

<YoutubeAccount />

<h3 class="grp" data-part="settings-group-title">{t('settings.sharing.playing')}</h3>
<Row
  id="share-cap" icon="gauge"
  title={t('settings.sharing.cap.title')}
  description={t('settings.sharing.cap.description')}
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
  <span class="unit">{t('settings.sharing.cap.unit')}</span>
</Row>

<h3 class="grp" data-part="settings-group-title">{t('settings.sharing.hosts')}</h3>
<div class="line" data-part="uploader">
  <div class="text" data-part="uploader-text">
    <span class="title">catbox.moe</span>
    <span class="desc">{t('settings.sharing.catbox.description')}</span>
  </div>
  <span class="note"
    >{publicOk.includes(CATBOX.slice(5)) ? t('settings.sharing.catbox.accepted') : t('settings.sharing.catbox.ask')}</span
  >
</div>
{#each uploaders as uploader, u (uploader.name)}
  {@const missing = missingSecrets(uploader).length > 0}
  <div class="line" class:missing data-part="uploader">
    <div class="text" data-part="uploader-text">
      <span class="title"
        >{uploader.name}{#if uploader.addon}<span class="origin" data-part="uploader-tag">{t('settings.sharing.uploader.addon')}</span>{/if}</span
      >
      <span class="desc">{uploader.url} · {secretsText(uploader)}</span>
    </div>
    {#if uploader.addon}
      <span class="note">{t('settings.sharing.uploader.addon_remove')}</span>
    {:else}
      <!-- ui-craft-detect-ignore-rule: dark-pattern/destructive-no-confirm (opens the confirmation dialog below) -->
      <button
        class="btn sm ghost"
        aria-label={t('settings.sharing.uploader.remove_label', { name: uploader.name })}
        onclick={() => (removing = uploader)}
      >
        {t('settings.sharing.uploader.remove')}
      </button>
    {/if}
    {#if uploader.secrets.length}
      <div class="secrets" data-part="uploader-secrets">
        {#each uploader.secrets as field, f (field)}
          {@const key = `uploader/${uploader.name}/${field}` as const}
          {@const fid = `up-${u}-${f}`}
          <div class="secret-line" data-part="uploader-secret">
            <span class="field" id="{fid}-n">{field}</span>
            <SecretField
              id={fid}
              label={t('settings.sharing.uploader.secret_label', { field, name: uploader.name })}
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
<Row
  id="share-import" icon="import"
  title={t('settings.sharing.import.title')}
  description={t('settings.sharing.import.description')}
  error={importError ?? removeError}
>
  <button id="share-import" class="btn" bind:this={importButton} disabled={importing} aria-busy={importing} onclick={browse}>
    {importing ? t('settings.sharing.import.importing') : t('settings.sharing.import.button')}
  </button>
  {#snippet below()}
    {#if imported}
      <div class="done" role="status" data-part="settings-success">
        <Icon name="check" size={13} />
        <span>
          {t('settings.sharing.import.done', { name: imported.name, url: imported.url, secrets: secretsText(imported) })}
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
    data-part="dialog"
  >
    <h2 id="sxcu-t" class="display" data-part="dialog-title">
      {preview.builtin
        ? t('settings.sharing.import.cannot', { file: fileName(path) })
        : t('settings.sharing.import.ask', { name: preview.name })}
    </h2>
    <div id="sxcu-d" data-part="dialog-text">
      <p class="path">{path}</p>
      <dl>
        <dt>{t('settings.sharing.import.where')}</dt>
        <dd>{lines.where}</dd>
        <dt>{t('settings.sharing.import.secrets')}</dt>
        <dd>{lines.secrets}</dd>
      </dl>
      {#if lines.warning}
        <p class="dwarn"><Icon name="warn" size={13} />{lines.warning}</p>
      {/if}
      {#if !preview.builtin}
        <p>{t('settings.sharing.import.note')}</p>
      {/if}
    </div>
    <div class="actions" data-part="dialog-actions">
      {#if preview.builtin}
        <button class="btn" data-cancel onclick={() => closeImport(false)}>{t('common.close')}</button>
      {:else}
        <button class="btn pri" onclick={() => closeImport(true)}>
          {t('settings.sharing.import.confirm', { name: preview.name })}
        </button>
        <button class="btn" data-cancel onclick={() => closeImport(false)}>{t('common.cancel')}</button>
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
    data-part="dialog"
  >
    <h2 id="sxcu-del-t" class="display" data-part="dialog-title">{t('settings.sharing.remove.title', { name: target.name })}</h2>
    <p id="sxcu-del-d" data-part="dialog-text">{t('settings.sharing.remove.text')}</p>
    <div class="actions" data-part="dialog-actions">
      <!-- ui-craft-detect-ignore-rule: dark-pattern/destructive-no-confirm (this is the confirmation dialog) -->
      <button class="btn danger" onclick={() => remove(target)}>
        {t('settings.sharing.remove.confirm', { name: target.name })}
      </button>
      <button class="btn" data-cancel onclick={() => (removing = null)}>{t('common.cancel')}</button>
    </div>
  </dialog>
{/if}

{#if asking}
  {@const ask = asking}
  <ConfirmPublic
    name={ask.name}
    title={t('profile.public.title', { name: ask.name })}
    confirmLabel={t('profile.public.confirm', { name: ask.name })}
    note={t('settings.sharing.public.note')}
    onconfirm={() => ask.resolve(true)}
    onclose={() => {
      ask.resolve(false)
      asking = null
    }}
  />
{/if}

<style>
  @layer windows11 {
    .grp {
      margin: 16px 0 6px;
      font-size: 13.5px;
      font-weight: 600;
    }

    :global(.sel.dest) {
      width: 220px;
    }

    .url {
      width: 320px;
    }

    .user {
      width: 150px;
    }

    :global(.sel.limit) {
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
      border: 1px solid var(--card-line);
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

    /* An uploader of an add-on: removed from Add-ons, not here. */
    .origin {
      margin-left: 8px;
      padding: 1px 6px;
      border-radius: var(--radius-ctl);
      background: var(--ctl);
      color: var(--mut);
      font-size: 12px;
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
      border-radius: var(--radius-card);
      background: var(--dialog);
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
  }
</style>
