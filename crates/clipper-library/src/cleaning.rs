//! What the cleaning assistant proposes to remove: duplicates, old media,
//! poor ones, large ones. It only proposes: nothing is deleted here, and a
//! favourite, or a media being sent, is never proposed.
//!
//! The rules are pure; what needs the files (their content, their picture)
//! goes through [`Eyes`], asked for the few media in doubt only.

use std::collections::{BTreeMap, HashMap};

use clipper_core::config::CleaningConfig;
use serde::Serialize;

use crate::model::{MediaItem, MediaKind, UploadStatus};
use crate::scan::is_copy_name;
use crate::sessions::local_seconds;

/// Screenshots further apart than this are never alike.
const BURST_S: i64 = 10;
/// Share of the shorter of two clips that the other holds too, for them to
/// be of the same moment.
const SAME_MOMENT: f64 = 0.8;
/// A clip shorter than this was cut short.
const SHORT_MS: u64 = 3_000;
/// The smaller side of a picture, under which it is tiny.
const TINY: u32 = 720;

/// Size of a [`Look`].
pub const LOOK_WIDTH: usize = 32;
pub const LOOK_HEIGHT: usize = 18;
/// A media seen from afar: the luma of `LOOK_WIDTH` × `LOOK_HEIGHT` cells.
pub type Look = Vec<u8>;

/// What reads the files.
pub trait Eyes {
    /// Whether both files hold the same bytes.
    fn same_file(&self, a: &MediaItem, b: &MediaItem) -> bool;
    /// `None`: it cannot be read.
    fn look(&self, item: &MediaItem) -> Option<Look>;
}

/// Why a media is proposed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Duplicates of [`Suggestion::same_as`].
    SameFile,
    SameMoment,
    Alike,
    Old,
    /// Poor.
    Tiny,
    Short,
    Blank,
    Large,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Suggestion {
    pub item: MediaItem,
    pub reasons: Vec<Reason>,
    /// The one to keep, of a duplicate.
    pub same_as: Option<MediaItem>,
}

/// The day `months` before `day` (`YYYY-MM-DD`), to compare with others only:
/// it may be a 31 June.
fn months_before(day: &str, months: u32) -> String {
    let number = |range: std::ops::Range<usize>| {
        day.get(range)
            .and_then(|text| text.parse::<i64>().ok())
            .unwrap_or(0)
    };
    let month = number(0..4) * 12 + number(5..7) - 1 - i64::from(months);
    format!(
        "{:04}-{:02}-{}",
        month.div_euclid(12),
        month.rem_euclid(12) + 1,
        day.get(8..10).unwrap_or("01")
    )
}

fn is_copy(item: &MediaItem) -> bool {
    let stem = item.path.file_stem().and_then(|stem| stem.to_str());
    stem.is_some_and(is_copy_name)
}

/// What of `media` may go by `rules`, on `today` (`YYYY-MM-DD`): the
/// heaviest first.
pub fn suggestions(
    media: &[MediaItem],
    rules: &CleaningConfig,
    today: &str,
    eyes: &dyn Eyes,
) -> Vec<Suggestion> {
    let twins = if rules.duplicates {
        duplicates(media, eyes)
    } else {
        HashMap::new()
    };
    let before = months_before(today, rules.old_months);
    let mut found: Vec<Suggestion> = media
        .iter()
        .enumerate()
        .filter(|(_, item)| may_go(item))
        .filter_map(|(i, item)| {
            let twin = twins.get(&i);
            let mut reasons: Vec<Reason> = twin.map(|(_, reason)| *reason).into_iter().collect();
            if rules.old_months > 0 && *item.taken_at < *before {
                reasons.push(Reason::Old);
            }
            if rules.poor {
                reasons.extend(poor(item, eyes));
            }
            if rules.large_mb > 0 && item.bytes >= u64::from(rules.large_mb) * 1_000_000 {
                reasons.push(Reason::Large);
            }
            (!reasons.is_empty()).then(|| Suggestion {
                item: item.clone(),
                reasons,
                same_as: twin.map(|(kept, _)| media[*kept].clone()),
            })
        })
        .collect();
    found.sort_by_key(|s| (std::cmp::Reverse(s.item.bytes), s.item.id));
    found
}

