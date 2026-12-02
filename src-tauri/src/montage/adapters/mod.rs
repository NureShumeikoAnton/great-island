//! The Windows side of the editor: Media Foundation reads a recording (its facts, thumbnails, the
//! sound for the wave) and writes the edited one.

pub mod reader;
pub mod writer;

use crate::fault::Failed;
pub use crate::gpu::{Card, video_device};
use crate::mf::{attributes, pack, unpack};
use windows::Win32::{Graphics::Direct3D11::ID3D11Device, Media::MediaFoundation::IMFDXGIDeviceManager};

/// Sample times and durations in seconds of 100 ns units.
const SECOND: f64 = crate::capture::video::SECOND as f64;

fn manager(device: &ID3D11Device) -> Result<IMFDXGIDeviceManager, Failed> {
    Ok(crate::gpu::manager(device)?)
}
