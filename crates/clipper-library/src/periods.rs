//! The recap of a week, a month or a year: what was played and captured in
//! it, from the plays and the media of the index. Computed when asked, never
//! stored. Pure.
//!
//! Every time is local, as in [`crate::sessions`]. A play belongs whole to
//! the day it started. The desktop and the copies are left out.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use clipper_core::library::is_desktop;
use serde::{Deserialize, Serialize};

use crate::model::{MediaItem, MediaKind};
use crate::sessions::{Play, local_seconds, split_copies};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeriodKind {
    /// From Monday to Sunday.
    Week,
    Month,
    Year,
}

/// What was done of one game in a period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameShare {
    pub game: String,
    /// `None` when none of its plays was recorded.
    pub seconds: Option<u64>,
    pub clips: u32,
    pub screenshots: u32,
    /// Never seen before, while other games were.
    pub new: bool,
}

/// A bar of the chart of a period: a day, or a month of a year.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Bucket {
    /// First and last day, `"YYYY-MM-DD"`.
    pub start: String,
    pub end: String,
    pub seconds: u64,
    pub captures: u32,
    /// The game most played in it.
    pub game: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recap {
    pub kind: PeriodKind,
    /// First and last day, `"YYYY-MM-DD"`.
    pub from: String,
    pub to: String,
    /// The nearest day with something in it before and after the period.
    pub previous: Option<String>,
    pub next: Option<String>,
    /// Time played; `None` when none was recorded.
    pub seconds: Option<u64>,
    /// The first day whose time was recorded, when it is after `from`.
    pub played_since: Option<String>,
    /// Days with a play or a capture.
    pub days: u32,
    /// The most played first.
    pub games: Vec<GameShare>,
    pub clips: u32,
    pub screenshots: u32,
    pub favourites: u32,
    /// The hour of the day most played (captured, without any play).
    pub hour: Option<u8>,
    pub chart: Vec<Bucket>,
    /// The captures, oldest first.
    pub media: Vec<MediaItem>,
}

/// A play longer than this (its two times) says nothing of its hours: the
/// computer slept meanwhile.
const LONGEST_S: i64 = 24 * 3600;

type Day = (i32, u32, u32);

