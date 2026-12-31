//! Audio side of the recorder: reads the WASAPI sources, keeps a continuous
//! timeline per source, mixes the tracks, encodes each to AAC and hands the
//! packets to the replay buffer.
//!
//! Two threads, beside the video one:
//!
//! - `clipper-audio` wakes every [`POLL_PERIOD`]: it reads every open source,
//!   places the chunks on their timelines by capture time, pulls every
//!   timeline up to `now − PULL_MARGIN_US` (all to the same instant, so they
//!   have the same length), sums the sources of each track and encodes it. It
//!   never blocks: WASAPI only keeps about 200 ms of audio.
//! - `clipper-audio-open` opens the sources (a process loopback can take
//!   seconds to activate) and hands them over through a channel. It also
//!   polls the device of the microphone, since neither choosing another
//!   default one nor plugging the chosen one back in raises an error on the
//!   open stream.
//!
//! A source that fails is silence from then on, with a warning, and is
//! reopened at most once per second. Every track keeps its stream for the
//! whole recording; the video never waits for the audio.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::devices::{self, AudioDevice, AudioFlow, Endpoint, MissingDevice};
use super::process::{find_root_process, process_loopback_supported};
use super::wasapi::{AudioCapture, AudioChunk, AudioSource};
use super::{AacEncoder, AudioTimeline, CHANNELS, mix_into};
use crate::CoreError;
use crate::clock::Clock;
use crate::mux::StreamParams;
use crate::replay::EncodedPacket;
use crate::settings::{AudioSettings, Track};

/// How often the audio thread reads, mixes and encodes.
pub const POLL_PERIOD: Duration = Duration::from_millis(10);
/// The tracks are encoded up to this long before now, so that late chunks
/// still find their place on the timelines.
pub const PULL_MARGIN_US: i64 = 100_000;
/// Smallest delay between two opening attempts of a failed source.
const REOPEN_INTERVAL_US: i64 = 1_000_000;
/// How often the device of the microphone is checked for a change.
const DEVICE_POLL: Duration = Duration::from_secs(2);
/// Chunks dated further than this in the future are bogus and dropped.
const MAX_AHEAD_US: i64 = 2_000_000;
/// Chunks dated further than this in the past are bogus and dropped.
const MAX_BEHIND_US: i64 = 10_000_000;
/// Distinct warnings kept for the status (a flapping source repeats them).
const MAX_WARNINGS: usize = 32;
/// Executables of the Discord applications, for [`Track::Voice`].
pub const DISCORD_EXES: &[&str] = &["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe"];

/// An open audio source, read by polling.
pub trait AudioInput: Send {
    /// Everything captured since the previous call, without waiting (see
    /// [`AudioCapture::read`]). Any error means the source is dead.
    fn read(&mut self, clock: &Clock) -> Result<Vec<AudioChunk>, CoreError>;
}

impl AudioInput for AudioCapture {
    fn read(&mut self, clock: &Clock) -> Result<Vec<AudioChunk>, CoreError> {
        AudioCapture::read(self, clock)
    }
}

/// Where the recorder gets its audio sources from: WASAPI
/// ([`WasapiBackend`]), or simulated sources in tests.
pub trait AudioBackend: Send + Sync {
    /// Opens a source. May block for seconds: only called on the opener
    /// thread, which is not single-threaded COM.
    fn open(&self, source: AudioSource) -> Result<Box<dyn AudioInput>, CoreError>;
    /// The microphone [`AudioSource::Microphone`] is taken from now: the
    /// chosen one if it is plugged in, else the default one. Cheap.
    fn microphone(&self) -> Endpoint;
    /// Whether this Windows can capture the audio of a process tree.
    fn loopback_supported(&self) -> bool {
        process_loopback_supported()
    }
    /// The root Discord process, if Discord runs.
    fn voice_process(&self) -> Option<u32> {
        find_root_process(DISCORD_EXES)
    }
}

/// The real sources: WASAPI loopbacks and a microphone.
#[derive(Debug, Clone, Default)]
pub struct WasapiBackend {
    /// The microphone chosen; `None`: the default one of Windows.
    pub input: Option<AudioDevice>,
}

impl AudioBackend for WasapiBackend {
    fn open(&self, source: AudioSource) -> Result<Box<dyn AudioInput>, CoreError> {
        Ok(Box::new(AudioCapture::open_on(
            source,
            self.input.as_ref(),
        )?))
    }

    fn microphone(&self) -> Endpoint {
        devices::endpoint(AudioFlow::Input, self.input.as_ref())
    }
}

/// What the system offers when the recording starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Environment {
    pub loopback_supported: bool,
    /// Our own process, left out of the mix.
    pub own_pid: u32,
    pub game_pid: Option<u32>,
    /// Root Discord process.
    pub voice_pid: Option<u32>,
    /// Whether there is a microphone, or one is chosen: it is recorded once
    /// it is plugged in.
    pub microphone: bool,
}

/// A track that will be recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlannedTrack {
    pub track: Track,
    /// Its stream: `StreamKind::Audio(index)`, 1 for the first audio track.
    pub index: u8,
    /// Indices in [`AudioPlan::sources`] summed into the track.
    pub sources: Vec<usize>,
}

/// The tracks to record and the sources they need, each captured once.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct AudioPlan {
    pub sources: Vec<AudioSource>,
    pub tracks: Vec<PlannedTrack>,
    /// Why wanted tracks are missing.
    pub warnings: Vec<String>,
}

impl AudioPlan {
    fn source_index(&mut self, source: AudioSource) -> usize {
        match self.sources.iter().position(|&s| s == source) {
            Some(i) => i,
            None => {
                self.sources.push(source);
                self.sources.len() - 1
            }
        }
    }
}

