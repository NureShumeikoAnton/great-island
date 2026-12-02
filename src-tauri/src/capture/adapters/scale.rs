//! A smaller video than the screen ("Medium", "Low" quality): Direct2D draws each frame
//! reduced into a texture of the video's size, on the video's own card. The recording and the
//! instant replay both reduce this way, so one quality looks the same in either; their
//! encoders only take frames of their own size.

use super::super::video::Plan;
use crate::gpu::texture;
use windows::{
    Win32::Graphics::{
        Direct2D::{
            Common::{D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT},
            D2D1_BITMAP_OPTIONS, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_NONE,
            D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
            D2D1_FACTORY_TYPE_MULTI_THREADED, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
            D2D1_UNIT_MODE_PIXELS, D2D1CreateFactory, ID2D1Bitmap1, ID2D1DeviceContext,
            ID2D1Factory1,
        },
        Direct3D11::{ID3D11Device, ID3D11Texture2D},
        Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGIDevice, IDXGISurface},
    },
    core::{Interface, Result},
};

pub struct Scaler {
    dc: ID2D1DeviceContext,
    out: ID3D11Texture2D,
    out_bitmap: ID2D1Bitmap1,
    size: (u32, u32),
    /// The frames come from one or two textures (the live one, the dissolve's): their
    /// bitmaps are made once.
    sources: Vec<(ID3D11Texture2D, ID2D1Bitmap1)>,
}

impl Scaler {
    /// `None` — the video is as large as the crop: nothing to reduce.
    pub fn for_plan(device: &ID3D11Device, plan: &Plan) -> Result<Option<Self>> {
        let size = (plan.width, plan.height);
        if size == (plan.crop.width, plan.crop.height) {
            return Ok(None);
        }
        Self::new(device, size).map(Some)
    }

    fn new(device: &ID3D11Device, size: (u32, u32)) -> Result<Self> {
        let dc = context(device)?;
        let out = texture(device, size)?;
        Ok(Self {
            out_bitmap: bitmap(
                &dc,
                &out,
                D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            )?,
            dc,
            out,
            size,
            sources: Vec::new(),
        })
    }

    pub fn scale(&mut self, frame: &ID3D11Texture2D) -> Result<&ID3D11Texture2D> {
        let source = match self.sources.iter().position(|(t, _)| t == frame) {
            Some(i) => self.sources[i].1.clone(),
            None => {
                let made = bitmap(&self.dc, frame, D2D1_BITMAP_OPTIONS_NONE)?;
                self.sources.push((frame.clone(), made.clone()));
                made
            }
        };
        let whole = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: self.size.0 as f32,
            bottom: self.size.1 as f32,
        };
        unsafe {
            self.dc.SetTarget(&self.out_bitmap);
            self.dc.BeginDraw();
            self.dc.DrawBitmap(
                &source,
                Some(&whole),
                1.0,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
            let drawn = self.dc.EndDraw(None, None);
            // Don't keep the output bound: the encoder copies it next.
            self.dc.SetTarget(None);
            drawn?;
        }
        Ok(&self.out)
    }
}

/// Direct2D on the video's device, in pixels.
pub(crate) fn context(device: &ID3D11Device) -> Result<ID2D1DeviceContext> {
    // Multithreaded: Media Foundation uses the same device from its own threads.
    let factory: ID2D1Factory1 =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None)? };
    let dc = unsafe {
        factory
            .CreateDevice(&device.cast::<IDXGIDevice>()?)?
            .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?
    };
    unsafe { dc.SetUnitMode(D2D1_UNIT_MODE_PIXELS) };
    Ok(dc)
}

pub(crate) fn bitmap(
    dc: &ID2D1DeviceContext,
    texture: &ID3D11Texture2D,
    options: D2D1_BITMAP_OPTIONS,
) -> Result<ID2D1Bitmap1> {
    unsafe {
        dc.CreateBitmapFromDxgiSurface(
            &texture.cast::<IDXGISurface>()?,
            Some(&D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: options,
                ..Default::default()
            }),
        )
    }
}
