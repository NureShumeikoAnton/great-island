//! A cut of the ring written as an MP4, without encoding again: the sink writer takes the
//! encoded frames as they are and only puts them into the file.
//!
//! The stream types travel to the writing thread as blobs: a media type is a COM object of the
//! thread that made it.

use super::{
    super::{
        annexb::parameter_sets,
        ring::{Cut, Kind},
    },
    store::Reader,
};
use crate::{capture::video::Codec, fault::Failed};
use std::path::Path;
use windows::{
    Win32::Media::MediaFoundation::{
        IMFAttributes, IMFByteStream, IMFMediaType, MF_MT_MPEG_SEQUENCE_HEADER,
        MF_TRANSCODE_CONTAINERTYPE, MFCreateAttributes, MFCreateMediaType, MFCreateMemoryBuffer,
        MFCreateSample, MFCreateSinkWriterFromURL, MFGetAttributesAsBlob,
        MFGetAttributesAsBlobSize, MFInitAttributesFromBlob, MFSampleExtension_CleanPoint,
        MFTranscodeContainerType_MPEG4,
    },
    core::{Error, HSTRING, Result},
};

/// A media type packed to cross threads.
#[derive(Clone)]
pub struct TypeBlob(Vec<u8>);

impl TypeBlob {
    pub fn of(media: &IMFMediaType) -> Result<Self> {
        unsafe {
            let size = MFGetAttributesAsBlobSize(media)?;
            let mut bytes = vec![0; size as usize];
            MFGetAttributesAsBlob(media, &mut bytes)?;
            Ok(Self(bytes))
        }
    }

    fn open(&self) -> Result<IMFMediaType> {
        unsafe {
            let media = MFCreateMediaType()?;
            MFInitAttributesFromBlob(&media, &self.0)?;
            Ok(media)
        }
    }
}

/// The picture's type with its parameter sets: an encoder that keeps them out of its type has
/// them at the head of a keyframe, `first_key`.
pub fn video_type(media: &IMFMediaType, codec: Codec, first_key: &[u8]) -> Result<TypeBlob> {
    unsafe {
        if media.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER).is_err()
            && let Some(sets) = parameter_sets(first_key, codec)
        {
            media.SetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &sets)?;
        }
    }
    TypeBlob::of(media)
}

/// Writes `cut` into `path`; its bytes are in the ring's folder `dir`.
pub fn write(
    path: &Path,
    cut: &Cut,
    video: &TypeBlob,
    audio: &TypeBlob,
    dir: &Path,
) -> std::result::Result<(), Failed> {
    let mut reader = Reader::new(dir);
    unsafe {
        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 1)?;
        let attrs = attrs.ok_or_else(Error::empty)?;
        attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
        let writer =
            MFCreateSinkWriterFromURL(&HSTRING::from(path), None::<&IMFByteStream>, &attrs)?;
        // The same type in and out: the writer passes the frames through.
        let video = video.open()?;
        let picture = writer.AddStream(&video)?;
        writer.SetInputMediaType(picture, &video, None::<&IMFAttributes>)?;
        let audio = audio.open()?;
        let sound = writer.AddStream(&audio)?;
        writer.SetInputMediaType(sound, &audio, None::<&IMFAttributes>)?;
        writer.BeginWriting()?;

        let frames: Vec<u64> = cut
            .packets
            .iter()
            .filter(|p| p.kind == Kind::Video)
            .map(|p| p.time)
            .collect();
        let mut frame = 0;
        for packet in &cut.packets {
            let bytes = reader.read(packet.spot)?;
            let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
            let mut target = std::ptr::null_mut();
            buffer.Lock(&mut target, None, None)?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), target, bytes.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(packet.time.saturating_sub(cut.start) as i64)?;
            let stream = match packet.kind {
                Kind::Video => {
                    // A frame lasts until the next one; the last one until the clip's end.
                    frame += 1;
                    let next = frames.get(frame).copied().unwrap_or(cut.end);
                    sample.SetSampleDuration(next.saturating_sub(packet.time).max(1) as i64)?;
                    if packet.key {
                        sample.SetUINT32(&MFSampleExtension_CleanPoint, 1)?;
                    }
                    picture
                }
                Kind::Audio => {
                    sample.SetSampleDuration(packet.duration as i64)?;
                    sound
                }
            };
            writer.WriteSample(stream, &sample)?;
        }
        writer.Finalize()?;
    }
    Ok(())
}
