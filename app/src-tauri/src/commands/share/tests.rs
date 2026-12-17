//! Tests of the share commands: a fake Credential Manager, a fake Fireshare,
//! settings in a temporary folder. Nothing here reaches the network.

use std::collections::HashMap;
use std::sync::Mutex;

use clipper_core::config::profile::GameProfile;
use clipper_library::{Library, MediaKind};
use clipper_upload::{HttpStatus, Problem};

use super::*;
use crate::commands::testing::{Recorder, write_png};
use crate::host::auto_destination;

const TOKEN: &str = "tok-SECRET-0123456789";
const PASSWORD: &str = "pass-SECRET-9876543210";
const HEADER_KEY: &str = "zipline-SECRET-key-4242";
const QUERY_KEY: &str = "q%2FSECRET%2Bkey";

/// A `.sxcu` with a secret header, a secret query parameter (written
/// percent-encoded) and a plain one.
const ZIPLINE: &str = r#"{
  "Version": "16.1.0",
  "Name": "Zipline",
  "DestinationType": "ImageUploader, FileUploader",
  "RequestMethod": "POST",
  "RequestURL": "https://zipline.example.com/api/upload?apikey=q%2FSECRET%2Bkey&folder=clips",
  "Headers": { "Authorization": "zipline-SECRET-key-4242" },
  "URL": "{json:files[0].url}",
  "Body": "MultipartFormData",
  "FileFormName": "file"
}"#;

/// The Credential Manager of the tests; writing the key in its second field
/// fails.
#[derive(Default)]
struct FakeSecrets(Mutex<HashMap<String, String>>, Mutex<Option<String>>);

impl FakeSecrets {
    fn fail_on(&self, key: Option<&str>) {
        *self.1.lock().unwrap() = key.map(str::to_owned);
    }

    fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.0.lock().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    }

    fn value(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().get(key).cloned()
    }
}

impl SecretStore for FakeSecrets {
    fn get(&self, key: &str) -> Option<String> {
        self.value(key)
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        if self.1.lock().unwrap().as_deref() == Some(key) {
            return Err(format!("{key} not written"));
        }
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

/// A Fireshare that answers what it is given, and echoes the secrets it
/// gets in its errors (as a careless server could).
struct FakeProbe {
    images_enabled: bool,
    check_fails: bool,
    login: fn(String) -> Result<(), PublicError>,
}

impl FireshareProbe for FakeProbe {
    fn check(&self, _url: &str, token: &str) -> Result<ServerInfo, UploadError> {
        if self.check_fails {
            return Err(UploadError::Permanent(Problem::AccessDenied(HttpStatus {
                code: 401,
                body: format!("bad token {token}"),
            })));
        }
        Ok(ServerInfo {
            username: "raid".into(),
            images_enabled: self.images_enabled,
        })
    }

    fn login(&self, _url: &str, _user: &str, password: &str) -> Result<(), PublicError> {
        (self.login)(password.to_owned())
    }
}

fn fine(_: String) -> Result<(), PublicError> {
    Ok(())
}

/// A state whose settings are in `temp\config`, `config.toml` written,
/// Fireshare's address and account set.
fn state_in(temp: &Path) -> AppState {
    let library = Library::open(&temp.join("library.db"), temp.join("lib")).unwrap();
    let state = AppState::for_tests(temp, Ok(library));
    let mut config = Config::default();
    config.share.fireshare_url = Some("https://fire.example".into());
    config.share.fireshare_user = Some("raid".into());
    std::fs::create_dir_all(&state.paths.dir).unwrap();
    save_config(&state.paths, &config).unwrap();
    *lock(&state.config) = Ok(config);
    state
}

/// `text` written as `<temp>\<name>`.
fn file(temp: &Path, name: &str, text: &str) -> PathBuf {
    let path = temp.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn import_zipline(state: &AppState, secrets: &FakeSecrets, temp: &Path) -> UploaderView {
    let path = file(temp, "zipline.sxcu", ZIPLINE);
    share_import_sxcu_impl(state, &Recorder::default(), secrets, &path).unwrap()
}

fn assert_no_secret(text: &str) {
    for secret in [TOKEN, PASSWORD, HEADER_KEY, QUERY_KEY, "SECRET"] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

#[test]
fn an_uploader_is_imported_without_its_secrets() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();

    let view = import_zipline(&state, &secrets, temp.path());
    assert_eq!(
        view,
        UploaderView {
            name: "Zipline".into(),
            url: "https://zipline.example.com/api/upload".into(),
            secrets: vec!["Authorization".into(), "apikey".into()],
            secrets_saved: vec!["Authorization".into(), "apikey".into()],
            addon: None,
        }
    );
    // The values went to the Credential Manager, as written (the query
    // value still percent-encoded)…
    assert_eq!(
        secrets.value("uploader/Zipline/Authorization").as_deref(),
        Some(HEADER_KEY)
    );
    assert_eq!(
        secrets.value("uploader/Zipline/apikey").as_deref(),
        Some(QUERY_KEY)
    );
    // … and only there.
    let saved = std::fs::read_to_string(uploader_file(&state, "Zipline")).unwrap();
    assert_no_secret(&saved);
    assert!(saved.contains("{secret:Authorization}"), "{saved}");
    assert!(saved.contains("folder=clips"), "{saved}");

    // The share queue reads it back, its secrets filled, as written.
    let uploader = sxcu::fill_secrets(
        &read_sxcu(&uploader_file(&state, "Zipline")).unwrap(),
        &|f| secrets.value(&uploader_key("Zipline", f)),
    )
    .unwrap();
    assert_eq!(
        uploader.url,
        "https://zipline.example.com/api/upload?apikey=q%2FSECRET%2Bkey&folder=clips"
    );
    assert_eq!(
        uploader.headers,
        vec![("Authorization".to_owned(), HEADER_KEY.to_owned())]
    );

    // Imported again: replaced, nothing doubled.
    import_zipline(&state, &secrets, temp.path());
    assert_eq!(
        secrets.keys(),
        ["uploader/Zipline/Authorization", "uploader/Zipline/apikey"]
    );
    assert_eq!(
        share_settings_impl(&state, &secrets)
            .unwrap()
            .uploaders
            .len(),
        1
    );
}

#[test]
fn the_preview_is_what_the_import_stores_and_writes_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();
    let path = file(temp.path(), "zipline.sxcu", ZIPLINE);

    let preview = share_preview_sxcu_impl(&state, &path).unwrap();
    assert_eq!(
        preview,
        SxcuPreview {
            name: "Zipline".into(),
            host: "https://zipline.example.com".into(),
            method: "POST".into(),
            body: "multipart",
            secrets: vec!["Authorization".into(), "apikey".into()],
            builtin: false,
            replaces: false,
        }
    );
    assert_no_secret(&serde_json::to_string(&preview).unwrap());
    // Nothing saved nor written.
    assert!(secrets.keys().is_empty());
    assert!(!shares::uploaders_dir(&state.paths).exists());

    // The import stores what the preview said.
    let view = share_import_sxcu_impl(&state, &Recorder::default(), &secrets, &path).unwrap();
    assert_eq!(view.name, preview.name);
    assert_eq!(view.secrets, preview.secrets);
    assert!(view.url.starts_with(&preview.host));
    let stored: Vec<String> = secrets
        .keys()
        .iter()
        .map(|k| k.rsplit('/').next().unwrap().to_owned())
        .collect();
    let mut fields = preview.secrets.clone();
    fields.sort();
    assert_eq!(stored, fields);

    // Again: it would replace the one imported.
    assert!(share_preview_sxcu_impl(&state, &path).unwrap().replaces);

    // Named like catbox.moe: said, not refused (the import refuses it).
    let catbox = file(
        temp.path(),
        "catbox.sxcu",
        &ZIPLINE.replace("\"Zipline\"", "\"Catbox.moe\""),
    );
    let preview = share_preview_sxcu_impl(&state, &catbox).unwrap();
    assert!(preview.builtin && !preview.replaces);

    // Binary body, PUT, a port, a path and a secret query: the host only.
    let binary = file(
        temp.path(),
        "bin.sxcu",
        r#"{"Name": "Bin", "RequestMethod": "put", "Body": "Binary",
            "RequestURL": "https://bin.example.com:8443/up/SECRET?token=SECRET",
            "URL": "{json:url}"}"#,
    );
    let preview = share_preview_sxcu_impl(&state, &binary).unwrap();
    assert_eq!(preview.host, "https://bin.example.com:8443");
    assert_eq!((preview.method.as_str(), preview.body), ("PUT", "binary"));
    assert_no_secret(&serde_json::to_string(&preview).unwrap());
}

#[test]
fn a_preview_refused_says_why_without_a_secret() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());

    let big = file(temp.path(), "big.sxcu", &" ".repeat(64 * 1024 + 1));
    let error = share_preview_sxcu_impl(&state, &big).unwrap_err();
    assert!(error.contains("too big"), "{error}");

    let broken = file(
        temp.path(),
        "broken.sxcu",
        r#"{"Name": "X", "Headers": {"Authorization": "SECRET-value"}, "RequestURL": 12}"#,
    );
    let error = share_preview_sxcu_impl(&state, &broken).unwrap_err();
    assert!(error.starts_with(&not_read()), "{error}");
    assert_no_secret(&error);

    let dots = file(
        temp.path(),
        "dots.sxcu",
        &ZIPLINE.replace("\"Zipline\"", "\"a..b\""),
    );
    let error = share_preview_sxcu_impl(&state, &dots).unwrap_err();
    assert!(error.contains("Invalid uploader name"), "{error}");
    assert_no_secret(&error);

    let missing = share_preview_sxcu_impl(&state, &temp.path().join("none.sxcu")).unwrap_err();
    assert!(missing.starts_with(&not_read()), "{missing}");
}

