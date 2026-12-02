//! The replay's picture encoder: the video card's own H.264 or HEVC encoder (a hardware Media
//! Foundation transform), fed frames converted on the card, giving encoded frames back.
//!
//! The recording hands its frames to a sink writer that encodes and writes the file in one
//! step; the replay needs the encoded frames themselves, to keep them in its ring and cut a
//! clip without encoding again.
//!
//! A frame of the video's size goes BGRA → NV12 (the encoder's) by the card's video processor.
//! A keyframe every second, no B-frames: a clip can start on any keyframe, and frames come out
//! in the order they went in.

use crate::capture::{
    adapters::encode::{QUALITY, frames_type, subtype, video_type},
    video::{Codec, Plan, SECOND},
};
use std::mem::ManuallyDrop;
use windows::{
    Win32::{
        Graphics::{
            Direct3D11::{
                D3D11_BIND_FLAG, D3D11_BIND_RENDER_TARGET, D3D11_BIND_VIDEO_ENCODER,
                D3D11_TEX2D_VPIV, D3D11_TEX2D_VPOV, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_COLOR_SPACE,
                D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
                D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC,
                D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0, D3D11_VIDEO_PROCESSOR_STREAM,
                D3D11_VIDEO_USAGE_OPTIMAL_SPEED, D3D11_VPIV_DIMENSION_TEXTURE2D,
                D3D11_VPOV_DIMENSION_TEXTURE2D, ID3D11Device, ID3D11Texture2D,
                ID3D11VideoContext, ID3D11VideoDevice, ID3D11VideoProcessor,
                ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorInputView,
                ID3D11VideoProcessorOutputView,
            },
            Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC},
        },
        Media::MediaFoundation::{
            CODECAPI_AVEncCommonQuality, CODECAPI_AVEncCommonRateControlMode,
            CODECAPI_AVEncMPVDefaultBPictureCount, CODECAPI_AVEncMPVGOPSize,
            CODECAPI_AVEncVideoForceKeyFrame, CODECAPI_AVLowLatencyMode, ICodecAPI, IMF2DBuffer,
            IMFActivate, IMFDXGIDeviceManager, IMFMediaEventGenerator, IMFMediaType, IMFSample,
            IMFTransform, METransformHaveOutput, METransformNeedInput, MF_E_NO_EVENTS_AVAILABLE,
            MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE, MF_EVENT_FLAG_NO_WAIT,
            MF_TRANSFORM_ASYNC, MF_TRANSFORM_ASYNC_UNLOCK, MFCreateDXGISurfaceBuffer,
            MFCreateMemoryBuffer, MFCreateSample, MFMediaType_Video,
            MFSampleExtension_CleanPoint, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG,
            MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER, MFT_FRIENDLY_NAME_Attribute,
            MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
            MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER,
            MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES,
            MFT_OUTPUT_STREAM_PROVIDES_SAMPLES, MFT_REGISTER_TYPE_INFO, MFTEnumEx,
            MFVideoFormat_NV12, eAVEncCommonRateControlMode_Quality,
        },
        System::{Com::CoTaskMemFree, Variant::VARIANT},
    },
    core::{Error, GUID, Interface, PWSTR, Result},
};

/// A frame as the encoder gave it: Annex B bytes, recorded time.
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub time: u64,
    pub duration: u64,
    pub key: bool,
}

pub struct VideoEncoder {
    transform: IMFTransform,
    events: IMFMediaEventGenerator,
    api: Option<ICodecAPI>,
    convert: Convert,
    /// Inputs the encoder asked for and has not got yet.
    need: u32,
    ready: Vec<Encoded>,
    /// The encoder hands out its own samples; otherwise each output takes one of this size.
    own_samples: Option<u32>,
    duration: u64,
    pub name: String,
}

/// The hardware encoders for `codec` by their names, the best first.
pub fn encoders(codec: Codec) -> Result<Vec<String>> {
    Ok(listed(codec)?.iter().map(friendly_name).collect())
}

