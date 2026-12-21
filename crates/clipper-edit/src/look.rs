//! Looks: eight sliders that change the colours of a picture, turned into a
//! chain of FFmpeg filters ([`look_filter`]), and the built-in looks
//! ([`builtin_looks`]). The user's own looks are files ([`crate::looks`]).

use serde::{Deserialize, Serialize};

/// The sliders of a look; each at its neutral value adds no filter.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LookValues {
    /// Stops, −2..2; neutral 0.
    #[serde(default)]
    pub exposure: f64,
    /// −1..1; neutral 0.
    #[serde(default)]
    pub contrast: f64,
    /// −1..1; neutral 0.
    #[serde(default)]
    pub saturation: f64,
    /// −1..1; neutral 0.
    #[serde(default)]
    pub vibrance: f64,
    /// Kelvin, 2000..12000; neutral 6500.
    #[serde(default = "neutral_temperature")]
    pub temperature: f64,
    /// 0..1; neutral 0.
    #[serde(default)]
    pub sharpness: f64,
    /// 0..1; neutral 0.
    #[serde(default)]
    pub vignette: f64,
    /// 0..1; neutral 0.
    #[serde(default)]
    pub grain: f64,
}

/// The temperature that changes nothing (daylight).
pub const NEUTRAL_TEMPERATURE: f64 = 6500.0;

fn neutral_temperature() -> f64 {
    NEUTRAL_TEMPERATURE
}

impl Default for LookValues {
    fn default() -> LookValues {
        LookValues {
            exposure: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            vibrance: 0.0,
            temperature: NEUTRAL_TEMPERATURE,
            sharpness: 0.0,
            vignette: 0.0,
            grain: 0.0,
        }
    }
}

impl LookValues {
    /// Every slider with its name and its range.
    fn fields(&self) -> [(&'static str, f64, f64, f64); 8] {
        [
            ("exposure", self.exposure, -2.0, 2.0),
            ("contrast", self.contrast, -1.0, 1.0),
            ("saturation", self.saturation, -1.0, 1.0),
            ("vibrance", self.vibrance, -1.0, 1.0),
            ("temperature", self.temperature, 2000.0, 12000.0),
            ("sharpness", self.sharpness, 0.0, 1.0),
            ("vignette", self.vignette, 0.0, 1.0),
            ("grain", self.grain, 0.0, 1.0),
        ]
    }

    /// `Ok` when every slider is in its range (a NaN is in none).
    pub fn validate(&self) -> Result<(), LookError> {
        for (field, value, min, max) in self.fields() {
            if !(min..=max).contains(&value) {
                return Err(LookError::OutOfRange { field, min, max });
            }
        }
        Ok(())
    }

    /// Whether every slider is at its neutral value: the look changes
    /// nothing.
    pub fn is_neutral(&self) -> bool {
        *self == LookValues::default()
    }
}

/// The most characters of the name of a look (a look file's, the
/// `look_name` of an edit).
pub const MAX_LOOK_NAME: usize = 64;

/// A look: built-in (name frozen in English, translated by the app) or the
/// user's own (a file).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Look {
    pub name: String,
    pub values: LookValues,
    pub builtin: bool,
}

/// Why a look is refused, or could not be saved, imported or deleted.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum LookError {
    /// Larger than [`crate::MAX_LOOK_BYTES`]: not read.
    #[error("file too large ({size} bytes): a look is at most {max_kib} KiB")]
    TooLarge { size: u64, max_kib: u64 },
    /// Not TOML, a field unknown or of the wrong type: TOML's message.
    #[error("invalid TOML: {0}")]
    Toml(String),
    /// A slider out of its range (or not a number).
    #[error("{field}: expected {min} to {max}")]
    OutOfRange {
        field: &'static str,
        min: f64,
        max: f64,
    },
    #[error("name: the name is empty")]
    EmptyName,
    /// A name longer than [`MAX_LOOK_NAME`] characters.
    #[error("name: at most {max} characters")]
    NameTooLong { max: usize },
    /// Another user look has this name (case aside).
    #[error("the name \"{0}\" is already taken")]
    NameTaken(String),
    /// The name of a built-in look (case aside).
    #[error("the name \"{0}\" is a built-in look's")]
    NameBuiltin(String),
    /// No user look has this name.
    #[error("no look is named \"{0}\"")]
    NotFound(String),
    /// The looks folder has no `.toml` file of this file name.
    #[error("no look file is named \"{0}\"")]
    FileNotFound(String),
    /// A file or the folder could not be read, written or deleted: the
    /// system's message.
    #[error("file error: {0}")]
    Io(String),
}