#[test]
fn share_settings_say_which_uploader_secret_is_saved() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();
    import_zipline(&state, &secrets, temp.path());

    let saved = |secrets: &FakeSecrets| {
        share_settings_impl(&state, secrets).unwrap().uploaders[0]
            .secrets_saved
            .clone()
    };
    assert_eq!(saved(&secrets), ["Authorization", "apikey"]);
    secrets.delete("uploader/Zipline/apikey").unwrap();
    assert_eq!(saved(&secrets), ["Authorization"]);
    secrets.set("uploader/Zipline/Authorization", "").unwrap();
    assert!(saved(&secrets).is_empty());
    assert_no_secret(
        &serde_json::to_string(&share_settings_impl(&state, &secrets).unwrap()).unwrap(),
    );
}

#[test]
fn a_big_sxcu_or_one_named_catbox_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();

    // Over 64 KiB: refused on its size, whatever it holds.
    let big = file(temp.path(), "big.sxcu", &" ".repeat(64 * 1024 + 1));
    let error = share_import_sxcu_impl(&state, &Recorder::default(), &secrets, &big).unwrap_err();
    assert!(error.contains("too big"), "{error}");

    // catbox.moe is built in: an imported one would take its place.
    for name in ["catbox.moe", "Catbox.MOE"] {
        let text = ZIPLINE.replace("\"Zipline\"", &format!("\"{name}\""));
        let path = file(temp.path(), "catbox.sxcu", &text);
        let error =
            share_import_sxcu_impl(&state, &Recorder::default(), &secrets, &path).unwrap_err();
        assert!(error.contains("is already built into the app"), "{error}");
    }
    // A name that is not one of a destination.
    let path = file(
        temp.path(),
        "dots.sxcu",
        &ZIPLINE.replace("\"Zipline\"", "\"a..b\""),
    );
    let error = share_import_sxcu_impl(&state, &Recorder::default(), &secrets, &path).unwrap_err();
    assert!(error.contains("Invalid uploader name"), "{error}");

    // Nothing was kept, and no error holds a secret.
    assert!(secrets.keys().is_empty());
    assert!(!shares::uploaders_dir(&state.paths).exists());
    let missing = share_import_sxcu_impl(
        &state,
        &Recorder::default(),
        &secrets,
        &temp.path().join("none.sxcu"),
    )
    .unwrap_err();
    assert!(missing.starts_with(&not_imported()), "{missing}");
    assert_eq!(
        share_remove_uploader_impl(&state, &Recorder::default(), &secrets, "catbox.moe")
            .unwrap_err(),
        "The uploader wasn't removed: catbox.moe is built into the app"
    );
    crate::i18n::set_language("fr");
    assert_eq!(
        share_remove_uploader_impl(&state, &Recorder::default(), &secrets, "catbox.moe")
            .unwrap_err(),
        "L'uploader n'a pas été retiré : catbox.moe est fourni par l'application"
    );
}

