//! Media Foundation as the recording, the instant replay, the editor and the player use it:
//! started for a thread, an attribute store, two numbers packed into one. Adapter layer, next
//! to `gpu.rs`, which gives it the video card.

use crate::fault::{Cause, Failed};
use windows::{
    Win32::{
        Media::MediaFoundation::{
            IMFAttributes, MF_VERSION, MFCreateAttributes, MFSTARTUP_NOSOCKET, MFShutdown,
            MFStartup,
        },
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    },
    core::{Error, Result},
};

/// Media Foundation alone, for a thread whose COM is set up by someone else (the player's).
/// Media Foundation counts its starts: another thread stopping it doesn't stop it here.
pub struct Started;

impl Started {
    pub fn new() -> Result<Self> {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)? };
        Ok(Self)
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}

/// COM and Media Foundation for a thread of our own, while it lives. Declared before the
/// Media Foundation objects of the thread, so it goes after them.
pub struct Session;

impl Session {
    pub fn start() -> std::result::Result<Self, Failed> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            // Windows N editions come without Media Foundation.
            if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) {
                CoUninitialize();
                return Err(Failed::because(Cause::Unsupported, e));
            }
        }
        Ok(Self)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

pub fn attributes(count: u32) -> Result<IMFAttributes> {
    let mut attrs = None;
    unsafe { MFCreateAttributes(&mut attrs, count)? };
    attrs.ok_or_else(Error::empty)
}

/// Two numbers in one attribute (a frame size, a rate), the high one first.
pub fn pack(hi: u32, lo: u32) -> u64 {
    (u64::from(hi) << 32) | u64::from(lo)
}

pub fn unpack(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

/// A setup step failed. The code alone rarely says which part of the system it was: when it
/// says nothing, the step's own cause stands.
pub fn step<T>(result: Result<T>, cause: Cause) -> std::result::Result<T, Failed> {
    result.map_err(|e| {
        let failed = Failed::from(e);
        match failed.cause {
            Cause::Unknown => Failed { cause, ..failed },
            _ => failed,
        }
    })
}
