mod common;

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use clipper_core::ffmpeg_next::{self as ff, media};
use clipper_core::screenshot::{BgraImage, encode_png};
use clipper_library::{
    Library, LibraryError, LibraryQuery, MediaItem, MediaKind, THUMB_WIDTH, Thumbnailer,
    UploadStatus,
};
use common::{write_mp4, write_png};

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];

/// A library folder and a thumbnail folder in one temporary folder.
struct Fixture {
    dir: tempfile::TempDir,
    root: PathBuf,
    thumbs: Thumbnailer,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Lib");
        let thumbs = Thumbnailer::new(dir.path().join("thumbs"));
        Fixture { dir, root, thumbs }
    }

    fn game(&self) -> PathBuf {
        self.root.join("Jeu")
    }

    fn thumbs_dir(&self) -> PathBuf {
        self.dir.path().join("thumbs")
    }

    /// The indexed items of the folder, as the app gets them.
    fn items(&self) -> Vec<MediaItem> {
        let mut lib =
            Library::open(&self.dir.path().join("library.db"), self.root.clone()).unwrap();
        lib.rescan().unwrap();
        lib.list(&LibraryQuery::default()).unwrap()
    }

    fn item(&self, name: &str) -> MediaItem {
        self.items()
            .into_iter()
            .find(|i| i.name == name)
            .unwrap_or_else(|| panic!("{name} is not indexed"))
    }

    fn cached(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.thumbs_dir())
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

/// An item that was never indexed (broken files, files outside a library).
fn loose_item(id: i64, path: &Path, kind: MediaKind) -> MediaItem {
    MediaItem {
        id,
        path: path.to_path_buf(),
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        game: "Jeu".into(),
        kind,
        taken_at: "2026-03-07 09:04:05".into(),
        duration_ms: None,
        bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        width: None,
        height: None,
        hdr: false,
        upload_status: UploadStatus::None,
        share_url: None,
        mtime_ms: 1_700_000_000_000 + id,
        favourite: false,
    }
}

/// Size and centre pixel (RGB) of a JPEG file, decoded by FFmpeg.
fn decode_jpeg(path: &Path) -> (u32, u32, [u8; 3]) {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(bytes[..3], [0xFF, 0xD8, 0xFF], "not a JPEG file");
    let mut input = ff::format::input(path).unwrap();
    let stream = input.streams().best(media::Type::Video).unwrap();
    let index = stream.index();
    let mut decoder = ff::codec::Context::from_parameters(stream.parameters())
        .unwrap()
        .decoder()
        .video()
        .unwrap();
    let mut frame = ff::frame::Video::empty();
    let mut packet = ff::Packet::empty();
    let mut decoded = false;
    while !decoded && packet.read(&mut input).is_ok() {
        if packet.stream() == index {
            decoder.send_packet(&packet).unwrap();
            decoded = decoder.receive_frame(&mut frame).is_ok();
        }
    }
    if !decoded {
        decoder.send_eof().unwrap();
        decoder.receive_frame(&mut frame).unwrap();
    }
    // 4:2:0, full range (JPEG): one chroma sample for 2×2 pixels.
    let (x, y) = (frame.width() as usize / 2, frame.height() as usize / 2);
    let luma = f64::from(frame.data(0)[y * frame.stride(0) + x]);
    let cb = f64::from(frame.data(1)[y / 2 * frame.stride(1) + x / 2]) - 128.0;
    let cr = f64::from(frame.data(2)[y / 2 * frame.stride(2) + x / 2]) - 128.0;
    let rgb = [
        luma + 1.402 * cr,
        luma - 0.344 * cb - 0.714 * cr,
        luma + 1.772 * cb,
    ]
    .map(|c| c.round().clamp(0.0, 255.0) as u8);
    (frame.width(), frame.height(), rgb)
}

fn modified(path: &Path) -> std::time::SystemTime {
    std::fs::metadata(path).unwrap().modified().unwrap()
}

/// Runs `f` with the FFmpeg log off: broken files make it print errors.
fn quietly<T>(f: impl FnOnce() -> T) -> T {
    clipper_core::init().unwrap();
    ff::log::set_level(ff::log::Level::Quiet);
    let out = f();
    ff::log::set_level(ff::log::Level::Warning);
    out
}