/// A number as FFmpeg reads it: at most six decimals, no trailing zeros.
pub(crate) fn number(value: f64) -> String {
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

/// The FFmpeg filters of `values`, comma-joined, in a fixed order:
/// exposure, colorlevels, huesaturation, vibrance, colortemperature, cas,
/// vignette, noise. `None` when the look is neutral. Most of these filters
/// work on RGB pictures: the graph converts once before the chain (see
/// [`LOOK_INPUT`]) and once after it. The caller validates the values
/// ([`LookValues::validate`]); one that is not a number gives `None` rather
/// than a filter FFmpeg would refuse.
pub fn look_filter(values: &LookValues) -> Option<String> {
    if values
        .fields()
        .iter()
        .any(|(_, value, _, _)| !value.is_finite())
    {
        return None;
    }
    let neutral = LookValues::default();
    let mut chain = Vec::new();
    if values.exposure != neutral.exposure {
        chain.push(format!("exposure=exposure={}", number(values.exposure)));
    }
    if values.contrast != neutral.contrast {
        let k = values.contrast.abs() * 0.25;
        let (low, high) = (number(k), number(1.0 - k));
        // More contrast: the inputs are stretched; less: the outputs are
        // squeezed.
        let side = if values.contrast > 0.0 { "i" } else { "o" };
        chain.push(format!(
            "colorlevels=r{side}min={low}:g{side}min={low}:b{side}min={low}:r{side}max={high}:g{side}max={high}:b{side}max={high}"
        ));
    }
    if values.saturation != neutral.saturation {
        // At its default strength `huesaturation` spares the pixels of
        // little colour and never reaches grey; at strength 100 it is the
        // plain linear blend towards the luma (Rec. 709 weights, as CSS
        // `saturate()` of the preview): the chroma follows 1 + s, grey at −1.
        chain.push(format!(
            "huesaturation=saturation={}:strength=100:rw=0.2126:gw=0.7152:bw=0.0722",
            number(values.saturation)
        ));
    }
    if values.vibrance != neutral.vibrance {
        chain.push(format!("vibrance=intensity={}", number(values.vibrance)));
    }
    if values.temperature != neutral.temperature {
        chain.push(format!(
            "colortemperature=temperature={}",
            number(values.temperature)
        ));
    }
    if values.sharpness != neutral.sharpness {
        chain.push(format!("cas=strength={}", number(values.sharpness)));
    }
    if values.vignette != neutral.vignette {
        let angle = values.vignette * std::f64::consts::PI / 2.0;
        chain.push(format!("vignette=angle={}", number(angle)));
    }
    // A grain under 1/60 rounds to a strength of 0: no filter.
    let strength = (values.grain * 30.0).round();
    if values.grain != neutral.grain && strength != 0.0 {
        chain.push(format!("noise=alls={}:allf=t+u", number(strength)));
    }
    (!chain.is_empty()).then(|| chain.join(","))
}

/// What a graph puts before a look's chain: planar float RGB, what
/// `exposure` needs and the other filters take, so that the pictures are
/// converted once into RGB, and once back after the chain. A 4:2:0 picture
/// first gets its full chroma (`yuv444p`, or its 10-bit twin): swscale has
/// no direct path from 4:2:0 to float RGB and warns of it on every graph;
/// an RGB picture (a screenshot) stays RGB.
pub const LOOK_INPUT: &str = "format=pix_fmts=yuv444p|yuv444p10le|gbrp|gbrp10le,format=gbrpf32le";

/// The built-in looks, in the order shown: Neutral, Vivid, Cinema, Cold,
/// Warm, Black and white.
pub fn builtin_looks() -> Vec<Look> {
    let look = |name: &str, values: LookValues| Look {
        name: name.into(),
        values,
        builtin: true,
    };
    let neutral = LookValues::default();
    vec![
        look("Neutral", neutral),
        look(
            "Vivid",
            LookValues {
                contrast: 0.15,
                saturation: 0.2,
                vibrance: 0.3,
                sharpness: 0.3,
                ..neutral
            },
        ),
        look(
            "Cinema",
            LookValues {
                contrast: 0.2,
                saturation: -0.1,
                vignette: 0.35,
                grain: 0.15,
                ..neutral
            },
        ),
        look(
            "Cold",
            LookValues {
                temperature: 8500.0,
                saturation: -0.05,
                ..neutral
            },
        ),
        look(
            "Warm",
            LookValues {
                temperature: 4800.0,
                vibrance: 0.15,
                ..neutral
            },
        ),
        look(
            "Black and white",
            LookValues {
                saturation: -1.0,
                contrast: 0.2,
                grain: 0.1,
                ..neutral
            },
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(change: impl FnOnce(&mut LookValues)) -> Option<String> {
        let mut values = LookValues::default();
        change(&mut values);
        look_filter(&values)
    }

    #[test]
    fn a_neutral_look_adds_no_filter() {
        assert_eq!(look_filter(&LookValues::default()), None);
        assert!(LookValues::default().is_neutral());
        assert!(
            !LookValues {
                grain: 0.1,
                ..LookValues::default()
            }
            .is_neutral()
        );
    }

    #[test]
    fn each_slider_gives_its_filter() {
        let some = |s: &str| Some(s.to_string());
        assert_eq!(only(|v| v.exposure = 0.5), some("exposure=exposure=0.5"));
        assert_eq!(only(|v| v.exposure = -2.0), some("exposure=exposure=-2"));
        assert_eq!(
            only(|v| v.contrast = 0.4),
            some("colorlevels=rimin=0.1:gimin=0.1:bimin=0.1:rimax=0.9:gimax=0.9:bimax=0.9")
        );
        assert_eq!(
            only(|v| v.contrast = -0.4),
            some("colorlevels=romin=0.1:gomin=0.1:bomin=0.1:romax=0.9:gomax=0.9:bomax=0.9")
        );
        assert_eq!(
            only(|v| v.saturation = -1.0),
            some("huesaturation=saturation=-1:strength=100:rw=0.2126:gw=0.7152:bw=0.0722")
        );
        assert_eq!(
            only(|v| v.saturation = 0.5),
            some("huesaturation=saturation=0.5:strength=100:rw=0.2126:gw=0.7152:bw=0.0722")
        );
        assert_eq!(only(|v| v.vibrance = 0.3), some("vibrance=intensity=0.3"));
        assert_eq!(
            only(|v| v.temperature = 8500.0),
            some("colortemperature=temperature=8500")
        );
        assert_eq!(only(|v| v.sharpness = 0.3), some("cas=strength=0.3"));
        assert_eq!(only(|v| v.vignette = 0.5), some("vignette=angle=0.785398"));
        assert_eq!(only(|v| v.vignette = 1.0), some("vignette=angle=1.570796"));
        assert_eq!(only(|v| v.grain = 0.5), some("noise=alls=15:allf=t+u"));
        assert_eq!(only(|v| v.grain = 0.15), some("noise=alls=5:allf=t+u"));
    }

    #[test]
    fn a_grain_too_small_to_show_adds_no_filter() {
        assert_eq!(only(|v| v.grain = 0.01), None);
        assert_eq!(only(|v| v.grain = 1.0 / 61.0), None);
        assert_eq!(
            only(|v| v.grain = 0.02),
            Some("noise=alls=1:allf=t+u".into())
        );
        // With another slider: that one alone.
        let chain = only(|v| {
            v.grain = 0.01;
            v.exposure = 0.5;
        });
        assert_eq!(chain, Some("exposure=exposure=0.5".into()));
    }

    #[test]
    fn a_value_that_is_not_a_number_gives_no_filter() {
        assert_eq!(only(|v| v.exposure = f64::NAN), None);
        assert_eq!(
            only(|v| {
                v.contrast = 0.4;
                v.temperature = f64::INFINITY;
            }),
            None
        );
        assert_eq!(only(|v| v.grain = f64::NEG_INFINITY), None);
    }

    #[test]
    fn the_filters_come_in_order() {
        let all = LookValues {
            exposure: 0.25,
            contrast: 0.2,
            saturation: 0.1,
            vibrance: -0.2,
            temperature: 4800.0,
            sharpness: 0.5,
            vignette: 0.2,
            grain: 0.1,
        };
        let chain = look_filter(&all).unwrap();
        let names: Vec<&str> = chain
            .split(',')
            .map(|filter| filter.split('=').next().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "exposure",
                "colorlevels",
                "huesaturation",
                "vibrance",
                "colortemperature",
                "cas",
                "vignette",
                "noise"
            ]
        );
    }

    #[test]
    fn out_of_range_values_are_refused() {
        let refused = |change: fn(&mut LookValues)| {
            let mut values = LookValues::default();
            change(&mut values);
            values.validate().unwrap_err()
        };
        assert_eq!(
            refused(|v| v.temperature = 1999.0),
            LookError::OutOfRange {
                field: "temperature",
                min: 2000.0,
                max: 12000.0
            }
        );
        assert_eq!(
            refused(|v| v.vignette = 1.01),
            LookError::OutOfRange {
                field: "vignette",
                min: 0.0,
                max: 1.0
            }
        );
        assert_eq!(
            refused(|v| v.exposure = f64::NAN),
            LookError::OutOfRange {
                field: "exposure",
                min: -2.0,
                max: 2.0
            }
        );
        assert_eq!(
            refused(|v| v.sharpness = -0.1),
            LookError::OutOfRange {
                field: "sharpness",
                min: 0.0,
                max: 1.0
            }
        );
        // The bounds themselves are in.
        let bounds = LookValues {
            exposure: -2.0,
            contrast: 1.0,
            saturation: -1.0,
            vibrance: 1.0,
            temperature: 12000.0,
            sharpness: 1.0,
            vignette: 1.0,
            grain: 0.0,
        };
        assert_eq!(bounds.validate(), Ok(()));
        assert_eq!(LookValues::default().validate(), Ok(()));
    }

    #[test]
    fn the_builtin_looks_are_the_six_of_the_plan() {
        let neutral = LookValues::default();
        let wanted = [
            ("Neutral", neutral),
            (
                "Vivid",
                LookValues {
                    contrast: 0.15,
                    saturation: 0.2,
                    vibrance: 0.3,
                    sharpness: 0.3,
                    ..neutral
                },
            ),
            (
                "Cinema",
                LookValues {
                    contrast: 0.2,
                    saturation: -0.1,
                    vignette: 0.35,
                    grain: 0.15,
                    ..neutral
                },
            ),
            (
                "Cold",
                LookValues {
                    temperature: 8500.0,
                    saturation: -0.05,
                    ..neutral
                },
            ),
            (
                "Warm",
                LookValues {
                    temperature: 4800.0,
                    vibrance: 0.15,
                    ..neutral
                },
            ),
            (
                "Black and white",
                LookValues {
                    saturation: -1.0,
                    contrast: 0.2,
                    grain: 0.1,
                    ..neutral
                },
            ),
        ];
        let looks = builtin_looks();
        assert_eq!(looks.len(), wanted.len());
        for (look, (name, values)) in looks.iter().zip(wanted) {
            assert_eq!(look.name, name);
            assert_eq!(look.values, values, "{name}");
            assert!(look.builtin, "{name}");
            assert_eq!(look.values.validate(), Ok(()), "{name}");
        }
        assert_eq!(look_filter(&looks[0].values), None);
    }

    #[test]
    fn missing_fields_are_neutral() {
        let values: LookValues = serde_json::from_str("{\"contrast\": 0.5}").unwrap();
        assert_eq!(
            values,
            LookValues {
                contrast: 0.5,
                ..LookValues::default()
            }
        );
    }
}