/// Neither a favourite nor being sent.
pub fn may_go(item: &MediaItem) -> bool {
    !item.favourite
        && !matches!(
            item.upload_status,
            UploadStatus::Queued | UploadStatus::Uploading
        )
}

fn poor(item: &MediaItem, eyes: &dyn Eyes) -> Option<Reason> {
    // A copy is small or short because it was asked to be.
    if is_copy(item) {
        return None;
    }
    let (width, height) = (item.width?, item.height?);
    if item.kind == MediaKind::Clip && item.duration_ms.is_some_and(|ms| ms < SHORT_MS) {
        return Some(Reason::Short);
    }
    if width.min(height) < TINY {
        return Some(Reason::Tiny);
    }
    // Only what is far too light for its size is looked at.
    let light = match item.kind {
        MediaKind::Screenshot => item.bytes < u64::from(width) * u64::from(height) / 20,
        // Under 1.5 Mbit/s, its sound included.
        MediaKind::Clip => item.bytes * 8 < item.duration_ms? * 1_500,
    };
    let look = light.then(|| eyes.look(item)).flatten()?;
    let (low, high) = (look.iter().min()?, look.iter().max()?);
    (high - low < 12).then_some(Reason::Blank)
}

/// The place of each duplicate → that of the one kept, and why.
fn duplicates(media: &[MediaItem], eyes: &dyn Eyes) -> HashMap<usize, (usize, Reason)> {
    let mut twins = HashMap::new();

    let mut sizes: BTreeMap<(bool, u64), Vec<usize>> = BTreeMap::new();
    for (i, item) in media.iter().enumerate().filter(|(_, m)| m.bytes > 0) {
        let clip = item.kind == MediaKind::Clip;
        sizes.entry((clip, item.bytes)).or_default().push(i);
    }
    for list in sizes.into_values().filter(|list| list.len() > 1) {
        gather(media, list, Reason::SameFile, &mut twins, &mut |a, b| {
            eyes.same_file(&media[a], &media[b])
        });
    }

    let mut games: BTreeMap<(bool, String), Vec<(i64, usize)>> = BTreeMap::new();
    for (i, item) in media.iter().enumerate() {
        let Some(at) = local_seconds(&item.taken_at) else {
            continue;
        };
        if !twins.contains_key(&i) && !is_copy(item) {
            let clip = item.kind == MediaKind::Clip;
            games
                .entry((clip, item.game.to_lowercase()))
                .or_default()
                .push((at, i));
        }
    }
    let mut looks: HashMap<usize, Option<Look>> = HashMap::new();
    for ((clip, _), mut list) in games {
        list.sort_unstable();
        // Those far from all the others are not compared at all.
        for near in runs(media, &list, clip) {
            if clip {
                gather(media, near, Reason::SameMoment, &mut twins, &mut |a, b| {
                    same_moment(&media[a], &media[b])
                });
            } else {
                gather(media, near, Reason::Alike, &mut twins, &mut |a, b| {
                    let apart = seconds(&media[a]) - seconds(&media[b]);
                    if apart.abs() > BURST_S {
                        return false;
                    }
                    for i in [a, b] {
                        looks.entry(i).or_insert_with(|| eyes.look(&media[i]));
                    }
                    match (&looks[&a], &looks[&b]) {
                        (Some(a), Some(b)) => alike(a, b),
                        _ => false,
                    }
                });
            }
        }
    }
    twins
}

/// `list` (by time) cut where nothing links two neighbours; those alone are
/// left out.
fn runs(media: &[MediaItem], list: &[(i64, usize)], clip: bool) -> Vec<Vec<usize>> {
    let mut runs: Vec<Vec<usize>> = Vec::new();
    let mut last = i64::MIN;
    for &(at, i) in list {
        let start = if clip {
            at - (media[i].duration_ms.unwrap_or(0) / 1000) as i64
        } else {
            at - BURST_S
        };
        match runs.last_mut() {
            Some(run) if start <= last => run.push(i),
            _ => runs.push(vec![i]),
        }
        last = at;
    }
    runs.retain(|run| run.len() > 1);
    runs
}

