//! WASAPI audio sources: loopback of a process tree (or of everything but a
//! process tree) and the default microphone.
//!
//! Every source delivers 48 kHz stereo float samples, read by polling:
//! [`AudioCapture::read`] never blocks and returns whatever the system has
//! queued since the previous call.

use std::mem::ManuallyDrop;
use std::sync::mpsc;
use std::time::Duration;

use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR, AUDCLNT_E_DEVICE_INVALIDATED,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync,
    IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
    IMMDeviceEnumerator, MMDeviceEnumerator, PROCESS_LOOPBACK_MODE,
    PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVEFORMATEX, eCapture, eConsole,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::{
    APTTYPE_CURRENT, APTTYPE_MAINSTA, APTTYPE_STA, APTTYPEQUALIFIER_NONE, BLOB, CLSCTX_ALL,
    CoCreateInstance, CoGetApartmentType, CoTaskMemFree,
};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{HRESULT, IUnknown, Interface, Ref, implement};

use super::{CHANNELS, SAMPLE_RATE};
use crate::CoreError;
use crate::clock::Clock;

/// `WAVE_FORMAT_IEEE_FLOAT`: 32-bit float PCM.
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
/// Size of the system-side capture buffer, in 100 ns units (200 ms): what a
/// late reader can catch up on before audio is lost.
const BUFFER_100NS: i64 = 2_000_000;
/// How long the activation of a process loopback may take.
const ACTIVATION_TIMEOUT: Duration = Duration::from_secs(5);

/// What an [`AudioCapture`] records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioSource {
    /// Everything played by this process and its descendants.
    ProcessTree(u32),
    /// Everything played on the system, except by this process and its
    /// descendants.
    AllExceptProcessTree(u32),
    /// The default microphone (console role).
    Microphone,
}

/// A run of captured audio.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioChunk {
    /// 48 kHz stereo samples, interleaved (L R).
    pub samples: Vec<f32>,
    /// When the first frame was captured, in microseconds on the recorder's
    /// clock.
    pub at_us: i64,
}

/// An open, running audio source.
///
/// Created and used on threads of the COM multithreaded apartment (any
/// thread that did not initialize COM as single-threaded): it may be created
/// on one such thread and moved to another.
pub struct AudioCapture {
    client: IAudioClient,
    capture: IAudioCaptureClient,
}

// SAFETY: the WASAPI objects are created in the multithreaded apartment
// (`init_com` keeps it alive and `open` runs on a thread that belongs to
// it), where interface pointers are valid on every thread; the struct is
// used by one thread at a time (`read` takes `&mut self`).
unsafe impl Send for AudioCapture {}

