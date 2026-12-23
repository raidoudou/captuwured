//! Output resolution: the size of the encoded video for a captured size,
//! and GPU downscaling to it.

use std::mem::ManuallyDrop;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_TEX2D_VPIV, D3D11_TEX2D_VPOV, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
    D3D11_VIDEO_PROCESSOR_ALPHA_FILL_MODE_OPAQUE, D3D11_VIDEO_PROCESSOR_COLOR_SPACE,
    D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0, D3D11_VIDEO_PROCESSOR_STREAM,
    D3D11_VIDEO_USAGE_PLAYBACK_NORMAL, D3D11_VPIV_DIMENSION_TEXTURE2D,
    D3D11_VPOV_DIMENSION_TEXTURE2D, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
    ID3D11VideoContext, ID3D11VideoContext1, ID3D11VideoDevice, ID3D11VideoProcessor,
    ID3D11VideoProcessorEnumerator,
    ID3D11VideoProcessorInputView, ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
    DXGI_RATIONAL,
};
use windows::core::Interface;

use crate::CoreError;
use crate::d3d;

/// The size of the encoded video for a `captured` size and the profile's
/// `output_height` (`None`: native).
///
/// Never enlarged: a height at or above the captured one gives the captured
/// size. Otherwise the aspect ratio is kept: the width is
/// `⌊w × output_height / h⌋`. Both are then rounded down to even (encoders
/// only take even sizes), so the result is `(0, 0)` when nothing can be
/// encoded.
pub fn output_size(captured: (u32, u32), output_height: Option<u32>) -> (u32, u32) {
    let (width, height) = captured;
    let (width, height) = match output_height {
        Some(wanted) if wanted < height => {
            // `wanted < height`, so the result fits in a u32.
            let scaled = u64::from(width) * u64::from(wanted) / u64::from(height);
            (scaled as u32, wanted)
        }
        _ => (width, height),
    };
    let (width, height) = (width & !1, height & !1);
    if width == 0 || height == 0 {
        (0, 0)
    } else {
        (width, height)
    }
}

fn scale_err(what: &str, e: windows::core::Error) -> CoreError {
    CoreError::Encoder(format!("scaler: {what}: {e}"))
}

/// Input views kept by a [`Processor`]: a capture writes two textures in turn.
const CACHED_INPUTS: usize = 2;

/// What a [`Processor`] writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Output {
    /// The same colours: full-range RGB.
    Bgra,
    /// BT.709, limited range: what the encoders say their pictures are.
    Nv12,
}

/// The D3D11 video processor, from BGRA textures of one size to those of
/// another size or format.
pub(crate) struct Processor {
    video_device: ID3D11VideoDevice,
    video_context: ID3D11VideoContext,
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    /// Views of the latest input textures; the texture is kept so that its
    /// address stays its identity.
    inputs: Vec<(ID3D11Texture2D, ID3D11VideoProcessorInputView)>,
}

