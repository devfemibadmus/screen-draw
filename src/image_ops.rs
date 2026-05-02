use std::borrow::Cow;
use std::path::PathBuf;

use arboard::{Clipboard, ImageData};
use image::RgbaImage;

use crate::models::{ImageCrop, ScreenshotImage};

pub fn save_png(image: ScreenshotImage, path: PathBuf) -> Result<(), String> {
    let rgba = RgbaImage::from_raw(image.width as u32, image.height as u32, image.rgba)
        .ok_or_else(|| "invalid image buffer".to_owned())?;
    rgba.save(path).map_err(|error| error.to_string())
}

pub fn copy_rgba_to_clipboard(image: ScreenshotImage) -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(|error| error.to_string())?;
    clipboard
        .set_image(ImageData {
            width: image.width,
            height: image.height,
            bytes: Cow::Owned(image.rgba),
        })
        .map_err(|error| error.to_string())
}

pub fn crop_image_to_mask(
    image: &ScreenshotImage,
    crop: ImageCrop,
    mask: &[bool],
) -> ScreenshotImage {
    let mut rgba = vec![0; crop.width * crop.height * 4];

    for y in 0..crop.height {
        for x in 0..crop.width {
            let source_pixel = (crop.y + y) * image.width + crop.x + x;
            if !mask[source_pixel] {
                continue;
            }

            let source_start = source_pixel * 4;
            let target_start = (y * crop.width + x) * 4;
            rgba[target_start..target_start + 4]
                .copy_from_slice(&image.rgba[source_start..source_start + 4]);
        }
    }

    ScreenshotImage {
        width: crop.width,
        height: crop.height,
        rgba,
    }
}