impl AudioCapture {
    /// Opens `source` and starts capturing.
    ///
    /// The process loopbacks need Windows 10 2004
    /// ([`process_loopback_supported`](super::process::process_loopback_supported)).
    /// A process that plays nothing, or does not exist, still gives a source:
    /// it delivers silence, or nothing at all, depending on the Windows build.
    ///
    /// Refused on a thread of a single-threaded apartment (a UI thread):
    /// the interface pointers would belong to that thread alone, and the
    /// capture is read from another one.
    pub fn open(source: AudioSource) -> Result<Self, CoreError> {
        // Before any COM call, `init_com` included.
        if on_sta_thread() {
            return Err(CoreError::Audio(
                "audio capture cannot be opened on an STA thread".into(),
            ));
        }
        crate::init_com();
        let (client, loopback) = match source {
            AudioSource::ProcessTree(pid) => (
                activate_process_loopback(pid, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE)?,
                true,
            ),
            AudioSource::AllExceptProcessTree(pid) => (
                activate_process_loopback(pid, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE)?,
                true,
            ),
            AudioSource::Microphone => (activate_microphone()?, false),
        };

        let block_align = (CHANNELS * size_of::<f32>()) as u16;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
            nChannels: CHANNELS as u16,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * u32::from(block_align),
            nBlockAlign: block_align,
            wBitsPerSample: (8 * size_of::<f32>()) as u16,
            cbSize: 0,
        };
        let mut flags =
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if loopback {
            flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
        }
        // SAFETY: `format` is a valid WAVEFORMATEX that outlives the call;
        // the client is a live IAudioClient, initialized once.
        unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                BUFFER_100NS,
                0,
                &format,
                None,
            )
        }
        .map_err(|e| audio_error("cannot initialize the audio stream", &e))?;
        // SAFETY: the client is initialized.
        let capture: IAudioCaptureClient = unsafe { client.GetService() }
            .map_err(|e| audio_error("cannot get the audio capture service", &e))?;
        // SAFETY: the client is initialized and not started yet.
        unsafe { client.Start() }.map_err(|e| audio_error("cannot start the audio stream", &e))?;
        Ok(AudioCapture { client, capture })
    }

    /// Everything captured since the previous call, oldest first, without
    /// waiting. Empty when nothing is queued. While its processes play
    /// nothing, a process loopback delivers either silence (Windows 11 build
    /// 26300) or no packet at all (as documented for earlier builds): callers
    /// must fill the holes themselves.
    ///
    /// `at_us` is the capture time WASAPI reports for each packet; when it
    /// reports none, the packet is dated backwards from the time of the call
    /// (or from the start of the packet that follows it).
    ///
    /// [`CoreError::AudioDeviceLost`] when the device was removed or its
    /// format changed: the source must be opened again.
    pub fn read(&mut self, clock: &Clock) -> Result<Vec<AudioChunk>, CoreError> {
        let mut chunks = Vec::new();
        // Chunks (by index) whose timestamp WASAPI could not provide.
        let mut undated = Vec::new();
        loop {
            // SAFETY: the capture client is live.
            let pending = unsafe { self.capture.GetNextPacketSize() }
                .map_err(|e| audio_error("cannot query the captured audio", &e))?;
            if pending == 0 {
                break;
            }
            let mut data = std::ptr::null_mut();
            let mut frames = 0;
            let mut flags = 0;
            let mut qpc_100ns = 0;
            // SAFETY: the out pointers are valid for the call.
            unsafe {
                self.capture.GetBuffer(
                    &mut data,
                    &mut frames,
                    &mut flags,
                    None,
                    Some(&mut qpc_100ns),
                )
            }
            .map_err(|e| audio_error("cannot read the captured audio", &e))?;
            let mut samples = vec![0.0f32; frames as usize * CHANNELS];
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 && !data.is_null() {
                // SAFETY: GetBuffer succeeded, so `data` points to `frames`
                // frames in the stream format (stereo f32) until
                // ReleaseBuffer; the copy is bytewise, so the alignment of
                // `data` does not matter, and the buffers do not overlap.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        data.cast_const(),
                        samples.as_mut_ptr().cast::<u8>(),
                        samples.len() * size_of::<f32>(),
                    );
                }
            }
            // SAFETY: releases the packet obtained above, entirely.
            unsafe { self.capture.ReleaseBuffer(frames) }
                .map_err(|e| audio_error("cannot release the captured audio", &e))?;
            if frames == 0 {
                // Nothing after all: never spin on an empty packet.
                break;
            }
            if flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 != 0 || qpc_100ns == 0 {
                undated.push(chunks.len());
            }
            chunks.push(AudioChunk {
                samples,
                at_us: clock.qpc_100ns_to_us(qpc_100ns),
            });
        }
        date_from_the_end(&mut chunks, &undated, clock.now_us());
        Ok(chunks)
    }
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        // SAFETY: the client is live; stopping a stopped or lost stream only
        // returns an error.
        let _ = unsafe { self.client.Stop() };
    }
}

/// Dates the chunks WASAPI gave no capture time for (`undated`, ascending
/// indices): each ends where the next chunk starts, the last one at
/// `now_us`.
fn date_from_the_end(chunks: &mut [AudioChunk], undated: &[usize], now_us: i64) {
    for &i in undated.iter().rev() {
        let end_us = chunks.get(i + 1).map_or(now_us, |next| next.at_us);
        chunks[i].at_us = end_us - duration_us(&chunks[i]);
    }
}

/// Duration of a chunk, in microseconds.
fn duration_us(chunk: &AudioChunk) -> i64 {
    (chunk.samples.len() / CHANNELS) as i64 * 1_000_000 / i64::from(SAMPLE_RATE)
}

/// Whether the current thread is in a single-threaded apartment. A thread
/// that did not initialize COM is not (`CoGetApartmentType` fails, or
/// reports the multithreaded apartment another thread keeps alive).
fn on_sta_thread() -> bool {
    let mut apartment = APTTYPE_CURRENT;
    let mut qualifier = APTTYPEQUALIFIER_NONE;
    // SAFETY: both out pointers are valid for the call.
    unsafe { CoGetApartmentType(&mut apartment, &mut qualifier) }.is_ok()
        && (apartment == APTTYPE_STA || apartment == APTTYPE_MAINSTA)
}

fn audio_error(what: &str, e: &windows::core::Error) -> CoreError {
    if e.code() == AUDCLNT_E_DEVICE_INVALIDATED {
        CoreError::AudioDeviceLost
    } else {
        CoreError::Audio(format!("{what}: {e}"))
    }
}

/// Endpoint ID of the default microphone (console role), or `None` when
/// there is none. Cheap: used to notice that the user picked another default
/// microphone, which WASAPI does not report as an error on the open stream.
pub fn default_microphone_id() -> Option<String> {
    crate::init_com();
    // SAFETY: COM is initialized (`init_com`, or the caller's own apartment:
    // the objects are created and released on this thread). `GetId` returns
    // a COM-allocated string, read once then freed with `CoTaskMemFree`.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .ok()?;
        let id = device.GetId().ok()?;
        let text = id.to_string().ok();
        CoTaskMemFree(Some(id.0.cast_const().cast()));
        text
    }
}