#[test]
fn an_uploader_removed_takes_its_secrets_with_it() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();
    secrets.set(FIRESHARE_TOKEN, TOKEN).unwrap();
    import_zipline(&state, &secrets, temp.path());

    share_remove_uploader_impl(&state, &Recorder::default(), &secrets, "Zipline").unwrap();
    assert_eq!(secrets.keys(), [FIRESHARE_TOKEN]);
    assert!(!uploader_file(&state, "Zipline").exists());
    assert!(
        share_settings_impl(&state, &secrets)
            .unwrap()
            .uploaders
            .is_empty()
    );
    let error =
        share_remove_uploader_impl(&state, &Recorder::default(), &secrets, "Zipline").unwrap_err();
    assert_eq!(error, "The uploader wasn't removed: Zipline isn't imported");
}

/// `name` is in `[share] public_ok`, as saved and as held.
fn accepted(state: &AppState, name: &str) -> bool {
    let saved = load_config(&state.paths).unwrap().share.public_ok;
    let held = lock(&state.config)
        .as_ref()
        .unwrap()
        .share
        .public_ok
        .clone();
    assert_eq!(saved, held);
    saved.iter().any(|known| known == name)
}

#[test]
fn an_uploader_removed_forgets_its_public_warning() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();
    let events = Recorder::default();
    import_zipline(&state, &secrets, temp.path());
    share_accept_public_impl(&state, &events, "catbox.moe").unwrap();
    share_accept_public_impl(&state, &events, "Zipline").unwrap();
    assert!(accepted(&state, "Zipline"));

    // `config.toml` changed by hand: nothing removed, nothing written.
    let mut by_hand = load_config(&state.paths).unwrap();
    by_hand.share.discord_limit_mib = 50;
    save_config(&state.paths, &by_hand).unwrap();
    let error = share_remove_uploader_impl(&state, &events, &secrets, "Zipline").unwrap_err();
    assert!(error.ends_with(&config_stale()), "{error}");
    assert!(uploader_file(&state, "Zipline").is_file());
    assert_eq!(secrets.keys().len(), 2);
    *lock(&state.config) = Ok(load_config(&state.paths).unwrap());

    let told = events.names().len();
    share_remove_uploader_impl(&state, &events, &secrets, "Zipline").unwrap();
    assert!(!accepted(&state, "Zipline"));
    // The others stay accepted, and the windows are told.
    assert!(accepted(&state, "catbox.moe"));
    assert_eq!(events.names()[told..], [CONFIG_CHANGED]);
    assert_eq!(
        events.payloads(CONFIG_CHANGED).last().unwrap()["share"]["public_ok"],
        serde_json::json!(["catbox.moe"])
    );

    // Imported again: the warning is asked again.
    import_zipline(&state, &secrets, temp.path());
    let list = share_destinations_impl(&state, &secrets, None).unwrap();
    assert!(
        list.iter()
            .any(|d| d.id == "sxcu:Zipline" && d.needs_public_ok)
    );
}

#[test]
fn an_uploader_imported_again_forgets_its_public_warning() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();
    let events = Recorder::default();
    import_zipline(&state, &secrets, temp.path());
    share_accept_public_impl(&state, &events, "Zipline").unwrap();
    assert!(accepted(&state, "Zipline"));

    // Another host under the same name: a new warning.
    let other = file(
        temp.path(),
        "other.sxcu",
        &ZIPLINE.replace("zipline.example.com", "other.example.net"),
    );
    share_import_sxcu_impl(&state, &events, &secrets, &other).unwrap();
    assert!(!accepted(&state, "Zipline"));
    assert_eq!(
        events.names().last().map(String::as_str),
        Some(CONFIG_CHANGED)
    );
    // Nothing to forget: nothing written.
    let told = events.names().len();
    share_import_sxcu_impl(&state, &events, &secrets, &other).unwrap();
    assert_eq!(events.names().len(), told);
}

#[test]
fn an_import_that_fails_leaves_the_old_uploader_as_it_was() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();
    let events = Recorder::default();
    import_zipline(&state, &secrets, temp.path());
    let before = std::fs::read_to_string(uploader_file(&state, "Zipline")).unwrap();

    // New values for both fields; the second cannot be written.
    let new = file(
        temp.path(),
        "new.sxcu",
        &ZIPLINE
            .replace(HEADER_KEY, "zipline-NEW-key")
            .replace("folder=clips", "folder=new"),
    );
    secrets.fail_on(Some("uploader/Zipline/apikey"));
    let error = share_import_sxcu_impl(&state, &events, &secrets, &new).unwrap_err();
    assert!(error.starts_with(&not_imported()), "{error}");
    assert_no_secret(&error);
    // The first one written is put back; the file is the old one.
    assert_eq!(
        secrets.value("uploader/Zipline/Authorization").as_deref(),
        Some(HEADER_KEY)
    );
    assert_eq!(
        secrets.value("uploader/Zipline/apikey").as_deref(),
        Some(QUERY_KEY)
    );
    assert_eq!(
        std::fs::read_to_string(uploader_file(&state, "Zipline")).unwrap(),
        before
    );
    assert!(
        !uploader_file(&state, "Zipline")
            .with_extension("sxcu.part")
            .exists()
    );

    // Through, without its query key: the new values, the old key gone.
    secrets.fail_on(None);
    let without_query = file(
        temp.path(),
        "noquery.sxcu",
        &ZIPLINE
            .replace(HEADER_KEY, "zipline-NEW-key")
            .replace("apikey=q%2FSECRET%2Bkey&", ""),
    );
    let view = share_import_sxcu_impl(&state, &events, &secrets, &without_query).unwrap();
    assert_eq!(view.secrets, ["Authorization"]);
    assert_eq!(secrets.keys(), ["uploader/Zipline/Authorization"]);
    assert_eq!(
        secrets.value("uploader/Zipline/Authorization").as_deref(),
        Some("zipline-NEW-key")
    );
}

