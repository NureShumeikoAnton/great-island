//! What the recording's and the instant replay's encoders share: the encoded video's type and
//! quality, the frames' type, the sound's PCM and AAC types, PCM as a sample, and the fallback
//! from HEVC to H.264. The encoders themselves differ: the recording's sink writer encodes and
//! writes the file in one step, the replay needs the encoded frames for its ring.

use super::super::{
    sound::{CHANNELS, RATE, SOUND_BITRATE, time_of},
    video::{Codec, Plan},
};
use crate::{
    fault::{Cause, Failed},
    mf::{pack, step},
};
use windows::{
    Win32::Media::MediaFoundation::{
        IMFMediaType, IMFSample, MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MF_MT_AUDIO_BITS_PER_SAMPLE,
        MF_MT_AUDIO_BLOCK_ALIGNMENT, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
        MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE,
        MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
        MFAudioFormat_AAC, MFAudioFormat_PCM, MFCreateMediaType, MFCreateMemoryBuffer,
        MFCreateSample, MFMediaType_Audio, MFMediaType_Video, MFVideoFormat_H264,
        MFVideoFormat_HEVC, MFVideoInterlace_Progressive, eAVEncH264VProfile_High,
        eAVEncH265VProfile_Main_420_8,
    },
    core::{GUID, Result},
};

/// Encoder quality, 0–100. Text on screen stays crisp; still parts cost almost nothing.
pub const QUALITY: u32 = 70;

pub fn subtype(codec: Codec) -> GUID {
    match codec {
        Codec::H264 => MFVideoFormat_H264,
        Codec::Hevc => MFVideoFormat_HEVC,
    }
}

fn profile(codec: Codec) -> u32 {
    match codec {
        Codec::H264 => eAVEncH264VProfile_High.0 as u32,
        Codec::Hevc => eAVEncH265VProfile_Main_420_8.0 as u32,
    }
}

pub fn video_type(plan: &Plan) -> Result<IMFMediaType> {
    let kind = frames_type(plan, &subtype(plan.codec))?;
    unsafe {
        kind.SetUINT32(&MF_MT_AVG_BITRATE, plan.bitrate())?;
        kind.SetUINT32(&MF_MT_MPEG2_PROFILE, profile(plan.codec))?;
    }
    Ok(kind)
}

/// Frames of `plan`'s size and rate in `format`: what goes into the encoder.
pub fn frames_type(plan: &Plan, format: &GUID) -> Result<IMFMediaType> {
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, format)?;
        kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        kind.SetUINT64(&MF_MT_FRAME_SIZE, pack(plan.width, plan.height))?;
        kind.SetUINT64(&MF_MT_FRAME_RATE, pack(plan.fps, 1))?;
        kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
        Ok(kind)
    }
}

fn sound_type(format: &GUID) -> Result<IMFMediaType> {
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        kind.SetGUID(&MF_MT_SUBTYPE, format)?;
        kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
        kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, CHANNELS as u32)?;
        Ok(kind)
    }
}

/// The track as the island mixes it.
pub fn pcm_type() -> Result<IMFMediaType> {
    let kind = sound_type(&MFAudioFormat_PCM)?;
    unsafe {
        kind.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, CHANNELS as u32 * 2)?;
        kind.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, RATE * CHANNELS as u32 * 2)?;
    }
    Ok(kind)
}

pub fn aac_type() -> Result<IMFMediaType> {
    let kind = sound_type(&MFAudioFormat_AAC)?;
    unsafe { kind.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, SOUND_BITRATE / 8)? };
    Ok(kind)
}

/// Interleaved `samples` as a sample that starts `first` sound frames into the track.
/// `None` — not a whole frame.
pub fn pcm_sample(samples: &[i16], first: u64) -> Result<Option<IMFSample>> {
    let frames = (samples.len() / CHANNELS) as u64;
    if frames == 0 {
        return Ok(None);
    }
    let bytes = (samples.len() * 2) as u32;
    unsafe {
        let buffer = MFCreateMemoryBuffer(bytes)?;
        let mut target = std::ptr::null_mut();
        buffer.Lock(&mut target, None, None)?;
        std::ptr::copy_nonoverlapping(samples.as_ptr() as *const u8, target, bytes as usize);
        buffer.Unlock()?;
        buffer.SetCurrentLength(bytes)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        let start = time_of(first);
        sample.SetSampleTime(start as i64)?;
        sample.SetSampleDuration((time_of(first + frames) - start) as i64)?;
        Ok(Some(sample))
    }
}

/// Not every video card encodes HEVC: a video in H.264 beats none. `plan` is left with the
/// codec that opened; `fell_back` hears why HEVC didn't.
pub fn open_encoder<E>(
    plan: &mut Plan,
    mut open: impl FnMut(&Plan) -> Result<E>,
    fell_back: impl FnOnce(Failed),
) -> std::result::Result<E, Failed> {
    match open(plan) {
        Err(e) if plan.codec == Codec::Hevc => {
            fell_back(e.into());
            plan.codec = Codec::H264;
            step(open(plan), Cause::Unsupported)
        }
        opened => step(opened, Cause::Unsupported),
    }
}