/// The hardware encoders for `codec`, the best first. Each comes activated; the caller keeps
/// the first that takes its device.
fn hardware(codec: Codec) -> Result<Vec<(IMFTransform, String)>> {
    Ok(listed(codec)?
        .into_iter()
        .filter_map(|activate| {
            let transform = unsafe { activate.ActivateObject::<IMFTransform>() }.ok()?;
            Some((transform, friendly_name(&activate)))
        })
        .collect())
}

fn listed(codec: Codec) -> Result<Vec<IMFActivate>> {
    let input = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_NV12,
    };
    let output = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: subtype(codec),
    };
    let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG(MFT_ENUM_FLAG_HARDWARE.0 | MFT_ENUM_FLAG_SORTANDFILTER.0),
            Some(&input),
            Some(&output),
            &mut list,
            &mut count,
        )?;
        if list.is_null() {
            return Ok(Vec::new());
        }
        // SAFETY: MFTEnumEx hands over an array of `count` references; each is taken out once
        // and the array itself is freed by its allocator.
        let activates: Vec<Option<IMFActivate>> = (0..count as usize)
            .map(|i| std::ptr::read(list.add(i)))
            .collect();
        CoTaskMemFree(Some(list as *const _));
        Ok(activates.into_iter().flatten().collect())
    }
}

fn friendly_name(activate: &IMFActivate) -> String {
    unsafe {
        let mut text = PWSTR::null();
        let mut len = 0;
        if activate
            .GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut text, &mut len)
            .is_err()
        {
            return String::new();
        }
        let name = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as *const _));
        name
    }
}

fn set(api: &ICodecAPI, key: &GUID, value: VARIANT) {
    // Each setting is a wish: an encoder that lacks one keeps its default.
    let _ = unsafe { api.SetValue(key, &value) };
}

