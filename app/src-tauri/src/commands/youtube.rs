//! Commands of YouTube: the connection of the account ([`crate::youtube`]),
//! what the dialog of a video starts with, and its sending
//! ([`crate::shares`]). Without a key built in, all but `youtube_status`
//! are refused.

use std::path::Path;
use std::sync::Arc;

use clipper_core::config::KeptVisibility;
use clipper_edit::{SoundChoice, SourceInfo, sound_choices};
use clipper_library::{LibraryError, MediaItem, MediaKind, given_name, is_copy_name};
use clipper_upload::youtube::{MAX_TITLE, VideoMeta, Visibility};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use super::share::ShareStartResult;
use super::{blocking, titled};
use crate::i18n::{long_date, tr};
use crate::shares::{ShareEnv, ShareRequest, YoutubePrefs};
use crate::state::AppState;
use crate::youtube::{self, YoutubeStatus};

/// A longer video is refused by YouTube on a channel whose phone number is
/// not verified.
const LONG_MS: u64 = 15 * 60 * 1000;

/// What the dialog of a video starts with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct YoutubeDraft {
    /// The name of the clip if the user gave it one, else its game and its
    /// date.
    pub title: String,
    pub description: String,
    pub visibility: Visibility,
    /// The sounds to choose from; none for a copy made by the app, which
    /// keeps the sound its author chose.
    pub sounds: Vec<SoundChoice>,
    /// The one chosen at first.
    pub sound: Option<SoundChoice>,
    /// The profile wants no voice, and the clip has no game track: the user
    /// is to choose.
    pub sound_missing: bool,
    /// Over 15 minutes.
    pub long: bool,
}

/// What the dialog of the clip `id` starts with.
pub(crate) fn youtube_draft_impl(env: &dyn ShareEnv, id: i64) -> Result<YoutubeDraft, String> {
    let config = env.config()?;
    let item = env
        .app_state()
        .with_library(|library| library.get(id))?
        .map_err(|e| {
            if !matches!(e, LibraryError::NotFound(_)) {
                tracing::warn!("media {id} not read: {e}");
            }
            tr("error.media_gone", &[])
        })?;
    if item.kind != MediaKind::Clip {
        return Err(tr("error.youtube.only_clips", &[]));
    }
    let info = clipper_edit::analyze(&item.path).map_err(|e| {
        tracing::warn!("{} not read: {e}", item.path.display());
        tr("share.unreadable_clip", &[])
    })?;
    let stem = Path::new(&item.name)
        .file_stem()
        .map_or_else(|| item.name.clone(), |stem| stem.to_string_lossy().into());
    let copy = is_copy_name(&stem);
    let no_voice = crate::shares::profile_of(env, &config, &item)
        .0
        .share_strip_voice;
    let (sounds, sound, sound_missing) = sounds(&info, copy, no_voice);
    let duration = item
        .duration_ms
        .unwrap_or_else(|| u64::try_from(info.duration_us / 1000).unwrap_or(0));
    Ok(YoutubeDraft {
        title: title_of(&item, &stem),
        description: String::new(),
        visibility: match config.share.youtube_visibility {
            Some(KeptVisibility::Private) => Visibility::Private,
            Some(KeptVisibility::Unlisted) | None => Visibility::Unlisted,
        },
        sounds,
        sound,
        sound_missing,
        long: is_long(duration),
    })
}

fn is_long(duration_ms: u64) -> bool {
    duration_ms > LONG_MS
}

/// The sounds of the dialog, the first one chosen, and whether the one the
/// profile wants is missing. `copy`: made by the app; `no_voice`: the
/// profile shares without the voices.
fn sounds(
    info: &SourceInfo,
    copy: bool,
    no_voice: bool,
) -> (Vec<SoundChoice>, Option<SoundChoice>, bool) {
    if copy && info.audio_streams <= 1 {
        return (Vec::new(), None, false);
    }
    let sounds = sound_choices(info);
    if !no_voice {
        let first = sounds.first().copied();
        return (sounds, first, false);
    }
    let game = sounds.contains(&SoundChoice::Game);
    let missing = !game && !sounds.is_empty();
    (sounds, game.then_some(SoundChoice::Game), missing)
}

