use screenshots::Screen;

use crate::models::ScreenshotImage;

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