impl VideoEncoder {
    pub fn new(device: &ID3D11Device, manager: &IMFDXGIDeviceManager, plan: &Plan) -> Result<Self> {
        let convert = Convert::new(device, (plan.width, plan.height), plan.fps)?;
        let mut last = Error::empty();
        for (transform, name) in hardware(plan.codec)? {
            match open(&transform, manager, plan) {
                Ok(()) => unsafe {
                    let events = transform.cast::<IMFMediaEventGenerator>()?;
                    let info = transform.GetOutputStreamInfo(0)?;
                    let provides = (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0
                        | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0)
                        as u32;
                    let own_samples = (info.dwFlags & provides == 0).then_some(info.cbSize);
                    return Ok(Self {
                        api: transform.cast::<ICodecAPI>().ok(),
                        transform,
                        events,
                        convert,
                        need: 0,
                        ready: Vec::new(),
                        own_samples,
                        duration: SECOND / u64::from(plan.fps.max(1)),
                        name,
                    });
                },
                // An encoder of another video card refuses this one's device: the next one.
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// `frame` (BGRA, the video's size) at `time`; `key`: this one starts a keyframe.
    /// `false` — the encoder is busy and the frame is dropped.
    pub fn put(&mut self, frame: &ID3D11Texture2D, time: u64, key: bool) -> Result<bool> {
        self.pump()?;
        if self.need == 0 {
            return Ok(false);
        }
        let nv12 = self.convert.run(frame)?;
        unsafe {
            let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &nv12, 0, false)?;
            // A DXGI buffer starts empty: the encoder would drop it.
            let length = buffer.cast::<IMF2DBuffer>()?.GetContiguousLength()?;
            buffer.SetCurrentLength(length)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time as i64)?;
            sample.SetSampleDuration(self.duration as i64)?;
            if key && let Some(api) = &self.api {
                set(api, &CODECAPI_AVEncVideoForceKeyFrame, VARIANT::from(1u32));
            }
            self.transform.ProcessInput(0, &sample, 0)?;
        }
        self.need -= 1;
        Ok(true)
    }

    pub fn take(&mut self) -> Result<Vec<Encoded>> {
        self.pump()?;
        Ok(std::mem::take(&mut self.ready))
    }

    pub fn output_type(&self) -> Result<IMFMediaType> {
        unsafe { self.transform.GetOutputCurrentType(0) }
    }

    fn pump(&mut self) -> Result<()> {
        loop {
            let event = match unsafe { self.events.GetEvent(MF_EVENT_FLAG_NO_WAIT) } {
                Ok(event) => event,
                Err(e) if e.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(()),
                Err(e) => return Err(e),
            };
            let kind = unsafe { event.GetType()? };
            if kind == METransformNeedInput.0 as u32 {
                self.need += 1;
            } else if kind == METransformHaveOutput.0 as u32
                && let Some(frame) = self.output()?
            {
                self.ready.push(frame);
            }
        }
    }

    fn output(&mut self) -> Result<Option<Encoded>> {
        let given = match self.own_samples {
            Some(size) => unsafe {
                let sample = MFCreateSample()?;
                sample.AddBuffer(&MFCreateMemoryBuffer(size.max(1))?)?;
                Some(sample)
            },
            None => None,
        };
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: 0,
            pSample: ManuallyDrop::new(given),
            dwStatus: 0,
            pEvents: ManuallyDrop::new(None),
        }];
        let mut status = 0;
        let result = unsafe { self.transform.ProcessOutput(0, &mut buffers, &mut status) };
        // SAFETY: each field is taken out once; the transform has added a reference to what
        // it handed over.
        let (sample, _events) = unsafe {
            (
                ManuallyDrop::take(&mut buffers[0].pSample),
                ManuallyDrop::take(&mut buffers[0].pEvents),
            )
        };
        match result {
            Ok(()) => sample.map(|s| self.encoded(&s)).transpose(),
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                unsafe {
                    let changed = self.transform.GetOutputAvailableType(0, 0)?;
                    self.transform.SetOutputType(0, &changed, 0)?;
                }
                Ok(None)
            }
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn encoded(&self, sample: &IMFSample) -> Result<Encoded> {
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer()?;
            let mut data = std::ptr::null_mut();
            let mut len = 0u32;
            buffer.Lock(&mut data, None, Some(&mut len))?;
            let bytes = std::slice::from_raw_parts(data, len as usize).to_vec();
            buffer.Unlock()?;
            Ok(Encoded {
                bytes,
                time: sample.GetSampleTime()?.max(0) as u64,
                duration: sample
                    .GetSampleDuration()
                    .map_or(self.duration, |d| d.max(0) as u64),
                key: sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0,
            })
        }
    }
}

fn open(transform: &IMFTransform, manager: &IMFDXGIDeviceManager, plan: &Plan) -> Result<()> {
    unsafe {
        let attrs = transform.GetAttributes()?;
        // A hardware encoder is asynchronous and locked until the caller says it knows that.
        if attrs.GetUINT32(&MF_TRANSFORM_ASYNC).unwrap_or(0) != 0 {
            attrs.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
        }
        transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)?;
        if let Ok(api) = transform.cast::<ICodecAPI>() {
            set(&api, &CODECAPI_AVEncMPVGOPSize, VARIANT::from(plan.fps));
            set(&api, &CODECAPI_AVEncMPVDefaultBPictureCount, VARIANT::from(0u32));
            set(&api, &CODECAPI_AVLowLatencyMode, VARIANT::from(true));
            set(
                &api,
                &CODECAPI_AVEncCommonRateControlMode,
                VARIANT::from(eAVEncCommonRateControlMode_Quality.0 as u32),
            );
            set(&api, &CODECAPI_AVEncCommonQuality, VARIANT::from(QUALITY));
        }
        // An encoder takes its output type first: the input it accepts depends on it.
        transform.SetOutputType(0, &video_type(plan)?, 0)?;
        transform.SetInputType(0, &frames_type(plan, &MFVideoFormat_NV12)?, 0)?;

        transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0)?;
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
        Ok(())
    }
}

/// BGRA → NV12, on the video card.
struct Convert {
    device: ID3D11Device,
    video: ID3D11VideoDevice,
    context: ID3D11VideoContext,
    processor: ID3D11VideoProcessor,
    kinds: ID3D11VideoProcessorEnumerator,
    /// The view of the one texture frames come in: made at the first frame.
    input: Option<(ID3D11Texture2D, ID3D11VideoProcessorInputView)>,
    size: (u32, u32),
    bind: D3D11_BIND_FLAG,
}

