//! The camera, through Media Foundation's source reader on a thread of its own: the first video
//! capture device, in the mode `model::camera::pick` chooses, turned to RGB32 by the reader.
//! The thread ends when the kit drops its end of the channel, at the next frame.

use async_channel::{Sender, TrySendError};

use crate::log::LogErr;
use model::camera::{self, Event, Failure, Frame, Mode};
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer, IMFActivate, IMFAttributes, IMFMediaBuffer, IMFMediaSource, IMFMediaType,
    IMFSourceReader, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID, MF_E_HW_MFT_FAILED_START_STREAMING,
    MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
    MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR,
    MF_VERSION, MFCreateAttributes, MFCreateMediaType, MFCreateSourceReaderFromMediaSource,
    MFEnumDeviceSources, MFMediaType_Video, MFSTARTUP_LITE, MFShutdown, MFStartup,
    MFVideoFormat_RGB32,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::core::Interface;

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// Open the camera on a thread of its own; `events` hears each frame, or why there are none.
pub fn start(events: Sender<Event>) {
    let spawned = std::thread::Builder::new()
        .name("breve-camera".into())
        .spawn(move || {
            super::with_mta(|| {
                // SAFETY: Media Foundation on this thread, started and shut down around the reading.
                let result = unsafe { run(&events) };
                if let Err(failure) = result {
                    crate::log(&format!("camera: {failure:?}"));
                    // Gone already if the kit stopped waiting.
                    events.send_blocking(Event::Failed(failure)).ok();
                }
            });
        });
    if let Err(err) = spawned {
        crate::log(&format!("camera thread: {err}"));
    }
}

unsafe fn run(events: &Sender<Event>) -> Result<(), Failure> {
    unsafe {
        MFStartup(MF_VERSION, MFSTARTUP_LITE).map_err(failure)?;
        let result = open().and_then(|(source, reader)| {
            let read = read(&reader, events);
            source.Shutdown().log_err();
            read
        });
        MFShutdown().log_err();
        result
    }
}

/// The first camera's source, and a reader on it giving RGB32.
unsafe fn open() -> Result<(IMFMediaSource, IMFSourceReader), Failure> {
    unsafe {
        let wanted = attributes()?;
        (wanted.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        ))
        .map_err(failure)?;
        let mut devices: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut count = 0;
        MFEnumDeviceSources(&wanted, &mut devices, &mut count).map_err(failure)?;
        if devices.is_null() {
            return Err(Failure::NoCamera);
        }
        let list = std::slice::from_raw_parts_mut(devices, count as usize);
        let first = list.first().cloned().flatten();
        for device in list.iter_mut() {
            device.take();
        }
        CoTaskMemFree(Some(devices.cast_const().cast()));
        let device = first.ok_or(Failure::NoCamera)?;
        let source: IMFMediaSource = device.ActivateObject().map_err(failure)?;
        let options = attributes()?;
        (options.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)).map_err(failure)?;
        let reader = MFCreateSourceReaderFromMediaSource(&source, &options).map_err(failure)?;
        choose_mode(&reader);
        let output = MFCreateMediaType().map_err(failure)?;
        (output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)).map_err(failure)?;
        (output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)).map_err(failure)?;
        (reader.SetCurrentMediaType(STREAM, None, &output)).map_err(failure)?;
        Ok((source, reader))
    }
}

/// Ask the camera for the mode `pick` likes; left at the camera's own choice if that fails.
unsafe fn choose_mode(reader: &IMFSourceReader) {
    unsafe {
        let natives: Vec<IMFMediaType> = (0..)
            .map_while(|at| reader.GetNativeMediaType(STREAM, at).ok())
            .collect();
        let modes: Vec<Mode> = natives.iter().map(|native| mode(native)).collect();
        if let Some(at) = camera::pick(&modes) {
            reader
                .SetCurrentMediaType(STREAM, None, &natives[at])
                .log_err();
        }
    }
}

unsafe fn mode(media: &IMFMediaType) -> Mode {
    let (width, height) = halves(unsafe { media.GetUINT64(&MF_MT_FRAME_SIZE) }.unwrap_or(0));
    let (frames, seconds) = halves(unsafe { media.GetUINT64(&MF_MT_FRAME_RATE) }.unwrap_or(0));
    Mode {
        width,
        height,
        fps: frames as f32 / seconds.max(1) as f32,
    }
}

