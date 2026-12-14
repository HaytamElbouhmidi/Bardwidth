//! Bardwidth v0.20.0 | Frozen production matte extraction by Haytam Elbouhmidi.

use image::RgbImage;

pub(crate) fn viewport(frame: &RgbImage) -> (u32, u32, u32, u32) {
    let (width, height) = frame.dimensions();
    let matte = |x, y| frame.get_pixel(x, y).0.into_iter().all(|value| value <= 10);
    let top = paired_matte(height, |y| (0..width).step_by(4).all(|x| matte(x, y)));
    let left = paired_matte(width, |x| {
        (top..height - top).step_by(3).all(|y| matte(x, y))
    });
    (left, top, width - left * 2, height - top * 2)
}

fn paired_matte(extent: u32, dark_line: impl Fn(u32) -> bool) -> u32 {
    let limit = extent / 3;
    let leading = (0..limit).take_while(|&line| dark_line(line)).count() as u32;
    if !(3..limit).contains(&leading) {
        return 0;
    }
    let trailing = (0..limit)
        .take_while(|&line| dark_line(extent - 1 - line))
        .count() as u32;
    if trailing >= 3 && leading.abs_diff(trailing) <= 1 {
        leading.min(trailing)
    } else {
        0
    }
}