impl Processor {
    /// From `input`-sized textures of `device` to `output`-sized ones
    /// (width, height). `context` is the immediate context of `device`, with
    /// multithread protection on if other threads use it.
    pub(crate) fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        input: (u32, u32),
        output: (u32, u32),
        format: Output,
    ) -> Result<Self, CoreError> {
        if input.0 == 0 || input.1 == 0 || output.0 == 0 || output.1 == 0 {
            return Err(CoreError::Encoder(format!(
                "scaler: empty size ({}x{} to {}x{})",
                input.0, input.1, output.0, output.1
            )));
        }
        let video_device: ID3D11VideoDevice = device
            .cast()
            .map_err(|e| scale_err("ID3D11VideoDevice", e))?;
        let video_context: ID3D11VideoContext = context
            .cast()
            .map_err(|e| scale_err("ID3D11VideoContext", e))?;
        // The rates only matter for frame-rate conversion, which is not used.
        let rate = DXGI_RATIONAL {
            Numerator: 60,
            Denominator: 1,
        };
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: input.0,
            InputHeight: input.1,
            OutputFrameRate: rate,
            OutputWidth: output.0,
            OutputHeight: output.1,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };
        // SAFETY: `content` is valid for the call.
        let enumerator = unsafe { video_device.CreateVideoProcessorEnumerator(&content) }
            .map_err(|e| scale_err("CreateVideoProcessorEnumerator", e))?;
        // SAFETY: plain COM call on live interfaces.
        let processor = unsafe { video_device.CreateVideoProcessor(&enumerator, 0) }
            .map_err(|e| scale_err("CreateVideoProcessor", e))?;

        let rect = |(width, height): (u32, u32)| RECT {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        let (source, target) = (rect(input), rect(output));
        // All bits clear: RGB, full range (0-255), in and out.
        let rgb_full_range = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 };
        // SAFETY: plain COM calls on live interfaces; the pointers are valid
        // for each call, which copies what they point to.
        unsafe {
            video_context.VideoProcessorSetStreamFrameFormat(
                &processor,
                0,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            );
            // The whole input onto the whole output.
            video_context.VideoProcessorSetStreamSourceRect(&processor, 0, true, Some(&source));
            video_context.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&target));
            video_context.VideoProcessorSetOutputTargetRect(&processor, true, Some(&target));
            match format {
                Output::Bgra => {
                    video_context.VideoProcessorSetStreamColorSpace(&processor, 0, &rgb_full_range);
                    video_context.VideoProcessorSetOutputColorSpace(&processor, &rgb_full_range);
                }
                Output::Nv12 => {
                    let context: ID3D11VideoContext1 = video_context
                        .cast()
                        .map_err(|e| scale_err("ID3D11VideoContext1", e))?;
                    context.VideoProcessorSetStreamColorSpace1(
                        &processor,
                        0,
                        DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
                    );
                    context.VideoProcessorSetOutputColorSpace1(
                        &processor,
                        DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
                    );
                }
            }
            // No driver "enhancement" (denoising, sharpening…) of the image.
            video_context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            video_context.VideoProcessorSetOutputAlphaFillMode(
                &processor,
                D3D11_VIDEO_PROCESSOR_ALPHA_FILL_MODE_OPAQUE,
                0,
            );
        }
        Ok(Self {
            video_device,
            video_context,
            enumerator,
            processor,
            inputs: Vec::with_capacity(CACHED_INPUTS),
        })
    }

    /// The view `texture` (a render target of the same device, of the output
    /// size and format, not an array) is written through.
    pub(crate) fn output_view(
        &self,
        texture: &ID3D11Texture2D,
    ) -> Result<ID3D11VideoProcessorOutputView, CoreError> {
        let desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
            },
        };
        let mut view = None;
        // SAFETY: `desc` and the out pointer are valid for the call; a
        // texture of another device or of a wrong kind is an error.
        unsafe {
            self.video_device.CreateVideoProcessorOutputView(
                texture,
                &self.enumerator,
                &desc,
                Some(&mut view),
            )
        }
        .map_err(|e| scale_err("CreateVideoProcessorOutputView", e))?;
        view.ok_or_else(|| {
            CoreError::Encoder("scaler: CreateVideoProcessorOutputView returned no view".into())
        })
    }

    /// Writes `input` (a BGRA texture of the same device and of the input
    /// size) through `output`. Queues GPU work only.
    pub(crate) fn run(
        &mut self,
        input: &ID3D11Texture2D,
        output: &ID3D11VideoProcessorOutputView,
    ) -> Result<(), CoreError> {
        let view = self.input_view(input)?;
        let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: ManuallyDrop::new(Some(view)),
            ..Default::default()
        };
        // SAFETY: the processor, the views and the stream are live for the
        // call; the views were made with this processor's enumerator.
        let result = unsafe {
            self.video_context.VideoProcessorBlt(
                &self.processor,
                output,
                0,
                std::slice::from_ref(&stream),
            )
        };
        // SAFETY: the field holds the reference put in it above, dropped
        // once and not used afterwards.
        unsafe { ManuallyDrop::drop(&mut stream.pInputSurface) };
        result.map_err(|e| scale_err("VideoProcessorBlt", e))
    }

    /// The video processor's view of `input`, created the first time the
    /// texture is seen.
    fn input_view(
        &mut self,
        input: &ID3D11Texture2D,
    ) -> Result<ID3D11VideoProcessorInputView, CoreError> {
        if let Some((_, view)) = self.inputs.iter().find(|(texture, _)| texture == input) {
            return Ok(view.clone());
        }
        let desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPIV {
                    MipSlice: 0,
                    ArraySlice: 0,
                },
            },
        };
        let mut view = None;
        // SAFETY: `desc` and the out pointer are valid for the call; a
        // texture of another device or of a wrong kind is an error.
        unsafe {
            self.video_device.CreateVideoProcessorInputView(
                input,
                &self.enumerator,
                &desc,
                Some(&mut view),
            )
        }
        .map_err(|e| scale_err("CreateVideoProcessorInputView", e))?;
        let view = view.ok_or_else(|| {
            CoreError::Encoder("scaler: CreateVideoProcessorInputView returned no view".into())
        })?;
        if self.inputs.len() >= CACHED_INPUTS {
            self.inputs.remove(0);
        }
        self.inputs.push((input.clone(), view.clone()));
        Ok(view)
    }
}

