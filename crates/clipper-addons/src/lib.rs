//! Captuwured add-ons: the `.cwaddon` format and its checks, the signed
//! catalogue of the store, and the folder add-ons are installed in.
//!
//! Nothing here is meant for the user as it is: an error is an
//! [`AddonError`] (English `Display`, for the log and the CLI), which the app
//! puts into words.

pub mod archive;
pub mod catalogue;
pub mod manifest;
pub mod store;
pub mod style_css;
pub mod theme_tokens;

pub use style_css::{StyleCssError, check_style_css, rewrite_style_css};

pub use store::{AddonStore, InstalledAddon};

pub use archive::{
    MAX_PACKAGE_BYTES, MAX_STYLE_CSS_BYTES, Package, manifest_min_app, read_package, sha256_hex, write_package,
};
pub use catalogue::{
    Availability, Catalogue, CatalogueEntry, DEV_PUBLIC_KEY, MAX_CATALOGUE_BYTES,
    RELEASE_PUBLIC_KEY, availability, verify_catalogue,
};

/// Where an installed add-on came from: the store (signed, updated from the
/// catalogue) or a file the user chose (never updated, "Not verified").
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Store,
    File,
}

pub use manifest::{
    AddonType, LanguageSpec, Manifest, Mode, STYLE_CONTRACT, SharingSpec, StyleSpec, ThemeSpec, Version,
    id_ok, parse_manifest,
};

/// Why an add-on, its archive or the catalogue was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AddonError {
    #[error("invalid id \"{0}\" (lower-case letters, digits and '-', 3 to 48 characters)")]
    BadId(String),
    #[error("invalid version \"{0}\" (expected major.minor.patch)")]
    BadVersion(String),
    #[error("add-ons of type {0:?} need a newer Captuwured")]
    TypeReserved(AddonType),
    #[error("the {mode:?} theme lacks the token {token}")]
    MissingToken { mode: Mode, token: String },
    #[error("the token {0} cannot be set by a theme")]
    TokenNotAllowed(String),
    #[error("{token}: \"{value}\" is not a colour (#RGB, #RRGGBB, #RRGGBBAA or rgba())")]
    BadColour { token: String, value: String },
    #[error("a language add-on cannot be {0} (English and French are built in)")]
    LanguageNotAllowed(String),
    #[error("addon.json: {0}")]
    Json(String),
    #[error("{what} is too large (at most {max} bytes)")]
    TooLarge { what: String, max: u64 },
    #[error("invalid path in the archive: {0}")]
    BadPath(String),
    #[error("unexpected file in the archive: {0}")]
    UnexpectedFile(String),
    #[error("missing file in the archive: {0}")]
    MissingFile(String),
    #[error("preview.png: {0}")]
    Preview(String),
    #[error("signature: {0}")]
    Signature(String),
    #[error("the archive of {id} does not match the catalogue")]
    Hash { id: String },
    #[error("needs Captuwured {0} or newer")]
    NeedsApp(Version),
    #[error("{0}")]
    Io(String),
    #[error("the ShareX uploader: {0}")]
    Sxcu(String),
    #[error("a style may hold only .woff2, .png, .webp and .txt files: {0}")]
    BadStyleFile(String),
    #[error("style.css: {0}")]
    StyleCss(#[from] style_css::StyleCssError),
}
