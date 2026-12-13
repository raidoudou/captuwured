//! Secrets of the uploads (Fireshare token and password, header values of the
//! `.sxcu` uploaders), kept in the Windows Credential Manager and nowhere
//! else: generic credentials named [`PREFIX`]`<key>`, readable by the user's
//! own session only.
//!
//! Keys: `fireshare/token`, `fireshare/password`, `uploader/<name>/<field>`.
//! A value is stored and returned unchanged, character for character. The
//! errors name the key, never the value.

use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows::core::{PCWSTR, PWSTR};

/// What every target name starts with in the Credential Manager.
pub const PREFIX: &str = "Raidtech Clipper/";

/// Most bytes of a value, in UTF-16 (`CRED_MAX_CREDENTIAL_BLOB_SIZE`).
const MAX_VALUE_BYTES: usize = 2560;

/// Stores `value` under `key`, replacing what was there. It stays on this
/// computer (`CRED_PERSIST_LOCAL_MACHINE`: never roamed to another one).
pub fn set(key: &str, value: &str) -> Result<(), String> {
    let mut target = target_name(key)?;
    let mut blob: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
    if blob.len() > MAX_VALUE_BYTES {
        return Err("Secret trop long : 2 560 octets au plus (en UTF-16)".into());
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
    unsafe { CredWriteW(&credential, 0) }.map_err(|e| failure("enregistrer", key, &e))
}

/// The value stored under `key`, `None` when there is none.
pub fn get(key: &str) -> Result<Option<String>, String> {
    let target = target_name(key)?;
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
        Err(e) => return Err(failure("lire", key, &e)),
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
        _ => Err(format!(
            "Le secret « {key} » du Gestionnaire d'identification Windows est illisible"
        )),
    }
}

/// Forgets the value stored under `key`. Not an error when there is none.
pub fn delete(key: &str) -> Result<(), String> {
    let target = target_name(key)?;
    // SAFETY: `target` is NUL-terminated and alive during the call.
    match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
        Err(e) => Err(failure("supprimer", key, &e)),
    }
}

/// Whether a value is stored under `key`.
pub fn has(key: &str) -> bool {
    matches!(get(key), Ok(Some(_)))
}

/// The target name of `key`, in UTF-16 with its NUL.
fn target_name(key: &str) -> Result<Vec<u16>, String> {
    if key.is_empty() || key.contains('\0') {
        return Err("Nom de secret invalide".into());
    }
    Ok(format!("{PREFIX}{key}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect())
}

/// The message of a refusal by Windows: the key and the system error, never
/// the value.
fn failure(action: &str, key: &str, error: &windows::core::Error) -> String {
    format!(
        "Impossible de {action} le secret « {key} » dans le Gestionnaire d'identification Windows ({error})"
    )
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
            let _ = delete(&self.0);
        }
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
        assert_eq!(error, "Secret trop long : 2 560 octets au plus (en UTF-16)");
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
            assert!(!error.contains("hunter2-value"), "{error}");
            assert!(get(key).is_err());
            assert!(delete(key).is_err());
            assert!(!has(key));
        }
    }
}
