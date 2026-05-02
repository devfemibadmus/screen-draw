use crate::models::ImageCrop;

pub fn mask_bounds(mask: &[bool], image_width: usize) -> Option<ImageCrop> {
    let image_height = mask.len().checked_div(image_width)?;
    let mut min_x = image_width;
    let mut min_y = image_height;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut found = false;

    for (index, selected) in mask.iter().enumerate() {
        if !selected {
            continue;
        }

        let x = index % image_width;
        let y = index / image_width;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
        found = true;
    }

    found.then_some(ImageCrop {
        x: min_x,
        y: min_y,
        width: max_x - min_x + 1,
        height: max_y - min_y + 1,
    })
}
