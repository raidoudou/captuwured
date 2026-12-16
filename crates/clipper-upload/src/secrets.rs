//! Secrets of the uploads (Fireshare token and password, header values of the
//! `.sxcu` uploaders), kept in the Windows Credential Manager and nowhere
//! else: generic credentials named [`PREFIX`]`<key>`, readable by the user's
//! own session only.
//!
//! Keys: `fireshare/token`, `fireshare/password`, `uploader/<name>/<field>`.
//! A value is stored and returned unchanged, character for character. The
//! errors name the key, never the value.
//!
//! The secrets saved under the app's former name ([`LEGACY_PREFIX`]) move
//! to [`PREFIX`] the first time they are read: written under the new name,
//! then, only once that worked, deleted under the old one.

use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows::core::{PCWSTR, PWSTR};

/// What every target name starts with in the Credential Manager.
pub const PREFIX: &str = "Captuwured/";

/// What target names started with before the app was renamed.
pub const LEGACY_PREFIX: &str = "Raidtech Clipper/";

/// Most bytes of a value, in UTF-16 (`CRED_MAX_CREDENTIAL_BLOB_SIZE`).
pub const MAX_VALUE_BYTES: usize = 2560;

/// What was being done with a secret when Windows refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretAction {
    Save,
    Read,
    Delete,
}

/// Why a secret could not be saved, read or deleted (the app says it). It
/// names the key, never the value.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    /// Longer than [`MAX_VALUE_BYTES`] in UTF-16.
    #[error("secret too long: {MAX_VALUE_BYTES} bytes at most (in UTF-16)")]
    TooLong,
    /// Stored by something else, not text: its content is not shown.
    #[error("the secret {0} of the Windows Credential Manager is unreadable")]
    Unreadable(String),
    /// An empty key, or one with a NUL.
    #[error("invalid secret name")]
    InvalidKey,
    /// Windows refused: the system's message (English).
    #[error("cannot {action:?} the secret {key} in the Windows Credential Manager ({error})")]
    Refused {
        action: SecretAction,
        key: String,
        error: String,
    },
}

/// Stores `value` under `key`, replacing what was there. It stays on this
/// computer (`CRED_PERSIST_LOCAL_MACHINE`: never roamed to another one).
pub fn set(key: &str, value: &str) -> Result<(), SecretError> {
    set_at(PREFIX, key, value)
}

/// The value stored under `key`, `None` when there is none. One found only
/// under [`LEGACY_PREFIX`] moves to [`PREFIX`]; a move that fails is tried
/// again at the next read, and the value is returned all the same.
pub fn get(key: &str) -> Result<Option<String>, SecretError> {
    if let Some(value) = get_at(PREFIX, key)? {
        return Ok(Some(value));
    }
    let Some(value) = get_at(LEGACY_PREFIX, key)? else {
        return Ok(None);
    };
    // Deleted under the old name only once it is under the new one.
    if set_at(PREFIX, key, &value).is_ok() {
        let _ = delete_at(LEGACY_PREFIX, key);
    }
    Ok(Some(value))
}

/// Forgets the value stored under `key`, under the app's former name too
/// (else it would come back at the next read). Not an error when there is
/// none.
pub fn delete(key: &str) -> Result<(), SecretError> {
    delete_at(PREFIX, key)?;
    delete_at(LEGACY_PREFIX, key)
}

/// Whether a value is stored under `key`.
pub fn has(key: &str) -> bool {
    matches!(get(key), Ok(Some(_)))
}

/// [`set`] under the target name `prefix` + `key`.
fn set_at(prefix: &str, key: &str, value: &str) -> Result<(), SecretError> {
    let mut target = target_name(prefix, key)?;
    let mut blob: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
    if blob.len() > MAX_VALUE_BYTES {
        return Err(SecretError::TooLong);
    }
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: `credential` points to `target` (NUL-terminated) and to the
    // `blob.len()` bytes of `blob`, both alive during the call, which only
    // reads them.
    unsafe { CredWriteW(&credential, 0) }.map_err(|e| failure(SecretAction::Save, key, &e))
}

/// The value stored under the target name `prefix` + `key`.
fn get_at(prefix: &str, key: &str) -> Result<Option<String>, SecretError> {
    let target = target_name(prefix, key)?;
    let mut credential: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `target` is NUL-terminated and alive during the call;
    // `credential` receives a block released by the `Found` guard below.
    let read = unsafe {
        CredReadW(
            PCWSTR(target.as_ptr()),
            CRED_TYPE_GENERIC,
            None,
            &mut credential,
        )
    };
    match read {
        Ok(()) => {}
        Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => return Ok(None),
        Err(e) => return Err(failure(SecretAction::Read, key, &e)),
    }
    let found = Found(credential);
    // SAFETY: a successful `CredReadW` returns a valid `CREDENTIALW` whose
    // blob holds `CredentialBlobSize` bytes; both live until `found` drops.
    let blob: &[u8] = unsafe {
        let credential = &*found.0;
        if credential.CredentialBlob.is_null() || credential.CredentialBlobSize == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(
                credential.CredentialBlob,
                credential.CredentialBlobSize as usize,
            )
        }
    };
    let (units, rest) = blob.as_chunks::<2>();
    let wide: Vec<u16> = units.iter().map(|&unit| u16::from_le_bytes(unit)).collect();
    match String::from_utf16(&wide) {
        Ok(value) if rest.is_empty() => Ok(Some(value)),
        // Written by something else: the content is not shown.
        _ => Err(SecretError::Unreadable(key.to_owned())),
    }
}