#[test]
fn only_known_secret_keys_can_be_set() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();
    import_zipline(&state, &secrets, temp.path());
    let set = |key: &str, value: Option<&str>| share_set_secret_impl(&state, &secrets, key, value);

    set(FIRESHARE_TOKEN, Some(TOKEN)).unwrap();
    set(FIRESHARE_PASSWORD, Some(PASSWORD)).unwrap();
    set("uploader/Zipline/Authorization", Some("new-SECRET-value")).unwrap();
    assert_eq!(
        secrets.value("uploader/Zipline/Authorization").as_deref(),
        Some("new-SECRET-value")
    );

    for key in [
        "fireshare/user",
        "fireshare",
        "uploader/Zipline/Format",
        "uploader/Zipline",
        "uploader/Other/Authorization",
        "uploader/catbox.moe/userhash",
        "uploader/../Authorization",
        "something/else",
        "",
    ] {
        let error = set(key, Some("x-SECRET-value")).unwrap_err();
        assert_eq!(error, format!("Unknown secret: {key}"));
        assert!(!error.contains("SECRET-value"), "{error}");
    }
    assert_eq!(
        secrets.keys(),
        [
            FIRESHARE_PASSWORD,
            FIRESHARE_TOKEN,
            "uploader/Zipline/Authorization",
            "uploader/Zipline/apikey"
        ]
    );

    // `None`, or nothing typed: forgotten.
    set(FIRESHARE_PASSWORD, None).unwrap();
    set(FIRESHARE_TOKEN, Some("")).unwrap();
    assert_eq!(
        secrets.keys(),
        ["uploader/Zipline/Authorization", "uploader/Zipline/apikey"]
    );
}

#[test]
fn share_settings_never_carry_a_secret_value() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();

    let empty = share_settings_impl(&state, &secrets).unwrap();
    assert!(!empty.fireshare_token_set && !empty.fireshare_password_set);
    assert!(empty.uploaders.is_empty());

    import_zipline(&state, &secrets, temp.path());
    secrets.set(FIRESHARE_TOKEN, TOKEN).unwrap();
    secrets.set(FIRESHARE_PASSWORD, PASSWORD).unwrap();
    let view = share_settings_impl(&state, &secrets).unwrap();
    assert!(view.fireshare_token_set && view.fireshare_password_set);
    assert_eq!(view.config.fireshare_user.as_deref(), Some("raid"));
    assert_eq!(view.uploaders[0].secrets, ["Authorization", "apikey"]);
    assert_no_secret(&serde_json::to_string(&view).unwrap());

    // Neither do the destinations of the menu.
    let destinations = share_destinations_impl(&state, &secrets, None).unwrap();
    assert_no_secret(&serde_json::to_string(&destinations).unwrap());
}

#[test]
fn the_destinations_say_what_is_configured_and_done() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();
    import_zipline(&state, &secrets, temp.path());
    secrets.delete("uploader/Zipline/apikey").unwrap();
    write_png(&temp.path().join(r"lib\Jeu\shot.png"));
    state.rescan_and_tidy().unwrap();
    let media = state
        .with_library(|library| library.list(&Default::default()))
        .unwrap()
        .unwrap()[0]
        .id;
    state
        .with_library(|library| {
            let share = library.add_share(media, "discord", "{}", true).unwrap();
            let mut share = library.share(share.id).unwrap();
            share.stage = ShareStage::Done;
            library.update_share(&share).unwrap();
        })
        .unwrap();

    let list = share_destinations_impl(&state, &secrets, Some(media)).unwrap();
    let row = |id: &str, label: &str, configured, done, needs_public_ok| DestinationView {
        id: id.into(),
        label: label.into(),
        configured,
        done,
        needs_public_ok,
    };
    assert_eq!(
        list,
        [
            // An address but no token.
            row("fireshare", "Fireshare", false, false, false),
            row("discord", "Discord", true, true, false),
            row("sxcu:catbox.moe", "catbox.moe", true, false, true),
            // A secret missing.
            row("sxcu:Zipline", "Zipline", false, false, true),
        ]
    );

    secrets.set(FIRESHARE_TOKEN, TOKEN).unwrap();
    secrets.set("uploader/Zipline/apikey", QUERY_KEY).unwrap();
    let events = Recorder::default();
    share_accept_public_impl(&state, &events, "Zipline").unwrap();
    let list = share_destinations_impl(&state, &secrets, None).unwrap();
    assert!(list.iter().all(|d| d.configured && !d.done), "{list:?}");
    assert_eq!(
        list.iter().map(|d| d.needs_public_ok).collect::<Vec<_>>(),
        [false, false, true, false]
    );
}

