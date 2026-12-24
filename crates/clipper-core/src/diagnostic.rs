//! What a problem report needs to know about this PC: its Windows, its
//! graphics cards and the encoders tried on them. Plain English text, the
//! same in every language of the app: it is read by whoever fixes the bug.

use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

use crate::{d3d, encode};

/// `(major, minor, build)` of this Windows. `None` when it does not tell.
pub fn windows_version() -> Option<(u32, u32, u32)> {
    windows::core::link!("ntdll.dll" "system" fn RtlGetVersion(info: *mut OSVERSIONINFOW) -> i32);
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a valid OSVERSIONINFOW with its size set.
    // RtlGetVersion reports the real version, whatever the manifest of the
    // executable (GetVersionEx does not).
    let status = unsafe { RtlGetVersion(&mut info) };
    (status >= 0).then_some((info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber))
}

/// The lines about this PC, each ended by a line feed.
pub fn system() -> String {
    describe(
        windows_version(),
        &d3d::adapters(),
        &encode::planned(),
        std::env::var("CAPTUWURED_ENCODER").ok().as_deref(),
    )
}

fn describe(
    windows: Option<(u32, u32, u32)>,
    adapters: &[d3d::Adapter],
    encoders: &[&str],
    wanted: Option<&str>,
) -> String {
    let mut text = String::new();
    match windows {
        Some((major, minor, build)) => text.push_str(&format!("Windows {major}.{minor}.{build}\n")),
        None => text.push_str("Windows: unknown version\n"),
    }
    if adapters.is_empty() {
        text.push_str("Graphics cards: none found\n");
    } else {
        text.push_str("Graphics cards (the first one records):\n");
    }
    for adapter in adapters {
        text.push_str(&format!(
            "- {} (vendor {:04x}, device {:04x}, {} MB{})\n",
            adapter.name,
            adapter.vendor,
            adapter.device,
            adapter.memory_mb,
            if adapter.software { ", software" } else { "" }
        ));
    }
    text.push_str(&format!(
        "Encoders tried, in order: {}\n",
        if encoders.is_empty() {
            "none".to_owned()
        } else {
            encoders.join(", ")
        }
    ));
    text.push_str(&format!(
        "CAPTUWURED_ENCODER: {}\n",
        wanted.unwrap_or("not set")
    ));
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_windows_tells_its_version() {
        let (major, _, build) = windows_version().unwrap();
        assert!(major >= 10, "{major}");
        assert!(build > 0);
    }

    #[test]
    fn the_report_names_the_cards_and_the_encoders() {
        let cards = [
            d3d::Adapter {
                name: "NVIDIA GeForce RTX 4070".into(),
                vendor: 0x10DE,
                device: 0x2786,
                memory_mb: 12_282,
                software: false,
            },
            d3d::Adapter {
                name: "Microsoft Basic Render Driver".into(),
                vendor: 0x1414,
                device: 0x8c,
                memory_mb: 0,
                software: true,
            },
        ];
        assert_eq!(
            describe(
                Some((10, 0, 26100)),
                &cards,
                &["nvenc", "mf", "mf-memory"],
                None
            ),
            "Windows 10.0.26100\n\
             Graphics cards (the first one records):\n\
             - NVIDIA GeForce RTX 4070 (vendor 10de, device 2786, 12282 MB)\n\
             - Microsoft Basic Render Driver (vendor 1414, device 008c, 0 MB, software)\n\
             Encoders tried, in order: nvenc, mf, mf-memory\n\
             CAPTUWURED_ENCODER: not set\n"
        );
    }

    #[test]
    fn a_pc_that_tells_nothing_still_gets_a_report() {
        assert_eq!(
            describe(None, &[], &[], Some("mf")),
            "Windows: unknown version\n\
             Graphics cards: none found\n\
             Encoders tried, in order: none\n\
             CAPTUWURED_ENCODER: mf\n"
        );
    }

    #[test]
    fn the_system_report_runs_on_this_pc() {
        let text = system();
        assert!(text.starts_with("Windows "), "{text}");
        assert!(text.contains("Encoders tried, in order: "), "{text}");
    }
}
