//! Bardwidth v0.20.0 | Frozen production geometry by Haytam Elbouhmidi.

pub(crate) fn text_sample_size(width: u32, height: u32) -> [u16; 2] {
    let (width, height) = (u64::from(width), u64::from(height));
    if width * 4 < height * 3 {
        [216, 384]
    } else if width * 6 < height * 7 {
        [288, 288]
    } else if width * 2 < height * 3 {
        [332, 248]
    } else if width * 10 > height * 29 {
        [544, 152]
    } else if width * 10 > height * 21 {
        [448, 184]
    } else {
        [640, 360]
    }
}

pub(crate) fn context_sample_size(width: u32, height: u32) -> [u16; 2] {
    let [base_width, base_height] = text_sample_size(width, height);
    let scale = (f64::from(base_width) * 2.0 / f64::from(width.max(1)))
        .min(f64::from(base_height) * 2.0 / f64::from(height.max(1)))
        .min(1.0);
    [
        (f64::from(width) * scale).round().max(1.0) as u16,
        (f64::from(height) * scale).round().max(1.0) as u16,
    ]
}