#[test]
fn a_clip_thumbnail_shows_the_frame_at_a_quarter_of_the_clip() {
    let fx = Fixture::new();
    // 8 s, one keyframe and one colour per second: green from 2 s to 3 s
    // only. A quarter of the clip is at 2 s: the keyframe there, neither the
    // one before nor the one after.
    let colors = [RED, RED, GREEN, RED, RED, RED, RED, RED];
    write_mp4(&fx.game().join("clip.mp4"), 8.0, 320, 180, &colors);
    let item = fx.item("clip.mp4");

    let thumb = fx.thumbs.get(&item).unwrap();
    assert_eq!(
        thumb,
        fx.thumbs_dir()
            .join(format!("{}-{}.jpg", item.id, item.mtime_ms))
    );
    let (width, height, [r, g, b]) = decode_jpeg(&thumb);
    assert_eq!((width, height), (THUMB_WIDTH, 270));
    assert!(r < 60 && g > 190 && b < 60, "centre pixel {r} {g} {b}");
    assert_eq!(fx.cached().len(), 1, "no .part left: {:?}", fx.cached());
}

#[test]
fn a_clip_without_a_keyframe_after_that_time_shows_the_frame_at_that_time() {
    let fx = Fixture::new();
    // 0.9 s, 27 frames: red for 0.1 s, then green. The encoder puts its
    // keyframes at the start and at the change of colour (0.1 s): none at
    // or after a quarter of the clip (0.225 s), so the frames are decoded
    // from 0.1 s up to that time.
    let colors = [RED, GREEN, GREEN, GREEN, GREEN, GREEN, GREEN, GREEN, GREEN];
    write_mp4(&fx.game().join("court.mp4"), 0.9, 320, 180, &colors);
    let (width, height, [r, g, b]) = decode_jpeg(&fx.thumbs.get(&fx.item("court.mp4")).unwrap());
    assert_eq!((width, height), (480, 270));
    assert!(r < 60 && g > 190 && b < 60, "centre pixel {r} {g} {b}");

    // Three frames: still a thumbnail.
    write_mp4(&fx.game().join("bref.mp4"), 0.1, 320, 180, &[GREEN]);
    let (width, _, [r, g, b]) = decode_jpeg(&fx.thumbs.get(&fx.item("bref.mp4")).unwrap());
    assert_eq!(width, 480);
    assert!(r < 60 && g > 190 && b < 60, "centre pixel {r} {g} {b}");
}
#[test]
fn a_screenshot_thumbnail_is_the_picture_itself() {
    let fx = Fixture::new();
    let image = BgraImage {
        width: 1000,
        height: 500,
        data: [255, 0, 0, 255].repeat(1000 * 500),
    };
    std::fs::create_dir_all(fx.game()).unwrap();
    std::fs::write(fx.game().join("shot.png"), encode_png(&image).unwrap()).unwrap();

    let thumb = fx.thumbs.get(&fx.item("shot.png")).unwrap();
    let (width, height, [r, g, b]) = decode_jpeg(&thumb);
    assert_eq!((width, height), (480, 240));
    assert!(r < 60 && g < 60 && b > 190, "centre pixel {r} {g} {b}");
}

#[test]
fn a_picture_is_as_wide_as_asked_but_never_enlarged_nor_kept() {
    let fx = Fixture::new();
    write_png(&fx.game().join("wide.png"), 1920, 1080, RED);
    write_png(&fx.game().join("small.png"), 640, 360, GREEN);
    let size = |name: &str| {
        let jpeg = fx.thumbs.picture(&fx.item(name), 960).unwrap();
        let file = fx.dir.path().join("picture.jpg");
        std::fs::write(&file, jpeg).unwrap();
        let (width, height, _) = decode_jpeg(&file);
        (width, height)
    };
    assert_eq!(size("wide.png"), (960, 540));
    assert_eq!(size("small.png"), (640, 360));
    assert!(fx.cached().is_empty(), "{:?}", fx.cached());
}