/// Decides which of the `wanted` tracks can be recorded, in MP4 order, and
/// which sources they need. A track without its source is left out with a
/// warning; before Windows 10 2004 there is no audio at all.
pub(crate) fn plan_tracks(wanted: &[Track], env: &Environment) -> AudioPlan {
    let mut plan = AudioPlan::default();
    if wanted.is_empty() {
        return plan;
    }
    if !env.loopback_supported {
        plan.warnings.push(
            "audio disabled: per-process audio capture needs Windows 10 2004 (build 19041) or later"
                .into(),
        );
        return plan;
    }
    let mut wanted = wanted.to_vec();
    wanted.sort();
    wanted.dedup();
    let microphone = env.microphone.then_some(AudioSource::Microphone);
    let voice = env.voice_pid.map(AudioSource::ProcessTree);
    for track in wanted {
        let needed: Result<Vec<AudioSource>, &str> = match track {
            Track::Mix => Ok([
                Some(AudioSource::AllExceptProcessTree(env.own_pid)),
                microphone,
            ]
            .into_iter()
            .flatten()
            .collect()),
            Track::Game => env
                .game_pid
                .map(|pid| vec![AudioSource::ProcessTree(pid)])
                .ok_or("no game process"),
            Track::Voice => voice.map(|v| vec![v]).ok_or("Discord is not running"),
            Track::Mic => microphone.map(|m| vec![m]).ok_or("no microphone"),
            Track::GameVoiceMic => env
                .game_pid
                .map(|pid| {
                    [Some(AudioSource::ProcessTree(pid)), voice, microphone]
                        .into_iter()
                        .flatten()
                        .collect()
                })
                .ok_or("no game process"),
        };
        let needed = match needed {
            Ok(needed) => needed,
            Err(why) => {
                plan.warnings
                    .push(format!("track {} not recorded: {why}", track.title()));
                continue;
            }
        };
        let mut sources = Vec::new();
        for source in needed {
            let i = plan.source_index(source);
            if !sources.contains(&i) {
                sources.push(i);
            }
        }
        let index = u8::try_from(plan.tracks.len() + 1).expect("at most five tracks");
        plan.tracks.push(PlannedTrack {
            track,
            index,
            sources,
        });
    }
    plan
}

/// The plan for `audio` with what `backend` offers now. Without `mic`, no
/// track captures the microphone; without `voice`, no track captures Discord
/// on its own (it stays in the mix, which is everything heard).
pub(crate) fn plan_for(
    audio: &AudioSettings,
    game_pid: Option<u32>,
    backend: &dyn AudioBackend,
) -> AudioPlan {
    let wanted: Vec<Track> = audio
        .tracks
        .iter()
        .copied()
        .filter(|&t| (audio.mic || t != Track::Mic) && (audio.voice || t != Track::Voice))
        .collect();
    if wanted.is_empty() {
        return AudioPlan::default();
    }
    let environment = Environment {
        loopback_supported: backend.loopback_supported(),
        own_pid: std::process::id(),
        game_pid,
        voice_pid: if audio.voice {
            backend.voice_process()
        } else {
            None
        },
        microphone: audio.mic && {
            let microphone = backend.microphone();
            microphone.id.is_some() || microphone.missing.is_some()
        },
    };
    plan_tracks(&wanted, &environment)
}

/// Whether a chunk captured at `at_us` can be placed on a timeline at
/// `now_us`. A bogus capture time would open a huge silent gap.
fn plausible_capture_time(at_us: i64, now_us: i64) -> bool {
    (now_us - MAX_BEHIND_US..=now_us + MAX_AHEAD_US).contains(&at_us)
}

/// The samples of one track: the sum of its sources (all pulled to the
/// same instant, so of the same length).
fn mix_sources(pulled: &[Vec<f32>], sources: &[usize]) -> Vec<f32> {
    match sources {
        [only] => pulled[*only].clone(),
        _ => {
            let len = sources.first().map_or(0, |&s| pulled[s].len());
            let mut out = vec![0.0; len];
            for &s in sources {
                mix_into(&mut out, &pulled[s]);
            }
            out
        }
    }
}

/// Where the audio thread delivers its work: the recorder.
pub(crate) trait AudioSink: Send + 'static {
    /// The audio streams, registered once before any packet.
    fn publish_streams(&self, streams: Vec<StreamParams>);
    /// Encoded packets, for the replay buffer.
    fn push(&self, packets: Vec<EncodedPacket>);
    /// A problem worth showing to the user.
    fn warn(&self, message: String);
    /// The microphone chosen, while it is not plugged in; each time that
    /// changes.
    fn missing_microphone(&self, missing: Option<MissingDevice>);
    /// Whether the audio thread should end.
    fn stopping(&self) -> bool;
}

/// A source to open, for the opener thread.
struct OpenRequest {
    slot: usize,
    source: AudioSource,
}

/// An opened source (or why it could not be), from the opener thread.
struct Opened {
    slot: usize,
    result: Result<Box<dyn AudioInput>, CoreError>,
}

/// What the opener thread tells the audio one.
enum Answer {
    Opened(Opened),
    /// The microphone chosen is no longer plugged in, or is back.
    Missing(Option<MissingDevice>),
}

/// One source on its timeline.
struct Slot {
    source: AudioSource,
    /// `None` while not open yet, or dead: silence.
    input: Option<Box<dyn AudioInput>>,
    timeline: AudioTimeline,
    /// An opening request is in flight.
    opening: bool,
    /// When it was last asked to open, or found dead (µs).
    last_attempt_us: Option<i64>,
}

/// One track and its encoder.
struct TrackOut {
    planned: PlannedTrack,
    encoder: AacEncoder,
    /// dts of the last packet handed out: a rebuilt encoder must not go back.
    last_dts: Option<i64>,
}

/// The audio thread's state.
pub(crate) struct Worker<S: AudioSink> {
    clock: Clock,
    slots: Vec<Slot>,
    tracks: Vec<TrackOut>,
    /// Time the timelines are pulled up to.
    pulled_us: i64,
    requests: Sender<OpenRequest>,
    opened: Receiver<Answer>,
    sink: S,
    warnings: Vec<String>,
}

