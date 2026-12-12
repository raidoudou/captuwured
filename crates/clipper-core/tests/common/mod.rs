//! Helpers shared by the integration tests.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use clipper_core::ffmpeg_next::{self as ff, Rational, codec, format, frame};
use clipper_core::mux::StreamParams;
use clipper_core::replay::{EncodedPacket, StreamKind};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2,
};
use windows::Win32::Graphics::Gdi::{
    GetStockObject, HBRUSH, RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow, WHITE_BRUSH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DispatchMessageW,
    GWLP_USERDATA, GetClientRect, GetMessageW, GetWindowLongPtrW, GetWindowRect, IsWindow, MSG,
    PM_REMOVE, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassW, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, TranslateMessage,
    WINDOW_EX_STYLE, WINDOW_STYLE, WINDOWPOS, WM_CLOSE, WM_DESTROY, WM_WINDOWPOSCHANGING,
    WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_VISIBLE,
};
use windows::core::{Interface, w};

/// Container and stream facts reported by ffprobe.
#[derive(Debug, Clone)]
pub struct Probe {
    pub duration_s: f64,
    pub start_time_s: f64,
    pub streams: Vec<ProbeStream>,
}

/// One stream as reported by ffprobe. `width`/`height` are 0 for non-video streams.
#[derive(Debug, Clone)]
pub struct ProbeStream {
    pub codec_name: String,
    /// `video` or `audio`.
    pub codec_type: String,
    /// Container codec tag (FourCC), e.g. `hvc1`.
    pub codec_tag_string: String,
    pub width: u32,
    pub height: u32,
    pub avg_fps: f64,
    /// Track title (`title` or, for MP4, `name` tag), empty if absent.
    pub title: String,
    /// `handler_name` tag, empty if absent.
    pub handler_name: String,
    /// Whether the stream carries the "default" disposition.
    pub default: bool,
    pub start_time_s: f64,
    pub duration_s: f64,
}

/// Runs `ffprobe -v error -show_format -show_streams -of json` on `path`.
pub fn ffprobe_json(path: &Path) -> Probe {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_format",
            "-show_streams",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .expect("failed to run ffprobe (is it on PATH?)");
    assert!(
        out.status.success(),
        "ffprobe failed on {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("ffprobe JSON");
    let num = |v: &serde_json::Value| -> f64 {
        v.as_str()
            .and_then(|s| s.parse().ok())
            .or_else(|| v.as_f64())
            .unwrap_or(0.0)
    };
    let streams = json["streams"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|s| {
            let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
            ProbeStream {
                codec_name: text(&s["codec_name"]),
                codec_type: text(&s["codec_type"]),
                codec_tag_string: text(&s["codec_tag_string"]),
                width: s["width"].as_u64().unwrap_or(0) as u32,
                height: s["height"].as_u64().unwrap_or(0) as u32,
                avg_fps: parse_ratio(s["avg_frame_rate"].as_str().unwrap_or("0/0")),
                // The MP4 muxer stores a track's `title` in its `udta/name`
                // box, which the demuxer reports back as `name`.
                title: s["tags"]["title"]
                    .as_str()
                    .or(s["tags"]["name"].as_str())
                    .unwrap_or_default()
                    .to_owned(),
                handler_name: text(&s["tags"]["handler_name"]),
                default: s["disposition"]["default"].as_u64() == Some(1),
                start_time_s: num(&s["start_time"]),
                duration_s: num(&s["duration"]),
            }
        })
        .collect();
    Probe {
        duration_s: num(&json["format"]["duration"]),
        start_time_s: num(&json["format"]["start_time"]),
        streams,
    }
}

fn parse_ratio(s: &str) -> f64 {
    let (n, d) = s.split_once('/').unwrap_or((s, "1"));
    let (n, d): (f64, f64) = (n.parse().unwrap_or(0.0), d.parse().unwrap_or(0.0));
    if d == 0.0 { 0.0 } else { n / d }
}

/// Creates a fresh, unique temporary directory for a test (kept on disk).
pub fn tmp(name: &str) -> PathBuf {
    tempfile::Builder::new()
        .prefix(&format!("clipper-{name}-"))
        .tempdir()
        .expect("temp dir")
        .keep()
}

/// Distinct, easily recognisable colour for frame `i`, as BGRA.
pub fn color_for(i: usize) -> [u8; 4] {
    const PALETTE: [[u8; 4]; 6] = [
        [0, 0, 255, 255],   // red
        [0, 255, 0, 255],   // green
        [255, 0, 0, 255],   // blue
        [0, 255, 255, 255], // yellow
        [255, 0, 255, 255], // magenta
        [255, 255, 0, 255], // cyan
    ];
    PALETTE[i % PALETTE.len()]
}

/// Decodes frame `n` of the clip with the `ffmpeg` CLI and returns its
/// average colour as BGRA.
pub fn decoded_frame_color(path: &Path, n: usize) -> [u8; 4] {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-vf", &format!("select=eq(n\\,{n}),scale=1:1:flags=area")])
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "bgra", "-"])
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    assert!(
        out.status.success(),
        "ffmpeg failed on {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
        .as_slice()
        .try_into()
        .unwrap_or_else(|_| panic!("expected one BGRA pixel, got {} bytes", out.stdout.len()))
}