#[test]
fn odd_sizes_give_an_even_height_and_the_colours_keep_their_range() {
    let fx = Fixture::new();
    // 480 × 333 / 1000 = 159.84: rounded to 160.
    write_png(&fx.game().join("a.png"), 1000, 333, [255, 255, 255]);
    // Narrower than a thumbnail, odd on both sides: 480 × 7 / 31 = 108.4.
    write_png(&fx.game().join("b.png"), 31, 7, [0, 0, 0]);
    let (width, height, white) = decode_jpeg(&fx.thumbs.get(&fx.item("a.png")).unwrap());
    assert_eq!((width, height), (480, 160));
    let (width, height, black) = decode_jpeg(&fx.thumbs.get(&fx.item("b.png")).unwrap());
    assert_eq!((width, height), (480, 108));
    // Full range: white stays white and black stays black.
    assert!(white.iter().all(|c| *c >= 252), "{white:?}");
    assert!(black.iter().all(|c| *c <= 3), "{black:?}");
}

#[test]
fn a_cached_thumbnail_is_not_written_again() {
    let fx = Fixture::new();
    write_png(&fx.game().join("shot.png"), 64, 48, [1, 2, 3]);
    let item = fx.item("shot.png");
    let first = fx.thumbs.get(&item).unwrap();
    let written = modified(&first);
    let opens = fx.thumbs.stats().opens;
    assert_eq!(opens, 1);
    std::thread::sleep(Duration::from_millis(50));

    assert_eq!(fx.thumbs.get(&item).unwrap(), first);
    assert_eq!(modified(&first), written);
    assert_eq!(fx.thumbs.stats().opens, opens, "the media was read again");

    // Another instance on the same folder (the app restarted): still cached.
    let again = Thumbnailer::new(fx.thumbs_dir());
    assert_eq!(again.get(&item).unwrap(), first);
    assert_eq!(modified(&first), written);
    assert_eq!(again.stats().opens, 0);
}

#[test]
fn a_changed_file_gets_a_new_thumbnail_and_the_old_one_goes() {
    let fx = Fixture::new();
    write_png(&fx.game().join("shot.png"), 64, 48, [1, 2, 3]);
    write_png(&fx.game().join("autre.png"), 64, 48, [1, 2, 3]);
    let item = fx.item("shot.png");
    let other = fx.item("autre.png");
    let old = fx.thumbs.get(&item).unwrap();
    let kept = fx.thumbs.get(&other).unwrap();

    let changed = MediaItem {
        mtime_ms: item.mtime_ms + 1000,
        ..item.clone()
    };
    let new = fx.thumbs.get(&changed).unwrap();
    assert_ne!(new, old);
    assert!(new.exists() && !old.exists());
    assert!(kept.exists(), "the thumbnail of another item was removed");
    assert_eq!(fx.cached().len(), 2, "{:?}", fx.cached());
}

#[test]
fn forget_removes_the_thumbnails_of_one_item() {
    let fx = Fixture::new();
    // Ids 1 and 1x must not be confused: index enough files to reach 10.
    for i in 0..10 {
        write_png(&fx.game().join(format!("{i}.png")), 16, 16, [9, 9, 9]);
    }
    let items = fx.items();
    for item in &items {
        fx.thumbs.get(item).unwrap();
    }
    let one = items.iter().find(|i| i.id == 1).unwrap();
    assert!(items.iter().any(|i| i.id == 10));

    fx.thumbs.forget(1);
    let left = fx.cached();
    assert_eq!(left.len(), 9, "{left:?}");
    assert!(!left.iter().any(|n| n.starts_with("1-")), "{left:?}");
    assert!(left.iter().any(|n| n.starts_with("10-")), "{left:?}");
    // Asked again: made again.
    assert!(fx.thumbs.get(one).unwrap().exists());
    // Nothing to forget, missing folder: no error.
    fx.thumbs.forget(9999);
    Thumbnailer::new(fx.dir.path().join("absent")).forget(1);
}