impl<S: AudioSink> Worker<S> {
    /// Encoders and timelines for `plan`, all starting at `start_us`.
    fn new(
        plan: &AudioPlan,
        clock: Clock,
        start_us: i64,
        sink: S,
        requests: Sender<OpenRequest>,
        opened: Receiver<Answer>,
    ) -> Result<Self, CoreError> {
        let tracks = plan
            .tracks
            .iter()
            .map(|planned| {
                let encoder =
                    AacEncoder::new(planned.index, planned.track.bitrate_bps(), start_us)?;
                Ok(TrackOut {
                    planned: planned.clone(),
                    encoder,
                    last_dts: None,
                })
            })
            .collect::<Result<Vec<_>, CoreError>>()?;
        let slots = plan
            .sources
            .iter()
            .map(|&source| Slot {
                source,
                input: None,
                timeline: AudioTimeline::new(start_us),
                opening: false,
                last_attempt_us: None,
            })
            .collect();
        Ok(Worker {
            clock,
            slots,
            tracks,
            pulled_us: start_us,
            requests,
            opened,
            sink,
            warnings: Vec::new(),
        })
    }

    /// Stream parameters of the tracks, in order; only the mix is default.
    fn stream_params(&self) -> Vec<StreamParams> {
        self.tracks
            .iter()
            .map(|t| {
                let track = t.planned.track;
                t.encoder.stream_params(track.title(), track == Track::Mix)
            })
            .collect()
    }

    /// Until asked to stop: one [`step`](Self::step) every [`POLL_PERIOD`].
    fn run(mut self) {
        while !self.sink.stopping() {
            let now_us = self.clock.now_us();
            self.step(now_us);
            std::thread::sleep(POLL_PERIOD);
        }
        // The buffer goes with the recorder: the last packets are not
        // needed, but a drained encoder closes quietly.
        for track in &mut self.tracks {
            let _ = track.encoder.flush();
        }
    }

    /// One round at `now_us`: takes the newly opened sources, asks for the
    /// missing ones, reads, then encodes up to `now_us − PULL_MARGIN_US`.
    fn step(&mut self, now_us: i64) {
        if now_us - self.pulled_us > MAX_GAP_US {
            self.skip_to(now_us - PULL_MARGIN_US);
        }
        self.receive_opened();
        self.request_missing(now_us);
        self.read_sources(now_us);
        self.encode_until(now_us - PULL_MARGIN_US);
    }

    /// Goes on from `at_us`, without the time since the last round: the PC
    /// was asleep. Hours of silence would be laid out in memory, then
    /// encoded.
    fn skip_to(&mut self, at_us: i64) {
        tracing::info!("no audio for {} s", (at_us - self.pulled_us) / 1_000_000);
        self.pulled_us = at_us;
        for slot in &mut self.slots {
            slot.timeline = AudioTimeline::new(at_us);
        }
        let mut problems = Vec::new();
        for track in &mut self.tracks {
            rebuild_and_push(track, &[], at_us, &mut problems);
        }
        for message in problems {
            self.warn(message);
        }
    }

