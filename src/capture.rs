use screenshots::Screen;

use crate::models::{ImageCrop, ScreenshotImage};

pub fn capture_first_screen() -> Result<ScreenshotImage, String> {
    let screens = Screen::all().map_err(|error| error.to_string())?;
    let screen = screens
        .first()
        .ok_or_else(|| "no display found".to_owned())?;
    let image = screen.capture().map_err(|error| error.to_string())?;
    let width = image.width() as usize;
    let height = image.height() as usize;

    Ok(ScreenshotImage {
        width,
        height,
        rgba: image.into_raw(),
    })
}

pub fn capture_first_screen_area(crop: ImageCrop) -> Result<ScreenshotImage, String> {
    let screens = Screen::all().map_err(|error| error.to_string())?;
    let screen = screens
        .first()
        .ok_or_else(|| "no display found".to_owned())?;
    let image = screen
        .capture_area(
            crop.x as i32,
            crop.y as i32,
            crop.width as u32,
            crop.height as u32,
        )
        .map_err(|error| error.to_string())?;
    let width = image.width() as usize;
    let height = image.height() as usize;

    Ok(ScreenshotImage {
        width,
        height,
        rgba: image.into_raw(),
    })
}