/// Deletes the target name `prefix` + `key`. Not an error when there is
/// none.
fn delete_at(prefix: &str, key: &str) -> Result<(), SecretError> {
    let target = target_name(prefix, key)?;
    // SAFETY: `target` is NUL-terminated and alive during the call.
    match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
        Err(e) => Err(failure(SecretAction::Delete, key, &e)),
    }
}

/// The target name of `key` under `prefix`, in UTF-16 with its NUL.
fn target_name(prefix: &str, key: &str) -> Result<Vec<u16>, SecretError> {
    if key.is_empty() || key.contains('\0') {
        return Err(SecretError::InvalidKey);
    }
    Ok(format!("{prefix}{key}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect())
}

/// The message of a refusal by Windows: the key and the system error, never
/// the value.
fn failure(action: SecretAction, key: &str, error: &windows::core::Error) -> SecretError {
    SecretError::Refused {
        action,
        key: key.to_owned(),
        error: error.to_string(),
    }
}

/// A credential returned by `CredReadW`, released on drop.
struct Found(*mut CREDENTIALW);

impl Drop for Found {
    fn drop(&mut self) {
        // SAFETY: the block comes from `CredReadW` and is released once.
        unsafe { CredFree(self.0.cast()) };
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    /// A key no other test or run uses, deleted from the Credential Manager
    /// on drop: a failed assertion leaves nothing behind.
    struct TestKey(String);

    impl TestKey {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            Self(format!(
                "test/{}-{nanos}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ))
        }
    }

    impl Drop for TestKey {
        fn drop(&mut self) {
            let _ = delete_at(PREFIX, &self.0);
            let _ = delete_at(LEGACY_PREFIX, &self.0);
        }
    }

    #[test]
    fn the_prefix_is_the_app_name() {
        assert_eq!(PREFIX, "Captuwured/");
        assert_eq!(LEGACY_PREFIX, "Raidtech Clipper/");
    }

    #[test]
    fn a_secret_of_the_former_name_moves_when_read() {
        let key = TestKey::new();
        set_at(LEGACY_PREFIX, &key.0, "old token").unwrap();
        assert_eq!(get_at(PREFIX, &key.0).unwrap(), None);

        assert_eq!(get(&key.0).unwrap().as_deref(), Some("old token"));
        assert_eq!(
            get_at(PREFIX, &key.0).unwrap().as_deref(),
            Some("old token")
        );
        assert_eq!(get_at(LEGACY_PREFIX, &key.0).unwrap(), None, "moved");
        // Read again: from the new name.
        assert_eq!(get(&key.0).unwrap().as_deref(), Some("old token"));
    }

    #[test]
    fn the_new_name_wins_over_the_former_one() {
        let key = TestKey::new();
        set_at(LEGACY_PREFIX, &key.0, "old").unwrap();
        set(&key.0, "new").unwrap();

        assert_eq!(get(&key.0).unwrap().as_deref(), Some("new"));
        assert_eq!(
            get_at(LEGACY_PREFIX, &key.0).unwrap().as_deref(),
            Some("old"),
            "not touched when the new name has a value"
        );
    }

    #[test]
    fn has_finds_a_secret_of_the_former_name() {
        let key = TestKey::new();
        set_at(LEGACY_PREFIX, &key.0, "v").unwrap();
        assert!(has(&key.0));
    }

    #[test]
    fn delete_forgets_both_names() {
        let key = TestKey::new();
        set_at(LEGACY_PREFIX, &key.0, "old").unwrap();
        set(&key.0, "new").unwrap();

        delete(&key.0).unwrap();

        assert_eq!(get_at(PREFIX, &key.0).unwrap(), None);
        assert_eq!(get_at(LEGACY_PREFIX, &key.0).unwrap(), None);
        assert_eq!(get(&key.0).unwrap(), None, "nothing comes back");
    }

    #[test]
    fn secrets_round_trip() {
        let key = TestKey::new();
        // Percent-encoded as written in a .sxcu: never decoded or re-encoded.
        let value = "s3cr%2Bt é 🔑 a+b/c==";
        assert!(!has(&key.0));
        set(&key.0, value).unwrap();
        assert_eq!(get(&key.0).unwrap().as_deref(), Some(value));
        assert!(has(&key.0));

        set(&key.0, "replaced").unwrap();
        assert_eq!(get(&key.0).unwrap().as_deref(), Some("replaced"));

        delete(&key.0).unwrap();
        assert_eq!(get(&key.0).unwrap(), None);
        assert!(!has(&key.0));
    }

    #[test]
    fn a_missing_secret_is_none() {
        let key = TestKey::new();
        assert_eq!(get(&key.0).unwrap(), None);
        assert!(!has(&key.0));
        // Deleting what is not there is fine.
        delete(&key.0).unwrap();
    }

    #[test]
    fn an_oversized_secret_is_refused() {
        let key = TestKey::new();
        // 1 281 UTF-16 units: 2 562 bytes.
        let too_long = "x".repeat(MAX_VALUE_BYTES / 2 + 1);
        let error = set(&key.0, &too_long).unwrap_err();
        assert_eq!(error, SecretError::TooLong);
        assert!(!has(&key.0), "nothing is stored");

        // Right at the limit; an emoji counts for 4 bytes.
        let longest = format!("{}🔑", "x".repeat(MAX_VALUE_BYTES / 2 - 2));
        set(&key.0, &longest).unwrap();
        assert_eq!(get(&key.0).unwrap().as_deref(), Some(longest.as_str()));
    }

    #[test]
    fn an_invalid_key_is_refused_without_the_value() {
        for key in ["", "a\0b"] {
            let error = set(key, "hunter2-value").unwrap_err();
            assert_eq!(error, SecretError::InvalidKey);
            assert!(!error.to_string().contains("hunter2-value"), "{error}");
            assert!(get(key).is_err());
            assert!(delete(key).is_err());
            assert!(!has(key));
        }
    }
}
