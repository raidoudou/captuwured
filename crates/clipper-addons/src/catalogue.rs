//! The catalogue of the store: `catalogue.json`, signed with minisign
//! (`catalogue.json.minisig`).

use serde::{Deserialize, Serialize};

use crate::{AddonError, AddonType, Origin, Version};

/// Largest catalogue read, in bytes.
pub const MAX_CATALOGUE_BYTES: u64 = 1024 * 1024;

/// The development public key: the local test catalogue is signed with its
/// secret half (`tests/fixtures/dev.key`, committed, never for a release).
pub const DEV_PUBLIC_KEY: &str = include_str!("../tests/fixtures/dev.pub");

/// The key the store online is trusted with: the public half of the
/// release key (`clipper-cli addon keygen`; its secret half never enters the
/// repository, see `addons/README.md`). The development key is only ever
/// trusted for a local store (`[addons] catalogue`).
pub const RELEASE_PUBLIC_KEY: Option<&str> = Some(include_str!("../release.pub"));

/// `catalogue.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalogue {
    /// The format: 1.
    pub version: u32,
    pub addons: Vec<CatalogueEntry>,
}

/// An add-on of the catalogue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogueEntry {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_fr: Option<String>,
    pub r#type: AddonType,
    pub version: Version,
    pub min_app: Version,
    /// Of the `.cwaddon`, in bytes.
    pub size: u64,
    /// Of the `.cwaddon`, lower-case hex.
    pub sha256: String,
    /// The `.cwaddon`, relative to the catalogue.
    pub file: String,
    /// Its preview (a PNG next to the catalogue), relative to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    pub author: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description_fr: Option<String>,
}

/// Checks the signature of `json` with `public_key` (the text of a
/// minisign `.pub` file), then reads it.
pub fn verify_catalogue(
    json: &[u8],
    minisig: &str,
    public_key: &str,
) -> Result<Catalogue, AddonError> {
    if json.len() as u64 > MAX_CATALOGUE_BYTES {
        return Err(AddonError::TooLarge {
            what: "the catalogue".into(),
            max: MAX_CATALOGUE_BYTES,
        });
    }
    let sig = |e: minisign_verify::Error| AddonError::Signature(e.to_string());
    let key = minisign_verify::PublicKey::decode(public_key).map_err(sig)?;
    let signature = minisign_verify::Signature::decode(minisig).map_err(sig)?;
    key.verify(json, &signature, false).map_err(sig)?;
    // Read loosely: a later store may add fields, or add-ons of a type this
    // app does not know; those entries are left out, the rest is offered.
    #[derive(Deserialize)]
    struct Loose {
        version: u32,
        addons: Vec<serde_json::Value>,
    }
    let loose: Loose =
        serde_json::from_slice(json).map_err(|e| AddonError::Json(format!("catalogue: {e}")))?;
    if loose.version != 1 {
        return Err(AddonError::Json(format!(
            "catalogue format {} is not known",
            loose.version
        )));
    }
    let addons = loose
        .addons
        .into_iter()
        .filter_map(
            |entry| match serde_json::from_value::<CatalogueEntry>(entry) {
                Ok(entry) => Some(entry),
                Err(e) => {
                    tracing::info!("catalogue entry left out: {e}");
                    None
                }
            },
        )
        .collect();
    Ok(Catalogue { version: 1, addons })
}

/// The secret half of the development key (committed: only for the local
/// test catalogue and the tests, never for a release).
#[cfg(feature = "sign")]
pub const DEV_SECRET_KEY: &str = include_str!("../tests/fixtures/dev.key");

/// The signature (`.minisig` text) of `data` with `secret_key`, the text of
/// a minisign secret key file; `password` for an encrypted one (the user's
/// real key), `None` for the development key.
#[cfg(feature = "sign")]
pub fn sign(data: &[u8], secret_key: &str, password: Option<String>) -> Result<String, AddonError> {
    let sig = |e: minisign::PError| AddonError::Signature(e.to_string());
    let key_box = minisign::SecretKeyBox::from_string(secret_key).map_err(sig)?;
    let key = match password {
        Some(password) => key_box.into_secret_key(Some(password)),
        None => key_box.into_unencrypted_secret_key(),
    }
    .map_err(sig)?;
    let signature = minisign::sign(
        None,
        &key,
        std::io::Cursor::new(data),
        Some("captuwured add-ons"),
        None,
    )
    .map_err(sig)?;
    Ok(signature.into_string())
}

/// What the store offers for an add-on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Install,
    Installed,
    Update { from: Version },
    NeedsApp(Version),
}