#[test]
fn accepting_the_public_warning_is_saved_once() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let events = Recorder::default();

    let error = share_accept_public_impl(&state, &events, "Nope").unwrap_err();
    assert_eq!(error, "The uploader Nope isn't set up");
    share_accept_public_impl(&state, &events, "catbox.moe").unwrap();
    share_accept_public_impl(&state, &events, "catbox.moe").unwrap();

    let saved = load_config(&state.paths).unwrap();
    assert_eq!(saved.share.public_ok, ["catbox.moe"]);
    assert_eq!(lock(&state.config).as_ref().unwrap(), &saved);
    // Told once, with the settings saved.
    assert_eq!(events.names(), [CONFIG_CHANGED]);
    assert_eq!(
        events.payloads(CONFIG_CHANGED)[0]["share"]["public_ok"],
        serde_json::json!(["catbox.moe"])
    );

    // `config.toml` changed by hand meanwhile: nothing is written over it.
    let mut by_hand = saved.clone();
    by_hand.share.discord_limit_mib = 50;
    save_config(&state.paths, &by_hand).unwrap();
    let secrets = FakeSecrets::default();
    import_zipline(&state, &secrets, temp.path());
    let error = share_accept_public_impl(&state, &events, "Zipline").unwrap_err();
    assert_eq!(error, config_stale());
}

#[test]
fn the_connection_test_checks_the_token_then_the_account() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();
    let probe = FakeProbe {
        images_enabled: true,
        check_fails: false,
        login: fine,
    };
    let test = |probe: &FakeProbe| share_test_fireshare_impl(&state, &secrets, probe).unwrap();

    // Nothing saved yet.
    assert_eq!(
        test(&probe),
        FireshareTest {
            token: TokenCheck::Error {
                message: no_fireshare_token()
            },
            login: LoginCheck::Skipped,
            message: None,
        }
    );

    secrets.set(FIRESHARE_TOKEN, TOKEN).unwrap();
    secrets.set(FIRESHARE_PASSWORD, PASSWORD).unwrap();
    assert_eq!(
        test(&probe),
        FireshareTest {
            token: TokenCheck::Ok {
                username: "raid".into(),
                images_enabled: true
            },
            login: LoginCheck::Ok,
            message: None,
        }
    );

    // Refusals, told without the secrets the server echoed.
    let refused = FakeProbe {
        images_enabled: true,
        check_fails: true,
        login: |password| {
            Err(PublicError::Other(UploadError::Transient {
                problem: Problem::Unavailable(HttpStatus {
                    code: 500,
                    body: format!("Fireshare crashed (login {password})"),
                }),
                retry_after: None,
            }))
        },
    };
    let result = test(&refused);
    assert_eq!(result.login, LoginCheck::Error);
    assert_eq!(
        result.token,
        TokenCheck::Error {
            message: "The server refused access (token or credentials): HTTP 401: bad token ***"
                .into()
        }
    );
    assert_eq!(
        result.message.as_deref(),
        Some("The server is unavailable for now (HTTP 500: Fireshare crashed (login ***))")
    );
    assert_no_secret(&serde_json::to_string(&result).unwrap());
    let mfa = FakeProbe {
        login: |_| Err(PublicError::Mfa),
        ..probe
    };
    assert_eq!(test(&mfa).login, LoginCheck::Mfa);
    let bad = FakeProbe {
        login: |_| Err(PublicError::BadLogin),
        ..probe
    };
    let result = test(&bad);
    assert_eq!(result.login, LoginCheck::Bad);
    assert_eq!(
        result.message.as_deref(),
        Some("Fireshare username or password refused")
    );
    crate::i18n::set_language("fr");
    assert_eq!(
        test(&bad).message.as_deref(),
        Some("identifiant ou mot de passe Fireshare refusé")
    );
    assert_eq!(
        test(&refused).message.as_deref(),
        Some(
            "Le serveur est indisponible pour le moment (HTTP 500 : Fireshare crashed (login ***))"
        )
    );
}

#[test]
fn images_refused_blocks_auto_screenshots_until_a_good_test() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();
    secrets.set(FIRESHARE_TOKEN, TOKEN).unwrap();
    let mut config = lock(&state.config).clone().unwrap();
    config.profile.upload_auto = Some(true);
    config.profile.upload_screenshots = Some(true);
    let profiles: Vec<GameProfile> = Vec::new();
    let auto = |kind| {
        auto_destination(
            &config,
            &profiles,
            None,
            kind,
            state.shares.images_refused(),
        )
    };
    assert_eq!(auto(MediaKind::Screenshot).as_deref(), Some("fireshare"));

    // Fireshare refused an image (503: no image folder).
    state.shares.set_images_refused(true);
    assert_eq!(auto(MediaKind::Screenshot), None);
    // The clips still go.
    assert_eq!(auto(MediaKind::Clip).as_deref(), Some("fireshare"));

    // A test that shows a server still without images changes nothing…
    let without = FakeProbe {
        images_enabled: false,
        check_fails: false,
        login: fine,
    };
    share_test_fireshare_impl(&state, &secrets, &without).unwrap();
    assert_eq!(auto(MediaKind::Screenshot), None);
    // … nor a failed one …
    let failed = FakeProbe {
        images_enabled: true,
        check_fails: true,
        login: fine,
    };
    share_test_fireshare_impl(&state, &secrets, &failed).unwrap();
    assert_eq!(auto(MediaKind::Screenshot), None);
    // … a good one does.
    let with = FakeProbe {
        images_enabled: true,
        check_fails: false,
        login: fine,
    };
    share_test_fireshare_impl(&state, &secrets, &with).unwrap();
    assert_eq!(auto(MediaKind::Screenshot).as_deref(), Some("fireshare"));
}

