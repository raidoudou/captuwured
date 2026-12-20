//! Shares asked together: « Partager (n) » and « Partager vers… » on a
//! selection of the library ([`ShareQueue::request_many`]).
//!
//! Each media gets its own share, carried out by the queue as any other.
//! While its batch is not over, a share that ends tells nothing by itself:
//! no link nor file on the clipboard, no toast. Once every share of the
//! batch is over ([`ShareQueue::batch_check`]):
//! - its links go to the clipboard together, one per line;
//! - without links, its files for Discord go there, [`DISCORD_PER_MESSAGE`]
//!   at most (what a Discord message takes); the next ones are put there by
//!   [`ShareQueue::batch_copy_next`];
//! - one toast tells it all, and [`BATCH_DONE`] tells the windows, which
//!   offer the next files, or a catbox.moe album when every link is one of
//!   catbox.moe ([`ShareQueue::batch_album`]).
//!
//! The batches live in memory only: after a restart, the shares that were
//! still open end one by one, as shares asked alone do.

use std::collections::VecDeque;
use std::path::PathBuf;

use clipper_library::{LibraryError, MediaItem, Share};
use clipper_upload::sxcu;
use serde::Serialize;

use super::{Asked, ShareEnv, ShareQueue, ShareRequest};
use crate::commands::send;
use crate::i18n::{tr, tr_count};
use crate::state::lock;
use crate::status::Toast;
use crate::words;

/// Name of the event that tells a batch is over ([`BatchView`]).
pub const BATCH_DONE: &str = "share-batch-done";

/// Most files of a Discord message.
pub const DISCORD_PER_MESSAGE: usize = 10;

/// How many batches over are kept, for their next files and their album.
const KEPT: usize = 8;

/// What [`ShareQueue::request_many`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ManyRequest {
    /// The shares are asked: the batch `batch` tells its end
    /// ([`BATCH_DONE`]).
    Started { batch: u64, count: u32 },
    /// Nothing asked: the answer of one of them (a warning to accept, a
    /// destination to configure), as [`ShareQueue::request`] gives it.
    Answer(ShareRequest),
}

/// A batch over, as the windows see it: payload of [`BATCH_DONE`], and the
/// answer of `share_batch_copy_next`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BatchView {
    pub batch: u64,
    /// Shares done.
    pub done: u32,
    /// Shares failed, cancelled or that could not be asked.
    pub failed: u32,
    /// The links, in the order of the selection.
    pub links: Vec<String>,
    /// Files ready for Discord.
    pub files: u32,
    /// How many of them were put on the clipboard so far, in order.
    pub files_copied: u32,
    /// Every link is a file of catbox.moe, and there are several: they can
    /// make an album.
    pub album: bool,
    /// The album made of them, once made.
    pub album_url: Option<String>,
}

/// A batch not over yet.
struct Open {
    id: u64,
    /// The shares asked, in the order of the selection.
    shares: Vec<i64>,
    /// The shares about to be asked (media, destination): one that ends
    /// before its id is known is still part of the batch.
    asking: Vec<(i64, String)>,
    /// Every share is asked: the batch may end.
    sealed: bool,
    /// Media that could not be asked.
    refused: u32,
}

/// A batch over.
struct Over {
    view: BatchView,
    files: Vec<PathBuf>,
}

#[derive(Default)]
pub(super) struct Batches {
    last: u64,
    open: Vec<Open>,
    over: VecDeque<Over>,
}

impl ShareQueue {
    /// Asks the share of each media of `media_ids` (in this order, each
    /// once) to `destination` (`None`: that of its profile), by hand, as
    /// one batch. Every share is checked first: when one needs a warning to
    /// be accepted or a destination to be configured, nothing is asked and
    /// that answer is given. A media that cannot be asked afterwards is
    /// counted as failed. `Err`: a message in the language in use.
    pub(crate) fn request_many(
        &self,
        env: &dyn ShareEnv,
        media_ids: &[i64],
        destination: Option<&str>,
        public: Option<bool>,
    ) -> Result<ManyRequest, String> {
        let mut ids: Vec<i64> = Vec::new();
        for id in media_ids {
            if !ids.contains(id) {
                ids.push(*id);
            }
        }
        let mut ready = Vec::new();
        for &id in &ids {
            match self.ask(env, id, destination, true, false, public)? {
                Asked::Answer(answer) => return Ok(ManyRequest::Answer(answer)),
                Asked::Ready(one) => ready.push(one),
            }
        }
        let batch = {
            let mut batches = lock(&self.batches);
            batches.last += 1;
            let id = batches.last;
            batches.open.push(Open {
                id,
                shares: Vec::new(),
                asking: ready
                    .iter()
                    .map(|one| (one.item.id, one.destination.clone()))
                    .collect(),
                sealed: false,
                refused: 0,
            });
            id
        };
        let count = ready.len() as u32;
        tracing::info!("batch {batch}: {count} shares asked");
        for one in ready {
            let media_id = one.item.id;
            let added = self.add(env, one, true, true);
            let mut batches = lock(&self.batches);
            let Some(open) = batches.open.iter_mut().find(|open| open.id == batch) else {
                break;
            };
            open.asking.retain(|(media, _)| *media != media_id);
            match added {
                Ok((_, share)) => open.shares.push(share),
                Err(e) => {
                    tracing::warn!("batch {batch}: media {media_id} not asked: {e}");
                    open.refused += 1;
                }
            }
        }
        if let Some(open) = lock(&self.batches)
            .open
            .iter_mut()
            .find(|open| open.id == batch)
        {
            open.sealed = true;
        }
        // Some may be over already (done before, or ended meanwhile).
        self.batch_check(env);
        Ok(ManyRequest::Started { batch, count })
    }