/// Of `list`, keeps the best and notes those `linked` to it as its twins,
/// then again with what is left.
fn gather(
    media: &[MediaItem],
    mut list: Vec<usize>,
    reason: Reason,
    twins: &mut HashMap<usize, (usize, Reason)>,
    linked: &mut dyn FnMut(usize, usize) -> bool,
) {
    list.sort_by_key(|&i| std::cmp::Reverse(worth(&media[i])));
    while !list.is_empty() {
        let kept = list.remove(0);
        list.retain(|&other| {
            let twin = linked(kept, other);
            if twin {
                twins.insert(other, (kept, reason));
            }
            !twin
        });
    }
}

/// Which of two duplicates is kept: a favourite, one already shared or being
/// sent, the larger picture, the longer, the heavier, the first.
fn worth(item: &MediaItem) -> impl Ord + use<> {
    (
        item.favourite,
        item.upload_status != UploadStatus::None || item.share_url.is_some(),
        u64::from(item.width.unwrap_or(0)) * u64::from(item.height.unwrap_or(0)),
        item.duration_ms,
        item.bytes,
        std::cmp::Reverse(item.id),
    )
}

fn seconds(item: &MediaItem) -> i64 {
    local_seconds(&item.taken_at).unwrap_or(0)
}

/// A clip holds what came before it was asked. Of the same second but not
/// as long: one was cut from the other, on purpose.
fn same_moment(a: &MediaItem, b: &MediaItem) -> bool {
    if a.taken_at == b.taken_at && a.duration_ms != b.duration_ms {
        return false;
    }
    let span = |item: &MediaItem| {
        let end = seconds(item) as f64;
        let length = item.duration_ms.unwrap_or(0) as f64 / 1000.0;
        (end - length, end, length)
    };
    let ((from_a, to_a, a), (from_b, to_b, b)) = (span(a), span(b));
    let shared = to_a.min(to_b) - from_a.max(from_b);
    a.min(b) > 0.0 && shared >= SAME_MOMENT * a.min(b)
}