#[test]
fn the_shares_are_listed_with_the_names_of_their_media() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    write_png(&temp.path().join(r"lib\Jeu\a.png"));
    write_png(&temp.path().join(r"lib\Jeu\b.png"));
    state.rescan_and_tidy().unwrap();
    let ids: Vec<i64> = state
        .with_library(|library| library.list(&Default::default()))
        .unwrap()
        .unwrap()
        .iter()
        .map(|item| item.id)
        .collect();
    state
        .with_library(|library| {
            for id in &ids {
                library.add_share(*id, "discord", "{}", true).unwrap();
            }
        })
        .unwrap();

    let list = shares_list_impl(&state, 10).unwrap();
    let mut names: Vec<&str> = list.iter().map(|item| item.media_name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["a.png", "b.png"]);
    assert!(list.iter().all(|item| item.stage == ShareStage::Pending));
    assert_eq!(shares_list_impl(&state, 1).unwrap().len(), 1);
}

/// The media `names` written in `temp\lib\Jeu` and indexed, then one share
/// per `(media name, destination, stage, copy)`; returns their ids in that
/// order.
fn shared(
    state: &AppState,
    temp: &Path,
    names: &[&str],
    wanted: &[(&str, &str, ShareStage, Option<PathBuf>)],
) -> Vec<i64> {
    for name in names {
        write_png(&temp.join(r"lib\Jeu").join(name));
    }
    state.rescan_and_tidy().unwrap();
    state
        .with_library(|library| {
            let media = library.list(&Default::default()).unwrap();
            wanted
                .iter()
                .map(|(name, destination, stage, copy)| {
                    let id = media.iter().find(|item| item.name == *name).unwrap().id;
                    let mut share = library.add_share(id, destination, "{}", true).unwrap();
                    share.stage = *stage;
                    share.copy_path = copy.clone();
                    library.update_share(&share).unwrap();
                    share.id
                })
                .collect()
        })
        .unwrap()
}

/// A file `<temp>\shares\<folder>\copy.mp4`, as the queue keeps its copies.
fn cache_copy(temp: &Path, folder: &str) -> PathBuf {
    let path = temp.join("shares").join(folder).join("copy.mp4");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"copy").unwrap();
    path
}

fn sorted(mut ids: Vec<i64>) -> Vec<i64> {
    ids.sort_unstable();
    ids
}

fn left(state: &AppState) -> Vec<i64> {
    sorted(
        state
            .with_library(|library| library.recent_shares(100).unwrap())
            .unwrap()
            .iter()
            .map(|share| share.id)
            .collect(),
    )
}

#[test]
fn history_keeps_the_uploads_in_progress() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let original = temp.path().join(r"lib\Jeu\a.png");
    // The copies are named by folder before the ids are known: ids 1 to 5.
    let sending = cache_copy(temp.path(), "1");
    let failed_copy = cache_copy(temp.path(), "3");
    let ids = shared(
        &state,
        temp.path(),
        &["a.png"],
        &[
            (
                "a.png",
                "fireshare",
                ShareStage::Uploading,
                Some(sending.clone()),
            ),
            ("a.png", "sxcu:x", ShareStage::Done, None),
            (
                "a.png",
                "sxcu:y",
                ShareStage::Failed,
                Some(failed_copy.clone()),
            ),
            ("a.png", "sxcu:z", ShareStage::Cancelled, None),
            // Sent as it is: its copy is the original.
            ("a.png", "discord", ShareStage::Done, Some(original.clone())),
        ],
    );
    assert_eq!(ids, [1, 2, 3, 4, 5]);
    let media_before = state
        .with_library(|library| library.list(&Default::default()).unwrap())
        .unwrap();

    let cleared = shares_clear_impl(&state, &Recorder::default(), ShareClear::History).unwrap();

    assert_eq!(sorted(cleared), [2, 3, 4, 5]);
    assert_eq!(left(&state), [1]);
    // The upload in progress keeps its copy; the copy of the failed one,
    // in the cache, goes; the original is never touched.
    assert!(sending.is_file());
    assert!(!failed_copy.exists());
    assert!(!temp.path().join(r"shares\3").exists());
    assert!(original.is_file());
    // The media keep their share state.
    let media_after = state
        .with_library(|library| library.list(&Default::default()).unwrap())
        .unwrap();
    assert_eq!(media_after, media_before);
}

#[test]
fn unavailable_takes_failures_cancels_and_missing_files() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let ids = shared(
        &state,
        temp.path(),
        &["a.png", "b.png"],
        &[
            ("a.png", "fireshare", ShareStage::Done, None),
            ("b.png", "fireshare", ShareStage::Done, None),
            ("a.png", "sxcu:x", ShareStage::Failed, None),
            ("a.png", "sxcu:y", ShareStage::Cancelled, None),
            ("b.png", "discord", ShareStage::Pending, None),
        ],
    );
    // b.png deleted from the disk, still in the index.
    std::fs::remove_file(temp.path().join(r"lib\Jeu\b.png")).unwrap();

    let cleared = shares_clear_impl(&state, &Recorder::default(), ShareClear::Unavailable).unwrap();

    // Done with its file there, and open (even without its file): kept.
    assert_eq!(sorted(cleared), [ids[1], ids[2], ids[3]]);
    assert_eq!(left(&state), [ids[0], ids[4]]);
}

#[test]
fn unavailable_keeps_the_shares_of_a_library_out_of_reach() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let ids = shared(
        &state,
        temp.path(),
        &["a.png", "b.png"],
        &[
            ("a.png", "fireshare", ShareStage::Done, None),
            ("b.png", "sxcu:x", ShareStage::Done, None),
            ("b.png", "sxcu:y", ShareStage::Failed, None),
        ],
    );
    // The library folder away (an unplugged disk, a NAS off): its files
    // are not gone, only out of reach.
    std::fs::rename(temp.path().join("lib"), temp.path().join("away")).unwrap();

    let cleared = shares_clear_impl(&state, &Recorder::default(), ShareClear::Unavailable).unwrap();

    // Only the failure goes.
    assert_eq!(cleared, [ids[2]]);
    assert_eq!(left(&state), [ids[0], ids[1]]);
}

