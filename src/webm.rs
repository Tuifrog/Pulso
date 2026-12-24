//! Local transform for WebM tracks. Decode directly into MF buffers, one packet
//! at a time. Opus and unrelated streams keep their existing Windows pipeline.
#![allow(non_snake_case)]
use std::{
    ffi::c_void,
    mem::ManuallyDrop,
    ptr::{null_mut, NonNull},
    sync::Mutex,
};
use windows::{
    core::{implement, Ref, Result, GUID},
    Win32::{
        Foundation::{E_INVALIDARG, E_NOTIMPL, E_POINTER},
        Media::MediaFoundation::*,
    },
};

extern "C" {
    fn pulso_vpx_new(vp9: i32, w: u32, h: u32, threads: u32) -> *mut c_void;
    fn pulso_vpx_free(p: *mut c_void);
    fn pulso_vpx_reset(p: *mut c_void) -> i32;
    fn pulso_vpx_decode(p: *mut c_void, b: *const u8, n: u32, out: *mut u8, cap: u32) -> i32;
    fn pulso_vorbis_new(data: *const u8, n: u32, rate: u32, ch: u32) -> *mut c_void;
    fn pulso_vorbis_free(p: *mut c_void);
    fn pulso_vorbis_reset(p: *mut c_void) -> i32;
    fn pulso_vorbis_decode(p: *mut c_void, b: *const u8, n: u32, out: *mut u8, cap: u32) -> i32;
}