/// What the store offers for `entry`, given the version and origin of the
/// one installed, if any, and the version of the app. An add-on installed
/// from a file is never updated from the catalogue.
pub fn availability(
    entry: &CatalogueEntry,
    installed: Option<(Version, Origin)>,
    app: &Version,
) -> Availability {
    match installed {
        Some((_, Origin::File)) => Availability::Installed,
        Some((version, Origin::Store)) if version >= entry.version => Availability::Installed,
        _ if entry.min_app > *app => Availability::NeedsApp(entry.min_app),
        Some((version, Origin::Store)) => Availability::Update { from: version },
        None => Availability::Install,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{AddonError, Origin, Version};

    #[test]
    fn the_release_key_is_a_key_of_its_own() {
        let release = RELEASE_PUBLIC_KEY.expect("the release key");
        assert!(minisign_verify::PublicKey::decode(release).is_ok());
        assert_ne!(release.trim(), DEV_PUBLIC_KEY.trim());
    }

    pub(crate) const DEV_SECRET_KEY: &str = include_str!("../tests/fixtures/dev.key");

    /// Signs `data` with the development key, as the publish command does.
    pub(crate) fn sign_dev(data: &[u8]) -> String {
        let sk = minisign::SecretKeyBox::from_string(DEV_SECRET_KEY)
            .unwrap()
            .into_unencrypted_secret_key()
            .unwrap();
        minisign::sign(
            None,
            &sk,
            std::io::Cursor::new(data),
            Some("captuwured add-ons"),
            None,
        )
        .unwrap()
        .into_string()
    }

    #[cfg(feature = "sign")]
    #[test]
    fn sign_gives_what_verify_accepts() {
        let json = br#"{"version": 1, "addons": []}"#;
        let signature = super::sign(json, super::DEV_SECRET_KEY, None).unwrap();
        assert!(verify_catalogue(json, &signature, DEV_PUBLIC_KEY).is_ok());
        assert!(verify_catalogue(b"{}", &signature, DEV_PUBLIC_KEY).is_err());
    }

    pub(crate) fn entry(id: &str, version: &str, min_app: &str) -> CatalogueEntry {
        CatalogueEntry {
            id: id.into(),
            name: id.into(),
            name_fr: None,
            r#type: crate::AddonType::Theme,
            version: version.parse().unwrap(),
            min_app: min_app.parse().unwrap(),
            size: 10,
            sha256: "00".repeat(32),
            file: format!("{id}-{version}.cwaddon"),
            preview: None,
            author: "Raidtech".into(),
            description: "D".into(),
            description_fr: None,
        }
    }

    fn catalogue_json() -> Vec<u8> {
        serde_json::to_vec(&Catalogue {
            version: 1,
            addons: vec![entry("theme-sauge", "1.0.0", "0.1.0")],
        })
        .unwrap()
    }

    #[test]
    #[ignore = "makes the development key pair (run once, commit the fixtures)"]
    fn make_dev_key() {
        let kp = minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519)
            .unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("dev.pub"), kp.pk.to_box().unwrap().into_string()).unwrap();
        std::fs::write(
            dir.join("dev.key"),
            kp.sk
                .to_box(Some("development key: never for a release"))
                .unwrap()
                .into_string(),
        )
        .unwrap();
    }

    #[test]
    fn signed_catalogue_verifies() {
        let json = catalogue_json();
        let c = verify_catalogue(&json, &sign_dev(&json), DEV_PUBLIC_KEY).unwrap();
        assert_eq!(c.addons.len(), 1);
    }

    #[test]
    fn tampered_catalogue_fails() {
        let json = catalogue_json();
        let sig = sign_dev(&json);
        let mut bad = json.clone();
        let at = bad.iter().position(|b| *b == b'1').unwrap();
        bad[at] = b'2';
        assert!(matches!(
            verify_catalogue(&bad, &sig, DEV_PUBLIC_KEY),
            Err(AddonError::Signature(_))
        ));
        assert!(matches!(
            verify_catalogue(&json, "garbage", DEV_PUBLIC_KEY),
            Err(AddonError::Signature(_))
        ));
    }

    #[test]
    fn unknown_catalogue_version_is_refused() {
        let json = br#"{"version": 2, "addons": []}"#;
        assert!(matches!(
            verify_catalogue(json, &sign_dev(json), DEV_PUBLIC_KEY),
            Err(AddonError::Json(_))
        ));
    }

    #[test]
    fn min_app_newer_is_incompatible() {
        let app: Version = "0.1.0".parse().unwrap();
        let e = entry("theme-x", "1.0.0", "9.0.0");
        assert_eq!(
            availability(&e, None, &app),
            Availability::NeedsApp("9.0.0".parse().unwrap())
        );
    }

    #[test]
    fn install_installed_update() {
        let app: Version = "0.1.0".parse().unwrap();
        let e = entry("theme-x", "1.1.0", "0.1.0");
        assert_eq!(availability(&e, None, &app), Availability::Install);
        let old: Version = "1.0.0".parse().unwrap();
        assert_eq!(
            availability(&e, Some((old, Origin::Store)), &app),
            Availability::Update { from: old }
        );
        assert_eq!(
            availability(&e, Some((e.version, Origin::Store)), &app),
            Availability::Installed
        );
    }

    #[test]
    fn file_addon_never_updates() {
        let app: Version = "0.1.0".parse().unwrap();
        let e = entry("theme-x", "2.0.0", "0.1.0");
        let old: Version = "1.0.0".parse().unwrap();
        assert_eq!(
            availability(&e, Some((old, Origin::File)), &app),
            Availability::Installed
        );
    }
}
