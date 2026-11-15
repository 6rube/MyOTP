use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use gstreamer as gst;
use gstreamer_video::prelude::*;

use crate::otp::Account;

pub(super) struct CameraFrame {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) rgb: Vec<u8>,
    grayscale: Vec<u8>,
}

pub(super) enum ScanEvent {
    Found(Account),
    Invalid(&'static str),
    Error(String),
}

struct CameraCapture {
    pipeline: gst::Pipeline,
}

impl Drop for CameraCapture {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

impl CameraCapture {
    fn new(source: &gst::Element) -> Result<(Self, gstreamer_app::AppSink), String> {
        let pipeline = gst::parse::launch(
            "decodebin name=decode ! videoconvert ! videoscale ! videorate ! \
             video/x-raw,format=RGB,width=640,height=480,framerate=10/1 ! \
             appsink name=frames max-buffers=1 drop=true sync=false",
        )
        .map_err(|_| {
            "Camera support is missing. Install the GStreamer base and good plugins.".to_owned()
        })?
        .downcast::<gst::Pipeline>()
        .map_err(|_| "Could not create the camera pipeline.")?;
        let capture = Self { pipeline };
        let decode = capture
            .pipeline
            .by_name("decode")
            .ok_or("Could not initialize the camera decoder.")?;
        capture
            .pipeline
            .add(source)
            .map_err(|_| "Could not initialize the camera.")?;
        source
            .link(&decode)
            .map_err(|_| "This camera's video format is not supported.")?;
        let sink = capture
            .pipeline
            .by_name("frames")
            .and_then(|sink| sink.downcast::<gstreamer_app::AppSink>().ok())
            .ok_or("Could not initialize the camera preview.")?;
        capture.pipeline.set_state(gst::State::Playing)
            .map_err(|_| "Could not open the camera. Check camera permissions and whether another app is using it.")?;
        Ok((capture, sink))
    }
}

fn frame_from_sample(sample: &gst::Sample) -> Result<CameraFrame, String> {
    let info =
        gstreamer_video::VideoInfo::from_caps(sample.caps().ok_or("Missing camera format.")?)
            .map_err(|_| "Unsupported camera format.")?;
    if info.format() != gstreamer_video::VideoFormat::Rgb {
        return Err("Unsupported camera format.".into());
    }
    let frame = gstreamer_video::VideoFrameRef::from_buffer_ref_readable(
        sample.buffer().ok_or("Missing camera frame.")?,
        &info,
    )
    .map_err(|_| "Could not read the camera frame.")?;
    let (width, height) = (info.width() as usize, info.height() as usize);
    let stride =
        usize::try_from(frame.plane_stride()[0]).map_err(|_| "Invalid camera frame stride.")?;
    let data = frame
        .plane_data(0)
        .map_err(|_| "Invalid camera frame data.")?;
    let mut rgb = Vec::with_capacity(width * height * 3);
    let mut grayscale = Vec::with_capacity(width * height);
    for y in 0..height {
        let row = data
            .get(y * stride..y * stride + width * 3)
            .ok_or("Incomplete camera frame.")?;
        rgb.extend_from_slice(row);
        grayscale.extend(row.chunks_exact(3).map(|pixel| {
            ((u32::from(pixel[0]) * 77 + u32::from(pixel[1]) * 150 + u32::from(pixel[2]) * 29) >> 8)
                as u8
        }));
    }
    Ok(CameraFrame {
        width,
        height,
        rgb,
        grayscale,
    })
}

pub(super) fn scan_camera(
    cancelled: &AtomicBool,
    latest: &Mutex<Option<CameraFrame>>,
    sender: &mpsc::Sender<ScanEvent>,
) -> Result<(), String> {
    // A restarted scan waits for the previous worker to release the device.
    static CAMERA_LOCK: Mutex<()> = Mutex::new(());
    let _guard = CAMERA_LOCK
        .lock()
        .map_err(|_| "Could not restart the camera.")?;
    if cancelled.load(Ordering::Relaxed) {
        return Ok(());
    }
    gst::init().map_err(|_| "Could not initialize camera support.")?;
    // Enumerate real video sources instead of autovideosrc's test-pattern fallback.
    let monitor = gst::DeviceMonitor::new();
    monitor.add_filter(Some("Video/Source"), None);
    monitor
        .start()
        .map_err(|_| "Could not discover cameras. Check camera permissions.")?;
    let devices = monitor.devices();
    monitor.stop();
    if cancelled.load(Ordering::Relaxed) {
        return Ok(());
    }
    let device = devices
        .iter()
        .next()
        .ok_or("No camera found. Connect a camera and select Retry camera.")?;
    let source = device
        .create_element(Some("camera"))
        .map_err(|_| "Could not open the camera. Check its permissions.")?;
    let (capture, sink) = CameraCapture::new(&source)?;
    let bus = capture
        .pipeline
        .bus()
        .ok_or("Could not monitor the camera.")?;
    let mut decoder = quircs::Quirc::default();
    let mut last_frame = Instant::now();
    let mut last_error = None;
    while !cancelled.load(Ordering::Relaxed) {
        while let Some(message) = bus.pop() {
            match message.view() {
                gst::MessageView::Error(_) => return Err("Camera capture failed. Check permissions, reconnect the camera, or close other camera apps and retry.".into()),
                gst::MessageView::Eos(_) => return Err("The camera stopped. Reconnect it and select Retry camera.".into()),
                _ => (),
            }
        }
        let Some(sample) = sink.try_pull_sample(gst::ClockTime::from_mseconds(100)) else {
            if last_frame.elapsed() > Duration::from_secs(10) {
                return Err(
                    "No video received from the camera. Check its connection and retry.".into(),
                );
            }
            continue;
        };
        last_frame = Instant::now();
        let frame = frame_from_sample(&sample)?;
        match crate::qr::decode_frame(&mut decoder, frame.width, frame.height, &frame.grayscale) {
            Some(Ok(account)) => {
                drop(capture);
                if !cancelled.load(Ordering::Relaxed) {
                    let _ = sender.send(ScanEvent::Found(account));
                }
                return Ok(());
            }
            Some(Err(error)) if last_error != Some(error) => {
                let _ = sender.send(ScanEvent::Invalid(error));
                last_error = Some(error);
            }
            _ => (),
        }
        if let Ok(mut latest) = latest.lock() {
            *latest = Some(frame);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_pipeline_produces_preview_and_decoder_pixels() {
        gst::init().unwrap();
        let source = gst::ElementFactory::make("videotestsrc")
            .property_from_str("pattern", "white")
            .build()
            .unwrap();
        let (_capture, sink) = CameraCapture::new(&source).unwrap();
        let sample = sink
            .try_pull_sample(gst::ClockTime::from_seconds(5))
            .expect("test video frame");
        let frame = frame_from_sample(&sample).unwrap();
        assert_eq!((frame.width, frame.height), (640, 480));
        assert_eq!(frame.rgb.len(), 640 * 480 * 3);
        assert_eq!(frame.grayscale.len(), 640 * 480);
        assert!(frame.grayscale.iter().all(|value| *value == 255));
        assert!(
            crate::qr::decode_frame(
                &mut quircs::Quirc::default(),
                frame.width,
                frame.height,
                &frame.grayscale
            )
            .is_none()
        );
    }
}