fn alike(a: &Look, b: &Look) -> bool {
    let apart: Vec<u32> = a
        .iter()
        .zip(b)
        .map(|(a, b)| u32::from(a.abs_diff(*b)))
        .collect();
    let most = apart.iter().max().copied().unwrap_or(0);
    !apart.is_empty() && most < 32 && apart.iter().sum::<u32>() < 4 * apart.len() as u32
}
#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::model::UploadStatus;

    const ALL: CleaningConfig = CleaningConfig {
        duplicates: true,
        poor: true,
        old_months: 12,
        large_mb: 500,
    };
    const NOTHING: CleaningConfig = CleaningConfig {
        duplicates: false,
        poor: false,
        old_months: 0,
        large_mb: 0,
    };
    const TODAY: &str = "2026-12-22";

    fn shot(id: i64, at: &str) -> MediaItem {
        MediaItem {
            id,
            path: PathBuf::from(format!(r"C:\lib\A\{id}.png")),
            name: format!("{id}.png"),
            game: "A".into(),
            kind: MediaKind::Screenshot,
            taken_at: at.into(),
            duration_ms: None,
            // Each its own size: only the same size may be the same file.
            bytes: 5_000_000 + id as u64,
            width: Some(1920),
            height: Some(1080),
            hdr: false,
            upload_status: UploadStatus::None,
            share_url: None,
            mtime_ms: id,
            favourite: false,
        }
    }

    fn clip(id: i64, at: &str, seconds: u64) -> MediaItem {
        MediaItem {
            path: PathBuf::from(format!(r"C:\lib\A\{id}.mp4")),
            kind: MediaKind::Clip,
            duration_ms: Some(seconds * 1000),
            bytes: seconds * 4_000_000 + id as u64,
            ..shot(id, at)
        }
    }

    /// Its files are what `same` says, its pictures what `look` says.
    struct Fake<S, L>(S, L);
    impl<S: Fn(i64, i64) -> bool, L: Fn(i64) -> Option<Look>> Eyes for Fake<S, L> {
        fn same_file(&self, a: &MediaItem, b: &MediaItem) -> bool {
            (self.0)(a.id, b.id)
        }
        fn look(&self, item: &MediaItem) -> Option<Look> {
            (self.1)(item.id)
        }
    }
    fn blind() -> impl Eyes {
        Fake(|_, _| false, |_| None)
    }

    /// `(id, reasons)`, by id.
    fn told(found: &[Suggestion]) -> Vec<(i64, Vec<Reason>)> {
        let mut list: Vec<_> = found
            .iter()
            .map(|s| (s.item.id, s.reasons.clone()))
            .collect();
        list.sort_by_key(|(id, _)| *id);
        list
    }

    /// A picture with a bright square that starts at the cell `at`.
    fn picture(at: usize) -> Option<Look> {
        let mut look = vec![40; LOOK_WIDTH * LOOK_HEIGHT];
        look[at..at + 8].fill(220);
        Some(look)
    }

    #[test]
    fn what_is_old_or_large_is_proposed() {
        let mut large = clip(3, "2026-12-01 10:00:00", 60);
        large.bytes = 500_000_000;
        let media = [
            shot(1, "2025-12-21 23:59:59"),
            shot(2, "2025-12-22 00:00:00"),
            large,
        ];
        let found = suggestions(&media, &ALL, TODAY, &blind());
        assert_eq!(
            told(&found),
            [(1, vec![Reason::Old]), (3, vec![Reason::Large])]
        );
        // The heaviest first.
        assert_eq!(found[0].item.id, 3);
        assert_eq!(suggestions(&media, &NOTHING, TODAY, &blind()), []);
    }

    #[test]
    fn months_go_over_the_years() {
        assert_eq!(months_before("2026-02-28", 3), "2025-11-28");
        assert_eq!(months_before("2026-12-22", 12), "2025-12-22");
        assert_eq!(months_before("2026-01-05", 24), "2024-01-05");
        assert_eq!(months_before("2026-12-31", 6), "2026-06-31");
    }

    #[test]
    fn a_favourite_or_a_media_being_sent_is_never_proposed() {
        let mut starred = shot(1, "2020-01-01 10:00:00");
        starred.favourite = true;
        let mut queued = shot(2, "2020-01-01 11:00:00");
        queued.upload_status = UploadStatus::Queued;
        let mut sending = shot(3, "2020-01-01 12:00:00");
        sending.upload_status = UploadStatus::Uploading;
        let media = [starred, queued, sending];
        let same = Fake(|_, _| true, |_| picture(0));
        assert_eq!(suggestions(&media, &ALL, TODAY, &same), []);
    }

    #[test]
    fn the_same_file_twice_keeps_the_favourite() {
        let at = "2026-12-01 10:00:00";
        let mut media = [shot(1, at), shot(2, at), shot(3, at)];
        media.iter_mut().for_each(|m| m.bytes = 1000);
        media[1].favourite = true;
        // 3 has the same size, not the same content.
        let eyes = Fake(|a, b| a != 3 && b != 3, |_| None);
        let found = suggestions(&media, &ALL, TODAY, &eyes);
        assert_eq!(told(&found), [(1, vec![Reason::SameFile])]);
        assert_eq!(found[0].same_as.as_ref().map(|m| m.id), Some(2));
    }

    #[test]
    fn screenshots_alike_keep_one() {
        let media = [
            shot(1, "2026-12-01 10:00:00"),
            shot(2, "2026-12-01 10:00:04"),
            // Alike, long after.
            shot(3, "2026-12-01 10:05:00"),
            // Another picture, right after.
            shot(4, "2026-12-01 10:05:03"),
        ];
        let eyes = Fake(|_, _| false, |id| picture(if id == 4 { 100 } else { 0 }));
        let found = suggestions(&media, &ALL, TODAY, &eyes);
        assert_eq!(told(&found).len(), 1);
        assert_eq!(found[0].reasons, [Reason::Alike]);
        assert!([1, 2].contains(&found[0].item.id));
    }

    #[test]
    fn clips_of_the_same_moment_keep_the_longest() {
        let mut other_game = clip(4, "2026-12-01 10:00:31", 30);
        other_game.game = "B".into();
        let media = [
            clip(1, "2026-12-01 10:00:30", 30),
            clip(2, "2026-12-01 10:00:33", 60),
            // Most of it is new.
            clip(3, "2026-12-01 10:01:20", 60),
            other_game,
        ];
        let found = suggestions(&media, &ALL, TODAY, &blind());
        assert_eq!(told(&found), [(1, vec![Reason::SameMoment])]);
        assert_eq!(found[0].same_as.as_ref().map(|m| m.id), Some(2));
    }

    #[test]
    fn a_clip_is_only_compared_with_the_one_kept() {
        // 1 and 2 share 25 s, 2 and 3 too, 1 and 3 only 20 of 30.
        let media = [
            clip(1, "2026-12-01 10:00:30", 30),
            clip(2, "2026-12-01 10:00:35", 30),
            clip(3, "2026-12-01 10:00:40", 30),
        ];
        let found = suggestions(&media, &ALL, TODAY, &blind());
        for s in &found {
            let kept = s.same_as.as_ref().unwrap();
            assert!(
                (kept.id - s.item.id).abs() == 1,
                "{} {}",
                kept.id,
                s.item.id
            );
            assert!(!found.iter().any(|other| other.item.id == kept.id));
        }
        assert!(!found.is_empty());
    }

    #[test]
    fn an_edited_copy_is_not_a_duplicate_nor_poor() {
        let mut copy = clip(2, "2026-12-01 10:00:30", 2);
        copy.path = PathBuf::from(r"C:\lib\A\A 2026-12-01 10-00-30 (edited).mp4");
        (copy.width, copy.height) = (Some(640), Some(360));
        let media = [clip(1, "2026-12-01 10:00:30", 30), copy];
        assert_eq!(suggestions(&media, &ALL, TODAY, &blind()), []);
    }

    #[test]
    fn a_renamed_cut_is_not_a_duplicate() {
        // Renamed in the app: it keeps the date of the clip it comes from.
        let mut cut = clip(2, "2026-12-01 10:02:00", 47);
        cut.path = PathBuf::from(r"C:\lib\A\My best round.mp4");
        let media = [clip(1, "2026-12-01 10:02:00", 120), cut];
        assert_eq!(suggestions(&media, &ALL, TODAY, &blind()), []);
    }

    #[test]
    fn what_is_poor_is_told_why() {
        let at = |n: i64| format!("2026-12-{n:02} 10:00:00");
        let mut tiny = shot(1, &at(1));
        (tiny.width, tiny.height) = (Some(800), Some(600));
        let short = clip(2, &at(2), 2);
        let mut black = shot(3, &at(3));
        black.bytes = 9_000;
        // As light, but there is something to see.
        let mut plain = shot(4, &at(4));
        plain.bytes = 9_001;
        let mut unread = shot(5, &at(5));
        (unread.width, unread.height) = (None, None);
        let media = [tiny, short, black, plain, unread];
        let eyes = Fake(
            |_, _| false,
            |id| match id {
                3 => Some(vec![2; LOOK_WIDTH * LOOK_HEIGHT]),
                4 => picture(0),
                _ => panic!("{id} is not to be opened"),
            },
        );
        assert_eq!(
            told(&suggestions(&media, &ALL, TODAY, &eyes)),
            [
                (1, vec![Reason::Tiny]),
                (2, vec![Reason::Short]),
                (3, vec![Reason::Blank]),
            ]
        );
    }
}