#[test]
fn a_broken_file_fails_once_and_is_not_read_again_before_clear_failures() {
    let fx = Fixture::new();
    let clip = write_mp4(&fx.game().join("cassé.mp4"), 2.0, 320, 180, &[]);
    let len = std::fs::metadata(&clip).unwrap().len();
    File::options()
        .write(true)
        .open(&clip)
        .unwrap()
        .set_len(len / 2)
        .unwrap();
    let item = loose_item(1, &clip, MediaKind::Clip);

    quietly(|| {
        let first = fx.thumbs.get(&item);
        assert!(
            matches!(first, Err(LibraryError::Thumbnail(_))),
            "{first:?}"
        );
        assert_eq!(fx.thumbs.stats().opens, 1);

        let second = fx.thumbs.get(&item);
        assert!(
            matches!(second, Err(LibraryError::Thumbnail(_))),
            "{second:?}"
        );
        assert_eq!(fx.thumbs.stats().opens, 1, "the broken file was read again");
        assert_eq!(
            first.unwrap_err().to_string(),
            second.unwrap_err().to_string()
        );

        // After a rescan: one new try.
        fx.thumbs.clear_failures();
        assert!(fx.thumbs.get(&item).is_err());
        assert_eq!(fx.thumbs.stats().opens, 2);
    });
    assert!(fx.cached().is_empty(), "{:?}", fx.cached());

    // The file is repaired (new modification time): no memory of the failure.
    let repaired = write_mp4(&fx.game().join("réparé.mp4"), 1.0, 320, 180, &[GREEN]);
    let repaired = MediaItem {
        path: repaired,
        mtime_ms: item.mtime_ms + 1,
        ..item
    };
    assert!(fx.thumbs.get(&repaired).unwrap().exists());
}

#[test]
fn unreadable_files_give_an_error_never_a_panic() {
    let fx = Fixture::new();
    let dir = fx.game();
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, bytes: &[u8]| {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    let good_png = {
        let path = dir.join("bon.png");
        write_png(&path, 64, 48, [1, 2, 3]);
        std::fs::read(&path).unwrap()
    };
    let good_mp4 = std::fs::read(write_mp4(&dir.join("bon.mp4"), 1.0, 320, 180, &[])).unwrap();
    // Deterministic noise.
    let mut x: u32 = 0x1234_5678;
    let noise: Vec<u8> = (0..4096)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect();
    // An MP4 whose index is whole but whose pictures are noise.
    let mut scrambled = good_mp4.clone();
    let mdat = scrambled
        .windows(4)
        .position(|w| w == b"mdat")
        .expect("mdat box");
    let end = scrambled.len().min(mdat + 4 + 20_000);
    for (i, byte) in scrambled[mdat + 4..end].iter_mut().enumerate() {
        *byte = noise[i % noise.len()];
    }

    let cases = [
        (write("vide.mp4", b""), MediaKind::Clip),
        (write("vide.png", b""), MediaKind::Screenshot),
        (write("bruit.mp4", &noise), MediaKind::Clip),
        (write("bruit.png", &noise), MediaKind::Screenshot),
        (
            write("entête seule.png", &good_png[..24]),
            MediaKind::Screenshot,
        ),
        (
            write("coupé.png", &good_png[..good_png.len() / 2]),
            MediaKind::Screenshot,
        ),
        (write("coupé.mp4", &good_mp4[..100]), MediaKind::Clip),
        (write("texte.png", b"not a picture"), MediaKind::Screenshot),
        (dir.join("absent.mp4"), MediaKind::Clip),
        (dir.join("absent.png"), MediaKind::Screenshot),
        (dir.clone(), MediaKind::Clip),
    ];
    quietly(|| {
        for (n, (path, kind)) in cases.iter().enumerate() {
            let started = Instant::now();
            let result = fx.thumbs.get(&loose_item(n as i64 + 1, path, *kind));
            assert!(
                matches!(result, Err(LibraryError::Thumbnail(_))),
                "{}: {result:?}",
                path.display()
            );
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "{}: {:?}",
                path.display(),
                started.elapsed()
            );
        }
        // Noise where the pictures should be: a thumbnail of what could be
        // decoded or an error, but an answer.
        let path = write("brouillé.mp4", &scrambled);
        let started = Instant::now();
        match fx.thumbs.get(&loose_item(100, &path, MediaKind::Clip)) {
            Ok(thumb) => assert_eq!(decode_jpeg(&thumb).0, 480),
            Err(e) => assert!(matches!(e, LibraryError::Thumbnail(_)), "{e:?}"),
        }
        assert!(started.elapsed() < Duration::from_secs(5));
    });
    let left = fx.cached();
    assert!(left.iter().all(|n| n.starts_with("100-")), "{left:?}");
}

