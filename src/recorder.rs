use std::{
    env,
    fs::{self, File},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use image::{
    Delay, Frame, RgbaImage,
    codecs::gif::{GifEncoder, Repeat},
};

use crate::{capture::capture_first_screen_area, models::ImageCrop};

pub struct RecordingRequest {
    pub crop: ImageCrop,
    pub fps: u32,
    pub output_path: PathBuf,
    pub stop: Arc<AtomicBool>,
}

pub fn default_recording_path() -> PathBuf {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);

    let base = env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|path| path.join("Videos"))
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    base.join("Screen Draw")
        .join(format!("screen-draw-recording-{seconds}.gif"))
}

pub fn record_gif(request: RecordingRequest) -> Result<PathBuf, String> {
    if let Some(parent) = request.output_path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }

    let file = File::create(&request.output_path).map_err(|error| error.to_string())?;
    let mut encoder = GifEncoder::new(file);
    encoder
        .set_repeat(Repeat::Infinite)
        .map_err(|error| error.to_string())?;

    let fps = request.fps.max(1);
    let frame_delay = Duration::from_millis(1000 / fps as u64);
    let gif_delay = Delay::from_numer_denom_ms((1000 / fps) as u32, 1);
    while !request.stop.load(Ordering::Relaxed) {
        let frame_started_at = std::time::Instant::now();
        let screenshot = capture_first_screen_area(request.crop)?;
        let rgba = RgbaImage::from_raw(
            screenshot.width as u32,
            screenshot.height as u32,
            screenshot.rgba,
        )
        .ok_or_else(|| "failed to build recording frame".to_owned())?;
        encoder
            .encode_frame(Frame::from_parts(rgba, 0, 0, gif_delay))
            .map_err(|error| error.to_string())?;

        let elapsed = frame_started_at.elapsed();
        if elapsed < frame_delay {
            thread::sleep(frame_delay - elapsed);
        }
    }

    Ok(request.output_path)
}
