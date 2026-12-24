//! The play sessions: the plays recorded and the media of the index, put
//! together into evenings. Computed when asked, never stored: files renamed,
//! moved or deleted need no repair. Pure.
//!
//! Every time is local, `"YYYY-MM-DD HH:MM:SS"`, as `MediaItem::taken_at`.

use std::collections::HashSet;

use clipper_core::library::is_desktop;
use serde::Serialize;

use crate::model::MediaItem;
use crate::scan::{is_copy_name, original_name};

/// A break this long (seconds), or longer, starts another session.
pub const BREAK_S: i64 = 90 * 60;
/// Media a session needs to be listed.
pub const MIN_MEDIA: usize = 2;
/// Plays of the same game closer than this are one stretch, and a media this
/// close to a play belongs to it (a clip can be saved right after the game).
const NEAR_S: i64 = 5 * 60;

/// One run of a game, as recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Play {
    pub id: i64,
    pub game: String,
    pub exe: String,
    pub started_at: String,
    pub ended_at: String,
    /// Time played, measured apart from the two times (sleep, clock changes).
    pub seconds: u64,
}

/// A part of a session spent on one game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stretch {
    pub game: String,
    pub start: String,
    pub end: String,
    /// `false`: known from its media only, from the first to the last.
    pub recorded: bool,
}

/// An evening of play.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Session {
    /// Its start: another one once its first media is deleted (see [`find`]).
    pub id: String,
    pub start: String,
    pub end: String,
    /// Time played; `None` when no play was recorded.
    pub seconds: Option<u64>,
    /// In order.
    pub stretches: Vec<Stretch>,
    /// The captures, oldest first, copies left out.
    pub media: Vec<MediaItem>,
    /// Edited, vertical and Discord copies of those captures.
    pub copies: Vec<MediaItem>,
}

/// `"YYYY-MM-DD HH:MM:SS"` in seconds, to compare two local times (there is
/// no time zone in it).
pub fn local_seconds(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let shape = |i: usize, b: u8| match i {
        4 | 7 => b == b'-',
        10 => b == b' ',
        13 | 16 => b == b':',
        _ => b.is_ascii_digit(),
    };
    if bytes.len() != 19 || !bytes.iter().enumerate().all(|(i, b)| shape(i, *b)) {
        return None;
    }
    let number = |from: usize, to: usize| text[from..to].parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days since a fixed date, the year starting in March so that a leap day
    // is its last.
    let y = if month <= 2 { year - 1 } else { year };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = 365 * y + y / 4 - y / 100 + y / 400 + day_of_year;
    Some(days * 86_400 + number(11, 13)? * 3600 + number(14, 16)? * 60 + number(17, 19)?)
}

/// The sessions of `plays` and `media`, most recent first, those with fewer
/// than [`MIN_MEDIA`] captures or no game left out.
pub fn sessions(plays: &[Play], media: &[MediaItem]) -> Vec<Session> {
    let mut events: Vec<(i64, i64, Event)> = Vec::new();
    for play in plays {
        if let (Some(start), Some(end)) = (
            local_seconds(&play.started_at),
            local_seconds(&play.ended_at),
        ) {
            events.push((start, end.max(start), Event::Play(play)));
        }
    }
    for item in media {
        if let Some(at) = local_seconds(&item.taken_at) {
            events.push((at, at, Event::Media(item)));
        }
    }
    events.sort_by_key(|(start, _, event)| {
        let id = match event {
            Event::Play(play) => (0, play.id),
            Event::Media(item) => (1, item.id),
        };
        (*start, id)
    });
    let mut list = Vec::new();
    let mut from = 0;
    let mut latest = i64::MIN;
    for i in 0..events.len() {
        if i > from && events[i].0 - latest >= BREAK_S {
            list.extend(session_of(&events[from..i]));
            from = i;
        }
        latest = latest.max(events[i].1);
    }
    list.extend(session_of(&events[from..]));
    list.reverse();
    list
}

