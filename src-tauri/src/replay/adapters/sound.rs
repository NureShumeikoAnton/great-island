//! The replay's sound encoder: Windows' AAC encoder (a Media Foundation transform on the
//! processor), PCM in, AAC frames out, each with its recorded time.

use super::video::Encoded;
use crate::capture::{
    adapters::encode::{aac_type, pcm_sample, pcm_type},
    sound::CHANNELS,
};
use std::mem::ManuallyDrop;
use windows::{
    Win32::{
        Media::MediaFoundation::{
            AACMFTEncoder, IMFMediaType, IMFTransform, MF_E_TRANSFORM_NEED_MORE_INPUT,
            MF_MT_AAC_PAYLOAD_TYPE, MFCreateMemoryBuffer, MFCreateSample,
            MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_START_OF_STREAM,
            MFT_OUTPUT_DATA_BUFFER,
        },
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    },
    core::Result,
};

pub struct SoundEncoder {
    transform: IMFTransform,
    /// Sound frames handed in so far: their count gives the time of the next ones.
    frames: u64,
    out_size: u32,
}

impl SoundEncoder {
    pub fn new() -> Result<Self> {
        unsafe {
            let transform: IMFTransform =
                CoCreateInstance(&AACMFTEncoder, None, CLSCTX_INPROC_SERVER)?;
            // The AAC encoder takes its input type first.
            transform.SetInputType(0, &pcm_type()?, 0)?;
            let output = aac_type()?;
            // Raw AAC frames, as an MP4 keeps them.
            output.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
            transform.SetOutputType(0, &output, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            let out_size = transform.GetOutputStreamInfo(0)?.cbSize.max(4096);
            Ok(Self {
                transform,
                frames: 0,
                out_size,
            })
        }
    }

    /// Interleaved samples that follow the ones already handed in; the frames ready by now.
    pub fn put(&mut self, samples: &[i16]) -> Result<Vec<Encoded>> {
        let Some(sample) = pcm_sample(samples, self.frames)? else {
            return Ok(Vec::new());
        };
        unsafe { self.transform.ProcessInput(0, &sample, 0)? };
        self.frames += (samples.len() / CHANNELS) as u64;
        let mut out = Vec::new();
        while let Some(frame) = self.output()? {
            out.push(frame);
        }
        Ok(out)
    }

    pub fn output_type(&self) -> Result<IMFMediaType> {
        unsafe { self.transform.GetOutputCurrentType(0) }
    }

    fn output(&mut self) -> Result<Option<Encoded>> {
        let sample = unsafe {
            let sample = MFCreateSample()?;
            sample.AddBuffer(&MFCreateMemoryBuffer(self.out_size)?)?;
            sample
        };
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: 0,
            pSample: ManuallyDrop::new(Some(sample.clone())),
            dwStatus: 0,
            pEvents: ManuallyDrop::new(None),
        }];
        let mut status = 0;
        let result = unsafe { self.transform.ProcessOutput(0, &mut buffers, &mut status) };
        // SAFETY: each field is taken out once.
        unsafe {
            ManuallyDrop::drop(&mut buffers[0].pSample);
            ManuallyDrop::drop(&mut buffers[0].pEvents);
        }
        match result {
            Ok(()) => unsafe {
                let buffer = sample.ConvertToContiguousBuffer()?;
                let mut data = std::ptr::null_mut();
                let mut len = 0u32;
                buffer.Lock(&mut data, None, Some(&mut len))?;
                let bytes = std::slice::from_raw_parts(data, len as usize).to_vec();
                buffer.Unlock()?;
                if bytes.is_empty() {
                    return Ok(None);
                }
                Ok(Some(Encoded {
                    bytes,
                    time: sample.GetSampleTime()?.max(0) as u64,
                    duration: sample.GetSampleDuration()?.max(0) as u64,
                    key: true,
                }))
            },
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(None),
            Err(e) => Err(e),
        }
    }
}
