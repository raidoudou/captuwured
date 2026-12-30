//! WASAPI capture tests. They need a desktop session with an audio output
//! (and a microphone for the microphone test): run with
//! `-- --ignored --test-threads=1`.

use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use clipper_core::audio::devices::{self, AudioDevice, AudioFlow, list_devices};
use clipper_core::audio::wasapi::{AudioCapture, AudioChunk, AudioSource};
use clipper_core::audio::{CHANNELS, SAMPLE_RATE};
use clipper_core::clock::Clock;
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::HSTRING;

const TONE_HZ: f32 = 1_000.0;
/// -30 dBFS peak, so about -33 dBFS RMS.
const TONE_AMPLITUDE: f32 = 0.031_622_78;
const TONE: Duration = Duration::from_secs(1);
/// Polling period of the future audio thread.
const POLL: Duration = Duration::from_millis(10);

/// Plays a 1 kHz sine on the default output from this process, on its own
/// thread, for `duration`.
fn play_tone(duration: Duration) -> JoinHandle<()> {
    play_tone_on(None, duration)
}

/// [`play_tone`], on the output `id` (`None`: the default one).
fn play_tone_on(id: Option<String>, duration: Duration) -> JoinHandle<()> {
    thread::spawn(move || {
        clipper_core::init_com();
        let block_align = (CHANNELS * size_of::<f32>()) as u16;
        let format = WAVEFORMATEX {
            wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
            nChannels: CHANNELS as u16,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * u32::from(block_align),
            nBlockAlign: block_align,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let total = (duration.as_secs_f64() * f64::from(SAMPLE_RATE)) as u32;
        // SAFETY: plain WASAPI rendering on live objects; `format` outlives
        // Initialize; each GetBuffer(n) gives room for n stereo f32 frames
        // until the matching ReleaseBuffer.
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let device = match id {
                Some(id) => enumerator.GetDevice(&HSTRING::from(id)).unwrap(),
                None => enumerator
                    .GetDefaultAudioEndpoint(eRender, eConsole)
                    .expect("default audio output"),
            };
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    1_000_000,
                    0,
                    &format,
                    None,
                )
                .unwrap();
            let render: IAudioRenderClient = client.GetService().unwrap();
            let capacity = client.GetBufferSize().unwrap();
            let mut written = 0u32;
            let mut started = false;
            while written < total {
                let free = capacity - client.GetCurrentPadding().unwrap();
                let n = free.min(total - written);
                if n > 0 {
                    let data = render.GetBuffer(n).unwrap().cast::<f32>();
                    for i in 0..n {
                        let t = (written + i) as f32 / SAMPLE_RATE as f32;
                        let v = TONE_AMPLITUDE * (std::f32::consts::TAU * TONE_HZ * t).sin();
                        for c in 0..CHANNELS {
                            data.add(i as usize * CHANNELS + c).write_unaligned(v);
                        }
                    }
                    render.ReleaseBuffer(n, 0).unwrap();
                    written += n;
                }
                if !started {
                    client.Start().unwrap();
                    started = true;
                }
                thread::sleep(Duration::from_millis(5));
            }
            while client.GetCurrentPadding().unwrap() > 0 {
                thread::sleep(Duration::from_millis(5));
            }
            client.Stop().unwrap();
        }
    })
}

/// Polls every capture for `duration`, like the audio thread will, and
/// checks that each chunk is dated just before the read that returned it.
fn poll(
    captures: &mut [&mut AudioCapture],
    clock: &Clock,
    duration: Duration,
) -> Vec<Vec<AudioChunk>> {
    let mut all = vec![Vec::new(); captures.len()];
    let end = Instant::now() + duration;
    while Instant::now() < end {
        for (capture, chunks) in captures.iter_mut().zip(&mut all) {
            let read = capture.read(clock).unwrap();
            let now_us = clock.now_us();
            for chunk in &read {
                assert_eq!(chunk.samples.len() % CHANNELS, 0);
                let age_us = now_us - chunk.at_us;
                assert!(
                    (0..500_000).contains(&age_us),
                    "chunk dated {age_us} µs before its read"
                );
            }
            chunks.extend(read);
        }
        thread::sleep(POLL);
    }
    all
}

fn frames(chunks: &[AudioChunk]) -> usize {
    chunks.iter().map(|c| c.samples.len() / CHANNELS).sum()
}

fn duration_us(chunk: &AudioChunk) -> i64 {
    (chunk.samples.len() / CHANNELS) as i64 * 1_000_000 / i64::from(SAMPLE_RATE)
}

fn dbfs(power: f64) -> f64 {
    10.0 * power.max(1e-20).log10()
}

/// RMS level of a chunk, in dBFS.
fn rms_dbfs(samples: &[f32]) -> f64 {
    let power = samples.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
    dbfs(power / samples.len().max(1) as f64)
}