#[test]
fn a_generation_out_of_time_fails_instead_of_hanging() {
    let fx = Fixture::new();
    write_mp4(&fx.game().join("clip.mp4"), 2.0, 320, 180, &[]);
    let item = fx.item("clip.mp4");
    let hurried = Thumbnailer::with_time_limit(fx.thumbs_dir(), Duration::ZERO);
    let result = quietly(|| hurried.get(&item));
    match result {
        Err(LibraryError::Thumbnail(message)) => {
            assert!(message.contains("timed out"), "{message}")
        }
        other => panic!("{other:?}"),
    }
    assert!(fx.cached().is_empty(), "{:?}", fx.cached());
    // Not the fault of the file: not remembered, the next request tries again.
    assert!(quietly(|| hurried.get(&item)).is_err());
    assert_eq!(hurried.stats().opens, 2);
    // The same file with the normal limit.
    assert!(fx.thumbs.get(&item).unwrap().exists());
}

#[test]
fn a_cache_folder_that_cannot_be_written_is_not_held_against_the_file() {
    let fx = Fixture::new();
    write_png(&fx.game().join("shot.png"), 64, 48, [1, 2, 3]);
    let item = fx.item("shot.png");
    // A file where the cache folder should be.
    std::fs::write(fx.thumbs_dir(), b"x").unwrap();
    let result = fx.thumbs.get(&item);
    assert!(
        matches!(result, Err(LibraryError::Thumbnail(_))),
        "{result:?}"
    );
    std::fs::remove_file(fx.thumbs_dir()).unwrap();
    // No clear_failures in between.
    assert!(fx.thumbs.get(&item).unwrap().exists());
}

#[test]
fn forget_waits_for_the_generation_of_that_item() {
    let fx = Fixture::new();
    write_mp4(&fx.game().join("clip.mp4"), 4.0, 640, 360, &[RED, GREEN]);
    let item = fx.item("clip.mp4");
    let thumbs = Arc::new(Thumbnailer::new(fx.thumbs_dir()));
    for _ in 0..5 {
        let barrier = Arc::new(Barrier::new(2));
        let getter = {
            let (thumbs, barrier, item) = (thumbs.clone(), barrier.clone(), item.clone());
            std::thread::spawn(move || {
                barrier.wait();
                thumbs.get(&item)
            })
        };
        barrier.wait();
        thumbs.forget(item.id);
        let thumb = getter.join().unwrap().unwrap();
        // Forgotten before the generation started (the file is there) or
        // after it ended (nothing is left): never a thumbnail deleted while
        // it is written, never a `.part` left behind.
        let left = fx.cached();
        assert!(
            left.is_empty() || (left.len() == 1 && thumb.exists()),
            "{left:?}"
        );
        thumbs.forget(item.id);
        assert!(fx.cached().is_empty(), "{:?}", fx.cached());
    }
}

#[test]
fn at_most_two_thumbnails_are_generated_at_a_time() {
    let fx = Fixture::new();
    for i in 0..6 {
        write_mp4(
            &fx.game().join(format!("clip {i}.mp4")),
            4.0,
            640,
            360,
            &[RED, GREEN],
        );
    }
    let items = fx.items();
    assert_eq!(items.len(), 6);
    let thumbs = Arc::new(Thumbnailer::new(fx.thumbs_dir()));
    let barrier = Arc::new(Barrier::new(items.len()));
    let threads: Vec<_> = items
        .into_iter()
        .map(|item| {
            let (thumbs, barrier) = (thumbs.clone(), barrier.clone());
            std::thread::spawn(move || {
                barrier.wait();
                thumbs.get(&item)
            })
        })
        .collect();
    for thread in threads {
        let thumb = thread.join().unwrap().unwrap();
        assert_eq!(decode_jpeg(&thumb).0, 480);
    }
    let stats = thumbs.stats();
    assert_eq!(stats.opens, 6);
    assert!(
        (1..=2).contains(&stats.peak_generations),
        "{} generations at the same time",
        stats.peak_generations
    );
    assert_eq!(fx.cached().len(), 6, "{:?}", fx.cached());
}

