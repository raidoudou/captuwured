//! Video encoding behind the [`VideoEncoder`] abstraction (AMF today,
//! NVENC/QSV later).

use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;

use crate::CoreError;
use crate::mux::StreamParams;
use crate::replay::EncodedPacket;

pub mod amf;

/// A hardware encoder fed with D3D11 textures that stay in VRAM.
pub trait VideoEncoder: Send {
    /// Encodes one frame. `pts_us` is in microseconds and must increase.
    /// Returns the packets that became available (possibly none: encoders
    /// may buffer a few frames).
    fn encode(
        &mut self,
        texture: &ID3D11Texture2D,
        pts_us: i64,
    ) -> Result<Vec<EncodedPacket>, CoreError>;

    /// Drains the encoder. No frame may be encoded afterwards.
    fn flush(&mut self) -> Result<Vec<EncodedPacket>, CoreError>;

    /// Parameters of the encoded stream, for muxing.
    fn stream_params(&self) -> StreamParams;

    /// Frame size the encoder was created for, `(width, height)`.
    fn size(&self) -> (u32, u32);
}
