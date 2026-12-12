//! GPU→CPU readback of one captured frame, for screenshots.
//!
//! In two steps, so that the thread that owns the frames (the recorder's)
//! never waits for the GPU: [`StagedFrame::stage`] only queues a GPU copy
//! into a staging texture; [`StagedFrame::read`] then brings the pixels to
//! the CPU on whichever thread wants the image.

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, ID3D11Device,
    ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::DXGI_ERROR_WAS_STILL_DRAWING;
use windows::core::Interface;

use crate::CoreError;
use crate::capture::CapturedFrame;
use crate::screenshot::BgraImage;

/// Longest wait for the GPU to finish the copy (it takes a few
/// milliseconds; more means the device is stuck).
const READ_TIMEOUT: Duration = Duration::from_secs(2);
/// Wait between two attempts at mapping while the GPU is still copying.
const READ_RETRY_DELAY: Duration = Duration::from_millis(1);

fn readback_err(what: &str, e: windows::core::Error) -> CoreError {
    CoreError::Screenshot(format!("{what}: {e}"))
}

/// A copy of one captured frame in a CPU-readable (staging) texture, still
/// on the GPU side until [`read`](Self::read).
pub struct StagedFrame {
    texture: ID3D11Texture2D,
    context: ID3D11DeviceContext,
    width: u32,
    height: u32,
}

// SAFETY: same reasoning as `capture::Shared`: the immediate context is only
// used with D3D11 multithread protection on (`stage` enables it), which
// serializes every call with those of the thread that staged the frame; the
// texture is only reached through that context, by the one owner of this
// value.
unsafe impl Send for StagedFrame {}

impl StagedFrame {
    /// Queues a GPU copy of the `width × height` region of `frame` into a
    /// new staging texture of `device`. Does not wait for the GPU.
    ///
    /// `context` is the immediate context of `device`, the device `frame`
    /// lives on.
    pub fn stage(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        frame: &CapturedFrame,
    ) -> Result<StagedFrame, CoreError> {
        if frame.width == 0 || frame.height == 0 {
            return Err(CoreError::Screenshot(format!(
                "empty frame ({}x{})",
                frame.width, frame.height
            )));
        }
        // `read` uses the context from another thread.
        let multithread: ID3D11Multithread = context
            .cast()
            .map_err(|e| readback_err("ID3D11Multithread", e))?;
        // SAFETY: plain COM call on a live interface.
        let _was_protected = unsafe { multithread.SetMultithreadProtected(true) };

        let desc = D3D11_TEXTURE2D_DESC {
            Width: frame.width,
            Height: frame.height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: `desc` and the out pointer are valid for the call.
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
            .map_err(|e| readback_err("CreateTexture2D (staging)", e))?;
        let texture = texture
            .ok_or_else(|| CoreError::Screenshot("CreateTexture2D returned no texture".into()))?;

        let region = D3D11_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: frame.width,
            bottom: frame.height,
            back: 1,
        };
        // SAFETY: both are live BGRA textures of `device`, the box lies
        // inside both (a captured texture is at least `width × height`), and
        // the context is multithread-protected.
        unsafe {
            context.CopySubresourceRegion(&texture, 0, 0, 0, 0, &frame.texture, 0, Some(&region));
            // Hands the copy to the GPU now (without waiting for it), so
            // that it is done, or nearly, when `read` asks for it.
            context.Flush();
        }
        Ok(StagedFrame {
            texture,
            context: context.clone(),
            width: frame.width,
            height: frame.height,
        })
    }