/// RMS level of the 1 kHz component of the left channel, in dBFS, averaged
/// over 10 ms windows (10 whole periods each, so about 100 Hz wide).
fn tone_dbfs(chunks: &[AudioChunk]) -> f64 {
    const WINDOW: usize = 480;
    let mut power = 0.0;
    let mut windows = 0;
    for chunk in chunks {
        let left: Vec<f64> = chunk
            .samples
            .iter()
            .step_by(CHANNELS)
            .map(|&s| f64::from(s))
            .collect();
        for window in left.as_chunks::<WINDOW>().0 {
            let (mut sin, mut cos) = (0.0, 0.0);
            for (n, s) in window.iter().enumerate() {
                let phase =
                    std::f64::consts::TAU * f64::from(TONE_HZ) * n as f64 / f64::from(SAMPLE_RATE);
                sin += s * phase.sin();
                cos += s * phase.cos();
            }
            // Amplitude² / 2 of the component: its mean power.
            power += 2.0 * (sin * sin + cos * cos) / (WINDOW * WINDOW) as f64;
            windows += 1;
        }
    }
    dbfs(power / f64::from(windows.max(1)))
}

/// Asserts that every chunk starts where the previous one ended, to ±20 ms.
fn assert_contiguous(chunks: &[AudioChunk]) {
    for pair in chunks.windows(2) {
        let gap_us = pair[1].at_us - (pair[0].at_us + duration_us(&pair[0]));
        assert!(gap_us.abs() <= 20_000, "{gap_us} µs between two chunks");
    }
}

#[test]
#[ignore = "needs desktop with audio output"]
fn a_process_tree_capture_hears_its_own_process() {
    let clock = Clock::start();
    let mut capture = AudioCapture::open(AudioSource::ProcessTree(std::process::id())).unwrap();
    let tone = play_tone(TONE);
    let chunks = poll(
        &mut [&mut capture],
        &clock,
        TONE + Duration::from_millis(500),
    )
    .remove(0);
    tone.join().unwrap();

    let loud: Vec<AudioChunk> = chunks
        .iter()
        .filter(|c| rms_dbfs(&c.samples) > -40.0)
        .cloned()
        .collect();
    let seconds = frames(&loud) as f64 / f64::from(SAMPLE_RATE);
    assert!(seconds >= 0.9, "{seconds} s above -40 dBFS RMS");
    assert!(seconds <= 1.1, "{seconds} s above -40 dBFS RMS");
    let level = tone_dbfs(&loud);
    assert!((-36.0..-30.0).contains(&level), "1 kHz at {level} dBFS");
    // Both channels carry the tone.
    assert!(loud.iter().all(|c| {
        c.samples
            .as_chunks::<CHANNELS>()
            .0
            .iter()
            .all(|f| f[0] == f[1])
    }));
    // The tone is one uninterrupted run on the clock.
    assert_contiguous(&loud);
}

#[test]
#[ignore = "needs desktop with audio output"]
fn an_all_except_capture_does_not_hear_the_excluded_process() {
    let clock = Clock::start();
    let me = std::process::id();
    let mut included = AudioCapture::open(AudioSource::ProcessTree(me)).unwrap();
    let mut excluded = AudioCapture::open(AudioSource::AllExceptProcessTree(me)).unwrap();
    let tone = play_tone(TONE);
    let mut all = poll(
        &mut [&mut included, &mut excluded],
        &clock,
        TONE + Duration::from_millis(500),
    );
    tone.join().unwrap();
    let (excluded, included) = (all.remove(1), all.remove(0));

    let heard = tone_dbfs(&included);
    let leaked = tone_dbfs(&excluded);
    assert!(heard > -40.0, "1 kHz at {heard} dBFS in the process tree");
    assert!(
        leaked < heard - 30.0,
        "1 kHz at {leaked} dBFS outside the process tree, {heard} dBFS inside"
    );
}

#[test]
#[ignore = "needs a microphone"]
fn the_microphone_delivers_48000_frames_per_second() {
    let clock = Clock::start();
    let mut capture = AudioCapture::open(AudioSource::Microphone).unwrap();
    // Let the stream settle, then measure between two packet boundaries.
    poll(&mut [&mut capture], &clock, Duration::from_millis(300));
    let chunks = poll(&mut [&mut capture], &clock, Duration::from_secs(2)).remove(0);

    assert!(chunks.len() >= 2, "{} chunks in 2 s", chunks.len());
    let (first, last) = (&chunks[0], &chunks[chunks.len() - 1]);
    let elapsed_us = last.at_us - first.at_us;
    let frames = frames(&chunks[..chunks.len() - 1]);
    let rate = frames as f64 * 1e6 / elapsed_us as f64;
    assert!(elapsed_us >= 1_800_000, "{elapsed_us} µs captured in 2 s");
    assert!(
        (47_500.0..48_500.0).contains(&rate),
        "{rate} frames per second"
    );
    assert_contiguous(&chunks);
}