    /// Whether `share` belongs to a batch not over yet.
    pub(super) fn in_batch(&self, share: &Share) -> bool {
        lock(&self.batches).open.iter().any(|open| {
            open.shares.contains(&share.id)
                || open
                    .asking
                    .iter()
                    .any(|(media, to)| *media == share.media_id && *to == share.destination)
        })
    }

    /// Ends every batch whose shares are all over: see the module docs.
    pub(super) fn batch_check(&self, env: &dyn ShareEnv) {
        let sealed: Vec<(u64, Vec<i64>)> = lock(&self.batches)
            .open
            .iter()
            .filter(|open| open.sealed)
            .map(|open| (open.id, open.shares.clone()))
            .collect();
        for (id, shares) in sealed {
            let read = env
                .app_state()
                .with_library(|library| -> Result<_, LibraryError> {
                    let mut found = Vec::new();
                    for &share in &shares {
                        let share = match library.share(share) {
                            Ok(share) => share,
                            // Deleted with its media: counted as failed.
                            Err(LibraryError::NotFound(_)) => continue,
                            Err(e) => return Err(e),
                        };
                        match library.get(share.media_id) {
                            Ok(item) => found.push((share, item)),
                            Err(LibraryError::NotFound(_)) => {}
                            Err(e) => return Err(e),
                        }
                    }
                    Ok(found)
                });
            let found = match read {
                Ok(Ok(found)) => found,
                Ok(Err(e)) => {
                    tracing::warn!("batch {id} not read: {e}");
                    continue;
                }
                Err(_) => continue,
            };
            if found.iter().any(|(share, _)| share.stage.is_open()) {
                continue;
            }
            // Taken out under the lock: another thread that looked at the
            // same time does not end it twice.
            let open = {
                let mut batches = lock(&self.batches);
                let at = batches.open.iter().position(|open| open.id == id);
                at.map(|at| batches.open.remove(at))
            };
            if let Some(open) = open {
                self.batch_over(env, &open, &found);
            }
        }
    }

    /// The batch `open` is over (`found`: its shares still there, closed).
    fn batch_over(&self, env: &dyn ShareEnv, open: &Open, found: &[(Share, MediaItem)]) {
        let mut links = Vec::new();
        let mut files = Vec::new();
        let mut done = 0u32;
        for (share, item) in found {
            if share.stage != clipper_library::ShareStage::Done {
                continue;
            }
            done += 1;
            if share.destination == "discord" {
                // No copy: the original itself fit.
                files.push(share.copy_path.clone().unwrap_or_else(|| item.path.clone()));
            } else if let Some(url) = &share.url {
                links.push(url.clone());
            }
        }
        let asked = open.shares.len() as u32 + open.refused;
        let failed = asked.saturating_sub(done);
        let album = links.len() >= 2
            && links.len() <= sxcu::CATBOX_ALBUM_MAX
            && links.iter().all(|link| sxcu::catbox_file(link).is_some());
        let mut view = BatchView {
            batch: open.id,
            done,
            failed,
            files: files.len() as u32,
            files_copied: 0,
            links,
            album,
            album_url: None,
        };
        tracing::info!(
            "batch {}: over, {done} done, {failed} failed, {} links, {} files",
            open.id,
            view.links.len(),
            view.files
        );

        let mut told = Vec::new();
        let mut refused = None;
        if !view.links.is_empty() {
            match env.clipboard_text(&view.links.join("\r\n")) {
                Ok(()) => told.push(tr_count("toast.batch_links", view.links.len() as u64, &[])),
                Err(e) => refused = Some(e.message()),
            }
        } else if !files.is_empty() {
            match copy_files(env, &files, 0) {
                Ok(copied) => {
                    view.files_copied = copied as u32;
                    told.push(tr_count("toast.batch_files", copied as u64, &[]));
                    let left = files.len() - copied;
                    if left > 0 {
                        told.push(tr_count("toast.batch_more", left as u64, &[]));
                    }
                }
                Err(message) => refused = Some(message),
            }
        }
        if failed > 0 && done > 0 {
            told.push(tr_count("toast.batch_failed", u64::from(failed), &[]));
        }
        let toast = match refused {
            Some(message) => Toast::error(message),
            None if done == 0 => Toast::error(tr_count("toast.batch_none", u64::from(asked), &[])),
            None => Toast::info(told.join(" · ")),
        };
        env.toast(toast);
        send(env.events(), BATCH_DONE, &view);

        let mut batches = lock(&self.batches);
        batches.over.push_back(Over { view, files });
        while batches.over.len() > KEPT {
            batches.over.pop_front();
        }
    }