#[test]
fn a_file_on_a_drive_out_of_reach_is_not_gone() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("lib");
    std::fs::create_dir_all(&root).unwrap();
    let mut gone = GoneFiles::new(root.clone());
    // In the library, the file deleted: gone; there: not gone.
    assert!(gone.is_gone(&root.join(r"Jeu\a.png")));
    write_png(&root.join(r"Jeu\b.png"));
    assert!(!gone.is_gone(&root.join(r"Jeu\b.png")));
    // Outside the library (an old folder), on a drive not mounted: not gone.
    let unmounted = ('D'..='Z')
        .map(|letter| PathBuf::from(format!(r"{letter}:\")))
        .find(|drive| !drive.is_dir())
        .expect("a drive letter not mounted");
    assert!(!gone.is_gone(&unmounted.join(r"Clips\Jeu\a.png")));
    assert!(!gone.is_gone(&unmounted.join(r"Clips\Jeu\b.png")));

    // The library root away: what is under it is not gone.
    let away =
        GoneFiles::new(temp.path().join("absent")).is_gone(&temp.path().join(r"absent\Jeu\a.png"));
    assert!(!away);
}

#[test]
fn unavailable_compares_the_library_root_case_ignored() {
    let temp = tempfile::tempdir().unwrap();
    let ids = {
        let state = state_in(temp.path());
        shared(
            &state,
            temp.path(),
            &["a.png"],
            &[("a.png", "fireshare", ShareStage::Done, None)],
        )
    };
    // The library root written in another case than the paths of its
    // media (`…\LIB` and `…\lib\Jeu\a.png`), then away.
    let library = Library::open(&temp.path().join("library.db"), temp.path().join("LIB")).unwrap();
    let state = AppState::for_tests(temp.path(), Ok(library));
    std::fs::rename(temp.path().join("lib"), temp.path().join("away")).unwrap();

    let cleared = shares_clear_impl(&state, &Recorder::default(), ShareClear::Unavailable).unwrap();

    assert!(cleared.is_empty());
    assert_eq!(left(&state), ids);
}

/// The disk of [`GoneFiles`] in the tests: which folders and files are
/// there, which volumes are away, and every question asked.
#[derive(Default)]
struct FakeDisk {
    dirs: Vec<PathBuf>,
    files: Vec<PathBuf>,
    offline: Vec<String>,
    asked: RefCell<Vec<String>>,
}

impl Disk for FakeDisk {
    fn exists(&self, path: &Path) -> bool {
        self.asked
            .borrow_mut()
            .push(format!("exists {}", path.display()));
        self.files.iter().any(|file| file == path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.asked
            .borrow_mut()
            .push(format!("is_dir {}", path.display()));
        self.dirs.iter().any(|dir| dir == path)
    }

    fn volume_offline(&self, path: &Path) -> bool {
        self.asked
            .borrow_mut()
            .push(format!("volume {}", path.display()));
        let volume = path.components().next().unwrap();
        let volume = volume.as_os_str().to_string_lossy().to_lowercase();
        self.offline.contains(&volume)
    }
}

#[test]
fn a_library_root_out_of_reach_is_asked_once_and_its_files_never() {
    let disk = FakeDisk::default();
    let mut gone = GoneFiles::with_disk(PathBuf::from(r"\\nas\clips\Captuwured"), &disk);
    for path in [
        r"\\nas\clips\Captuwured\Jeu\a.mp4",
        r"\\NAS\Clips\captuwured\Jeu\b.mp4",
        r"\\nas\clips\Captuwured\Autre\c.png",
    ] {
        assert!(!gone.is_gone(Path::new(path)), "{path}");
    }
    assert_eq!(
        *disk.asked.borrow(),
        [r"is_dir \\nas\clips\Captuwured"],
        "one check of the root, no file looked at"
    );
}

#[test]
fn a_volume_out_of_reach_is_asked_once_and_its_files_never() {
    let disk = FakeDisk {
        dirs: vec![PathBuf::from(r"C:\Clips")],
        files: vec![PathBuf::from(r"C:\Clips\Jeu\here.mp4")],
        offline: vec![r"\\nas\old".into()],
        ..FakeDisk::default()
    };
    let mut gone = GoneFiles::with_disk(PathBuf::from(r"C:\Clips"), &disk);
    // Outside the library, on a share away: kept, its files never looked at.
    assert!(!gone.is_gone(Path::new(r"\\nas\old\Jeu\a.mp4")));
    assert!(!gone.is_gone(Path::new(r"\\NAS\Old\Jeu\b.mp4")));
    // In the library, which is there: looked at.
    assert!(!gone.is_gone(Path::new(r"C:\Clips\Jeu\here.mp4")));
    assert!(gone.is_gone(Path::new(r"c:\clips\Jeu\deleted.mp4")));
    assert_eq!(
        *disk.asked.borrow(),
        [
            r"is_dir C:\Clips",
            r"volume \\nas\old\Jeu\a.mp4",
            r"exists C:\Clips\Jeu\here.mp4",
            r"exists c:\clips\Jeu\deleted.mp4",
        ]
    );
}

#[test]
fn clearing_tells_the_ids() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let ids = shared(
        &state,
        temp.path(),
        &["a.png"],
        &[
            ("a.png", "sxcu:x", ShareStage::Failed, None),
            ("a.png", "fireshare", ShareStage::Linking, None),
        ],
    );
    let events = Recorder::default();
    let cleared = shares_clear_impl(&state, &events, ShareClear::History).unwrap();
    assert_eq!(cleared, [ids[0]]);
    assert_eq!(
        events.payloads(shares::SHARES_CLEARED),
        [serde_json::json!({ "ids": [ids[0]] })]
    );
    assert_eq!(shares::SHARES_CLEARED, "shares-cleared");

    // Nothing left to clear: nothing told.
    let again = Recorder::default();
    assert!(
        shares_clear_impl(&state, &again, ShareClear::History)
            .unwrap()
            .is_empty()
    );
    assert!(again.names().is_empty());

    // As the window names them.
    assert_eq!(
        serde_json::from_str::<ShareClear>("\"history\"").unwrap(),
        ShareClear::History
    );
    assert_eq!(
        serde_json::from_str::<ShareClear>("\"unavailable\"").unwrap(),
        ShareClear::Unavailable
    );
}

#[test]
fn the_json_forms_of_the_share_commands() {
    fn json(value: impl Serialize) -> serde_json::Value {
        serde_json::to_value(value).unwrap()
    }
    assert_eq!(
        json(ShareStartResult::from(ShareRequest::AlreadyDone {
            url: Some("https://x/w/1".into())
        })),
        serde_json::json!({"kind": "already_done", "share_id": null, "url": "https://x/w/1", "name": null})
    );
    assert_eq!(
        json(ShareStartResult::from(ShareRequest::Queued(7))),
        serde_json::json!({"kind": "queued", "share_id": 7, "url": null, "name": null})
    );
    assert_eq!(
        json(ShareStartResult::from(ShareRequest::NeedsPublicOk(
            "catbox.moe".into()
        ))),
        serde_json::json!({"kind": "needs_public_ok", "share_id": null, "url": null, "name": "catbox.moe"})
    );
    assert_eq!(
        json(ShareStartResult::from(ShareRequest::InProgress(8)))["kind"],
        "in_progress"
    );
    assert_eq!(
        json(ShareStartResult::from(ShareRequest::NeedsSetup(
            "Fireshare".into()
        ))),
        serde_json::json!({"kind": "needs_setup", "share_id": null, "url": null, "name": "Fireshare"})
    );
    assert_eq!(
        json(FireshareTest {
            token: TokenCheck::Ok {
                username: "raid".into(),
                images_enabled: false
            },
            login: LoginCheck::Skipped,
            message: None,
        }),
        serde_json::json!({
            "token": {"status": "ok", "username": "raid", "images_enabled": false},
            "login": "skipped",
            "message": null
        })
    );
    assert_eq!(
        json(TokenCheck::Error {
            message: "non".into()
        }),
        serde_json::json!({"status": "error", "message": "non"})
    );
    assert_eq!(
        json(DestinationView {
            id: "discord".into(),
            label: "Discord".into(),
            configured: true,
            done: false,
            needs_public_ok: false,
        }),
        serde_json::json!({
            "id": "discord", "label": "Discord", "configured": true, "done": false,
            "needs_public_ok": false
        })
    );
}

/// The Discord webhook add-on of the repository, installed in `state`.
fn install_discord_addon(state: &AppState) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../addons/sharing/discord-webhook");
    let manifest = std::fs::read_to_string(root.join("addon.json")).unwrap();
    let sxcu = std::fs::read(root.join("Discord webhook.sxcu")).unwrap();
    let bytes =
        clipper_addons::write_package(&manifest, &[("Discord webhook.sxcu", &sxcu)]).unwrap();
    let package = clipper_addons::read_package(&bytes).unwrap();
    state
        .addons
        .install(&package, clipper_addons::Origin::Store)
        .unwrap();
}

#[test]
fn addon_uploader_is_listed() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();
    install_discord_addon(&state);

    let view = share_settings_impl(&state, &secrets).unwrap();
    assert_eq!(
        view.uploaders,
        [UploaderView {
            name: "Discord webhook".into(),
            url: "{secret:webhook_url}".into(),
            secrets: vec!["webhook_url".into()],
            secrets_saved: vec![],
            addon: Some("Discord webhook".into()),
        }]
    );
    // Not set up until its address is saved, then a destination like another.
    let configured = |state: &AppState| {
        share_destinations_impl(state, &secrets, None)
            .unwrap()
            .into_iter()
            .find(|d| d.id == "sxcu:Discord webhook")
            .map(|d| d.configured)
    };
    assert_eq!(configured(&state), Some(false));
    let url = "https://discord.com/api/webhooks/1/SECRET-token";
    share_set_secret_impl(
        &state,
        &secrets,
        "uploader/Discord webhook/webhook_url",
        Some(url),
    )
    .unwrap();
    assert_eq!(configured(&state), Some(true));
    // The share queue finds it, its address filled.
    let found = crate::addons::addon_uploader(&state.addons, "Discord webhook").unwrap();
    let filled = sxcu::fill_secrets(&read_sxcu(&found).unwrap(), &|f| {
        secrets.value(&uploader_key("Discord webhook", f))
    })
    .unwrap();
    assert_eq!(filled.url, url);
}

