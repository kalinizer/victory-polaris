//! Checkerboard stand-ins for texture slots that would read zeros (diagnostics
//! builds only). Off unless `VICTORY_DEBUG_NULL_VIEWS=1`.
//!
//! A slot the title wrote a texture view into, for which the host has no
//! texture (not uploaded yet, streamed out, refused), reads zeros: a surface
//! that picks it is black. With this switch, 2D/2D-array slots whose texture
//! is missing read a checkerboard instead, so a live window shows which black
//! surfaces are missing textures and which are simply lit/drawn black:
//!
//! - magenta: the title wrote a view and the host has no texture for it;
//! - cyan: no view at all (never written, cleared, or past the host heap).
//!
//! Other dimensions keep reading zeros: a stand-in of another dimension is a
//! view mismatch the hardware need not survive. The titles' own colours are
//! arbitrary; they only distinguish the two reasons on screen.
//!
//! After victory-fork PR 687 and victory-ka1qux `43cfda0` (GPL).

use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

/// Stand-ins used, by reason: magenta (view but no texture), cyan (no view).
static USED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
const NAMES: [&str; 2] = ["magenta", "cyan"];

struct Stands {
    /// Magenta and cyan, in that order.
    textures: [ID3D12Resource; 2],
}

// SAFETY: D3D12 resources are free-threaded; these are only read.
unsafe impl Send for Stands {}
// SAFETY: as above.
unsafe impl Sync for Stands {}

/// A `side`x`side` RGBA8 texture of alternating `colour` and black texels,
/// written once on the CPU and read by shaders from then on.
fn texture(
    device: &ID3D12Device,
    colour: [u8; 4],
    side: u32,
) -> windows::core::Result<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_CUSTOM,
        CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK,
        MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(side),
        Height: side,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        ..Default::default()
    };
    let texels: Vec<u8> = (0..side * side)
        .flat_map(|i| {
            if (i % side + i / side).is_multiple_of(2) {
                colour
            } else {
                [0, 0, 0, 255]
            }
        })
        .collect();
    let mut texture: Option<ID3D12Resource> = None;
    // SAFETY: creation of a CPU-writable texture, then one write of `texels`
    // (side rows of side*4 bytes) into its only subresource.
    unsafe {
        device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE
                | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            None,
            &mut texture,
        )?;
        let texture = texture.ok_or_else(windows::core::Error::empty)?;
        texture.Map(0, None, None)?;
        let written = texture.WriteToSubresource(
            0,
            None,
            texels.as_ptr().cast(),
            side * 4,
            side * side * 4,
        );
        texture.Unmap(0, None);
        written?;
        Ok(texture)
    }
}

/// The stand-ins, if the switch asks for them (made on first use).
fn get() -> Option<&'static Stands> {
    static STANDS: LazyLock<Option<Stands>> = LazyLock::new(|| {
        let on = cfg!(feature = "diagnostics")
            && std::env::var_os("VICTORY_DEBUG_NULL_VIEWS").is_some_and(|v| v == "1");
        if !on {
            return None;
        }
        let Some(host) = host() else { return None };
        let made: windows::core::Result<Vec<ID3D12Resource>> = [
            [255, 0, 255, 255],
            [0, 255, 255, 255],
        ]
        .into_iter()
        .map(|colour| texture(&host.device, colour, 8))
        .collect();
        let textures = match made {
            Ok(v) if v.len() == 2 => [v[0].clone(), v[1].clone()],
            Ok(_) => return None,
            Err(e) => {
                tracing::warn!(error = %e, "stand-in textures for missing slots: none made");
                return None;
            }
        };
        tracing::info!(
            "VICTORY_DEBUG_NULL_VIEWS: missing texture slots read a checkerboard: magenta where \
             the title wrote a view and the host has no texture for it, cyan where there is no \
             view at all; a surface that stays black is not a missing texture"
        );
        Some(Stands { textures })
    });
    STANDS.as_ref()
}

/// Makes `at` a view of the stand-in for the reason `known` (`true`: a title
/// view the host cannot show; `false`: no view at all) if the switch asks and
/// `dimension` is a 2D texture or 2D array; whether it did.
pub(super) fn view(known: bool, dimension: u32, at: D3D12_CPU_DESCRIPTOR_HANDLE) -> bool {
    let Some(stands) = get() else { return false };
    let which = usize::from(!known);
    let Some(host) = host() else { return false };
    let mut desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        ..Default::default()
    };
    match D3D12_SRV_DIMENSION(dimension as i32) {
        D3D12_SRV_DIMENSION_TEXTURE2D => {
            desc.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D;
            desc.Anonymous.Texture2D = D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() };
        }
        D3D12_SRV_DIMENSION_TEXTURE2DARRAY => {
            desc.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2DARRAY;
            desc.Anonymous.Texture2DArray = D3D12_TEX2D_ARRAY_SRV {
                MipLevels: 1,
                ArraySize: 1,
                ..Default::default()
            };
        }
        _ => return false,
    }
    let n = USED[which].fetch_add(1, Ordering::Relaxed) + 1;
    if n == 1 || (n.is_power_of_two() && n >= 1024) {
        tracing::info!(colour = NAMES[which], slots_made_so_far = n, "missing slot made a stand-in");
    }
    // SAFETY: a slot of our heap and a live texture the view fits.
    unsafe { host.device.CreateShaderResourceView(&stands.textures[which], Some(&desc), at) };
    true
}