/// A packed `UINT64` attribute's high and low halves.
fn halves(packed: u64) -> (u32, u32) {
    ((packed >> 32) as u32, packed as u32)
}

unsafe fn attributes() -> Result<IMFAttributes, Failure> {
    let mut attributes = None;
    unsafe { MFCreateAttributes(&mut attributes, 1) }.map_err(failure)?;
    attributes.ok_or(Failure::Broken)
}

/// Read frames until the kit stops listening or the camera stops.
unsafe fn read(reader: &IMFSourceReader, events: &Sender<Event>) -> Result<(), Failure> {
    unsafe {
        let current = reader.GetCurrentMediaType(STREAM).map_err(failure)?;
        let Mode { width, height, .. } = mode(&current);
        // RGB with no stride said is bottom-up.
        let stride = (current.GetUINT32(&MF_MT_DEFAULT_STRIDE))
            .map_or(-(width as i32) * 4, |stride| stride as i32);
        crate::log(&format!("camera {width}x{height}"));
        loop {
            let mut flags = 0u32;
            let mut sample = None;
            (reader.ReadSample(STREAM, 0, None, Some(&mut flags), None, Some(&mut sample)))
                .map_err(failure)?;
            let ended = MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0;
            if flags & ended as u32 != 0 {
                return Err(Failure::Broken);
            }
            // A gap in the stream, or a format change, carries no picture.
            let Some(sample) = sample else {
                continue;
            };
            let buffer = sample.ConvertToContiguousBuffer().map_err(failure)?;
            let Some(frame) = frame(&buffer, width, height, stride) else {
                continue;
            };
            match events.try_send(Event::Frame(frame)) {
                Ok(()) | Err(TrySendError::Full(_)) => {}
                Err(TrySendError::Closed(_)) => return Ok(()),
            }
        }
    }
}

/// The buffer's picture, through its 2D interface where it has one, which knows its own stride.
unsafe fn frame(buffer: &IMFMediaBuffer, width: u32, height: u32, stride: i32) -> Option<Frame> {
    unsafe {
        if let Ok(planar) = buffer.cast::<IMF2DBuffer>() {
            let mut first = std::ptr::null_mut();
            let mut pitch = 0;
            if planar.Lock2D(&mut first, &mut pitch).is_ok() {
                let frame = rows(first, pitch, width, height);
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "nothing to do if unlocking fails"
                )]
                let _ = planar.Unlock2D();
                return frame;
            }
        }
        let mut start = std::ptr::null_mut();
        let mut length = 0;
        buffer.Lock(&mut start, None, Some(&mut length)).ok()?;
        let top = match stride < 0 {
            // The top row is the last in memory.
            true => start.wrapping_offset(-(stride as isize) * (height as isize - 1)),
            false => start,
        };
        let frame = (length as usize >= stride.unsigned_abs() as usize * height as usize)
            .then(|| rows(top, stride, width, height))
            .flatten();
        #[expect(
            clippy::let_underscore_must_use,
            reason = "nothing to do if unlocking fails"
        )]
        let _ = buffer.Unlock();
        frame
    }
}

/// The rows from the top one at `top`, each `pitch` bytes after the one above (before it when
/// negative).
unsafe fn rows(top: *mut u8, pitch: i32, width: u32, height: u32) -> Option<Frame> {
    if top.is_null() || height == 0 {
        return None;
    }
    let stride = pitch.unsigned_abs() as usize;
    let bottom_up = pitch < 0;
    let start = match bottom_up {
        true => top.wrapping_offset(pitch as isize * (height as isize - 1)),
        false => top,
    };
    // SAFETY: a locked buffer holds `height` rows `stride` apart from its lowest address.
    let bytes = unsafe { std::slice::from_raw_parts(start.cast_const(), stride * height as usize) };
    camera::bgrx(bytes, width, height, stride, bottom_up)
}

fn failure(err: windows::core::Error) -> Failure {
    let code = err.code();
    if code == E_ACCESSDENIED {
        Failure::Denied
    } else if code == MF_E_HW_MFT_FAILED_START_STREAMING
        || code == MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED
    {
        Failure::Busy
    } else {
        crate::log(&format!("camera: {err}"));
        Failure::Broken
    }
}