#[cfg(test)]
pub static FRAMES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
pub static PCM: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct State {
    codec: NonNull<c_void>,
    subtype: GUID,
    input: IMFMediaType,
    output: IMFMediaType,
    input_set: bool,
    output_set: bool,
    rate: u32,
    capacity: u32,
    frame_time: i64,
    next: i64,
    pending: Option<IMFSample>,
}
// Each codec is exclusively owned by a single mutex. MF buffers and media
// types are free threaded. No raw frame reference escapes a decode call.
unsafe impl Send for State {}
impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            if self.rate == 0 {
                pulso_vpx_free(self.codec.as_ptr())
            } else {
                pulso_vorbis_free(self.codec.as_ptr())
            }
        }
    }
}
impl State {
    unsafe fn new(mt: &IMFMediaType, subtype: GUID) -> Result<Self> {
        let mut rate = 0;
        let (output, capacity, frame_time, codec) = if subtype == MFAudioFormat_Vorbis {
            rate = mt.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
            let ch = mt.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?;
            let n = mt.GetBlobSize(&MF_MT_USER_DATA)?;
            if !(8000..=192000).contains(&rate)
                || !(1..=2).contains(&ch)
                || !(24..=1048576).contains(&n)
            {
                return Err(MF_E_INVALIDMEDIATYPE.into());
            }
            let mut data = vec![0; n as usize];
            mt.GetBlob(&MF_MT_USER_DATA, &mut data, None)?;
            (
                crate::ac3::pcm_type(rate)?,
                8192 * 4,
                0,
                pulso_vorbis_new(data.as_ptr(), n, rate, ch),
            )
        } else {
            let size = mt.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (w, h) = ((size >> 32) as u32, size as u32);
            if !(2..=8192).contains(&w) || !(2..=4320).contains(&h) || (w | h) & 1 != 0 {
                return Err(MF_E_INVALIDMEDIATYPE.into());
            }
            let cap = w * h * 3 / 2;
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
            t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as _)?;
            t.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
            t.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
            t.SetUINT32(&MF_MT_DEFAULT_STRIDE, w)?;
            t.SetUINT32(&MF_MT_SAMPLE_SIZE, cap)?;
            for key in [
                MF_MT_VIDEO_PRIMARIES,
                MF_MT_TRANSFER_FUNCTION,
                MF_MT_YUV_MATRIX,
                MF_MT_VIDEO_NOMINAL_RANGE,
            ] {
                if let Ok(v) = mt.GetUINT32(&key) {
                    t.SetUINT32(&key, v)?
                }
            }
            let ratio = |key: &GUID, default: u64| {
                mt.GetUINT64(key)
                    .ok()
                    .filter(|x| (x >> 32) > 0 && *x as u32 != 0)
                    .unwrap_or(default)
            };
            let fps = ratio(&MF_MT_FRAME_RATE, (30 << 32) | 1);
            t.SetUINT64(&MF_MT_FRAME_RATE, fps)?;
            t.SetUINT64(
                &MF_MT_PIXEL_ASPECT_RATIO,
                ratio(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1),
            )?;
            let frame_time = 10_000_000i64 * i64::from(fps as u32) / ((fps >> 32) as i64);
            let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4)) as u32;
            (
                t,
                cap,
                frame_time.max(1),
                pulso_vpx_new(i32::from(subtype == MFVideoFormat_VP90), w, h, threads),
            )
        };
        Ok(Self {
            codec: NonNull::new(codec).ok_or(MF_E_INVALIDMEDIATYPE)?,
            subtype,
            input: mt.clone(),
            output,
            input_set: true,
            output_set: true,
            rate,
            capacity,
            frame_time,
            next: 0,
            pending: None,
        })
    }
    unsafe fn reset(&mut self) -> Result<()> {
        self.pending = None;
        self.next = 0;
        let ok = if self.rate == 0 {
            pulso_vpx_reset(self.codec.as_ptr())
        } else {
            pulso_vorbis_reset(self.codec.as_ptr())
        };
        if ok == 0 {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        Ok(())
    }
    unsafe fn decode(&mut self, input: &IMFSample) -> Result<()> {
        if self.pending.is_some() {
            return Err(MF_E_NOTACCEPTING.into());
        }
        if !self.input_set || !self.output_set {
            return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into());
        }
        let src = input.ConvertToContiguousBuffer()?;
        let mut n = src.GetCurrentLength()?;
        if n == 0 {
            return Ok(());
        }
        if n > 64 * 1024 * 1024 {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        let dst = MFCreateMemoryBuffer(self.capacity)?;
        let (mut a, mut b) = (null_mut(), null_mut());
        src.Lock(&mut a, None, Some(&mut n))?;
        if let Err(e) = dst.Lock(&mut b, None, None) {
            let _ = src.Unlock();
            return Err(e);
        }
        let size = if self.rate == 0 {
            pulso_vpx_decode(self.codec.as_ptr(), a, n, b, self.capacity)
        } else {
            pulso_vorbis_decode(self.codec.as_ptr(), a, n, b, self.capacity)
        };
        let unlock = dst.Unlock();
        src.Unlock()?;
        unlock?;
        if size < 0 {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        if size == 0 {
            return Ok(());
        }
        dst.SetCurrentLength(size as u32)?;
        let out = MFCreateSample()?;
        out.AddBuffer(&dst)?;
        let time = input.GetSampleTime().unwrap_or(self.next);
        let duration = if self.rate == 0 {
            #[cfg(test)]
            FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            out.SetUINT32(&MFSampleExtension_CleanPoint, 1)?;
            input
                .GetSampleDuration()
                .ok()
                .filter(|&d| d > 0)
                .unwrap_or(self.frame_time)
        } else {
            #[cfg(test)]
            PCM.fetch_add(size as usize, std::sync::atomic::Ordering::Relaxed);
            i64::from(size / 4) * 10_000_000 / i64::from(self.rate)
        };
        out.SetSampleTime(time)?;
        out.SetSampleDuration(duration)?;
        if input
            .GetUINT32(&MFSampleExtension_Discontinuity)
            .unwrap_or(0)
            != 0
        {
            out.SetUINT32(&MFSampleExtension_Discontinuity, 1)?;
        }
        self.next = time.saturating_add(duration);
        self.pending = Some(out);
        Ok(())
    }
}
#[implement(IMFTransform)]
struct Transform {
    state: Mutex<State>,
}
impl Transform_Impl {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}
fn put<T>(p: *mut T, value: T) -> Result<()> {
    if p.is_null() {
        return Err(E_POINTER.into());
    }
    unsafe { p.write(value) }
    Ok(())
}
impl IMFTransform_Impl for Transform_Impl {
    fn GetStreamLimits(&self, a: *mut u32, b: *mut u32, c: *mut u32, d: *mut u32) -> Result<()> {
        for p in [a, b, c, d] {
            put(p, 1)?
        }
        Ok(())
    }
    fn GetStreamCount(&self, a: *mut u32, b: *mut u32) -> Result<()> {
        put(a, 1)?;
        put(b, 1)
    }
    fn GetStreamIDs(&self, _: u32, _: *mut u32, _: u32, _: *mut u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetInputStreamInfo(&self, _: u32, p: *mut MFT_INPUT_STREAM_INFO) -> Result<()> {
        put(
            p,
            MFT_INPUT_STREAM_INFO {
                dwFlags: MFT_INPUT_STREAM_DOES_NOT_ADDREF.0 as u32,
                cbSize: 1,
                ..Default::default()
            },
        )
    }
    fn GetOutputStreamInfo(&self, _: u32) -> Result<MFT_OUTPUT_STREAM_INFO> {
        Ok(MFT_OUTPUT_STREAM_INFO {
            dwFlags: (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_WHOLE_SAMPLES.0)
                as _,
            cbSize: self.state().capacity,
            cbAlignment: 0,
        })
    }
    fn GetAttributes(&self) -> Result<IMFAttributes> {
        Err(E_NOTIMPL.into())
    }
    fn GetInputStreamAttributes(&self, _: u32) -> Result<IMFAttributes> {
        Err(E_NOTIMPL.into())
    }
    fn GetOutputStreamAttributes(&self, _: u32) -> Result<IMFAttributes> {
        Err(E_NOTIMPL.into())
    }
    fn DeleteInputStream(&self, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn AddInputStreams(&self, _: u32, _: *const u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetInputAvailableType(&self, _: u32, i: u32) -> Result<IMFMediaType> {
        if i != 0 {
            return Err(MF_E_NO_MORE_TYPES.into());
        }
        Ok(self.state().input.clone())
    }
    fn GetOutputAvailableType(&self, _: u32, i: u32) -> Result<IMFMediaType> {
        if i != 0 {
            return Err(MF_E_NO_MORE_TYPES.into());
        }
        Ok(self.state().output.clone())
    }
    fn SetInputType(&self, _: u32, t: Ref<IMFMediaType>, flags: u32) -> Result<()> {
        let mut s = self.state();
        if let Some(mt) = t.as_ref() {
            unsafe {
                if mt.GetGUID(&MF_MT_SUBTYPE)? != s.subtype
                    || (s.rate == 0
                        && mt.GetUINT64(&MF_MT_FRAME_SIZE)?
                            != s.input.GetUINT64(&MF_MT_FRAME_SIZE)?)
                    || (s.rate != 0
                        && (mt.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)? != s.rate
                            || mt.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?
                                != s.input.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?))
                {
                    return Err(MF_E_INVALIDMEDIATYPE.into());
                }
            }
        }
        if flags & 1 == 0 {
            s.input_set = t.as_ref().is_some();
        }
        Ok(())
    }
    fn SetOutputType(&self, _: u32, t: Ref<IMFMediaType>, flags: u32) -> Result<()> {
        let mut s = self.state();
        if let Some(mt) = t.as_ref() {
            unsafe {
                if mt.GetGUID(&MF_MT_SUBTYPE)? != s.output.GetGUID(&MF_MT_SUBTYPE)?
                    || (s.rate == 0
                        && mt.GetUINT64(&MF_MT_FRAME_SIZE)?
                            != s.output.GetUINT64(&MF_MT_FRAME_SIZE)?)
                    || (s.rate != 0
                        && (mt.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? != 2
                            || mt.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)? != 16
                            || mt.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)? != s.rate))
                {
                    return Err(MF_E_INVALIDMEDIATYPE.into());
                }
            }
        }
        if flags & 1 == 0 {
            s.output_set = t.as_ref().is_some();
        }
        Ok(())
    }
    fn GetInputCurrentType(&self, _: u32) -> Result<IMFMediaType> {
        let s = self.state();
        if !s.input_set {
            return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into());
        }
        Ok(s.input.clone())
    }
    fn GetOutputCurrentType(&self, _: u32) -> Result<IMFMediaType> {
        let s = self.state();
        if !s.output_set {
            return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into());
        }
        Ok(s.output.clone())
    }
    fn GetInputStatus(&self, _: u32) -> Result<u32> {
        Ok(u32::from(self.state().pending.is_none()))
    }
    fn GetOutputStatus(&self) -> Result<u32> {
        Ok(u32::from(self.state().pending.is_some()))
    }
    fn SetOutputBounds(&self, _: i64, _: i64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn ProcessEvent(&self, _: u32, _: Ref<IMFMediaEvent>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn ProcessMessage(&self, m: MFT_MESSAGE_TYPE, _: usize) -> Result<()> {
        if m == MFT_MESSAGE_COMMAND_FLUSH {
            unsafe { self.state().reset()? }
        }
        Ok(())
    }
    fn ProcessInput(&self, _: u32, sample: Ref<IMFSample>, _: u32) -> Result<()> {
        unsafe { self.state().decode(sample.ok()?) }
    }
    fn ProcessOutput(
        &self,
        _: u32,
        n: u32,
        out: *mut MFT_OUTPUT_DATA_BUFFER,
        status: *mut u32,
    ) -> Result<()> {
        if n != 1 || out.is_null() {
            return Err(E_INVALIDARG.into());
        }
        put(status, 0)?;
        let sample = self
            .state()
            .pending
            .take()
            .ok_or(MF_E_TRANSFORM_NEED_MORE_INPUT)?;
        unsafe {
            (*out).dwStatus = 0;
            (*out).pSample = ManuallyDrop::new(Some(sample));
        }
        Ok(())
    }
}

pub unsafe fn connect(
    top: &IMFTopology,
    input: &IMFTopologyNode,
    output: &IMFTopologyNode,
    mt: &IMFMediaType,
) -> Result<bool> {
    let Ok(sub) = mt.GetGUID(&MF_MT_SUBTYPE) else {
        return Ok(false);
    };
    if sub != MFVideoFormat_VP80 && sub != MFVideoFormat_VP90 && sub != MFAudioFormat_Vorbis {
        return Ok(false);
    }
    if sub == MFAudioFormat_Vorbis && mt.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? > 2 {
        return Ok(false);
    }
    // Leave non-4:2:0 profiles and odd-sized frames to native decoders.
    if sub == MFVideoFormat_VP90
        && mt
            .GetUINT32(&MF_MT_MPEG2_PROFILE)
            .is_ok_and(|profile| profile > 0)
    {
        return Ok(false);
    }
    if sub != MFAudioFormat_Vorbis && mt.GetUINT64(&MF_MT_FRAME_SIZE)? & 0x1_0000_0001 != 0 {
        return Ok(false);
    }
    let state = State::new(mt, sub)?;
    let format = state.output.clone();
    let dec: IMFTransform = Transform {
        state: Mutex::new(state),
    }
    .into();
    let node = MFCreateTopologyNode(MF_TOPOLOGY_TRANSFORM_NODE)?;
    // Request preroll from the preceding keyframe. Otherwise the session
    // discards reference frames after a seek and delivers only deltas.
    node.SetUINT32(&MF_TOPONODE_DECODER, 1)?;
    node.SetObject(&dec)?;
    node.SetInputPrefType(0, mt)?;
    node.SetOutputPrefType(0, &format)?;
    top.AddNode(&node)?;
    input.ConnectOutput(0, &node, 0)?;
    node.ConnectOutput(0, output, 0)?;
    Ok(true)
}