#[test]
#[ignore = "needs desktop with audio output"]
fn a_capture_can_be_opened_on_one_thread_and_read_on_another() {
    let clock = Clock::start();
    let capture = AudioCapture::open(AudioSource::ProcessTree(std::process::id())).unwrap();
    let tone = play_tone(Duration::from_millis(300));
    let seconds = thread::spawn(move || {
        let mut capture = capture;
        let chunks = poll(&mut [&mut capture], &clock, Duration::from_millis(600)).remove(0);
        frames(&chunks) as f64 / f64::from(SAMPLE_RATE)
    })
    .join()
    .unwrap();
    tone.join().unwrap();
    assert!(seconds >= 0.25, "{seconds} s captured");
}

#[test]
#[ignore = "needs desktop with audio output"]
fn a_process_that_does_not_exist_delivers_nothing() {
    let clock = Clock::start();
    // PIDs are multiples of 4: this one is never a process.
    match AudioCapture::open(AudioSource::ProcessTree(0x7FFF_FFF1)) {
        Ok(mut capture) => {
            let chunks = poll(&mut [&mut capture], &clock, Duration::from_millis(200)).remove(0);
            assert!(chunks.iter().all(|c| c.samples.iter().all(|&s| s == 0.0)));
        }
        Err(e) => assert!(matches!(e, clipper_core::CoreError::Audio(_)), "{e}"),
    }
}

#[test]
#[ignore = "needs a microphone"]
fn the_default_microphone_has_a_stable_id() {
    let microphone = devices::default_device(AudioFlow::Input).expect("a microphone");
    assert!(!microphone.id.is_empty() && !microphone.name.is_empty());
    assert_eq!(
        devices::default_device(AudioFlow::Input),
        Some(microphone.clone())
    );
    // It is in the list the settings show, under the same name.
    assert!(list_devices(AudioFlow::Input).contains(&microphone));
}

#[test]
#[ignore = "needs a microphone"]
fn each_microphone_can_be_chosen() {
    let microphones = list_devices(AudioFlow::Input);
    assert!(!microphones.is_empty());
    let clock = Clock::start();
    for microphone in &microphones {
        let now = devices::endpoint(AudioFlow::Input, Some(microphone));
        assert_eq!(now.id.as_ref(), Some(&microphone.id));
        assert_eq!(now.missing, None);
        match AudioCapture::open_on(AudioSource::Microphone, Some(microphone)) {
            Ok(mut capture) => {
                let chunks = poll(&mut [&mut capture], &clock, Duration::from_millis(500));
                println!(
                    "{}: {} frames in 500 ms",
                    microphone.name,
                    frames(&chunks[0])
                );
            }
            // Virtual or held in exclusive mode by another program.
            Err(e) => println!("{}: {e}", microphone.name),
        }
    }
}

#[test]
#[ignore = "needs a microphone"]
fn a_chosen_microphone_not_plugged_in_gives_way_to_the_default_one() {
    let gone = AudioDevice {
        id: "{0.0.1.00000000}.{00000000-0000-0000-0000-000000000000}".into(),
        name: "Gone".into(),
    };
    let default = devices::default_device(AudioFlow::Input).expect("a microphone");
    let now = devices::endpoint(AudioFlow::Input, Some(&gone));
    assert_eq!(now.id, Some(default.id));
    let missing = now.missing.expect("told missing");
    assert_eq!(
        (missing.name.as_str(), missing.instead),
        ("Gone", Some(default.name))
    );
    let clock = Clock::start();
    let mut capture = AudioCapture::open_on(AudioSource::Microphone, Some(&gone)).unwrap();
    let chunks = poll(&mut [&mut capture], &clock, Duration::from_millis(500));
    assert!(frames(&chunks[0]) > 0);
}

/// Why no output has to be chosen to record the sound of the PC: a process
/// loopback is not tied to a device.
#[test]
#[ignore = "needs desktop with audio output"]
fn a_process_loopback_hears_every_output() {
    let clock = Clock::start();
    for output in list_devices(AudioFlow::Output) {
        let mut capture = AudioCapture::open(AudioSource::ProcessTree(std::process::id())).unwrap();
        let tone = play_tone_on(Some(output.id), Duration::from_millis(400));
        let chunks = poll(&mut [&mut capture], &clock, Duration::from_millis(800)).remove(0);
        let played = tone.join();
        println!(
            "{}: played {}, 1 kHz at {:.1} dBFS",
            output.name,
            played.is_ok(),
            tone_dbfs(&chunks)
        );
        if played.is_ok() {
            assert!(tone_dbfs(&chunks) > -45.0, "{} is not heard", output.name);
        }
    }
}