/// The title proposed for `item`, whose file is named `stem`: one YouTube
/// takes.
fn title_of(item: &MediaItem, stem: &str) -> String {
    let own = || format!("{} · {}", item.game, long_date(&item.taken_at));
    let title = given_name(stem, &item.game).map_or_else(own, str::to_owned);
    let mut left = MAX_TITLE;
    let kept: String = title
        .chars()
        .filter(|c| !matches!(c, '<' | '>'))
        .take_while(|c| {
            let fits = c.len_utf16() <= left;
            left = left.saturating_sub(c.len_utf16());
            fits
        })
        .collect();
    kept.trim().to_owned()
}

/// Sends the clip `id` to YouTube as chosen. Who can see it is proposed
/// again next time, but public: that is a choice of the moment.
pub(crate) fn youtube_send_impl(
    env: &dyn ShareEnv,
    id: i64,
    meta: VideoMeta,
    sound: Option<SoundChoice>,
) -> Result<ShareStartResult, String> {
    let app = env.app_state();
    let kept = match meta.visibility {
        Visibility::Public => None,
        Visibility::Unlisted => Some(KeptVisibility::Unlisted),
        Visibility::Private => Some(KeptVisibility::Private),
    };
    let asked = app
        .shares
        .request_youtube(env, id, YoutubePrefs { meta, sound })?;
    if matches!(asked, ShareRequest::Queued(_))
        && kept.is_some()
        && let Err(e) = youtube::change_share(app, env.events(), |share| {
            // Unlisted is what is proposed anyway.
            if share.youtube_visibility.is_some() || kept != Some(KeptVisibility::Unlisted) {
                share.youtube_visibility = kept;
            }
        })
    {
        tracing::warn!("the visibility on YouTube is not kept: {e}");
    }
    Ok(asked.into())
}

/// Refused in a build without the key.
fn with_key(app: &AppHandle) -> Result<(), String> {
    app.state::<AppState>().youtube.client().map(|_| ())
}

/// Where the connection is; `refresh`: Google is asked for a fresh access
/// first (the dialog, before anything is typed).
#[tauri::command]
pub async fn youtube_status(app: AppHandle, refresh: bool) -> Result<YoutubeStatus, String> {
    blocking(app, move |app| Ok(youtube::status(app, refresh))).await
}

/// Opens the browser on the sign-in of Google; the end comes with
/// `youtube-changed`.
#[tauri::command]
pub async fn youtube_connect(app: AppHandle) -> Result<YoutubeStatus, String> {
    blocking(app, |app| youtube::connect(&Arc::new(app.clone()))).await
}

/// Gives up the sign-in in progress.
#[tauri::command]
pub async fn youtube_cancel(app: AppHandle) -> Result<YoutubeStatus, String> {
    blocking(app, |app| youtube::cancel(app)).await
}

/// Gives the access back to Google and forgets it; the videos not sent yet
/// are cancelled.
#[tauri::command]
pub async fn youtube_disconnect(app: AppHandle) -> Result<YoutubeStatus, String> {
    blocking(app, |app| youtube::disconnect(app)).await
}

/// What the dialog of the clip `id` starts with.
#[tauri::command]
pub async fn youtube_draft(app: AppHandle, id: i64) -> Result<YoutubeDraft, String> {
    blocking(app, move |app| {
        with_key(app)?;
        youtube_draft_impl(app, id)
    })
    .await
}

/// Sends the clip `id` to YouTube; the rest comes with `share-changed`.
#[tauri::command]
pub async fn youtube_send(
    app: AppHandle,
    id: i64,
    meta: VideoMeta,
    sound: Option<SoundChoice>,
) -> Result<ShareStartResult, String> {
    blocking(app, move |app| {
        with_key(app)?;
        youtube_send_impl(app, id, meta, sound)
    })
    .await
}

/// A page the windows may open in the browser: these alone.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YoutubePage {
    /// YouTube's Terms of Service.
    Terms,
    /// What Captuwured keeps and sends.
    Privacy,
}

impl YoutubePage {
    fn address(self) -> &'static str {
        match self {
            YoutubePage::Terms => "https://www.youtube.com/t/terms",
            YoutubePage::Privacy => "https://github.com/raidoudou/captuwured/blob/main/PRIVACY.md",
        }
    }
}

/// Opens `page` in the browser.
#[tauri::command]
pub async fn youtube_link(app: AppHandle, page: YoutubePage) -> Result<(), String> {
    blocking(app, move |app| {
        app.opener()
            .open_url(page.address(), None::<&str>)
            .map_err(|e| titled(&tr("error.youtube.browser", &[]), e))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_is_long_over_fifteen_minutes() {
        assert!(!is_long(900_000));
        assert!(is_long(900_001));
    }
}
