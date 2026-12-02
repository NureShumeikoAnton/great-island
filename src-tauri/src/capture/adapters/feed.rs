//! The screen as a video takes it, shared by the recording and the instant replay: the monitor
//! through Windows.Graphics.Capture, the newest frame's crop kept in one texture on the video
//! card, the thread's clock that the sound packets are stamped in, and the disk watch.
//!
//! What each does with the frames (a file with its dissolve, the ring) stays its own.

use super::{
    super::{DISK_RESERVE, Image, Source, video::{Format, Pacer, Plan}},
    files::free_space,
    graphics,
    sound::ticks,
};
use crate::{
    capture::sound::frames,
    fault::{Cause, Failed},
    gpu,
    lang::tr,
    mf::step,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::{
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureSession},
        SizeInt32,
    },
    Win32::Graphics::Direct3D11::{
        D3D11_BOX, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
    },
    core::Result,
};

const DISK_CHECK: Duration = Duration::from_secs(2);

pub struct Feed {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    size: SizeInt32,
    crop: D3D11_BOX,
    latest: ID3D11Texture2D,
    has_frame: bool,
}

impl Feed {
    /// The monitor of `source`, not started yet, and the plan for its real size. The callbacks
    /// run on a thread of Windows' own: they only pass the news on.
    pub fn open(
        device: &ID3D11Device,
        source: Source,
        format: Format,
        on_frame: impl Fn() + Send + 'static,
        on_lost: impl Fn() + Send + 'static,
    ) -> std::result::Result<(Self, Plan), Failed> {
        let graphics_failed = |e| Failed::because(Cause::Graphics, e);
        let item = step(graphics::item(source.monitor), Cause::Missing)?;
        let size = step(item.Size(), Cause::Missing)?;
        let plan = Plan::new(source.area, (size.Width as u32, size.Height as u32), format)
            .ok_or_else(|| Failed::because(Cause::Missing, tr!("journal.empty_area")))?;
        let crop = plan.crop;
        let latest = gpu::texture(device, (crop.width, crop.height)).map_err(graphics_failed)?;
        let context = unsafe { device.GetImmediateContext() }.map_err(graphics_failed)?;
        let (pool, session) = step(
            graphics::open(device, &item, size, on_frame, on_lost),
            Cause::Unsupported,
        )?;
        let _ = session.SetIsCursorCaptureEnabled(true);
        graphics::borderless(&session);
        let feed = Self {
            device: device.clone(),
            context,
            pool,
            session,
            size,
            crop: D3D11_BOX {
                left: crop.x,
                top: crop.y,
                front: 0,
                right: crop.x + crop.width,
                bottom: crop.y + crop.height,
                back: 1,
            },
            latest,
            has_frame: false,
        };
        Ok((feed, plan))
    }

    pub fn start(&self) -> std::result::Result<(), Failed> {
        step(self.session.StartCapture(), Cause::Unsupported)
    }

    /// Takes the frames that came; the newest one's crop goes to [`Self::latest`].
    /// `true` — the monitor changed its size: this video can't go on.
    pub fn take(&mut self) -> Result<bool> {
        let mut resized = false;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            if frame.ContentSize()? != self.size {
                resized = true;
            }
            let surface = graphics::texture(&frame)?;
            unsafe {
                self.context.CopySubresourceRegion(
                    &self.latest,
                    0,
                    0,
                    0,
                    0,
                    &surface,
                    0,
                    Some(&self.crop),
                );
            }
            self.has_frame = true;
        }
        Ok(resized)
    }

    /// The crop of the newest frame, BGRA.
    pub fn latest(&self) -> &ID3D11Texture2D {
        &self.latest
    }

    pub fn has_frame(&self) -> bool {
        self.has_frame
    }

    pub fn context(&self) -> &ID3D11DeviceContext {
        &self.context
    }

    pub fn thumb(&self, width: u32) -> Option<Image> {
        let size = (self.crop.right - self.crop.left, self.crop.bottom - self.crop.top);
        let pixels = gpu::read_back(&self.device, &self.latest, size).ok()?;
        Some(
            Image {
                width: size.0,
                height: size.1,
                pixels,
            }
            .preview(width),
        )
    }

    /// No more frames; the newest one stays for the thumbnail.
    pub fn close(&self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.close();
    }
}

/// The thread's own time from its start, in 100 ns: the performance counter, which the sound
/// inputs stamp their packets with too.
pub struct Timeline {
    started: u64,
}

impl Timeline {
    pub fn start() -> Self {
        Self { started: ticks() }
    }

    pub fn now(&self) -> u64 {
        ticks().saturating_sub(self.started)
    }

    /// A sound packet's stamp as a frame of the track; heard before the start — below zero.
    pub fn frame_of(&self, at: u64) -> i64 {
        if at >= self.started {
            frames(at - self.started) as i64
        } else {
            -(frames(self.started - at) as i64)
        }
    }
}

/// How long the thread may sleep: until the next frame is due, the next mix or the disk check.
pub fn wait(pacer: &Pacer, paused: bool, mix_due: u64, now: u64) -> Duration {
    let ticks = |due: u64| Duration::from_nanos(due.saturating_sub(now) * 100);
    let frame = match (pacer.due(), paused) {
        (Some(due), false) => ticks(due),
        _ => DISK_CHECK,
    };
    frame.min(DISK_CHECK).min(ticks(mix_due))
}

/// The free space where the video goes, looked at every couple of seconds.
pub struct Disk {
    dir: PathBuf,
    checked: Instant,
}

impl Disk {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            checked: Instant::now(),
        }
    }

    /// Less than the reserve is left: the video stops.
    pub fn full(&mut self) -> bool {
        if self.checked.elapsed() < DISK_CHECK {
            return false;
        }
        self.checked = Instant::now();
        free_space(&self.dir).is_some_and(|free| free < DISK_RESERVE)
    }
}