    fn receive_opened(&mut self) {
        loop {
            match self.opened.try_recv() {
                Ok(Answer::Missing(missing)) => self.sink.missing_microphone(missing),
                Ok(Answer::Opened(Opened { slot, result })) => {
                    let label = source_label(self.slots[slot].source);
                    self.slots[slot].opening = false;
                    match result {
                        Ok(input) => {
                            tracing::info!("audio source {label} open");
                            self.slots[slot].input = Some(input);
                        }
                        Err(e) => self.warn(format!("{label}: cannot open: {e}")),
                    }
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return,
            }
        }
    }

    /// Asks the opener for every source that is not open, at most once per
    /// [`REOPEN_INTERVAL_US`] each.
    fn request_missing(&mut self, now_us: i64) {
        for (i, slot) in self.slots.iter_mut().enumerate() {
            let due = slot
                .last_attempt_us
                .is_none_or(|t| now_us - t >= REOPEN_INTERVAL_US);
            if slot.input.is_none() && !slot.opening && due {
                slot.last_attempt_us = Some(now_us);
                // The opener only goes away with this worker.
                if self
                    .requests
                    .send(OpenRequest {
                        slot: i,
                        source: slot.source,
                    })
                    .is_ok()
                {
                    slot.opening = true;
                }
            }
        }
    }

    fn read_sources(&mut self, now_us: i64) {
        let mut failures = Vec::new();
        for slot in &mut self.slots {
            let Some(input) = slot.input.as_mut() else {
                continue;
            };
            match input.read(&self.clock) {
                Ok(chunks) => {
                    for chunk in chunks {
                        if !plausible_capture_time(chunk.at_us, now_us) {
                            tracing::debug!(
                                "audio chunk of {} dated {} µs at {now_us} µs: dropped",
                                source_label(slot.source),
                                chunk.at_us
                            );
                            continue;
                        }
                        let whole = chunk.samples.len() / CHANNELS * CHANNELS;
                        slot.timeline.push(&chunk.samples[..whole], chunk.at_us);
                    }
                }
                Err(e) => {
                    // Dead: silence until it is open again.
                    slot.input = None;
                    slot.last_attempt_us = Some(now_us);
                    failures.push(format!(
                        "{}: {e} (silence until it can be reopened)",
                        source_label(slot.source)
                    ));
                }
            }
        }
        for message in failures {
            self.warn(message);
        }
    }

    /// Pulls every timeline to `until_us`, mixes and encodes every track.
    fn encode_until(&mut self, until_us: i64) {
        if until_us <= self.pulled_us || self.slots.is_empty() {
            return;
        }
        let from_us = self.pulled_us;
        self.pulled_us = until_us;
        let pulled: Vec<Vec<f32>> = self
            .slots
            .iter_mut()
            .map(|s| s.timeline.pull_until(until_us))
            .collect();
        if pulled[0].is_empty() {
            return;
        }
        let mut packets = Vec::new();
        let mut problems = Vec::new();
        for track in &mut self.tracks {
            let samples = mix_sources(&pulled, &track.planned.sources);
            let encoded = match track.encoder.push(&samples) {
                Ok(encoded) => encoded,
                Err(e) => {
                    problems.push(format!(
                        "track {}: AAC encoder restarted after: {e}",
                        track.planned.track.title()
                    ));
                    rebuild_and_push(track, &samples, from_us, &mut problems)
                }
            };
            for packet in encoded {
                if track.last_dts.is_some_and(|last| packet.dts <= last) {
                    continue;
                }
                track.last_dts = Some(packet.dts);
                packets.push(packet);
            }
        }
        for message in problems {
            self.warn(message);
        }
        if !packets.is_empty() {
            self.sink.push(packets);
        }
    }

    /// Logs a problem and reports it once; repeats are only logged at debug
    /// level (a flapping source repeats them every second).
    fn warn(&mut self, message: String) {
        if self.warnings.len() < MAX_WARNINGS && !self.warnings.contains(&message) {
            tracing::warn!("{message}");
            self.warnings.push(message.clone());
            self.sink.warn(message);
        } else {
            tracing::debug!("{message}");
        }
    }
}

/// Replaces the encoder of `track` by a new one whose first sample is at
/// `start_us` (same settings, so same stream parameters), and encodes
/// `samples` with it.
fn rebuild_and_push(
    track: &mut TrackOut,
    samples: &[f32],
    start_us: i64,
    problems: &mut Vec<String>,
) -> Vec<EncodedPacket> {
    let planned = &track.planned;
    match AacEncoder::new(planned.index, planned.track.bitrate_bps(), start_us) {
        Ok(encoder) => {
            track.encoder = encoder;
            track.encoder.push(samples).unwrap_or_else(|e| {
                problems.push(format!("track {}: {e}", planned.track.title()));
                Vec::new()
            })
        }
        Err(e) => {
            problems.push(format!("track {}: {e}", planned.track.title()));
            Vec::new()
        }
    }
}

/// A round this late (5 s) is not caught up: the PC was asleep.
const MAX_GAP_US: i64 = 5_000_000;

/// How a source is named in warnings.
fn source_label(source: AudioSource) -> String {
    match source {
        AudioSource::AllExceptProcessTree(_) => "system sound".into(),
        AudioSource::ProcessTree(pid) => format!("audio of process {pid}"),
        AudioSource::Microphone => "microphone".into(),
    }
}

/// How long the opener waits for a request at `now`: until the next
/// microphone poll, or `None` (block until a request comes) when there is no
/// microphone to poll.
fn request_wait(has_microphone: bool, next_poll: Instant, now: Instant) -> Option<Duration> {
    has_microphone.then(|| next_poll.saturating_duration_since(now))
}

/// Opens the sources the worker asks for, and reopens the microphone when
/// its device changes (checked every `poll`): another default one, the
/// chosen one unplugged or back. Ends when the worker is gone.
fn opener_loop(
    backend: Arc<dyn AudioBackend>,
    requests: Receiver<OpenRequest>,
    opened: Sender<Answer>,
    microphone_slot: Option<usize>,
    poll: Duration,
) {
    crate::init_com();
    let mut microphone = Endpoint::default();
    let mut next_poll = Instant::now() + poll;
    loop {
        let received = match request_wait(microphone_slot.is_some(), next_poll, Instant::now()) {
            Some(timeout) => requests.recv_timeout(timeout),
            None => requests.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match received {
            Ok(OpenRequest { slot, source }) => {
                if source == AudioSource::Microphone {
                    let now = backend.microphone();
                    if now.missing != microphone.missing
                        && opened.send(Answer::Missing(now.missing.clone())).is_err()
                    {
                        return;
                    }
                    microphone = now;
                }
                let result = backend.open(source);
                if opened
                    .send(Answer::Opened(Opened { slot, result }))
                    .is_err()
                {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // Checked after every request too: a source failing every second
        // must not keep the poll from ever running.
        let Some(slot) = microphone_slot else {
            continue;
        };
        if Instant::now() < next_poll {
            continue;
        }
        next_poll = Instant::now() + poll;
        let now = backend.microphone();
        if now.missing != microphone.missing
            && opened.send(Answer::Missing(now.missing.clone())).is_err()
        {
            return;
        }
        let reopen = now.id.is_some() && now.id != microphone.id;
        microphone = now;
        if reopen {
            tracing::info!("the microphone changed: reopening it");
            let result = backend.open(AudioSource::Microphone);
            if opened
                .send(Answer::Opened(Opened { slot, result }))
                .is_err()
            {
                return;
            }
        }
    }
}

/// The running audio side of a recorder.
pub(crate) struct AudioThread {
    pub thread: JoinHandle<()>,
    /// Titles of the recorded tracks, in order.
    pub titles: Vec<String>,
}

/// Starts recording the tracks of `plan`: registers their streams with
/// `sink`, then starts the audio and opener threads. `Ok(None)` when the plan
/// has no track.
pub(crate) fn spawn<S: AudioSink>(
    plan: &AudioPlan,
    clock: Clock,
    backend: Arc<dyn AudioBackend>,
    sink: S,
) -> Result<Option<AudioThread>, CoreError> {
    if plan.tracks.is_empty() {
        return Ok(None);
    }
    let start_us = clock.now_us();
    let (request_tx, request_rx) = mpsc::channel();
    let (opened_tx, opened_rx) = mpsc::channel();
    let worker = Worker::new(plan, clock, start_us, sink, request_tx, opened_rx)?;
    worker.sink.publish_streams(worker.stream_params());

    let microphone_slot = plan
        .sources
        .iter()
        .position(|&s| s == AudioSource::Microphone);
    // Not joined: it ends by itself once the worker is gone, at the latest
    // when a pending activation times out.
    std::thread::Builder::new()
        .name("clipper-audio-open".into())
        .spawn(move || opener_loop(backend, request_rx, opened_tx, microphone_slot, DEVICE_POLL))?;
    let thread = std::thread::Builder::new()
        .name("clipper-audio".into())
        .spawn(move || worker.run())?;
    Ok(Some(AudioThread {
        thread,
        titles: plan
            .tracks
            .iter()
            .map(|t| t.track.title().to_owned())
            .collect(),
    }))
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use super::*;
    use crate::replay::StreamKind;

    const ME: u32 = 1000;
    const GAME: u32 = 2000;
    const DISCORD: u32 = 3000;

    fn env() -> Environment {
        Environment {
            loopback_supported: true,
            own_pid: ME,
            game_pid: Some(GAME),
            voice_pid: Some(DISCORD),
            microphone: true,
        }
    }

    fn titles(plan: &AudioPlan) -> Vec<&'static str> {
        plan.tracks.iter().map(|t| t.track.title()).collect()
    }

    fn indices(plan: &AudioPlan) -> Vec<u8> {
        plan.tracks.iter().map(|t| t.index).collect()
    }

    /// The sources of track `i`.
    fn sources_of(plan: &AudioPlan, i: usize) -> Vec<AudioSource> {
        plan.tracks[i]
            .sources
            .iter()
            .map(|&s| plan.sources[s])
            .collect()
    }

    #[test]
    fn every_track_with_every_source() {
        let plan = plan_tracks(&Track::ALL, &env());
        assert_eq!(
            titles(&plan),
            ["Mix", "Game", "Voice", "Mic", "Game + Voice + Mic"]
        );
        assert_eq!(indices(&plan), [1, 2, 3, 4, 5]);
        assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
        use AudioSource::*;
        // Each source captured once.
        assert_eq!(
            plan.sources,
            [
                AllExceptProcessTree(ME),
                Microphone,
                ProcessTree(GAME),
                ProcessTree(DISCORD)
            ]
        );
        assert_eq!(sources_of(&plan, 0), [AllExceptProcessTree(ME), Microphone]);
        assert_eq!(sources_of(&plan, 1), [ProcessTree(GAME)]);
        assert_eq!(sources_of(&plan, 2), [ProcessTree(DISCORD)]);
        assert_eq!(sources_of(&plan, 3), [Microphone]);
        assert_eq!(
            sources_of(&plan, 4),
            [ProcessTree(GAME), ProcessTree(DISCORD), Microphone]
        );
    }

    #[test]
    fn without_a_game_the_game_tracks_are_left_out() {
        let plan = plan_tracks(
            &Track::ALL,
            &Environment {
                game_pid: None,
                ..env()
            },
        );
        assert_eq!(titles(&plan), ["Mix", "Voice", "Mic"]);
        // The tracks after a missing one move up: indices stay contiguous.
        assert_eq!(indices(&plan), [1, 2, 3]);
        assert_eq!(plan.warnings.len(), 2, "{:?}", plan.warnings);
        assert!(plan.warnings[0].contains("Game"), "{:?}", plan.warnings);
    }

    #[test]
    fn without_discord_or_microphone_the_mixed_track_keeps_what_exists() {
        let plan = plan_tracks(
            &Track::ALL,
            &Environment {
                voice_pid: None,
                microphone: false,
                ..env()
            },
        );
        assert_eq!(titles(&plan), ["Mix", "Game", "Game + Voice + Mic"]);
        assert_eq!(indices(&plan), [1, 2, 3]);
        assert_eq!(plan.warnings.len(), 2, "{:?}", plan.warnings);
        use AudioSource::*;
        assert_eq!(sources_of(&plan, 0), [AllExceptProcessTree(ME)]);
        assert_eq!(sources_of(&plan, 2), [ProcessTree(GAME)]);
    }

    #[test]
    fn an_old_windows_records_no_audio() {
        let plan = plan_tracks(
            &Track::ALL,
            &Environment {
                loopback_supported: false,
                ..env()
            },
        );
        assert!(plan.tracks.is_empty());
        assert!(plan.sources.is_empty());
        assert_eq!(plan.warnings.len(), 1, "{:?}", plan.warnings);
        assert!(plan.warnings[0].contains("19041"), "{:?}", plan.warnings);
    }

    #[test]
    fn wanted_tracks_come_out_in_mp4_order_once() {
        let wanted = [Track::Mic, Track::Mix, Track::Mic, Track::Game];
        let plan = plan_tracks(&wanted, &env());
        assert_eq!(titles(&plan), ["Mix", "Game", "Mic"]);
        assert_eq!(indices(&plan), [1, 2, 3]);
        assert!(plan_tracks(&[], &env()).warnings.is_empty());
        assert!(plan_tracks(&[], &env()).tracks.is_empty());
    }

    #[test]
    fn the_game_and_discord_as_one_process_are_captured_once() {
        let plan = plan_tracks(
            &[Track::GameVoiceMic],
            &Environment {
                voice_pid: Some(GAME),
                ..env()
            },
        );
        use AudioSource::*;
        assert_eq!(sources_of(&plan, 0), [ProcessTree(GAME), Microphone]);
    }

    /// Every source available: Discord runs, there is a microphone.
    struct EverySource;

    impl AudioBackend for EverySource {
        fn open(&self, _source: AudioSource) -> Result<Box<dyn AudioInput>, CoreError> {
            Ok(Box::new(Scripted(VecDeque::new())))
        }
        fn microphone(&self) -> Endpoint {
            Endpoint {
                id: Some("headset".into()),
                missing: None,
            }
        }
        fn loopback_supported(&self) -> bool {
            true
        }
        fn voice_process(&self) -> Option<u32> {
            Some(DISCORD)
        }
    }

    #[test]
    fn without_the_microphone_no_track_captures_it() {
        let audio = AudioSettings {
            mic: false,
            ..AudioSettings::default()
        };
        let plan = plan_for(&audio, Some(GAME), &EverySource);
        assert_eq!(
            titles(&plan),
            ["Mix", "Game", "Voice", "Game + Voice + Mic"]
        );
        assert!(!plan.sources.contains(&AudioSource::Microphone));
        assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
    }

    #[test]
    fn without_voice_discord_stays_only_in_the_mix() {
        let audio = AudioSettings {
            voice: false,
            ..AudioSettings::default()
        };
        let plan = plan_for(&audio, Some(GAME), &EverySource);
        assert_eq!(titles(&plan), ["Mix", "Game", "Mic", "Game + Voice + Mic"]);
        use AudioSource::*;
        assert!(!plan.sources.contains(&ProcessTree(DISCORD)));
        assert_eq!(sources_of(&plan, 3), [ProcessTree(GAME), Microphone]);
        // The mix is everything heard: unchanged.
        assert_eq!(
            sources_of(&plan, 0),
            [AllExceptProcessTree(std::process::id()), Microphone]
        );
        assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
    }

    #[test]
    fn capture_times_far_from_now_are_rejected() {
        let now = 60_000_000;
        assert!(plausible_capture_time(now - 36_000, now));
        assert!(plausible_capture_time(now + 2_000_000, now));
        assert!(plausible_capture_time(now - 10_000_000, now));
        assert!(!plausible_capture_time(now + 2_000_001, now));
        assert!(!plausible_capture_time(now - 10_000_001, now));
        assert!(!plausible_capture_time(i64::MAX / 2, now));
    }

    #[test]
    fn tracks_sum_their_sources() {
        let pulled = vec![vec![0.5, -0.5, 0.25, 0.0], vec![0.75, -0.75, 0.25, 0.1]];
        assert_eq!(mix_sources(&pulled, &[1]), pulled[1]);
        assert_eq!(mix_sources(&pulled, &[0, 1]), [1.0, -1.0, 0.5, 0.1]);
    }

    // --- The worker, with simulated sources and the test as the opener. ---

    #[derive(Default)]
    struct SinkState {
        packets: Vec<EncodedPacket>,
        warnings: Vec<String>,
        missing: Vec<Option<MissingDevice>>,
    }

    #[derive(Clone, Default)]
    struct FakeSink(Arc<Mutex<SinkState>>);

    impl FakeSink {
        fn state(&self) -> std::sync::MutexGuard<'_, SinkState> {
            self.0.lock().unwrap()
        }
    }

    impl AudioSink for FakeSink {
        fn publish_streams(&self, _streams: Vec<StreamParams>) {}
        fn push(&self, packets: Vec<EncodedPacket>) {
            self.state().packets.extend(packets);
        }
        fn warn(&self, message: String) {
            self.state().warnings.push(message);
        }
        fn missing_microphone(&self, missing: Option<MissingDevice>) {
            self.state().missing.push(missing);
        }
        fn stopping(&self) -> bool {
            false
        }
    }

    /// Plays back scripted reads, then returns nothing.
    struct Scripted(VecDeque<Result<Vec<AudioChunk>, CoreError>>);

    impl AudioInput for Scripted {
        fn read(&mut self, _clock: &Clock) -> Result<Vec<AudioChunk>, CoreError> {
            self.0.pop_front().unwrap_or(Ok(Vec::new()))
        }
    }

    struct Harness {
        worker: Worker<FakeSink>,
        sink: FakeSink,
        requests: Receiver<OpenRequest>,
        opened: Sender<Answer>,
    }

    impl Harness {
        /// Mix and Micro, without a game: sources 0 = system, 1 = microphone.
        fn new() -> Self {
            let plan = plan_tracks(
                &[Track::Mix, Track::Mic],
                &Environment {
                    game_pid: None,
                    ..env()
                },
            );
            let sink = FakeSink::default();
            let (request_tx, requests) = mpsc::channel();
            let (opened, opened_rx) = mpsc::channel();
            let worker = Worker::new(
                &plan,
                Clock::start(),
                0,
                sink.clone(),
                request_tx,
                opened_rx,
            )
            .unwrap();
            Harness {
                worker,
                sink,
                requests,
                opened,
            }
        }

        fn requested(&self) -> Vec<(usize, AudioSource)> {
            self.requests
                .try_iter()
                .map(|r| (r.slot, r.source))
                .collect()
        }

        fn open(&self, slot: usize, input: impl AudioInput + 'static) {
            let result = Ok(Box::new(input) as Box<dyn AudioInput>);
            self.opened
                .send(Answer::Opened(Opened { slot, result }))
                .unwrap();
        }

        /// Steps every 10 ms from `from_us` (included) to `to_us` (excluded).
        fn run(&mut self, from_us: i64, to_us: i64) {
            for now in (from_us..to_us).step_by(10_000) {
                self.worker.step(now);
            }
        }

        fn packets(&self, index: u8) -> Vec<EncodedPacket> {
            self.sink
                .state()
                .packets
                .iter()
                .filter(|p| p.stream == StreamKind::Audio(index))
                .cloned()
                .collect()
        }
    }

    /// `ms` milliseconds of a constant signal, dated `at_us`.
    fn chunk(ms: usize, at_us: i64) -> AudioChunk {
        AudioChunk {
            samples: vec![0.25; ms * 48 * CHANNELS],
            at_us,
        }
    }

    fn assert_continuous(packets: &[EncodedPacket]) {
        assert!(!packets.is_empty());
        for pair in packets.windows(2) {
            assert!(pair[1].dts > pair[0].dts, "{pair:?}");
            assert!(
                (pair[1].pts - (pair[0].pts + pair[0].duration)).abs() <= 1,
                "hole between {} and {}",
                pair[0].pts,
                pair[1].pts
            );
        }
    }

    #[test]
    fn every_source_is_opened_once_then_the_tracks_run_on_silence() {
        let mut h = Harness::new();
        h.run(0, 1_000_000);
        use AudioSource::*;
        assert_eq!(
            h.requested(),
            [(0, AllExceptProcessTree(ME)), (1, Microphone)]
        );
        // Still opening (slow activation): not asked again.
        h.run(1_000_000, 3_000_000);
        assert!(h.requested().is_empty());
        // Nothing open yet: both tracks are continuous silence up to
        // 3 s − 100 ms (minus what the encoder holds back).
        for index in [1, 2] {
            let packets = h.packets(index);
            assert_continuous(&packets);
            let end = packets.last().map(|p| p.pts + p.duration).unwrap();
            assert!((2_800_000..=2_900_000).contains(&end), "end {end}");
        }
        assert!(h.sink.state().warnings.is_empty());
    }

    #[test]
    fn a_failing_source_turns_to_silence_and_is_reopened_once_per_second() {
        let mut h = Harness::new();
        h.worker.step(0);
        assert_eq!(h.requested().len(), 2);
        let failing = || {
            Scripted(VecDeque::from([
                Ok(vec![chunk(10, -40_000)]),
                Err(CoreError::AudioDeviceLost),
            ]))
        };
        h.open(1, failing());
        h.open(0, Scripted(VecDeque::new()));
        // Read once fine, then lost at 20 ms.
        h.run(10_000, 30_000);
        let warnings = h.sink.state().warnings.clone();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("microphone"), "{warnings:?}");
        // Reopened one second after the failure, not before.
        h.run(30_000, 1_020_000);
        assert!(h.requested().is_empty());
        h.run(1_020_000, 1_030_000);
        assert_eq!(h.requested(), [(1, AudioSource::Microphone)]);
        // The reopen fails: one more warning, retried a second later.
        h.opened
            .send(Answer::Opened(Opened {
                slot: 1,
                result: Err(CoreError::Audio("no default microphone".into())),
            }))
            .unwrap();
        h.run(1_030_000, 2_020_000);
        assert!(h.requested().is_empty());
        h.run(2_020_000, 2_040_000);
        assert_eq!(h.requested(), [(1, AudioSource::Microphone)]);
        // The same failure again is not reported twice.
        h.open(1, failing());
        h.run(2_040_000, 2_100_000);
        assert_eq!(h.sink.state().warnings.len(), 2);
        // The tracks never stopped.
        for index in [1, 2] {
            assert_continuous(&h.packets(index));
        }
    }

    #[test]
    fn a_night_asleep_is_not_caught_up() {
        const HOUR: i64 = 3_600_000_000;
        let mut h = Harness::new();
        h.run(0, 1_000_000);
        let before = [h.packets(1).len(), h.packets(2).len()];
        // Eight hours of silence would take 11 GB per source.
        h.run(8 * HOUR, 8 * HOUR + 1_000_000);
        for (index, before) in [1, 2].into_iter().zip(before) {
            let packets = h.packets(index);
            let (awake, back) = packets.split_at(before);
            assert_continuous(awake);
            assert_continuous(back);
            assert!(back[0].pts >= 8 * HOUR - 1_000_000, "{}", back[0].pts);
            assert!(back.len() < 100, "{} packets", back.len());
        }
        assert!(h.sink.state().warnings.is_empty());
    }

    #[test]
    fn a_failed_encoder_is_rebuilt_without_going_back_in_time() {
        let mut h = Harness::new();
        h.run(0, 500_000);
        let before = h.packets(1).len();
        // A flushed encoder refuses further input.
        let _ = h.worker.tracks[0].encoder.flush().unwrap();
        h.run(500_000, 1_500_000);
        let packets = h.packets(1);
        assert!(packets.len() > before + 30, "{} packets", packets.len());
        assert!(packets.windows(2).all(|w| w[1].dts > w[0].dts));
        let warnings = h.sink.state().warnings.clone();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("Mix"), "{warnings:?}");
        // Same settings, same stream.
        assert_eq!(h.worker.stream_params().len(), 2);
    }

    #[test]
    fn streams_are_titled_and_only_the_mix_is_default() {
        let h = Harness::new();
        let streams = h.worker.stream_params();
        let summary: Vec<_> = streams
            .iter()
            .map(|s| (s.kind, s.title.clone().unwrap(), s.default))
            .collect();
        assert_eq!(
            summary,
            [
                (StreamKind::Audio(1), "Mix".to_owned(), true),
                (StreamKind::Audio(2), "Mic".to_owned(), false)
            ]
        );
    }

    #[test]
    fn without_a_microphone_the_opener_blocks_on_its_requests() {
        let now = Instant::now();
        let past = now - Duration::from_secs(5);
        // Nothing to poll: block until a request comes, even long after the
        // poll time (no busy loop).
        assert_eq!(request_wait(false, past, now), None);
        assert_eq!(request_wait(false, now + Duration::from_secs(2), now), None);
        // A microphone to poll: wait until the next poll.
        assert_eq!(
            request_wait(true, now + Duration::from_millis(1500), now),
            Some(Duration::from_millis(1500))
        );
        assert_eq!(request_wait(true, past, now), Some(Duration::ZERO));
    }

    #[test]
    fn a_chosen_microphone_not_plugged_in_keeps_its_track() {
        struct Unplugged;
        impl AudioBackend for Unplugged {
            fn open(&self, _source: AudioSource) -> Result<Box<dyn AudioInput>, CoreError> {
                Err(CoreError::Audio("no default microphone".into()))
            }
            fn microphone(&self) -> Endpoint {
                Endpoint {
                    id: None,
                    missing: Some(missing_headset(None)),
                }
            }
            fn loopback_supported(&self) -> bool {
                true
            }
        }
        let plan = plan_for(
            &AudioSettings {
                tracks: vec![Track::Mic],
                ..AudioSettings::default()
            },
            None,
            &Unplugged,
        );
        assert_eq!(titles(&plan), ["Mic"]);
        assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
    }

    fn missing_headset(instead: Option<&str>) -> MissingDevice {
        MissingDevice {
            name: "headset".into(),
            instead: instead.map(String::from),
        }
    }

    #[test]
    fn a_missing_microphone_is_told_to_the_recorder() {
        let mut h = Harness::new();
        for missing in [Some(missing_headset(Some("webcam"))), None] {
            h.opened.send(Answer::Missing(missing)).unwrap();
        }
        h.worker.step(0);
        assert_eq!(
            h.sink.state().missing,
            [Some(missing_headset(Some("webcam"))), None]
        );
        assert!(h.sink.state().warnings.is_empty());
    }

    /// A backend whose microphone the test changes; records what is opened.
    #[derive(Default)]
    struct SwitchingMicrophones {
        microphone: Mutex<Endpoint>,
        opened: Mutex<Vec<AudioSource>>,
    }

    impl SwitchingMicrophones {
        fn set(&self, id: Option<&str>, missing: Option<MissingDevice>) {
            *self.microphone.lock().unwrap() = Endpoint {
                id: id.map(String::from),
                missing,
            };
        }
    }

    impl AudioBackend for SwitchingMicrophones {
        fn open(&self, source: AudioSource) -> Result<Box<dyn AudioInput>, CoreError> {
            self.opened.lock().unwrap().push(source);
            Ok(Box::new(Scripted(VecDeque::new())))
        }
        fn microphone(&self) -> Endpoint {
            self.microphone.lock().unwrap().clone()
        }
    }

    /// The opener thread on a [`SwitchingMicrophones`], its microphone in
    /// slot 1 and asked for.
    struct Opener {
        backend: Arc<SwitchingMicrophones>,
        requests: Sender<OpenRequest>,
        answers: Receiver<Answer>,
        thread: JoinHandle<()>,
    }

    impl Opener {
        fn start(id: Option<&str>, missing: Option<MissingDevice>) -> Self {
            let backend = Arc::new(SwitchingMicrophones::default());
            backend.set(id, missing);
            let (requests, request_rx) = mpsc::channel();
            let (answers_tx, answers) = mpsc::channel();
            let thread = {
                let backend = Arc::clone(&backend) as Arc<dyn AudioBackend>;
                std::thread::spawn(move || {
                    opener_loop(
                        backend,
                        request_rx,
                        answers_tx,
                        Some(1),
                        Duration::from_millis(20),
                    )
                })
            };
            requests
                .send(OpenRequest {
                    slot: 1,
                    source: AudioSource::Microphone,
                })
                .unwrap();
            Opener {
                backend,
                requests,
                answers,
                thread,
            }
        }

        fn expect_opened(&self) {
            match self.answers.recv_timeout(Duration::from_secs(2)) {
                Ok(Answer::Opened(Opened { slot: 1, result })) => assert!(result.is_ok()),
                Ok(Answer::Opened(other)) => panic!("slot {} opened", other.slot),
                Ok(Answer::Missing(missing)) => panic!("missing: {missing:?}"),
                Err(e) => panic!("nothing opened: {e}"),
            }
        }

        fn expect_missing(&self, expected: Option<MissingDevice>) {
            match self.answers.recv_timeout(Duration::from_secs(2)) {
                Ok(Answer::Missing(missing)) => assert_eq!(missing, expected),
                Ok(Answer::Opened(_)) => panic!("opened, the missing microphone not told"),
                Err(e) => panic!("nothing told: {e}"),
            }
        }

        fn expect_quiet(&self) {
            assert!(
                self.answers
                    .recv_timeout(Duration::from_millis(200))
                    .is_err()
            );
        }

        /// Ends the thread, and gives what it opened.
        fn end(self) -> Vec<AudioSource> {
            drop(self.requests);
            self.thread.join().unwrap();
            self.backend.opened.lock().unwrap().clone()
        }
    }

    #[test]
    fn the_opener_reopens_the_microphone_when_the_default_one_changes() {
        let opener = Opener::start(Some("headset"), None);
        opener.expect_opened();
        // Same default microphone: nothing more.
        opener.expect_quiet();
        // Another default microphone: reopened, unasked.
        opener.backend.set(Some("webcam"), None);
        opener.expect_opened();
        // Unplugged: nothing to open (the stream itself reports the loss).
        opener.backend.set(None, None);
        opener.expect_quiet();
        // Plugged back: reopened.
        opener.backend.set(Some("headset"), None);
        opener.expect_opened();
        assert_eq!(opener.end(), [AudioSource::Microphone; 3]);
    }

    #[test]
    fn a_chosen_microphone_gives_way_to_the_default_one_until_it_is_back() {
        let opener = Opener::start(Some("headset"), None);
        opener.expect_opened();
        // Unplugged: told, and the default one opened.
        opener
            .backend
            .set(Some("webcam"), Some(missing_headset(Some("webcam"))));
        opener.expect_missing(Some(missing_headset(Some("webcam"))));
        opener.expect_opened();
        opener.expect_quiet();
        // Back: told, and opened again.
        opener.backend.set(Some("headset"), None);
        opener.expect_missing(None);
        opener.expect_opened();
        opener.expect_quiet();
        assert_eq!(opener.end(), [AudioSource::Microphone; 3]);
    }

    #[test]
    fn a_chosen_microphone_missing_from_the_start_is_told_then_opened_once_there() {
        let opener = Opener::start(None, Some(missing_headset(None)));
        opener.expect_missing(Some(missing_headset(None)));
        opener.expect_opened();
        opener.expect_quiet();
        opener.backend.set(Some("headset"), None);
        opener.expect_missing(None);
        opener.expect_opened();
        opener.end();
    }
}