enum Event<'a> {
    Play(&'a Play),
    Media(&'a MediaItem),
}

/// The session of `events` (start, end, what), in order; `None` when there is
/// too little in it to be listed.
fn session_of(events: &[(i64, i64, Event)]) -> Option<Session> {
    let mut plays: Vec<(i64, i64, &Play)> = Vec::new();
    let mut items: Vec<(i64, &MediaItem)> = Vec::new();
    for (start, end, event) in events {
        match event {
            Event::Play(play) => plays.push((*start, *end, play)),
            Event::Media(item) => items.push((*start, item)),
        }
    }
    let (media, copies) = split_copies(items.iter().map(|(_, item)| *item));
    let has_game = !plays.is_empty() || items.iter().any(|(_, item)| !is_desktop(&item.game));
    if media.len() < MIN_MEDIA || !has_game {
        return None;
    }

    let mut stretches: Vec<(i64, i64, Stretch)> = Vec::new();
    for (start, end, play) in &plays {
        match stretches.last_mut() {
            Some((_, last, stretch))
                if stretch.game.eq_ignore_ascii_case(&play.game) && start - *last < NEAR_S =>
            {
                if end > last {
                    *last = *end;
                    stretch.end.clone_from(&play.ended_at);
                }
            }
            _ => stretches.push((
                *start,
                *end,
                Stretch {
                    game: play.game.clone(),
                    start: play.started_at.clone(),
                    // Not `ended_at`: before the start after a clock change.
                    end: if end > start {
                        &play.ended_at
                    } else {
                        &play.started_at
                    }
                    .clone(),
                    recorded: true,
                },
            )),
        }
    }
    let recorded = stretches.len();
    for (at, item) in items {
        let played = stretches[..recorded]
            .iter()
            .any(|(start, end, _)| start - NEAR_S <= at && at <= end + NEAR_S);
        if played || is_desktop(&item.game) {
            continue;
        }
        let game_between = |since: i64| {
            stretches[..recorded]
                .iter()
                .any(|(start, ..)| since < *start && *start < at)
        };
        let joins = stretches[recorded..].last().is_some_and(|(_, last, s)| {
            s.game.eq_ignore_ascii_case(&item.game) && !game_between(*last)
        });
        if joins {
            let (_, last, stretch) = stretches.last_mut().expect("just looked at");
            *last = at;
            stretch.end.clone_from(&item.taken_at);
        } else {
            stretches.push((
                at,
                at,
                Stretch {
                    game: item.game.clone(),
                    start: item.taken_at.clone(),
                    end: item.taken_at.clone(),
                    recorded: false,
                },
            ));
        }
    }
    stretches.sort_by_key(|(start, ..)| *start);

    let text = |(_, _, event): &(i64, i64, Event), end: bool| match event {
        Event::Play(play) if end => play.ended_at.clone(),
        Event::Play(play) => play.started_at.clone(),
        Event::Media(item) => item.taken_at.clone(),
    };
    let start = text(events.first()?, false);
    let end = text(events.iter().max_by_key(|(_, end, _)| *end)?, true);
    Some(Session {
        id: start.clone(),
        start,
        end,
        seconds: (!plays.is_empty()).then(|| plays.iter().map(|(_, _, p)| p.seconds).sum()),
        stretches: stretches.into_iter().map(|(_, _, s)| s).collect(),
        media,
        copies,
    })
}

/// The captures, and the copies made of them. A copy has the time of its
/// original, or its name when it was renamed (its time is then that of its
/// file); without an original (deleted), the first of the copies is the
/// capture.
pub(crate) fn split_copies<'a>(
    items: impl Iterator<Item = &'a MediaItem> + Clone,
) -> (Vec<MediaItem>, Vec<MediaItem>) {
    let stem = |item: &MediaItem| {
        let stem = item.path.file_stem().unwrap_or_default();
        stem.to_string_lossy().into_owned()
    };
    // What a capture and its copies share: a moment, or a name.
    let moment = |item: &MediaItem| (item.game.to_lowercase(), item.taken_at.clone());
    let name = |item: &MediaItem| {
        let name = original_name(&stem(item)).to_lowercase();
        (item.game.to_lowercase(), item.kind.as_str(), name)
    };
    let mut moments = HashSet::new();
    let mut names = HashSet::new();
    for item in items.clone().filter(|item| !is_copy_name(&stem(item))) {
        moments.insert(moment(item));
        names.insert(name(item));
    }
    items.cloned().partition(|item| {
        if !is_copy_name(&stem(item)) {
            return true;
        }
        let known = moments.contains(&moment(item)) || names.contains(&name(item));
        // The copies after this one are counted with it.
        moments.insert(moment(item));
        names.insert(name(item));
        !known
    })
}