    /// Brings the pixels to the CPU, on the calling thread.
    ///
    /// The texture is mapped without waiting (`DO_NOT_WAIT`), again every
    /// millisecond until the GPU has finished the copy: a blocking `Map`
    /// would hold the device lock meanwhile and stall whoever shares the
    /// context (the recorder's encoding).
    pub fn read(self) -> Result<BgraImage, CoreError> {
        let deadline = Instant::now() + READ_TIMEOUT;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        loop {
            // SAFETY: `texture` is a live staging texture readable by the
            // CPU, `mapped` a valid out pointer; the context is
            // multithread-protected.
            let result = unsafe {
                self.context.Map(
                    &self.texture,
                    0,
                    D3D11_MAP_READ,
                    D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
                    Some(&mut mapped),
                )
            };
            match result {
                Ok(()) => break,
                Err(e) if e.code() == DXGI_ERROR_WAS_STILL_DRAWING => {
                    if Instant::now() >= deadline {
                        return Err(CoreError::Screenshot(
                            "the GPU did not finish copying the frame".into(),
                        ));
                    }
                    std::thread::sleep(READ_RETRY_DELAY);
                }
                Err(e) => return Err(readback_err("Map", e)),
            }
        }

        let row_pitch = mapped.RowPitch as usize;
        let row_len = self.width as usize * 4;
        let data = if mapped.pData.is_null() || row_pitch < row_len {
            Err(CoreError::Screenshot(format!(
                "unexpected mapping (row pitch {row_pitch} for {} pixels)",
                self.width
            )))
        } else {
            let len = row_pitch * (self.height as usize - 1) + row_len;
            // SAFETY: a mapped `width × height` BGRA texture is readable
            // from `pData` up to the last pixel of the last row, rows being
            // `RowPitch` bytes apart; it stays mapped until `Unmap` below,
            // and nothing writes to it (staging texture owned by `self`).
            let src = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), len) };
            Ok(pack_rows(src, row_pitch, self.width, self.height))
        };
        // SAFETY: the texture was mapped by the `Map` above.
        unsafe { self.context.Unmap(&self.texture, 0) };
        Ok(BgraImage {
            width: self.width,
            height: self.height,
            data: data?,
        })
    }
}

/// Packs the `height` rows of a mapped BGRA texture (`row_pitch` bytes
/// apart in `src`, the first `width × 4` of which are pixels) into one
/// buffer without the padding. `src` may end at the last pixel of the last
/// row.
fn pack_rows(src: &[u8], row_pitch: usize, width: u32, height: u32) -> Vec<u8> {
    let row_len = width as usize * 4;
    let mut packed = Vec::with_capacity(row_len * height as usize);
    for row in 0..height as usize {
        let start = row * row_pitch;
        packed.extend_from_slice(&src[start..start + row_len]);
    }
    packed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_packed_without_their_padding() {
        // 600 px wide (2400 bytes) in rows 2560 bytes apart, as the GPU
        // aligns them. Pixels of row `r` hold `r + 1`, the padding 0xEE.
        let (width, height, row_pitch) = (600u32, 3u32, 2560usize);
        let mut src = vec![0xEE; row_pitch * height as usize];
        for row in 0..height as usize {
            let pixels = &mut src[row * row_pitch..row * row_pitch + 2400];
            for (i, byte) in pixels.iter_mut().enumerate() {
                // Distinct per row and varying along the row.
                *byte = ((row + 1) * 16 + i % 13) as u8;
            }
        }

        let packed = pack_rows(&src, row_pitch, width, height);
        assert_eq!(packed.len(), 600 * 4 * 3);
        for row in 0..3 {
            assert_eq!(
                packed[row * 2400..(row + 1) * 2400],
                src[row * row_pitch..row * row_pitch + 2400],
                "row {row}"
            );
        }
        assert!(!packed.contains(&0xEE), "padding bytes in the output");
    }

    #[test]
    fn the_last_row_may_stop_at_its_last_pixel() {
        // A mapping is only guaranteed up to the last pixel of the last row.
        let src = [1, 1, 1, 1, 9, 9, 2, 2, 2, 2];
        assert_eq!(pack_rows(&src, 6, 1, 2), [1, 1, 1, 1, 2, 2, 2, 2]);
        assert_eq!(pack_rows(&src, 6, 0, 2), [0u8; 0]);
    }
}