#[test]
fn hand_uploader_wins_over_addon() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();
    install_discord_addon(&state);
    let hand = ZIPLINE.replace("\"Zipline\"", "\"Discord webhook\"");
    let path = file(temp.path(), "mine.sxcu", &hand);
    share_import_sxcu_impl(&state, &Recorder::default(), &secrets, &path).unwrap();

    let uploaders = share_settings_impl(&state, &secrets).unwrap().uploaders;
    assert_eq!(uploaders.len(), 1);
    assert_eq!(uploaders[0].addon, None);
    assert_eq!(uploaders[0].url, "https://zipline.example.com/api/upload");
    let ids: Vec<String> = share_destinations_impl(&state, &secrets, None)
        .unwrap()
        .into_iter()
        .map(|d| d.id)
        .filter(|id| id == "sxcu:Discord webhook")
        .collect();
    assert_eq!(ids.len(), 1);
}

#[test]
fn addon_uploader_cannot_be_removed_here() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let secrets = FakeSecrets::default();
    install_discord_addon(&state);
    let error =
        share_remove_uploader_impl(&state, &Recorder::default(), &secrets, "Discord webhook")
            .unwrap_err();
    assert!(
        error.contains(&tr(
            "error.share.addon_uploader",
            &[("name", &"Discord webhook")]
        )),
        "{error}"
    );
    assert_eq!(
        share_settings_impl(&state, &secrets)
            .unwrap()
            .uploaders
            .len(),
        1
    );
}