/// The session `id`; when its start has changed since, the one around.
/// `end`: its end when it was read, to find what is left of it once several
/// of its first media are gone.
pub fn find<'a>(sessions: &'a [Session], id: &str, end: Option<&str>) -> Option<&'a Session> {
    if let Some(session) = sessions.iter().find(|s| s.id == id) {
        return Some(session);
    }
    let at = local_seconds(id)?;
    let until = end.and_then(local_seconds).map_or(at, |end| end.max(at));
    sessions
        .iter()
        .filter_map(|s| Some((local_seconds(&s.start)?, local_seconds(&s.end)?, s)))
        .filter(|(start, end, _)| start - BREAK_S <= until && at <= end + BREAK_S)
        .min_by_key(|(start, ..)| (start - at).abs())
        .map(|(_, _, s)| s)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::model::{MediaKind, UploadStatus};

    fn play(game: &str, start: &str, end: &str) -> Play {
        Play {
            id: 1,
            game: game.into(),
            exe: format!("{game}.exe"),
            started_at: start.into(),
            ended_at: end.into(),
            seconds: (local_seconds(end).unwrap_or(0) - local_seconds(start).unwrap_or(0)) as u64,
        }
    }

    fn named(id: i64, game: &str, at: &str, name: &str) -> MediaItem {
        MediaItem {
            id,
            path: PathBuf::from(format!(r"C:\lib\{game}\{name}")),
            name: name.into(),
            game: game.into(),
            kind: MediaKind::Screenshot,
            taken_at: at.into(),
            duration_ms: None,
            bytes: 1,
            width: None,
            height: None,
            hdr: false,
            upload_status: UploadStatus::None,
            share_url: None,
            mtime_ms: id,
            favourite: false,
        }
    }

    fn shot(id: i64, game: &str, at: &str) -> MediaItem {
        named(
            id,
            game,
            at,
            &format!("{game} {}.png", at.replace(':', "-")),
        )
    }

    fn ids(items: &[MediaItem]) -> Vec<i64> {
        items.iter().map(|m| m.id).collect()
    }

    #[test]
    fn local_times_are_compared_in_seconds() {
        let s = |t| local_seconds(t).unwrap();
        assert_eq!(s("2026-12-21 00:00:10") - s("2026-12-20 23:59:50"), 20);
        assert_eq!(
            s("2028-03-01 00:00:00") - s("2028-02-28 00:00:00"),
            2 * 86_400
        );
        assert_eq!(s("2027-01-01 00:00:00") - s("2026-12-31 00:00:00"), 86_400);
        for bad in [
            "",
            "2026-12-20",
            "2026-12-20T21:00:00Z",
            "a026-12-20 21:00:00",
        ] {
            assert_eq!(local_seconds(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_break_of_90_minutes_makes_two_sessions() {
        let evening = |third: &str| {
            sessions(
                &[],
                &[
                    shot(1, "A", "2026-12-20 20:00:00"),
                    shot(2, "A", "2026-12-20 20:10:00"),
                    shot(3, "A", third),
                    shot(4, "A", "2026-12-20 21:50:00"),
                ],
            )
        };
        let two = evening("2026-12-20 21:40:00");
        assert_eq!(two.len(), 2);
        // Most recent first.
        assert_eq!(ids(&two[0].media), [3, 4]);
        assert_eq!(ids(&two[1].media), [1, 2]);
        assert_eq!(evening("2026-12-20 21:39:59").len(), 1);
    }

    #[test]
    fn a_session_crosses_midnight() {
        let list = sessions(
            &[play("A", "2026-12-20 23:00:00", "2026-12-21 01:00:00")],
            &[
                shot(1, "A", "2026-12-20 23:30:00"),
                shot(2, "A", "2026-12-21 00:30:00"),
            ],
        );
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "2026-12-20 23:00:00");
        assert_eq!(list[0].start, list[0].id);
        assert_eq!(list[0].end, "2026-12-21 01:00:00");
        assert_eq!(list[0].seconds, Some(7200));
    }

    #[test]
    fn an_evening_holds_several_games() {
        let list = sessions(
            &[
                play("A", "2026-12-20 21:00:00", "2026-12-20 22:00:00"),
                play("B", "2026-12-20 22:10:00", "2026-12-20 23:00:00"),
            ],
            &[
                shot(1, "A", "2026-12-20 21:30:00"),
                shot(2, "B", "2026-12-20 22:30:00"),
            ],
        );
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].seconds, Some(110 * 60));
        let games: Vec<_> = list[0]
            .stretches
            .iter()
            .map(|s| (s.game.as_str(), s.recorded))
            .collect();
        assert_eq!(games, [("A", true), ("B", true)]);
    }

    #[test]
    fn a_game_started_again_at_once_is_one_stretch() {
        let list = sessions(
            &[
                play("A", "2026-12-20 21:00:00", "2026-12-20 22:00:00"),
                play("A", "2026-12-20 22:02:00", "2026-12-20 23:00:00"),
            ],
            &[
                shot(1, "A", "2026-12-20 21:30:00"),
                shot(2, "A", "2026-12-20 22:30:00"),
            ],
        );
        assert_eq!(list[0].stretches.len(), 1);
        assert_eq!(list[0].stretches[0].end, "2026-12-20 23:00:00");
    }

    #[test]
    fn one_media_makes_no_session() {
        let plays = [play("A", "2026-12-20 21:00:00", "2026-12-20 22:00:00")];
        assert!(sessions(&plays, &[shot(1, "A", "2026-12-20 21:30:00")]).is_empty());
        assert!(sessions(&plays, &[]).is_empty());
    }

    #[test]
    fn the_desktop_alone_makes_no_session() {
        let desktop = clipper_core::library::DESKTOP_NAME;
        let media = [
            shot(1, desktop, "2026-12-20 21:00:00"),
            shot(2, desktop, "2026-12-20 21:20:00"),
            shot(3, desktop, "2026-12-20 21:40:00"),
        ];
        assert!(sessions(&[], &media).is_empty());
        let plays = [play("A", "2026-12-20 21:10:00", "2026-12-20 21:30:00")];
        let list = sessions(&plays, &media);
        assert_eq!(list.len(), 1);
        assert_eq!(ids(&list[0].media), [1, 2, 3]);
        assert_eq!(list[0].stretches.len(), 1, "none for the desktop");
    }

    #[test]
    fn old_media_give_a_session_without_play_time() {
        let list = sessions(
            &[],
            &[
                shot(3, "A", "2026-12-20 22:00:00"),
                shot(1, "A", "2026-12-20 21:00:00"),
                shot(2, "A", "2026-12-20 21:30:00"),
            ],
        );
        assert_eq!(list[0].seconds, None);
        assert_eq!(ids(&list[0].media), [1, 2, 3]);
        assert_eq!(
            list[0].stretches,
            [Stretch {
                game: "A".into(),
                start: "2026-12-20 21:00:00".into(),
                end: "2026-12-20 22:00:00".into(),
                recorded: false,
            }]
        );
    }

    #[test]
    fn a_copy_is_not_a_capture() {
        let at = "2026-12-20 21:40:12";
        let list = sessions(
            &[],
            &[
                named(1, "X", at, "X 2026-12-20 21-40-12 (edited).png"),
                named(2, "X", at, "X 2026-12-20 21-40-12.png"),
                shot(3, "X", "2026-12-20 21:50:00"),
            ],
        );
        assert_eq!(ids(&list[0].media), [2, 3]);
        assert_eq!(ids(&list[0].copies), [1]);
    }

    #[test]
    fn a_copy_left_alone_counts() {
        let at = "2026-12-20 21:40:12";
        let list = sessions(
            &[],
            &[
                named(1, "X", at, "X 2026-12-20 21-40-12 (edited).png"),
                named(2, "X", at, "X 2026-12-20 21-40-12 (Discord).png"),
                shot(3, "X", "2026-12-20 21:50:00"),
            ],
        );
        assert_eq!(ids(&list[0].media), [1, 3]);
        assert_eq!(ids(&list[0].copies), [2]);
    }

    #[test]
    fn the_copy_of_a_renamed_media_is_no_capture() {
        // Dated by their files, a little apart.
        let list = sessions(
            &[],
            &[
                named(1, "X", "2026-12-20 21:40:12", "Best shot.png"),
                named(2, "X", "2026-12-20 21:40:14", "Best shot (edited).png"),
                named(3, "X", "2026-12-20 21:40:15", "best shot (edited) (2).png"),
                named(4, "X", "2026-12-20 21:50:00", "Best shot (2).png"),
                named(5, "X", "2026-12-20 21:50:03", "Best shot (2) (edited).png"),
            ],
        );
        assert_eq!(ids(&list[0].media), [1, 4]);
        assert_eq!(ids(&list[0].copies), [2, 3, 5]);
    }

    #[test]
    fn a_copy_belongs_to_the_media_of_its_name_only() {
        let list = sessions(
            &[],
            &[
                named(1, "X", "2026-12-20 21:40:12", "Best shot.png"),
                named(2, "X", "2026-12-20 21:45:00", "Other (edited).png"),
                named(3, "X", "2026-12-20 21:45:02", "Other (Discord).png"),
                named(4, "Y", "2026-12-20 21:46:00", "Best shot (edited).png"),
            ],
        );
        // The original of the others is gone: the first of them counts.
        assert_eq!(ids(&list[0].media), [1, 2, 4]);
        assert_eq!(ids(&list[0].copies), [3]);
    }

    #[test]
    fn a_session_is_found_after_its_start_moved() {
        let media = [
            shot(1, "A", "2026-12-20 21:00:00"),
            shot(2, "A", "2026-12-20 21:30:00"),
            shot(3, "A", "2026-12-20 22:00:00"),
        ];
        let id = sessions(&[], &media)[0].id.clone();
        let after = sessions(&[], &media[1..]);
        assert_ne!(after[0].id, id);
        assert_eq!(find(&after, &id, None), Some(&after[0]));
        assert_eq!(find(&after, "2026-12-18 21:00:00", None), None);
        assert_eq!(find(&after, "nonsense", None), None);
    }

    #[test]
    fn a_session_is_found_after_several_of_its_media_are_deleted() {
        let media = [
            shot(1, "A", "2026-12-20 21:00:00"),
            shot(2, "A", "2026-12-20 22:00:00"),
            shot(3, "A", "2026-12-20 23:00:00"),
            shot(4, "A", "2026-12-20 23:10:00"),
        ];
        let before = sessions(&[], &media)[0].clone();
        let end = Some(before.end.as_str());
        // The first two: what is left starts two hours later.
        let after = sessions(&[], &media[2..]);
        assert_eq!(find(&after, &before.id, end), Some(&after[0]));
        // The second alone: the evening splits, the first media is no session.
        let split = sessions(&[], &[&media[..1], &media[2..]].concat());
        assert_eq!(split.len(), 1);
        assert_eq!(find(&split, &before.id, end), Some(&split[0]));
        // Nothing left of it: another evening is not taken for it.
        let other = sessions(
            &[],
            &[
                shot(5, "A", "2026-12-21 21:00:00"),
                shot(6, "A", "2026-12-21 21:10:00"),
            ],
        );
        assert_eq!(find(&other, &before.id, end), None);
    }

    #[test]
    fn a_media_right_after_the_game_belongs_to_it() {
        let list = sessions(
            &[play("A", "2026-12-20 21:00:00", "2026-12-20 22:00:00")],
            &[
                shot(1, "A", "2026-12-20 21:30:00"),
                shot(2, "A", "2026-12-20 22:00:40"),
            ],
        );
        assert_eq!(list[0].stretches.len(), 1);
        assert_eq!(list[0].end, "2026-12-20 22:00:40");
    }
}
