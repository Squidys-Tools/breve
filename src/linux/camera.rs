//! The camera, through V4L2 on a thread of its own: the first `/dev/video*` that captures video
//! as MJPEG or YUYV, at the size `model::camera::pick` chooses. The thread ends when the kit
//! drops its end of the channel, at the next frame.

use std::io;

use async_channel::{Sender, TrySendError};
use image::ImageFormat;
use linuxvideo::format::{FrameSizes, PixFormat, PixelFormat};
use linuxvideo::{BufType, CapabilityFlags, Device};

use model::camera::{self, Event, Failure, Frame, Mode};

/// More `/dev/video*` nodes than a machine has cameras: each camera has a metadata node too.
const NODES: u32 = 64;
/// What a webcam's sizes are taken to run at: V4L2 lists rates per size, and MJPEG runs them all
/// at full speed.
const RATE: f32 = 30.0;
/// Frames that don't decode in a row before the camera counts as broken.
const BAD_FRAMES: u32 = 30;

/// Open the camera on a thread of its own; `events` hears each frame, or why there are none.
pub fn start(events: Sender<Event>) {
    let spawned = std::thread::Builder::new()
        .name("breve-camera".into())
        .spawn(move || {
            if let Err(failure) = run(&events) {
                crate::log(&format!("camera: {failure:?}"));
                // Gone already if the kit stopped waiting.
                events.send_blocking(Event::Failed(failure)).ok();
            }
        });
    if let Err(err) = spawned {
        crate::log(&format!("camera thread: {err}"));
    }
}

fn run(events: &Sender<Event>) -> Result<(), Failure> {
    let (device, format) = open()?;
    let sizes: Vec<(u32, u32)> = match device.frame_sizes(format) {
        Ok(FrameSizes::Discrete(sizes)) => sizes
            .iter()
            .map(|size| (size.width(), size.height()))
            .collect(),
        Ok(FrameSizes::Stepwise(_) | FrameSizes::Continuous(_)) | Err(_) => Vec::new(),
    };
    let modes: Vec<Mode> = (sizes.iter())
        .map(|&(width, height)| Mode {
            width,
            height,
            fps: RATE,
        })
        .collect();
    let (width, height) = camera::pick(&modes).map_or((1280, 720), |at| sizes[at]);
    let capture = (device.video_capture(PixFormat::new(width, height, format))).map_err(failure)?;
    let got = capture.format();
    let shape = Shape {
        width: got.width(),
        height: got.height(),
        jpeg: got.pixel_format() == PixelFormat::MJPG,
        stride: got.bytes_per_line() as usize,
    };
    crate::log(&format!(
        "camera {}x{} {format:?}",
        shape.width, shape.height
    ));
    let mut stream = capture.into_stream().map_err(failure)?;
    let mut bad = 0;
    loop {
        let frame = (stream.dequeue(|buffer| Ok(decode(&buffer, &shape)))).map_err(failure)?;
        let Some(frame) = frame else {
            bad += 1;
            if bad >= BAD_FRAMES {
                return Err(Failure::Broken);
            }
            continue;
        };
        bad = 0;
        match events.try_send(Event::Frame(frame)) {
            Ok(()) | Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Closed(_)) => return Ok(()),
        }
    }
}

/// The first video capture device, and the format to read it in: MJPEG if it sends it, which
/// keeps larger sizes at full speed over USB, else YUYV.
fn open() -> Result<(Device, PixelFormat), Failure> {
    let mut refused = None;
    for node in 0..NODES {
        let device = match Device::open(format!("/dev/video{node}")) {
            Ok(device) => device,
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => {
                refused.get_or_insert(failure(err));
                continue;
            }
        };
        let captures = (device.capabilities()).is_ok_and(|caps| {
            caps.device_capabilities()
                .contains(CapabilityFlags::VIDEO_CAPTURE)
        });
        if !captures {
            continue;
        }
        let formats: Vec<PixelFormat> = (device.formats(BufType::VIDEO_CAPTURE))
            .filter_map(|desc| desc.ok().map(|desc| desc.pixel_format()))
            .collect();
        let format = [PixelFormat::MJPG, PixelFormat::YUYV]
            .into_iter()
            .find(|format| formats.contains(format));
        if let Some(format) = format {
            return Ok((device, format));
        }
    }
    Err(refused.unwrap_or(Failure::NoCamera))
}

/// The frames the camera agreed to send.
struct Shape {
    width: u32,
    height: u32,
    /// MJPEG, else YUYV.
    jpeg: bool,
    stride: usize,
}

fn decode(buffer: &[u8], shape: &Shape) -> Option<Frame> {
    if !shape.jpeg {
        return camera::yuyv(buffer, shape.width, shape.height, shape.stride);
    }
    let picture = image::load_from_memory_with_format(buffer, ImageFormat::Jpeg).ok()?;
    let picture = picture.to_rgb8();
    camera::rgb(picture.as_raw(), picture.width(), picture.height())
}

fn failure(err: io::Error) -> Failure {
    match err.kind() {
        io::ErrorKind::PermissionDenied => Failure::Denied,
        io::ErrorKind::ResourceBusy => Failure::Busy,
        io::ErrorKind::NotFound => Failure::NoCamera,
        _ => {
            crate::log(&format!("camera: {err}"));
            Failure::Broken
        }
    }
}