/// BT.601 limited-range conversion of a BGRA colour to (Y, U, V).
fn bgra_to_yuv([b, g, r, _]: [u8; 4]) -> (u8, u8, u8) {
    let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
    let y = 16.0 + 0.257 * r + 0.504 * g + 0.098 * b;
    let u = 128.0 - 0.148 * r - 0.291 * g + 0.439 * b;
    let v = 128.0 + 0.439 * r - 0.368 * g - 0.071 * b;
    (y.round() as u8, u.round() as u8, v.round() as u8)
}

/// Encodes `frames` solid-colour frames with the software `mpeg4` encoder
/// (keyframe every second, no B-frames). Packet timestamps are in
/// microseconds, like the real encoder's output.
pub fn encode_mpeg4_test_pattern(
    w: u32,
    h: u32,
    fps: i32,
    frames: usize,
) -> (StreamParams, Vec<EncodedPacket>) {
    clipper_core::init().unwrap();
    let codec = ff::encoder::find(codec::Id::MPEG4).expect("mpeg4 encoder");
    let mut enc = codec::Context::new_with_codec(codec)
        .encoder()
        .video()
        .unwrap();
    enc.set_width(w);
    enc.set_height(h);
    enc.set_format(format::Pixel::YUV420P);
    enc.set_time_base(Rational(1, fps));
    enc.set_frame_rate(Some(Rational(fps, 1)));
    enc.set_gop(fps as u32);
    enc.set_max_b_frames(0);
    enc.set_bit_rate(1_000_000);
    enc.set_flags(codec::Flags::GLOBAL_HEADER);
    let mut enc = enc.open().expect("open mpeg4 encoder");

    let encoder_tb = Rational(1, fps);
    let us = Rational(1, 1_000_000);
    let mut packets = Vec::new();
    let drain = |enc: &mut ff::encoder::Video, packets: &mut Vec<EncodedPacket>| {
        let mut pkt = ff::Packet::empty();
        while enc.receive_packet(&mut pkt).is_ok() {
            pkt.rescale_ts(encoder_tb, us);
            packets.push(EncodedPacket {
                stream: StreamKind::Video,
                data: bytes::Bytes::copy_from_slice(pkt.data().unwrap_or_default()),
                pts: pkt.pts().expect("pts"),
                dts: pkt.dts().expect("dts"),
                duration: if pkt.duration() > 0 {
                    pkt.duration()
                } else {
                    1_000_000 / i64::from(fps)
                },
                keyframe: pkt.is_key(),
            });
        }
    };

    let mut frame = frame::Video::new(format::Pixel::YUV420P, w, h);
    for i in 0..frames {
        let (y, u, v) = bgra_to_yuv(color_for(i / fps as usize));
        frame.data_mut(0).fill(y);
        frame.data_mut(1).fill(u);
        frame.data_mut(2).fill(v);
        frame.set_pts(Some(i as i64));
        enc.send_frame(&frame).unwrap();
        drain(&mut enc, &mut packets);
    }
    enc.send_eof().unwrap();
    drain(&mut enc, &mut packets);

    let params = StreamParams {
        kind: StreamKind::Video,
        parameters: codec::Parameters::from(&enc),
        title: None,
        default: true,
    };
    (params, packets)
}

