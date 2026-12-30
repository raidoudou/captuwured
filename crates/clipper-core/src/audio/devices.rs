//! The audio devices of Windows (microphones, outputs), and which one a
//! source is taken from: the one the settings choose while it is plugged in,
//! else the default one of Windows.

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, EDataFlow, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
    eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::core::HSTRING;

/// Which way the sound goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioFlow {
    /// Microphones.
    Input,
    /// Speakers, headsets.
    Output,
}

impl AudioFlow {
    fn data_flow(self) -> EDataFlow {
        match self {
            AudioFlow::Input => eCapture,
            AudioFlow::Output => eRender,
        }
    }
}

/// An audio device.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AudioDevice {
    /// Its endpoint ID: the same after a restart, or once plugged in again.
    pub id: String,
    /// Its name in the settings of Windows.
    pub name: String,
}

/// A device chosen in the settings that is not plugged in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingDevice {
    pub name: String,
    /// The name of the default device of Windows, used meanwhile. `None`:
    /// there is none, nothing is captured.
    pub instead: Option<String>,
}

/// The device a source would be taken from now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Endpoint {
    /// Its endpoint ID; `None` when there is no device at all.
    pub id: Option<String>,
    /// The chosen device it replaces, if that one is not there.
    pub missing: Option<MissingDevice>,
}

/// The active devices, by name.
pub fn list_devices(flow: AudioFlow) -> Vec<AudioDevice> {
    crate::init_com();
    let mut devices = active_devices(flow).unwrap_or_else(|e| {
        tracing::warn!("cannot list the audio devices: {e}");
        Vec::new()
    });
    devices.sort_by_key(|device| device.name.to_lowercase());
    devices
}

/// The default device of Windows (console role).
pub fn default_device(flow: AudioFlow) -> Option<AudioDevice> {
    crate::init_com();
    describe(&default_endpoint(flow).ok()?).ok()
}

/// The device `flow` is taken from now: `chosen` if it is active, else the
/// default one. Cheap: polled to notice the devices that come and go.
pub fn endpoint(flow: AudioFlow, chosen: Option<&AudioDevice>) -> Endpoint {
    crate::init_com();
    let active = chosen.is_some_and(|device| active_endpoint(&device.id).is_some());
    pick(chosen, active, || default_device(flow))
}

/// [`endpoint`], knowing whether `chosen` is `active`.
fn pick(
    chosen: Option<&AudioDevice>,
    active: bool,
    default: impl FnOnce() -> Option<AudioDevice>,
) -> Endpoint {
    match chosen {
        Some(chosen) if active => Endpoint {
            id: Some(chosen.id.clone()),
            missing: None,
        },
        chosen => {
            let default = default();
            Endpoint {
                missing: chosen.map(|chosen| MissingDevice {
                    name: chosen.name.clone(),
                    instead: default.as_ref().map(|device| device.name.clone()),
                }),
                id: default.map(|device| device.id),
            }
        }
    }
}

/// The device `id`, if it is plugged in and enabled.
pub(super) fn active_endpoint(id: &str) -> Option<IMMDevice> {
    // SAFETY: COM is initialized by the callers; plain COM calls on live
    // objects, the string outlives the call.
    unsafe {
        let device = enumerator().ok()?.GetDevice(&HSTRING::from(id)).ok()?;
        (device.GetState().ok()? == DEVICE_STATE_ACTIVE).then_some(device)
    }
}

/// The default device of Windows (console role).
pub(super) fn default_endpoint(flow: AudioFlow) -> windows::core::Result<IMMDevice> {
    // SAFETY: as `active_endpoint`.
    unsafe { enumerator()?.GetDefaultAudioEndpoint(flow.data_flow(), eConsole) }
}

fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    // SAFETY: COM is initialized by the callers.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn active_devices(flow: AudioFlow) -> windows::core::Result<Vec<AudioDevice>> {
    // SAFETY: as `active_endpoint`; the indices are below the count.
    unsafe {
        let all = enumerator()?.EnumAudioEndpoints(flow.data_flow(), DEVICE_STATE_ACTIVE)?;
        // A device unplugged meanwhile is left out.
        Ok((0..all.GetCount()?)
            .filter_map(|i| describe(&all.Item(i).ok()?).ok())
            .collect())
    }
}

fn describe(device: &IMMDevice) -> windows::core::Result<AudioDevice> {
    // SAFETY: plain COM calls on a live device. `GetId` returns a
    // COM-allocated string, read once then freed with `CoTaskMemFree`.
    unsafe {
        let raw = device.GetId()?;
        let id = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast_const().cast()));
        let id = id?;
        let name = device
            .OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
            .map(|name| name.to_string())
            .unwrap_or_default();
        Ok(AudioDevice {
            name: if name.is_empty() { id.clone() } else { name },
            id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str) -> AudioDevice {
        AudioDevice {
            id: format!("{{id of {name}}}"),
            name: name.into(),
        }
    }

    #[test]
    fn without_a_choice_the_default_device_is_used() {
        let endpoint = pick(None, false, || Some(device("Webcam")));
        assert_eq!(endpoint.id.as_deref(), Some("{id of Webcam}"));
        assert_eq!(endpoint.missing, None);
        assert_eq!(pick(None, false, || None), Endpoint::default());
    }

    #[test]
    fn a_chosen_device_is_used_while_it_is_there() {
        let headset = device("Headset");
        let endpoint = pick(Some(&headset), true, || {
            panic!("the default one is not looked for")
        });
        assert_eq!(endpoint.id, Some(headset.id));
        assert_eq!(endpoint.missing, None);
    }

    #[test]
    fn a_chosen_device_that_is_not_there_gives_way_to_the_default_one() {
        let headset = device("Headset");
        let missing = |instead: Option<&str>| {
            Some(MissingDevice {
                name: "Headset".into(),
                instead: instead.map(String::from),
            })
        };
        let endpoint = pick(Some(&headset), false, || Some(device("Webcam")));
        assert_eq!(endpoint.id.as_deref(), Some("{id of Webcam}"));
        assert_eq!(endpoint.missing, missing(Some("Webcam")));
        let endpoint = pick(Some(&headset), false, || None);
        assert_eq!(endpoint.id, None);
        assert_eq!(endpoint.missing, missing(None));
    }

    #[test]
    fn an_unknown_device_is_not_active() {
        crate::init_com();
        assert!(active_endpoint("{0.0.1.00000000}.{no-such-device}").is_none());
        assert!(active_endpoint("").is_none());
    }
}