/// Scales BGRA textures of one size to another on the GPU.
pub struct Scaler {
    processor: Processor,
    output: ID3D11Texture2D,
    output_view: ID3D11VideoProcessorOutputView,
}

impl Scaler {
    /// A scaler of `input`-sized textures of `device` to `output`-sized
    /// ones (width, height). `context` is the immediate context of `device`,
    /// with multithread protection on if other threads use it.
    pub fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        input: (u32, u32),
        output: (u32, u32),
    ) -> Result<Self, CoreError> {
        let processor = Processor::new(device, context, input, output, Output::Bgra)?;
        let texture = d3d::bgra_texture(device, output.0, output.1)?;
        let output_view = processor.output_view(&texture)?;
        Ok(Scaler {
            processor,
            output: texture,
            output_view,
        })
    }

    /// Scales `input` (a BGRA texture of the scaler's device and input size)
    /// into the scaler's own output texture, which is returned: the next
    /// call overwrites it. Queues GPU work only.
    pub fn scale(&mut self, input: &ID3D11Texture2D) -> Result<ID3D11Texture2D, CoreError> {
        self.processor.run(input, &self.output_view)?;
        Ok(self.output.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_keeps_the_aspect_ratio_and_is_even() {
        assert_eq!(output_size((3440, 1440), Some(1080)), (2580, 1080));
        assert_eq!(output_size((1366, 768), Some(720)), (1280, 720));
        // An odd height asked for is rounded down too.
        assert_eq!(output_size((1920, 1080), Some(721)), (1280, 720));
    }

    #[test]
    fn output_is_never_enlarged() {
        assert_eq!(output_size((1920, 1080), Some(1440)), (1920, 1080));
        assert_eq!(output_size((1920, 1080), Some(1080)), (1920, 1080));
        assert_eq!(output_size((801, 601), Some(720)), (800, 600));
    }

    #[test]
    fn native_output_is_the_captured_size_rounded_down_to_even() {
        assert_eq!(output_size((801, 601), None), (800, 600));
        assert_eq!(output_size((3440, 1440), None), (3440, 1440));
        assert_eq!(output_size((1, 1), None), (0, 0));
    }

    #[test]
    fn degenerate_sizes_give_an_empty_output() {
        assert_eq!(output_size((0, 0), Some(720)), (0, 0));
        assert_eq!(output_size((1920, 1080), Some(0)), (0, 0));
        assert_eq!(output_size((1920, 1080), Some(1)), (0, 0));
    }

    /// Mean of each BGRA channel of `image`.
    fn mean_color(image: &crate::screenshot::BgraImage) -> [f64; 4] {
        let mut sums = [0u64; 4];
        for pixel in image.data.as_chunks::<4>().0 {
            for (sum, &channel) in sums.iter_mut().zip(pixel) {
                *sum += u64::from(channel);
            }
        }
        let pixels = (image.width * image.height) as f64;
        sums.map(|sum| sum as f64 / pixels)
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn scaling_keeps_the_colours() {
        use crate::capture::CapturedFrame;
        use crate::d3d;
        use crate::readback::StagedFrame;

        let (device, context) = d3d::create_device().unwrap();
        // Odd input size, as a window can have.
        let input = (1281, 721);
        let output = output_size(input, Some(360));
        assert_eq!(output, (638, 360));
        let mut scaler = Scaler::new(&device, &context, input, output).unwrap();
        // Twice: the views of an input texture are reused.
        for color in [[40, 120, 200, 255], [250, 10, 90, 255], [40, 120, 200, 255]] {
            let texture =
                d3d::solid_bgra_texture(&device, &context, input.0, input.1, color).unwrap();
            for _ in 0..2 {
                let scaled = scaler.scale(&texture).unwrap();
                let frame = CapturedFrame {
                    texture: scaled,
                    width: output.0,
                    height: output.1,
                    qpc_us: 0,
                    complete: true,
                };
                let image = StagedFrame::stage(&device, &context, &frame)
                    .unwrap()
                    .read()
                    .unwrap();
                assert_eq!((image.width, image.height), output);
                let mean = mean_color(&image);
                for (channel, (&got, &want)) in mean.iter().zip(&color).enumerate().take(3) {
                    assert!(
                        (got - f64::from(want)).abs() <= 2.0,
                        "channel {channel}: {mean:?} for {color:?}"
                    );
                }
            }
        }
    }
}