/// Encodes `seconds` of a `freq_hz` sine (both channels) as AAC track
/// `track` at 160 kbit/s, sample 0 at `start_us`. Returns the stream
/// parameters (titled `title`) and every packet, priming packet included.
pub fn encode_aac_sine(
    track: u8,
    title: &str,
    default: bool,
    start_us: i64,
    seconds: f64,
    freq_hz: f64,
) -> (StreamParams, Vec<EncodedPacket>) {
    use clipper_core::audio::{AacEncoder, SAMPLE_RATE};
    let rate = f64::from(SAMPLE_RATE);
    let samples: Vec<f32> = (0..(seconds * rate) as usize)
        .flat_map(|i| {
            let v = (0.3 * (2.0 * std::f64::consts::PI * freq_hz * i as f64 / rate).sin()) as f32;
            [v, v]
        })
        .collect();
    let mut enc = AacEncoder::new(track, 160_000, start_us).expect("aac encoder");
    // 10 ms chunks, like the capture thread.
    let mut packets = Vec::new();
    for chunk in samples.chunks(960) {
        packets.extend(enc.push(chunk).unwrap());
    }
    packets.extend(enc.flush().unwrap());
    (enc.stream_params(title, default), packets)
}

/// Merges packet lists by dts (stable: earlier lists first on ties), as
/// [`clipper_core::replay::ReplayBuffer::snapshot`] does.
pub fn merge_by_dts(lists: Vec<Vec<EncodedPacket>>) -> Vec<EncodedPacket> {
    let mut all: Vec<(usize, EncodedPacket)> = lists
        .into_iter()
        .enumerate()
        .flat_map(|(i, l)| l.into_iter().map(move |p| (i, p)))
        .collect();
    all.sort_by_key(|(i, p)| (p.dts, *i));
    all.into_iter().map(|(_, p)| p).collect()
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: forwards the arguments the system gave us.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Creates a visible borderless white window of `width`x`height`.
pub fn create_test_window(width: i32, height: i32) -> HWND {
    // SAFETY: plain Win32 calls with valid arguments; the class name and the
    // window procedure live for the whole process.
    unsafe {
        let instance = GetModuleHandleW(None).unwrap();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            lpszClassName: w!("ClipperTestWindow"),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            ..Default::default()
        };
        // Fails harmlessly when a previous test already registered the class.
        let _ = RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("ClipperTestWindow"),
            w!("clipper test window"),
            WS_POPUP | WS_VISIBLE,
            100,
            100,
            width,
            height,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .unwrap()
    }
}

