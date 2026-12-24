//! Direct3D 11 helpers: device creation and GPU-filled test textures.

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIDevice, IDXGIFactory1,
};
use windows::core::Interface;

use crate::CoreError;

fn d3d_err(what: &str, e: windows::core::Error) -> CoreError {
    CoreError::Encoder(format!("{what}: {e}"))
}

/// Creates a D3D11 device on the default hardware adapter, with BGRA and
/// video support, and multithread protection enabled (the device is shared
/// between the capture thread and the encoder).
pub fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext), CoreError> {
    let mut device = None;
    let mut context = None;
    // SAFETY: the out pointers are valid for the duration of the call.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }
    .map_err(|e| d3d_err("D3D11CreateDevice", e))?;
    let missing = || CoreError::Encoder("D3D11CreateDevice returned no device".into());
    let device = device.ok_or_else(missing)?;
    let context = context.ok_or_else(missing)?;

    let multithread: ID3D11Multithread = context
        .cast()
        .map_err(|e| d3d_err("ID3D11Multithread", e))?;
    // SAFETY: plain COM call on a live interface.
    let _was_protected = unsafe { multithread.SetMultithreadProtected(true) };
    Ok((device, context))
}

/// PCI vendor of the card of `device` (0x1002: AMD…). 0 when unknown.
pub fn vendor_of(device: &ID3D11Device) -> u32 {
    let vendor = || -> windows::core::Result<u32> {
        // SAFETY: plain COM calls on live interfaces.
        unsafe { Ok(device.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc()?.VendorId) }
    };
    vendor().unwrap_or(0)
}

/// PCI vendor of the card [`create_device`] takes, without making a device.
/// 0 when unknown.
pub fn default_vendor() -> u32 {
    let vendor = || -> windows::core::Result<u32> {
        // SAFETY: plain COM calls on live interfaces.
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
            Ok(factory.EnumAdapters1(0)?.GetDesc1()?.VendorId)
        }
    };
    vendor().unwrap_or(0)
}

/// A graphics card of this PC, as DXGI lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    pub name: String,
    /// PCI vendor and device.
    pub vendor: u32,
    pub device: u32,
    /// Its own video memory.
    pub memory_mb: u64,
    /// Drawn by the processor (the basic driver of Windows).
    pub software: bool,
}

/// The graphics cards of this PC, in the order of DXGI: the first is the
/// one [`create_device`] takes. Empty when DXGI does not answer.
pub fn adapters() -> Vec<Adapter> {
    let mut found = Vec::new();
    // SAFETY: plain COM calls on live interfaces.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return found;
        };
        // Ends at the first index without a card (DXGI_ERROR_NOT_FOUND).
        for index in 0.. {
            let Ok(desc) = factory.EnumAdapters1(index).and_then(|a| a.GetDesc1()) else {
                break;
            };
            let len = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            found.push(Adapter {
                name: String::from_utf16_lossy(&desc.Description[..len]),
                vendor: desc.VendorId,
                device: desc.DeviceId,
                memory_mb: (desc.DedicatedVideoMemory / (1024 * 1024)) as u64,
                software: desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0,
            });
        }
    }
    found
}

/// Creates an uninitialized BGRA texture usable as a copy destination and
/// as encoder input.
pub fn bgra_texture(
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> Result<ID3D11Texture2D, CoreError> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let mut texture = None;
    // SAFETY: `desc` and the out pointer are valid for the call.
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
        .map_err(|e| d3d_err("CreateTexture2D", e))?;
    texture.ok_or_else(|| CoreError::Encoder("CreateTexture2D returned no texture".into()))
}

/// Creates a BGRA texture filled with `color` (B, G, R, A), entirely on the
/// GPU (render-target clear). Meant for tests and diagnostics.
pub fn solid_bgra_texture(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    width: u32,
    height: u32,
    color: [u8; 4],
) -> Result<ID3D11Texture2D, CoreError> {
    let texture = bgra_texture(device, width, height)?;
    let [b, g, r, a] = color.map(|c| f32::from(c) / 255.0);
    // SAFETY: the out pointer is valid for the call; the view targets the
    // texture just created on the same device.
    unsafe {
        let mut view = None;
        device
            .CreateRenderTargetView(&texture, None, Some(&mut view))
            .map_err(|e| d3d_err("CreateRenderTargetView", e))?;
        let view = view
            .ok_or_else(|| CoreError::Encoder("CreateRenderTargetView returned no view".into()))?;
        context.ClearRenderTargetView(&view, &[r, g, b, a]);
    }
    Ok(texture)
}
