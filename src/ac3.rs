//! Synchronous, in-process AC-3 transform. No system registration or temp media.
#![allow(non_snake_case)]
use filmcraft_ac3::{parse_header, Decoder};
use std::{mem::ManuallyDrop, ptr::null_mut, sync::Mutex};
use windows::{
    core::{implement, Error, Ref, Result},
    Win32::{
        Foundation::{E_INVALIDARG, E_NOTIMPL, E_POINTER},
        Media::MediaFoundation::*,
    },
};

#[cfg(test)]
pub static OUTPUT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
struct Audio {
    decoder: Decoder,
    rate: u32,
    bytes: Vec<u8>,
    pcm: Vec<i16>,
    pts: i64,
    input: Option<IMFMediaType>,
    output: Option<IMFMediaType>,
}
// Media Foundation media types are free threaded. All decoder state is mutex protected.
unsafe impl Send for Audio {}
impl Audio {
    fn new(rate: u32) -> Self {
        Self {
            decoder: Decoder::new(),
            rate,
            bytes: vec![],
            pcm: vec![],
            pts: 0,
            input: None,
            output: None,
        }
    }
    fn push(&mut self, data: &[u8], pts: Option<i64>) -> Result<()> {
        if self.bytes.is_empty() {
            if let Some(t) = pts {
                self.pts = t
            }
        }
        if data.len() > 131072 {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        self.bytes.extend_from_slice(data);
        let mut start = 0;
        while self.bytes.len() - start >= 8 {
            let buf = &self.bytes[start..];
            if !buf.starts_with(&[0x0b, 0x77]) {
                start += 1;
                continue;
            }
            let Ok(h) = parse_header(buf) else {
                start += 1;
                continue;
            };
            if h.frame_bytes == 0 || h.frame_bytes > 8192 {
                return Err(MF_E_INVALIDMEDIATYPE.into());
            }
            if h.frame_bytes > buf.len() {
                break;
            }
            start += h.frame_bytes;
            if !h.is_primary() {
                continue;
            }
            if h.sample_rate != self.rate {
                return Err(MF_E_INVALIDMEDIATYPE.into());
            }
            let decoded = self
                .decoder
                .decode(&buf[..h.frame_bytes])
                .map_err(|_| Error::from(MF_E_INVALIDMEDIATYPE))?;
            let ch = &decoded.channels;
            for j in 0..h.samples() {
                let at = |c: usize| ch.get(c).and_then(|v| v.get(j)).copied().unwrap_or(0.);
                let (mut l, mut r) = if h.acmod == 1 {
                    (at(0), at(0))
                } else {
                    (at(0), at(1))
                };
                if h.acmod >= 3 {
                    let center = h.acmod & 1 != 0;
                    let first = 2 + usize::from(center) + usize::from(h.lfeon);
                    if center {
                        l += 0.707 * at(2);
                        r += 0.707 * at(2)
                    }
                    if h.acmod >= 4 {
                        l += 0.707 * at(first);
                        r += 0.707 * at(first + usize::from(h.acmod >= 6))
                    }
                    let norm =
                        1.0 / (1.0 + 0.707 * (u8::from(center) + u8::from(h.acmod >= 4)) as f32);
                    l *= norm;
                    r *= norm;
                }
                self.pcm.extend([(l * 32767.) as i16, (r * 32767.) as i16]);
            }
        }
        self.bytes.drain(..start);
        Ok(())
    }
}
pub(crate) unsafe fn pcm_type(rate: u32) -> Result<IMFMediaType> {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
    t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
    for (k, v) in [
        (&MF_MT_AUDIO_NUM_CHANNELS, 2),
        (&MF_MT_AUDIO_BITS_PER_SAMPLE, 16),
        (&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate),
        (&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4),
        (&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 4 * rate),
        (&MF_MT_ALL_SAMPLES_INDEPENDENT, 1),
        (&MF_MT_AUDIO_CHANNEL_MASK, 3),
        (&MF_MT_FIXED_SIZE_SAMPLES, 1),
    ] {
        t.SetUINT32(k, v)?
    }
    Ok(t)
}
#[implement(IMFTransform)]
struct Transform {
    state: Mutex<Audio>,
}
impl Transform_Impl {
    fn state(&self) -> std::sync::MutexGuard<'_, Audio> {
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
            cbSize: 6144,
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
        self.GetInputCurrentType(0)
    }
    fn GetOutputAvailableType(&self, _: u32, i: u32) -> Result<IMFMediaType> {
        if i != 0 {
            return Err(MF_E_NO_MORE_TYPES.into());
        }
        unsafe { pcm_type(self.state().rate) }
    }
    fn SetInputType(&self, _: u32, t: Ref<IMFMediaType>, flags: u32) -> Result<()> {
        if let Some(mt) = t.as_ref() {
            unsafe {
                let sub = mt.GetGUID(&MF_MT_SUBTYPE)?;
                if sub != MFAudioFormat_Dolby_AC3 && sub != MFAudioFormat_Dolby_DDPlus {
                    return Err(MF_E_INVALIDMEDIATYPE.into());
                }
            }
        }
        if flags & 1 == 0 {
            self.state().input = t.cloned()
        }
        Ok(())
    }
    fn SetOutputType(&self, _: u32, t: Ref<IMFMediaType>, flags: u32) -> Result<()> {
        if let Some(mt) = t.as_ref() {
            unsafe {
                if mt.GetGUID(&MF_MT_SUBTYPE)? != MFAudioFormat_PCM
                    || mt.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? != 2
                    || mt.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)? != 16
                    || mt.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)? != self.state().rate
                {
                    return Err(MF_E_INVALIDMEDIATYPE.into());
                }
            }
        }
        if flags & 1 == 0 {
            self.state().output = t.cloned()
        }
        Ok(())
    }
    fn GetInputCurrentType(&self, _: u32) -> Result<IMFMediaType> {
        self.state()
            .input
            .clone()
            .ok_or(MF_E_TRANSFORM_TYPE_NOT_SET.into())
    }
    fn GetOutputCurrentType(&self, _: u32) -> Result<IMFMediaType> {
        self.state()
            .output
            .clone()
            .ok_or(MF_E_TRANSFORM_TYPE_NOT_SET.into())
    }
    fn GetInputStatus(&self, _: u32) -> Result<u32> {
        Ok(self.state().pcm.is_empty() as u32)
    }
    fn GetOutputStatus(&self) -> Result<u32> {
        Ok(u32::from(!self.state().pcm.is_empty()))
    }
    fn SetOutputBounds(&self, _: i64, _: i64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn ProcessEvent(&self, _: u32, _: Ref<IMFMediaEvent>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn ProcessMessage(&self, m: MFT_MESSAGE_TYPE, _: usize) -> Result<()> {
        if m == MFT_MESSAGE_COMMAND_FLUSH || m == MFT_MESSAGE_NOTIFY_START_OF_STREAM {
            let mut s = self.state();
            s.pcm.clear();
            s.bytes.clear();
            s.decoder.reset();
            s.pts = 0
        }
        Ok(())
    }
    fn ProcessInput(&self, _: u32, sample: Ref<IMFSample>, _: u32) -> Result<()> {
        unsafe {
            let mut s = self.state();
            if !s.pcm.is_empty() {
                return Err(MF_E_NOTACCEPTING.into());
            }
            let input = sample.ok()?;
            let pts = input.GetSampleTime().ok();
            let b = input.ConvertToContiguousBuffer()?;
            let mut ptr = null_mut();
            let mut n = 0;
            b.Lock(&mut ptr, None, Some(&mut n))?;
            let res = if n == 0 || ptr.is_null() {
                Ok(())
            } else {
                s.push(std::slice::from_raw_parts(ptr, n as usize), pts)
            };
            b.Unlock()?;
            res
        }
    }
    fn ProcessOutput(
        &self,
        _: u32,
        n: u32,
        out: *mut MFT_OUTPUT_DATA_BUFFER,
        status: *mut u32,
    ) -> Result<()> {
        unsafe {
            if n != 1 || out.is_null() {
                return Err(E_INVALIDARG.into());
            }
            put(status, 0)?;
            let mut s = self.state();
            if s.pcm.is_empty() {
                return Err(MF_E_TRANSFORM_NEED_MORE_INPUT.into());
            }
            let size = (s.pcm.len() * 2) as u32;
            let b = MFCreateMemoryBuffer(size)?;
            let mut p = null_mut();
            b.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(s.pcm.as_ptr().cast::<u8>(), p, size as usize);
            b.Unlock()?;
            b.SetCurrentLength(size)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&b)?;
            let len = (size as i64 / 4) * 10_000_000 / s.rate as i64;
            sample.SetSampleTime(s.pts)?;
            sample.SetSampleDuration(len)?;
            s.pts += len;
            s.pcm.clear();
            #[cfg(test)]
            OUTPUT.fetch_add(size as usize, std::sync::atomic::Ordering::Relaxed);
            (*out).dwStatus = 0;
            (*out).pSample = ManuallyDrop::new(Some(sample));
            Ok(())
        }
    }
}
pub unsafe fn connect(
    top: &IMFTopology,
    input: &IMFTopologyNode,
    output: &IMFTopologyNode,
    mt: &IMFMediaType,
) -> Result<bool> {
    let sub = mt.GetGUID(&MF_MT_SUBTYPE)?;
    if sub != MFAudioFormat_Dolby_AC3 && sub != MFAudioFormat_Dolby_DDPlus {
        return Ok(false);
    }
    let rate = mt
        .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
        .unwrap_or(48000);
    if !(16000..=48000).contains(&rate) {
        return Err(MF_E_INVALIDMEDIATYPE.into());
    }
    let mut state = Audio::new(rate);
    state.input = Some(mt.clone());
    let pcm = pcm_type(rate)?;
    state.output = Some(pcm.clone());
    let dec: IMFTransform = Transform {
        state: Mutex::new(state),
    }
    .into();
    let node = MFCreateTopologyNode(MF_TOPOLOGY_TRANSFORM_NODE)?;
    node.SetObject(&dec)?;
    node.SetInputPrefType(0, mt)?;
    node.SetOutputPrefType(0, &pcm)?;
    top.AddNode(&node)?;
    input.ConnectOutput(0, &node, 0)?;
    node.ConnectOutput(0, output, 0)?;
    Ok(true)
}
#[test]
#[ignore = "requires tone.ac3"]
fn actual_signal() {
    let f = std::path::PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap()).join("tone.ac3");
    let data = std::fs::read(f).unwrap();
    let mut s = Audio::new(48000);
    for fragment in data.chunks(233) {
        s.push(fragment, None).unwrap()
    }
    assert!(s.pcm.len() >= 96000);
    assert!(s.pcm.iter().any(|x| x.unsigned_abs() > 500));
    assert!(s.bytes.is_empty())
}