unsafe extern "system" fn test_window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_WINDOWPOSCHANGING => {
            // SAFETY: plain call on the window this procedure serves.
            let cap = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
            if cap != 0 {
                // SAFETY: for this message the system passes a WINDOWPOS it
                // lets the procedure modify.
                let pos = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
                if !pos.flags.contains(SWP_NOSIZE) {
                    pos.cx = pos.cx.min((cap >> 32) as i32);
                    pos.cy = pos.cy.min(cap as u32 as i32);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // Ends the message loop of the window's thread.
            // SAFETY: no precondition.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: forwards the arguments the system gave us.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// A visible borderless white window that lives on its own thread, which
/// runs its message loop: the window keeps answering (repaints, resizes,
/// closing) while the test thread is blocked in the code under test.
///
/// Created at (100, 100). Closed on drop.
pub struct TestWindow {
    hwnd: isize,
    thread: Option<JoinHandle<()>>,
}

impl TestWindow {
    /// Opens a `width`x`height` window.
    pub fn open(width: i32, height: i32) -> Self {
        Self::open_with_cap(width, height, None)
    }

    /// Opens a `width`x`height` window that refuses to grow beyond `cap`
    /// (width, height): a larger [`Self::resize`] is clamped, like a game
    /// that does not follow the size it is asked for.
    pub fn open_capped(width: i32, height: i32, cap: (i32, i32)) -> Self {
        Self::open_with(WS_POPUP, width, height, Some(cap))
    }

    /// Opens a window with a title bar and a sizing border around a client
    /// area of `width`x`height`, like a game in windowed mode.
    pub fn open_framed(width: i32, height: i32) -> Self {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        // SAFETY: `rect` is a valid in/out pointer.
        unsafe {
            AdjustWindowRectEx(
                &mut rect,
                WS_OVERLAPPEDWINDOW,
                false,
                WINDOW_EX_STYLE::default(),
            )
            .unwrap();
        }
        Self::open_with(
            WS_OVERLAPPEDWINDOW,
            rect.right - rect.left,
            rect.bottom - rect.top,
            None,
        )
    }

    fn open_with_cap(width: i32, height: i32, cap: Option<(i32, i32)>) -> Self {
        Self::open_with(WS_POPUP, width, height, cap)
    }

    /// Opens a window of `style` whose outer size is `width`x`height`.
    fn open_with(style: WINDOW_STYLE, width: i32, height: i32, cap: Option<(i32, i32)>) -> Self {
        let (hwnd_tx, hwnd_rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("test-window".into())
            .spawn(move || {
                // SAFETY: plain Win32 calls with valid arguments; the class
                // name and the window procedure live for the whole process.
                unsafe {
                    let instance = GetModuleHandleW(None).unwrap();
                    let class = WNDCLASSW {
                        style: CS_HREDRAW | CS_VREDRAW,
                        lpfnWndProc: Some(test_window_proc),
                        hInstance: instance.into(),
                        lpszClassName: w!("ClipperPumpedTestWindow"),
                        hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
                        ..Default::default()
                    };
                    // Fails harmlessly when the class is already registered.
                    let _ = RegisterClassW(&class);
                    let hwnd = CreateWindowExW(
                        WINDOW_EX_STYLE::default(),
                        w!("ClipperPumpedTestWindow"),
                        w!("clipper test window"),
                        style | WS_VISIBLE,
                        100,
                        100,
                        width,
                        height,
                        None,
                        None,
                        Some(instance.into()),
                        None,
                    )
                    .unwrap();
                    if let Some((max_w, max_h)) = cap {
                        let packed = ((max_w as isize) << 32) | (max_h as u32 as isize);
                        SetWindowLongPtrW(hwnd, GWLP_USERDATA, packed);
                    }
                    hwnd_tx.send(hwnd.0 as isize).unwrap();
                    let mut msg = MSG::default();
                    // 0 on WM_QUIT (window destroyed), -1 on error.
                    while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            })
            .unwrap();
        let hwnd = hwnd_rx.recv().expect("test window thread");
        Self {
            hwnd,
            thread: Some(thread),
        }
    }

    pub fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut std::ffi::c_void)
    }

    /// The handle as [`clipper_core::capture::CaptureTarget::Window`] takes it.
    pub fn handle(&self) -> isize {
        self.hwnd
    }

    /// Moves the top-left corner to (`x`, `y`), in screen coordinates.
    pub fn move_to(&self, x: i32, y: i32) {
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: plain call; the window's thread answers it.
        unsafe { SetWindowPos(self.hwnd(), None, x, y, 0, 0, flags).unwrap() };
    }

    /// Asks for a new outer size (clamped by the cap, if any). Returns once
    /// the window has it.
    pub fn resize(&self, width: i32, height: i32) {
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: as above.
        unsafe { SetWindowPos(self.hwnd(), None, 0, 0, width, height, flags).unwrap() };
    }

    /// Repaints the whole window (the same white), as a game presenting a
    /// new image: Windows then delivers a new frame to whoever captures it.
    /// A window that does not repaint delivers nothing more, in particular
    /// no whole frame after an enlargement if it was painted before the
    /// capture noticed the new size.
    pub fn repaint(&self) {
        let flags = RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW;
        // SAFETY: plain call; the window's thread does the painting.
        let _ = unsafe { RedrawWindow(Some(self.hwnd()), None, None, flags) };
    }

    /// Position and outer size of the window, in screen coordinates.
    pub fn rect(&self) -> RECT {
        let mut rect = RECT::default();
        // SAFETY: `rect` is a valid out pointer.
        unsafe { GetWindowRect(self.hwnd(), &mut rect).unwrap() };
        rect
    }

    /// Current size of the client area (the whole window unless it is
    /// [framed](Self::open_framed)).
    pub fn size(&self) -> (i32, i32) {
        let mut rect = RECT::default();
        // SAFETY: `rect` is a valid out pointer.
        unsafe { GetClientRect(self.hwnd(), &mut rect).unwrap() };
        (rect.right - rect.left, rect.bottom - rect.top)
    }

    /// Closes the window, as a user would (`WM_CLOSE`), and waits until it
    /// is destroyed. Callable from any thread, unlike `DestroyWindow`.
    pub fn close(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        let Some(thread) = self.thread.take() else {
            return;
        };
        // SAFETY: plain call; fails harmlessly if the window is gone.
        let _ = unsafe { PostMessageW(Some(self.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        let _ = thread.join();
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Presents white images in a window through a D3D11 swap chain, about 120
/// times per second, following the size of its client area: what a game
/// does. Unlike GDI painting, which Windows clips to the screen, the whole
/// client area is drawn even where the window hangs off the desktop.
///
/// Stops on drop, or by itself once the window is gone.
pub struct Presenter {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Presenter {
    pub fn start(window: &TestWindow) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let hwnd = window.handle();
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = {
            let stop = Arc::clone(&stop);
            std::thread::Builder::new()
                .name("test-presenter".into())
                .spawn(move || {
                    let result = present_white(hwnd, &stop, &ready_tx);
                    let window = HWND(hwnd as *mut std::ffi::c_void);
                    // SAFETY: accepts any value.
                    let closed = !unsafe { IsWindow(Some(window)) }.as_bool();
                    // Failing is expected once the window is closed.
                    if let (Err(e), false) = (result, closed) {
                        println!("presenter stopped: {e}");
                    }
                })
                .unwrap()
        };
        ready_rx.recv().expect("the presenter shows a first image");
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn present_white(
    hwnd: isize,
    stop: &AtomicBool,
    ready: &mpsc::Sender<()>,
) -> Result<(), Box<dyn std::error::Error>> {
    let hwnd = HWND(hwnd as *mut std::ffi::c_void);
    let (device, context) = clipper_core::d3d::create_device()?;
    // SAFETY: plain COM calls on live interfaces, with valid pointers; the
    // views of the back buffer are released before it is resized.
    unsafe {
        let factory: IDXGIFactory2 = device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            ..Default::default()
        };
        let swap_chain = factory.CreateSwapChainForHwnd(&device, hwnd, &desc, None, None)?;
        let mut size = (0, 0);
        let mut shown = false;
        while !stop.load(Ordering::SeqCst) {
            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client)?;
            let wanted = (client.right - client.left, client.bottom - client.top);
            if wanted.0 > 0 && wanted.1 > 0 {
                if shown && wanted != size {
                    swap_chain.ResizeBuffers(
                        0,
                        wanted.0 as u32,
                        wanted.1 as u32,
                        DXGI_FORMAT_UNKNOWN,
                        DXGI_SWAP_CHAIN_FLAG(0),
                    )?;
                }
                size = wanted;
                let back: ID3D11Texture2D = swap_chain.GetBuffer(0)?;
                let mut view = None;
                device.CreateRenderTargetView(&back, None, Some(&mut view))?;
                context.ClearRenderTargetView(view.as_ref().unwrap(), &[1.0; 4]);
                drop(view);
                drop(back);
                swap_chain.Present(0, DXGI_PRESENT(0)).ok()?;
                if !shown {
                    shown = true;
                    let _ = ready.send(());
                }
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    }
    Ok(())
}

/// Pumps this thread's window messages until `done` returns true or
/// `timeout` elapses. Returns whether `done` became true.
pub fn pump_until(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        let mut msg = MSG::default();
        // SAFETY: `msg` is a valid out pointer.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if done() {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