#[test]
fn one_item_asked_several_times_at_once_is_generated_once() {
    let fx = Fixture::new();
    write_mp4(&fx.game().join("clip.mp4"), 4.0, 640, 360, &[RED, GREEN]);
    let item = fx.item("clip.mp4");
    let thumbs = Arc::new(Thumbnailer::new(fx.thumbs_dir()));
    let barrier = Arc::new(Barrier::new(4));
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let (thumbs, barrier, item) = (thumbs.clone(), barrier.clone(), item.clone());
            std::thread::spawn(move || {
                barrier.wait();
                thumbs.get(&item)
            })
        })
        .collect();
    let paths: Vec<PathBuf> = threads
        .into_iter()
        .map(|t| t.join().unwrap().unwrap())
        .collect();
    assert!(paths.iter().all(|p| *p == paths[0] && p.exists()));
    assert_eq!(thumbs.stats().opens, 1);
    assert_eq!(fx.cached().len(), 1, "{:?}", fx.cached());
}

#[test]
#[ignore = "needs AMD GPU"]
fn thumbnail_of_a_real_hevc_clip() {
    use clipper_core::capture::{CaptureTarget, list_monitors};
    use clipper_core::recorder::Recorder;
    use clipper_core::settings::{AudioSettings, VideoSettings};

    let fx = Fixture::new();
    let monitor = list_monitors().into_iter().next().expect("a monitor");
    let recorder = Recorder::start(
        CaptureTarget::Monitor(0),
        VideoSettings::default_for(monitor.width, monitor.height),
        AudioSettings::disabled(),
    )
    .unwrap();
    std::thread::sleep(Duration::from_secs(3));
    std::fs::create_dir_all(fx.game()).unwrap();
    let clip = recorder.save_clip(&fx.game(), "Bureau").unwrap();
    recorder.stop().unwrap();

    let item = loose_item(1, &clip.path, MediaKind::Clip);
    // Working set of the process, sampled while the thumbnail is made.
    let before = working_set();
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let sampler = {
        let done = done.clone();
        std::thread::spawn(move || {
            let mut peak = 0;
            while !done.load(std::sync::atomic::Ordering::SeqCst) {
                peak = peak.max(working_set());
                std::thread::sleep(Duration::from_micros(500));
            }
            peak
        })
    };
    let started = Instant::now();
    let thumb = fx.thumbs.get(&item).unwrap();
    let elapsed = started.elapsed();
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    let peak = sampler.join().unwrap().max(working_set());
    println!(
        "working set: {} MiB before, {} MiB at most during the generation",
        before >> 20,
        peak >> 20
    );
    let (width, height, _) = decode_jpeg(&thumb);
    println!(
        "thumbnail of a {}x{} HEVC clip: {width}x{height}, {} bytes, {elapsed:?}",
        monitor.width,
        monitor.height,
        std::fs::metadata(&thumb).unwrap().len()
    );
    assert_eq!(width, 480);
    assert!(elapsed < Duration::from_millis(150), "{elapsed:?}");
}

/// Working set of this process, in bytes.
fn working_set() -> usize {
    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(
            process: isize,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }
    let mut counters = ProcessMemoryCounters::default();
    let cb = size_of::<ProcessMemoryCounters>() as u32;
    // SAFETY: the structure has the layout of PROCESS_MEMORY_COUNTERS and
    // `cb` is its size; the pseudo-handle of the process is always valid.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, cb) };
    assert_ne!(ok, 0, "GetProcessMemoryInfo failed");
    counters.working_set_size
}