fn days_in(year: i32, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn parse_day(text: &str) -> Option<Day> {
    local_seconds(&format!("{text} 00:00:00"))?;
    let day = (
        text[..4].parse().ok()?,
        text[5..7].parse().ok()?,
        text[8..].parse().ok()?,
    );
    (day.2 <= days_in(day.0, day.1)).then_some(day)
}

fn day_text((year, month, day): Day) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

fn day_after((year, month, day): Day) -> Day {
    match (month, day) {
        (12, 31) => (year + 1, 1, 1),
        _ if day == days_in(year, month) => (year, month + 1, 1),
        _ => (year, month, day + 1),
    }
}

fn day_before((year, month, day): Day) -> Day {
    match (month, day) {
        (1, 1) => (year - 1, 12, 31),
        (_, 1) => (year, month - 1, days_in(year, month - 1)),
        _ => (year, month, day - 1),
    }
}

/// The first and the last day of the period of `day` (`"YYYY-MM-DD"`);
/// `None` when it is not a day.
pub fn period_of(kind: PeriodKind, day: &str) -> Option<(String, String)> {
    let day = parse_day(day)?;
    let (from, to) = match kind {
        PeriodKind::Week => {
            let number = |text: &str| Some(local_seconds(&format!("{text} 00:00:00"))? / 86_400);
            // A Monday.
            let weekday = (number(&day_text(day))? - number("2026-12-21")?).rem_euclid(7);
            let from = (0..weekday).fold(day, |d, _| day_before(d));
            (from, (0..6).fold(from, |d, _| day_after(d)))
        }
        PeriodKind::Month => ((day.0, day.1, 1), (day.0, day.1, days_in(day.0, day.1))),
        PeriodKind::Year => ((day.0, 1, 1), (day.0, 12, 31)),
    };
    Some((day_text(from), day_text(to)))
}

fn buckets(kind: PeriodKind, from: &str, to: &str) -> Vec<Bucket> {
    let Some(first) = parse_day(from) else {
        return Vec::new();
    };
    let bucket = |start: String, end: String| Bucket {
        start,
        end,
        ..Bucket::default()
    };
    if kind == PeriodKind::Year {
        return (1..=12)
            .map(|m| {
                bucket(
                    day_text((first.0, m, 1)),
                    day_text((first.0, m, days_in(first.0, m))),
                )
            })
            .collect();
    }
    std::iter::successors(Some(first), |d| Some(day_after(*d)))
        .map(day_text)
        .take_while(|day| day.as_str() <= to)
        .map(|day| bucket(day.clone(), day))
        .collect()
}

/// The recap of the period of `day`; when there is nothing in it, of the
/// nearest one before (else after); without a day, of the last one. `None`
/// when nothing was ever played nor captured.
pub fn recap(
    plays: &[Play],
    media: &[MediaItem],
    kind: PeriodKind,
    day: Option<&str>,
) -> Option<Recap> {
    let plays: Vec<&Play> = plays
        .iter()
        .filter(|p| p.seconds > 0 && local_seconds(&p.started_at).is_some() && !is_desktop(&p.game))
        .collect();
    let (mut media, _) = split_copies(
        media
            .iter()
            .filter(|m| local_seconds(&m.taken_at).is_some() && !is_desktop(&m.game)),
    );
    media.sort_by(|a, b| (&a.taken_at, a.id).cmp(&(&b.taken_at, b.id)));

    let day_of = |text: &str| text[..10].to_owned();
    let known: BTreeSet<String> = plays
        .iter()
        .map(|p| day_of(&p.started_at))
        .chain(media.iter().map(|m| day_of(&m.taken_at)))
        .collect();
    let last = known.last()?;
    let asked = day.and_then(|day| period_of(kind, day));
    let near = match &asked {
        None => last,
        Some((_, to)) => known.range(..=to.clone()).next_back().or(known.first())?,
    };
    let (from, to) = period_of(kind, near)?;
    let within = |text: &str| from.as_str() <= &text[..10] && &text[..10] <= to.as_str();

    let key = |game: &str| game.to_lowercase();
    let before: BTreeSet<String> = plays
        .iter()
        .filter(|p| p.started_at[..10] < *from)
        .map(|p| key(&p.game))
        .chain(
            media
                .iter()
                .filter(|m| m.taken_at[..10] < *from)
                .map(|m| key(&m.game)),
        )
        .collect();
    let played_since = plays
        .iter()
        .map(|p| day_of(&p.started_at))
        .min()
        .filter(|first| *first > from);

    let mut chart = buckets(kind, &from, &to);
    // By bucket, then by game: seconds, captures.
    let mut tops: Vec<BTreeMap<String, (u64, u32)>> = vec![BTreeMap::new(); chart.len()];
    let bucket_at = |chart: &[Bucket], text: &str| {
        chart
            .iter()
            .position(|b| b.start.as_str() <= &text[..10] && &text[..10] <= b.end.as_str())
    };
    let mut games: Vec<GameShare> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut share = |games: &mut Vec<GameShare>, game: &str| {
        *places.entry(key(game)).or_insert_with(|| {
            games.push(GameShare {
                game: game.to_owned(),
                seconds: None,
                clips: 0,
                screenshots: 0,
                new: !before.is_empty() && !before.contains(&key(game)),
            });
            games.len() - 1
        })
    };

    let mut hours = [0_i64; 24];
    let mut seconds = None;
    let mut days = BTreeSet::new();
    for play in plays.iter().filter(|p| within(&p.started_at)) {
        let at = share(&mut games, &play.game);
        *games[at].seconds.get_or_insert(0) += play.seconds;
        *seconds.get_or_insert(0) += play.seconds;
        days.insert(day_of(&play.started_at));
        if let Some(i) = bucket_at(&chart, &play.started_at) {
            chart[i].seconds += play.seconds;
            tops[i].entry(games[at].game.clone()).or_default().0 += play.seconds;
        }
        let (Some(start), Some(end)) = (
            local_seconds(&play.started_at),
            local_seconds(&play.ended_at),
        ) else {
            continue;
        };
        let mut now = start;
        while end - start <= LONGEST_S && now < end {
            let until = ((now / 3600 + 1) * 3600).min(end);
            hours[(now / 3600).rem_euclid(24) as usize] += until - now;
            now = until;
        }
    }
    let media: Vec<MediaItem> = media.into_iter().filter(|m| within(&m.taken_at)).collect();
    let mut captured = [0_i64; 24];
    for item in &media {
        let at = share(&mut games, &item.game);
        match item.kind {
            MediaKind::Clip => games[at].clips += 1,
            MediaKind::Screenshot => games[at].screenshots += 1,
        }
        days.insert(day_of(&item.taken_at));
        if let Some(i) = bucket_at(&chart, &item.taken_at) {
            chart[i].captures += 1;
            tops[i].entry(games[at].game.clone()).or_default().1 += 1;
        }
        if let Ok(hour) = item.taken_at[11..13].parse::<usize>() {
            captured[hour.min(23)] += 1;
        }
    }
    for (bucket, top) in chart.iter_mut().zip(tops) {
        bucket.game = top
            .into_iter()
            .max_by_key(|(_, share)| *share)
            .map(|(game, _)| game);
    }
    games.sort_by_key(|g| std::cmp::Reverse((g.seconds.unwrap_or(0), g.clips + g.screenshots)));
    let busiest = |hours: &[i64; 24]| {
        let most = *hours.iter().max()?;
        (most > 0)
            .then(|| hours.iter().position(|h| *h == most))
            .flatten()
            .map(|h| h as u8)
    };
    let of = |kind| media.iter().filter(|m| m.kind == kind).count() as u32;
    Some(Recap {
        kind,
        previous: known.range(..from.clone()).next_back().cloned(),
        next: known.iter().find(|day| **day > to).cloned(),
        seconds,
        played_since,
        days: days.len() as u32,
        games,
        clips: of(MediaKind::Clip),
        screenshots: of(MediaKind::Screenshot),
        favourites: media.iter().filter(|m| m.favourite).count() as u32,
        hour: busiest(&hours).or_else(|| busiest(&captured)),
        chart,
        media,
        from,
        to,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::model::UploadStatus;

    fn play(game: &str, start: &str, end: &str) -> Play {
        Play {
            id: 1,
            game: game.into(),
            exe: format!("{game}.exe"),
            started_at: start.into(),
            ended_at: end.into(),
            seconds: (local_seconds(end).unwrap() - local_seconds(start).unwrap()) as u64,
        }
    }

    fn shot(id: i64, game: &str, at: &str) -> MediaItem {
        MediaItem {
            id,
            path: PathBuf::from(format!(r"C:\lib\{game}\{id}.png")),
            name: format!("{id}.png"),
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

    fn bounds(kind: PeriodKind, day: &str) -> (String, String) {
        period_of(kind, day).unwrap()
    }

    #[test]
    fn a_period_has_its_first_and_last_day() {
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        // 2026-12-21 is a Monday.
        for day in ["2026-12-21", "2026-12-23", "2026-12-27"] {
            assert_eq!(
                bounds(PeriodKind::Week, day),
                pair("2026-12-21", "2026-12-27")
            );
        }
        // Over the end of a year, and a leap day.
        assert_eq!(
            bounds(PeriodKind::Week, "2027-01-01"),
            pair("2026-12-28", "2027-01-03")
        );
        assert_eq!(
            bounds(PeriodKind::Month, "2028-02-10"),
            pair("2028-02-01", "2028-02-29")
        );
        assert_eq!(
            bounds(PeriodKind::Month, "2026-12-31"),
            pair("2026-12-01", "2026-12-31")
        );
        assert_eq!(
            bounds(PeriodKind::Year, "2026-05-05"),
            pair("2026-01-01", "2026-12-31")
        );
        for bad in ["", "2026", "2026-13-01", "2026-02-30", "x026-01-01"] {
            assert_eq!(period_of(PeriodKind::Week, bad), None, "{bad}");
        }
    }

    #[test]
    fn a_month_is_told_with_its_games() {
        let plays = [
            play("Celeste", "2026-11-10 21:00:00", "2026-11-10 22:00:00"),
            play("Celeste", "2026-12-02 20:00:00", "2026-12-02 21:00:00"),
            play("Hades", "2026-12-03 21:30:00", "2026-12-04 00:30:00"),
            play("Hades", "2027-01-01 10:00:00", "2027-01-01 11:00:00"),
        ];
        let mut clip = shot(1, "hades", "2026-12-03 22:00:00");
        clip.kind = MediaKind::Clip;
        clip.favourite = true;
        let media = [
            clip,
            shot(2, "Tunic", "2026-12-05 10:00:00"),
            shot(3, "Bureau", "2026-12-05 11:00:00"),
            shot(4, "Tunic", "2026-11-30 11:00:00"),
        ];
        let recap = recap(&plays, &media, PeriodKind::Month, Some("2026-12-24")).unwrap();
        assert_eq!(
            (recap.from.as_str(), recap.to.as_str()),
            ("2026-12-01", "2026-12-31")
        );
        assert_eq!(recap.seconds, Some(4 * 3600));
        assert_eq!(recap.days, 3);
        assert_eq!(
            (recap.clips, recap.screenshots, recap.favourites),
            (1, 1, 1)
        );
        let games: Vec<_> = recap
            .games
            .iter()
            .map(|g| (g.game.as_str(), g.seconds, g.clips, g.screenshots, g.new))
            .collect();
        assert_eq!(
            games,
            [
                ("Hades", Some(3 * 3600), 1, 0, true),
                ("Celeste", Some(3600), 0, 0, false),
                ("Tunic", None, 0, 1, false),
            ]
        );
        // 21:30 to 00:30 fills 22 h and 23 h, 20:00 to 21:00 its own.
        assert_eq!(recap.hour, Some(20));
        assert_eq!(recap.media.iter().map(|m| m.id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(recap.previous.as_deref(), Some("2026-11-30"));
        assert_eq!(recap.next.as_deref(), Some("2027-01-01"));
        assert_eq!(recap.chart.len(), 31);
        assert_eq!(recap.chart[2].start, "2026-12-03");
        assert_eq!(recap.chart[2].seconds, 3 * 3600);
        assert_eq!(recap.chart[2].captures, 1);
        assert_eq!(recap.chart[2].game.as_deref(), Some("Hades"));
        assert_eq!(recap.chart[4].game.as_deref(), Some("Tunic"));
        assert_eq!(recap.chart[5].game, None);
        assert_eq!(recap.played_since, None);
    }

    #[test]
    fn a_year_is_drawn_by_month_and_a_week_by_day() {
        let plays = [play("A", "2026-03-04 10:00:00", "2026-03-04 11:00:00")];
        let year = recap(&plays, &[], PeriodKind::Year, None).unwrap();
        assert_eq!(year.chart.len(), 12);
        assert_eq!(year.chart[2].start, "2026-03-01");
        assert_eq!(year.chart[2].end, "2026-03-31");
        assert_eq!(year.chart[2].seconds, 3600);
        let week = recap(&plays, &[], PeriodKind::Week, None).unwrap();
        assert_eq!(week.chart.len(), 7);
    }

    #[test]
    fn nothing_is_new_when_nothing_is_known_before() {
        let media = [shot(1, "A", "2026-12-01 10:00:00")];
        let recap = recap(&[], &media, PeriodKind::Year, None).unwrap();
        assert!(!recap.games[0].new);
        // Told by its captures, without any time recorded.
        assert_eq!(recap.seconds, None);
        assert_eq!(recap.hour, Some(10));
    }

    #[test]
    fn it_says_since_when_the_time_is_known() {
        let plays = [play("A", "2026-12-20 10:00:00", "2026-12-20 11:00:00")];
        let media = [shot(1, "A", "2026-12-01 10:00:00")];
        let of = |kind| recap(&plays, &media, kind, None).unwrap().played_since;
        assert_eq!(of(PeriodKind::Month).as_deref(), Some("2026-12-20"));
        let earlier = recap(&plays, &media, PeriodKind::Week, Some("2026-12-01")).unwrap();
        assert_eq!(earlier.played_since.as_deref(), Some("2026-12-20"));
        // No time recorded at all (erased): nothing to say about it.
        let none = recap(&[], &media, PeriodKind::Week, None).unwrap();
        assert_eq!(none.played_since, None);
    }

    #[test]
    fn an_empty_period_gives_the_nearest_before_it() {
        let media = [
            shot(1, "A", "2026-10-01 10:00:00"),
            shot(2, "A", "2026-12-01 10:00:00"),
        ];
        let of = |day| recap(&[], &media, PeriodKind::Month, day).unwrap().from;
        assert_eq!(of(None), "2026-12-01");
        assert_eq!(of(Some("2026-11-15")), "2026-10-01");
        assert_eq!(of(Some("2026-01-15")), "2026-10-01");
        assert_eq!(of(Some("nonsense")), "2026-12-01");
        assert_eq!(recap(&[], &[], PeriodKind::Month, None), None);
    }

    #[test]
    fn a_copy_is_not_counted_again() {
        let mut copy = shot(2, "A", "2026-12-01 10:00:00");
        copy.path = PathBuf::from(r"C:\lib\A\A 2026-12-01 10-00-00 (edited).png");
        let media = [shot(1, "A", "2026-12-01 10:00:00"), copy];
        let recap = recap(&[], &media, PeriodKind::Week, None).unwrap();
        assert_eq!(recap.screenshots, 1);
        assert_eq!(recap.media.len(), 1);
    }
}
