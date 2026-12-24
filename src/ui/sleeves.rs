//! Pixel-art sleeves for local files without an embedded cover.
//! The same album has the same landscape in the library, the player and the queue.
use super::*;
use widgets::mix;

const SIDE: usize = 160;
const HORIZON: usize = 103;
// Night sky, horizon, sun, distant hills, foreground.
const COLORS: [[u32; 5]; 8] = [
    [0x172451, 0x5CE5BD, 0xFFF4BD, 0x236685, 0x08162A],
    [0x271950, 0xF786AB, 0xFFE7A2, 0x79459A, 0x140F33],
    [0x07335B, 0x71CEFF, 0xEBFFFA, 0x346AC3, 0x091738],
    [0x46214D, 0xFF9958, 0xFFF6B5, 0xA54152, 0x25152E],
    [0x1A1446, 0xBC91FC, 0xFFEAC9, 0x5043AB, 0x111433],
    [0x172655, 0xFEBE8E, 0xFFEEB7, 0x5758A1, 0x111A36],
    [0x0D3555, 0xA1E9DA, 0xFFFFCF, 0x368F99, 0x0A2335],
    [0x31154C, 0xF65C8E, 0xFFF1C3, 0x66469D, 0x210F3A],
];

/// At most eight small textures, independent of library size. No per-frame rasterization.
#[derive(Default)]
pub(super) struct Sleeves([Option<TextureHandle>; COLORS.len()]);

impl Sleeves {
    pub(super) fn paint(&mut self, ui: &Ui, song: Option<&Track>, rect: Rect) {
        let index = song.map_or(0, |song| {
            let key = if song.album.is_empty() {
                &song.id
            } else {
                &song.album
            };
            let hash = key.bytes().fold(0_u32, |total, byte| {
                total.wrapping_mul(31).wrapping_add(u32::from(byte))
            });
            (hash.wrapping_mul(0x9E37_79B9) >> 29) as usize
        });
        let handle = self.0[index].get_or_insert_with(|| {
            ui.ctx()
                .load_texture("album landscape", landscape(index), TextureOptions::LINEAR)
        });
        Image::new((handle.id(), rect.size()))
            .corner_radius(if rect.height() < 80. { 6 } else { 12 })
            .paint_at(ui, rect);
    }
}

fn landscape(index: usize) -> ColorImage {
    let [night, glow, sun, hills, ink] =
        COLORS[index].map(|rgb| Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8));
    let mut seed = index as u32 + 1;
    let mut rand = |range: usize| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 12) as usize % range
    };
    let mut art = ColorImage::new([SIDE; 2], night);
    let cx = 58 + rand(45);
    let cy = 48 + rand(23);
    let radius = 17 + rand(8);
    for y in 0..SIDE {
        let sky = mix(night, glow, (y as f32 / 88.).powf(1.4));
        let water = mix(glow, night, (y.saturating_sub(HORIZON) as f32 / 50.).sqrt());
        for x in 0..SIDE {
            let d = (x.abs_diff(cx).pow(2) + y.abs_diff(cy).pow(2)) as f32;
            let halo = (1. - d / 3000.).max(0.).powi(2);
            art[(x, y)] = if y >= HORIZON {
                water
            } else if d < (radius * radius) as f32 {
                mix(sun, glow, y.saturating_sub(cy) as f32 / 48.)
            } else {
                mix(sky, sun, halo * 0.42)
            };
        }
    }
    for _ in 0..85 {
        let (x, y) = (rand(SIDE), rand(cy));
        art[(x, y)] = mix(art[(x, y)], sun, 0.3 + rand(65) as f32 / 100.);
    }
    // Horizontal flecks of light on the water.
    for _ in 0..200 {
        let y = HORIZON + rand(SIDE - HORIZON);
        let x = rand(SIDE);
        let reflection = x.abs_diff(cx) < 4 + rand(13);
        let light = if reflection { sun } else { glow };
        let weight = if reflection { 0.82 } else { 0.22 };
        for px in x..(x + 1 + rand(10)).min(SIDE) {
            art[(px, y)] = mix(art[(px, y)], light, weight);
        }
    }
    // Overlapping ridges descend towards a valley. Dark pines frame the near shore.
    for layer in 0..4 {
        let phase = rand(100) as f32;
        let color = [mix(hills, glow, 0.45), hills, mix(hills, ink, 0.55), ink][layer];
        for x in 0..SIDE {
            let u = x as f32;
            let slope = x.abs_diff(cx) as f32 * (0.28 + layer as f32 * 0.12);
            let ridge = 7. * (phase + u * 0.085).sin() + 3. * (u * 0.26 + phase).cos();
            let top = (91. + 10. * layer as f32 - slope + ridge) as usize + rand(3);
            let bottom = HORIZON + layer * 2 + x.abs_diff(cx) * layer / 16;
            if top >= bottom {
                continue;
            }
            for y in top..bottom.min(SIDE) {
                art[(x, y)] = color;
            }
            if layer >= 2 && rand(4) == 0 {
                let height = 5 + rand(9) + x.abs_diff(cx) * (layer - 2) / 3;
                for offset in 0..height {
                    let width = (offset + rand(5)) / 7;
                    for px in x.saturating_sub(width)..=(x + width).min(SIDE - 1) {
                        art[(px, top.saturating_sub(height - offset))] = color;
                    }
                }
            }
        }
    }
    art
}