/// The default microphone, not initialized.
fn activate_microphone() -> Result<IAudioClient, CoreError> {
    // SAFETY: COM is initialized (`init_com`); plain COM calls on live
    // objects.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| audio_error("cannot list the audio devices", &e))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .map_err(|e| audio_error("no default microphone", &e))?;
        device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| audio_error("cannot open the default microphone", &e))
    }
}

/// Signals the end of an asynchronous activation. `#[implement]` makes the
/// object agile (`IAgileObject`), as `ActivateAudioInterfaceAsync` requires.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct ActivationDone(mpsc::SyncSender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationDone_Impl {
    fn ActivateCompleted(
        &self,
        _operation: Ref<IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        // The receiver is gone if the activation timed out.
        let _ = self.0.try_send(());
        Ok(())
    }
}

/// The loopback of a process tree (or of everything else), not initialized.
fn activate_process_loopback(
    pid: u32,
    mode: PROCESS_LOOPBACK_MODE,
) -> Result<IAudioClient, CoreError> {
    let params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: mode,
            },
        },
    };
    // A VT_BLOB that borrows `params`. It must never be dropped: PROPVARIANT
    // clears itself on drop, which would free `params` (a stack variable) as
    // if the COM allocator owned it and corrupt the heap.
    let variant = ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                        pBlobData: (&raw const params).cast_mut().cast(),
                    },
                },
            }),
        },
    });
    let (done, completed) = mpsc::sync_channel(1);
    let handler: IActivateAudioInterfaceCompletionHandler = ActivationDone(done).into();
    // SAFETY: `variant` and the `params` it points to are valid for the call,
    // which copies them before it returns; the handler is a live agile COM
    // object.
    let operation = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*variant),
            &handler,
        )
    }
    .map_err(|e| audio_error("cannot activate the process loopback", &e))?;
    if completed.recv_timeout(ACTIVATION_TIMEOUT).is_err() {
        return Err(CoreError::Audio(format!(
            "the process loopback of process {pid} did not activate within {} s",
            ACTIVATION_TIMEOUT.as_secs()
        )));
    }
    let mut status = HRESULT(0);
    let mut activated: Option<IUnknown> = None;
    // SAFETY: the operation has completed; the out pointers are valid for
    // the call.
    unsafe { operation.GetActivateResult(&mut status, &mut activated) }
        .and_then(|()| status.ok())
        .map_err(|e| audio_error("cannot activate the process loopback", &e))?;
    activated
        .ok_or_else(|| CoreError::Audio("the process loopback gave no audio client".into()))?
        .cast()
        .map_err(|e| audio_error("the process loopback gave no audio client", &e))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chunk of `frames` frames dated `at_us`.
    fn chunk(frames: usize, at_us: i64) -> AudioChunk {
        AudioChunk {
            samples: vec![0.0; frames * CHANNELS],
            at_us,
        }
    }

    fn dates(chunks: &[AudioChunk]) -> Vec<i64> {
        chunks.iter().map(|c| c.at_us).collect()
    }

    #[test]
    fn opening_on_an_sta_thread_is_refused() {
        use windows::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
        };
        let result = std::thread::spawn(|| {
            // SAFETY: balanced by the `CoUninitialize` below, on this thread.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
                .ok()
                .unwrap();
            let result = AudioCapture::open(AudioSource::Microphone).map(|_| ());
            // SAFETY: COM was initialized above on this thread.
            unsafe { CoUninitialize() };
            result
        })
        .join()
        .unwrap();
        match result {
            Err(CoreError::Audio(message)) => assert!(message.contains("STA"), "{message}"),
            other => panic!("expected the STA error, got {other:?}"),
        }
    }

    #[test]
    fn a_thread_without_com_is_not_an_sta() {
        assert!(!std::thread::spawn(on_sta_thread).join().unwrap());
    }

    #[test]
    fn dated_chunks_keep_their_capture_time() {
        let mut chunks = [chunk(480, 1_000), chunk(480, 11_000)];
        date_from_the_end(&mut chunks, &[], 50_000);
        assert_eq!(dates(&chunks), [1_000, 11_000]);
    }

    #[test]
    fn an_undated_chunk_ends_at_the_time_of_the_read() {
        let mut chunks = [chunk(480, -7)];
        date_from_the_end(&mut chunks, &[0], 50_000);
        assert_eq!(dates(&chunks), [40_000]);
    }

    #[test]
    fn undated_chunks_are_laid_end_to_end_before_the_read() {
        let mut chunks = [chunk(480, -7), chunk(960, -7), chunk(480, -7)];
        date_from_the_end(&mut chunks, &[0, 1, 2], 50_000);
        assert_eq!(dates(&chunks), [10_000, 20_000, 40_000]);
    }

    #[test]
    fn an_undated_chunk_ends_where_the_next_dated_one_starts() {
        let mut chunks = [chunk(480, -7), chunk(480, 30_000), chunk(480, -7)];
        date_from_the_end(&mut chunks, &[0, 2], 50_000);
        assert_eq!(dates(&chunks), [20_000, 30_000, 40_000]);
    }
}
