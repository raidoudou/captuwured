//! The audio devices to choose from in the settings, and the leave the page
//! needs to play on one of them.

use std::sync::mpsc;
use std::time::Duration;

use clipper_core::audio::devices::{AudioDevice, AudioFlow, list_devices};
use serde::Serialize;
use tauri::{AppHandle, WebviewWindow};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PERMISSION_KIND_MICROPHONE, COREWEBVIEW2_PERMISSION_STATE_ALLOW, ICoreWebView2_13,
    ICoreWebView2Profile4,
};
use webview2_com::SetPermissionStateCompletedHandler;
use webview2_core::{HSTRING, Interface};

use super::blocking;

/// How long the web view has to answer.
const ALLOW_TIMEOUT: Duration = Duration::from_secs(5);

/// The devices plugged in now, by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AudioDevicesView {
    /// Microphones.
    pub inputs: Vec<AudioDevice>,
    /// Speakers, headsets.
    pub outputs: Vec<AudioDevice>,
}

/// The audio devices plugged in now.
#[tauri::command]
pub async fn audio_devices(app: AppHandle) -> Result<AudioDevicesView, String> {
    blocking(app, |_| {
        Ok(AudioDevicesView {
            inputs: list_devices(AudioFlow::Input),
            outputs: list_devices(AudioFlow::Output),
        })
    })
    .await
}

/// Lets the page see the audio outputs, to play on the one chosen: the web
/// view only tells them to a page that may use the microphones. Asked for
/// once an output is chosen, never before; the page opens no microphone.
#[tauri::command]
pub async fn audio_output_allow(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    let origin = window
        .url()
        .map_err(|e| e.to_string())?
        .origin()
        .ascii_serialization();
    let (done, answer) = mpsc::channel();
    window
        .with_webview(move |webview| {
            let told = done.clone();
            let asked = allow_microphones(&webview.controller(), &origin, move |result| {
                let _ = told.send(result);
            });
            if let Err(e) = asked {
                let _ = done.send(Err(e));
            }
        })
        .map_err(|e| e.to_string())?;
    blocking(app, move |_| {
        answer
            .recv_timeout(ALLOW_TIMEOUT)
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    })
    .await
}

/// Allows the microphones to the pages of `origin`; `done` is told once it
/// is so. On the thread of the web view.
fn allow_microphones(
    controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
    origin: &str,
    done: impl FnOnce(webview2_core::Result<()>) + 'static,
) -> webview2_core::Result<()> {
    let handler = SetPermissionStateCompletedHandler::create(Box::new(move |result| {
        done(result);
        Ok(())
    }));
    // SAFETY: plain COM calls on live objects, on their thread (the caller
    // is in `with_webview`); the string outlives the call.
    unsafe {
        controller
            .CoreWebView2()?
            .cast::<ICoreWebView2_13>()?
            .Profile()?
            .cast::<ICoreWebView2Profile4>()?
            .SetPermissionState(
                COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
                &HSTRING::from(origin),
                COREWEBVIEW2_PERMISSION_STATE_ALLOW,
                &handler,
            )
    }
}