impl Convert {
    fn new(device: &ID3D11Device, size: (u32, u32), fps: u32) -> Result<Self> {
        unsafe {
            let video = device.cast::<ID3D11VideoDevice>()?;
            let context = device.GetImmediateContext()?.cast::<ID3D11VideoContext>()?;
            let rate = DXGI_RATIONAL {
                Numerator: fps,
                Denominator: 1,
            };
            let kinds = video.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: rate,
                InputWidth: size.0,
                InputHeight: size.1,
                OutputFrameRate: rate,
                OutputWidth: size.0,
                OutputHeight: size.1,
                Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
            })?;
            let processor = video.CreateVideoProcessor(&kinds, 0)?;
            context.VideoProcessorSetStreamFrameFormat(
                &processor,
                0,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            );
            // The screen is full-range RGB; the video BT.709 in the studio range, as players
            // expect from H.264 without a note in the stream.
            context.VideoProcessorSetStreamColorSpace(
                &processor,
                0,
                &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 },
            );
            context.VideoProcessorSetOutputColorSpace(
                &processor,
                &D3D11_VIDEO_PROCESSOR_COLOR_SPACE {
                    // YCbCr_Matrix = BT.709 (bit 2), Nominal_Range = 16–235 (bits 4–5).
                    _bitfield: (1 << 2) | (1 << 4),
                },
            );
            Ok(Self {
                device: device.clone(),
                video,
                context,
                processor,
                kinds,
                input: None,
                size,
                bind: D3D11_BIND_FLAG(D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_VIDEO_ENCODER.0),
            })
        }
    }

    /// A new texture each frame: the encoder may still be reading the previous ones.
    fn run(&mut self, frame: &ID3D11Texture2D) -> Result<ID3D11Texture2D> {
        unsafe {
            let input = match &self.input {
                Some((texture, view)) if texture == frame => view.clone(),
                _ => {
                    let mut view = None;
                    self.video.CreateVideoProcessorInputView(
                        frame,
                        &self.kinds,
                        &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                            FourCC: 0,
                            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                            Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                                Texture2D: D3D11_TEX2D_VPIV {
                                    MipSlice: 0,
                                    ArraySlice: 0,
                                },
                            },
                        },
                        Some(&mut view),
                    )?;
                    let view = view.ok_or_else(Error::empty)?;
                    self.input = Some((frame.clone(), view.clone()));
                    view
                }
            };
            let out = self.texture()?;
            let mut view: Option<ID3D11VideoProcessorOutputView> = None;
            self.video.CreateVideoProcessorOutputView(
                &out,
                &self.kinds,
                &D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                    Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                        Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
                    },
                },
                Some(&mut view),
            )?;
            let view = view.ok_or_else(Error::empty)?;
            let stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: ManuallyDrop::new(Some(input)),
                ..Default::default()
            };
            let mut streams = [stream];
            let blt = self
                .context
                .VideoProcessorBlt(&self.processor, &view, 0, &streams);
            // SAFETY: the stream's reference to the input view was put there above and is
            // released once.
            ManuallyDrop::drop(&mut streams[0].pInputSurface);
            blt?;
            Ok(out)
        }
    }

    fn texture(&mut self) -> Result<ID3D11Texture2D> {
        let mut desc = D3D11_TEXTURE2D_DESC {
            Width: self.size.0,
            Height: self.size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_NV12,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: self.bind.0 as u32,
            ..Default::default()
        };
        let mut texture = None;
        let made = unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) };
        if made.is_err() && self.bind != D3D11_BIND_RENDER_TARGET {
            // Not every driver takes the encoder's bind flag with a render target.
            self.bind = D3D11_BIND_RENDER_TARGET;
            desc.BindFlags = self.bind.0 as u32;
            unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture))? };
        } else {
            made?;
        }
        texture.ok_or_else(Error::empty)
    }
}