    /// « Copier les suivants »: the next files of the batch `batch` for
    /// Discord go to the clipboard, [`DISCORD_PER_MESSAGE`] at most; once
    /// all were, the first ones again. `Err`: a message in the language in
    /// use.
    pub(crate) fn batch_copy_next(
        &self,
        env: &dyn ShareEnv,
        batch: u64,
    ) -> Result<BatchView, String> {
        let (files, from) = {
            let batches = lock(&self.batches);
            let over = find(&batches, batch)?;
            if over.files.is_empty() {
                return Err(tr("share.batch_no_files", &[]));
            }
            let from = over.view.files_copied as usize;
            let from = if from >= over.files.len() { 0 } else { from };
            (over.files.clone(), from)
        };
        let copied = copy_files(env, &files, from)?;
        let mut batches = lock(&self.batches);
        let over = find_mut(&mut batches, batch)?;
        over.view.files_copied = (from + copied) as u32;
        Ok(over.view.clone())
    }

    /// « Créer un album »: an anonymous catbox.moe album of the links of
    /// the batch `batch`, its link on the clipboard and returned. Made once:
    /// asked again, the same link. `Err`: a message in the language in use.
    pub(crate) fn batch_album(&self, env: &dyn ShareEnv, batch: u64) -> Result<String, String> {
        let names = {
            let batches = lock(&self.batches);
            let over = find(&batches, batch)?;
            if let Some(url) = &over.view.album_url {
                let url = url.clone();
                drop(batches);
                env.clipboard_text(&url).map_err(|e| e.message())?;
                return Ok(url);
            }
            if !over.view.album {
                return Err(tr("share.album_refused", &[]));
            }
            over.view
                .links
                .iter()
                .filter_map(|link| sxcu::catbox_file(link).map(str::to_owned))
                .collect::<Vec<String>>()
        };
        let url = env
            .http()
            .catbox_album(&names, &tr("share.album_title", &[]))
            .map_err(|e| {
                let (title, detail) = words::upload(&e);
                match detail {
                    Some(detail) => crate::commands::titled(&title, detail),
                    None => title,
                }
            })?;
        tracing::info!("batch {batch}: catbox.moe album made");
        if let Ok(over) = find_mut(&mut lock(&self.batches), batch) {
            over.view.album_url = Some(url.clone());
        }
        env.clipboard_text(&url).map_err(|e| e.message())?;
        Ok(url)
    }
}

fn find(batches: &Batches, batch: u64) -> Result<&Over, String> {
    batches
        .over
        .iter()
        .find(|over| over.view.batch == batch)
        .ok_or_else(|| tr("share.batch_gone", &[]))
}

fn find_mut(batches: &mut Batches, batch: u64) -> Result<&mut Over, String> {
    batches
        .over
        .iter_mut()
        .find(|over| over.view.batch == batch)
        .ok_or_else(|| tr("share.batch_gone", &[]))
}

/// Puts `files[from..]`, [`DISCORD_PER_MESSAGE`] at most, on the
/// clipboard: how many. A file gone meanwhile is left out of the copy but
/// counted, so the next ones stay where they were.
pub(super) fn copy_files(
    env: &dyn ShareEnv,
    files: &[PathBuf],
    from: usize,
) -> Result<usize, String> {
    let chunk = &files[from.min(files.len())..(from + DISCORD_PER_MESSAGE).min(files.len())];
    let there: Vec<PathBuf> = chunk
        .iter()
        .filter(|file| file.is_file())
        .cloned()
        .collect();
    if there.is_empty() {
        return Err(tr("share.batch_files_gone", &[]));
    }
    env.clipboard_files(&there).map_err(|e| e.message())?;
    Ok(chunk.len())
}
