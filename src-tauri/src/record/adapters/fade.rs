//! The dissolve after a pause, drawn by Direct2D on the recording's video card:
//! the live picture with the one from before the pause over it, fading out.
//! Works for a few frames per pause; the rest of the time it does nothing.

use crate::capture::adapters::scale::{bitmap, context};
use windows::{
    Win32::Graphics::{
        Direct2D::{
            D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET,
            D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, ID2D1Bitmap1, ID2D1DeviceContext,
        },
        Direct3D11::{ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D},
    },
    core::Result,
};

pub struct Mixer {
    dc: ID2D1DeviceContext,
    held: ID3D11Texture2D,
    held_bitmap: ID2D1Bitmap1,
    live: ID2D1Bitmap1,
    out: ID3D11Texture2D,
    out_bitmap: ID2D1Bitmap1,
}

impl Mixer {
    pub fn new(device: &ID3D11Device, live: &ID3D11Texture2D, size: (u32, u32)) -> Result<Self> {
        let dc = context(device)?;
        let held = crate::gpu::texture(device, size)?;
        let out = crate::gpu::texture(device, size)?;
        Ok(Self {
            held_bitmap: bitmap(&dc, &held, D2D1_BITMAP_OPTIONS_NONE)?,
            live: bitmap(&dc, live, D2D1_BITMAP_OPTIONS_NONE)?,
            out_bitmap: bitmap(
                &dc,
                &out,
                D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            )?,
            dc,
            held,
            out,
        })
    }

    pub fn hold(&self, context: &ID3D11DeviceContext, live: &ID3D11Texture2D) {
        unsafe { context.CopyResource(&self.held, live) };
    }

    pub fn mix(&self, old: f32) -> Result<&ID3D11Texture2D> {
        unsafe {
            self.dc.SetTarget(&self.out_bitmap);
            self.dc.BeginDraw();
            for (bitmap, opacity) in [(&self.live, 1.0), (&self.held_bitmap, old)] {
                self.dc.DrawBitmap(
                    bitmap,
                    None,
                    opacity,
                    D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                    None,
                    None,
                );
            }
            self.dc.EndDraw(None, None)?;
            // Don't keep the output bound: the encoder copies it next.
            self.dc.SetTarget(None);
        }
        Ok(&self.out)
    }
}
