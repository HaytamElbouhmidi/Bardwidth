//! Bardwidth v0.2.0 | Embedded album covers for visible tracks.

use eframe::egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions};
use image::{ImageFormat, ImageReader, Limits};
use lofty::{
    config::ParseOptions,
    file::{FileType, TaggedFileExt},
    picture::PictureType,
    probe::Probe,
};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{self, BufReader, Cursor, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
};

const MAX_PENDING: usize = 8;
const MAX_CACHED: usize = 96;
const THUMBNAIL_EDGE: u32 = 128;
const MAX_TAG_BYTES: usize = 12 * 1024 * 1024;
const MAX_ART_BYTES: usize = 4 * 1024 * 1024;
const MAX_ART_EDGE: u32 = 3072;
const MAX_IMAGE_ALLOCATION: u64 = 32 * 1024 * 1024;

#[derive(Default)]
pub struct Covers {
    entries: HashMap<PathBuf, Entry>,
    pending: HashSet<PathBuf>,
    worker: Option<Worker>,
    generation: u64,
    access: u64,
}

struct Entry {
    texture: Option<TextureHandle>,
    last_used: u64,
}

struct Job {
    path: PathBuf,
    generation: u64,
}

struct Worker {
    requests: SyncSender<Job>,
    completed: Receiver<(Job, Option<ColorImage>)>,
}

impl Worker {
    fn start(ctx: Context) -> Option<Self> {
        let (requests, jobs) = mpsc::sync_channel::<Job>(MAX_PENDING);
        let (results, completed) = mpsc::channel();
        thread::Builder::new()
            .name("bardwidth-covers".into())
            .spawn(move || {
                while let Ok(job) = jobs.recv() {
                    let image = read_cover(&job.path);
                    if results.send((job, image)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .ok()?;
        Some(Self {
            requests,
            completed,
        })
    }
}

impl Covers {
    pub fn get(&mut self, ctx: &Context, path: &Path) -> Option<TextureId> {
        self.collect(ctx);
        if let Some(entry) = self.entries.get_mut(path) {
            self.access += 1;
            entry.last_used = self.access;
            return entry.texture.as_ref().map(TextureHandle::id);
        }

        if path.as_os_str().is_empty()
            || self.pending.len() >= MAX_PENDING
            || self.pending.contains(path)
        {
            return None;
        }

        if self.worker.is_none() {
            self.worker = Worker::start(ctx.clone());
        }
        let worker = self.worker.as_ref()?;
        let job = Job {
            path: path.to_owned(),
            generation: self.generation,
        };
        if worker.requests.try_send(job).is_ok() {
            self.pending.insert(path.to_owned());
        }
        None
    }

    pub fn clear(&mut self) {
        self.generation += 1;
        self.entries.clear();
    }

    fn collect(&mut self, ctx: &Context) {
        let Some(worker) = &self.worker else {
            return;
        };
        while let Ok((job, image)) = worker.completed.try_recv() {
            self.pending.remove(&job.path);
            if job.generation != self.generation {
                continue;
            }
            if self.entries.len() == MAX_CACHED
                && let Some(oldest) = self.entries.iter().min_by_key(|(_, entry)| entry.last_used)
            {
                let path = oldest.0.clone();
                self.entries.remove(&path);
            }
            self.access += 1;
            let texture = image
                .map(|data| ctx.load_texture("Embedded album art", data, TextureOptions::LINEAR));
            self.entries.insert(
                job.path,
                Entry {
                    texture,
                    last_used: self.access,
                },
            );
        }
    }
}

/// Limit total tag reads while allowing the parser to seek over audio data.
struct ReadBudget<R> {
    inner: R,
    remaining: usize,
}

impl<R: Read> Read for ReadBudget<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.remaining == 0 && !buf.is_empty() {
            return Err(io::Error::other(
                "Album art metadata exceeded the read limit",
            ));
        }
        let len = buf.len().min(self.remaining);
        let read = self.inner.read(&mut buf[..len])?;
        self.remaining -= read;
        Ok(read)
    }
}

impl<R: Seek> Seek for ReadBudget<R> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.inner.seek(pos)
    }
}

fn read_cover(path: &Path) -> Option<ColorImage> {
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let source = ReadBudget {
        inner: BufReader::new(file),
        remaining: MAX_TAG_BYTES,
    };
    let mut probe = Probe::new(source);
    if let Some(format) = FileType::from_path(path) {
        probe = probe.set_file_type(format);
    }
    decode_cover(probe)
}

fn decode_cover<R: Read + Seek>(probe: Probe<R>) -> Option<ColorImage> {
    let audio = probe
        .options(ParseOptions::new().read_properties(false))
        .guess_file_type()
        .ok()?
        .read()
        .ok()?;
    let pictures = audio.tags().iter().flat_map(|tag| tag.pictures());
    pictures
        .clone()
        .filter(|picture| picture.pic_type() == PictureType::CoverFront)
        .chain(pictures.filter(|picture| picture.pic_type() != PictureType::CoverFront))
        .map(|picture| picture.data())
        .filter(|data| data.len() <= MAX_ART_BYTES)
        .take(4)
        .find_map(decode_image)
}

fn decode_image(bytes: &[u8]) -> Option<ColorImage> {
    let format = image::guess_format(bytes).ok()?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
        return None;
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_ART_EDGE);
    limits.max_image_height = Some(MAX_ART_EDGE);
    limits.max_alloc = Some(MAX_IMAGE_ALLOCATION);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    let small = if image.width() > THUMBNAIL_EDGE || image.height() > THUMBNAIL_EDGE {
        image.thumbnail(THUMBNAIL_EDGE, THUMBNAIL_EDGE)
    } else {
        image
    };
    let rgba = small.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;
    use image::{Rgb, RgbImage};
    use lofty::picture::{MimeType, Picture, PictureInformation};

    fn solid(width: u32, height: u32, format: ImageFormat, color: [u8; 3]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        RgbImage::from_pixel(width, height, Rgb(color))
            .write_to(&mut buf, format)
            .unwrap();
        buf.into_inner()
    }

    #[test]
    fn extracts_an_embedded_front_cover_and_preserves_aspect_ratio() {
        let mut flac = b"fLaC\0\0\0\x22".to_vec();
        flac.extend([0; 34]);
        for (kind, flag, color) in [
            (PictureType::CoverBack, 6, [18, 52, 71]),
            (PictureType::CoverFront, 0x86, [0, 132, 61]),
        ] {
            let png = solid(256, 128, ImageFormat::Png, color);
            let picture = Picture::new_unchecked(kind, Some(MimeType::Png), None, png);
            let data = picture.as_flac_bytes(PictureInformation::default(), false);
            flac.push(flag);
            flac.extend_from_slice(&(data.len() as u32).to_be_bytes()[1..]);
            flac.extend(data);
        }
        let art = decode_cover(Probe::new(Cursor::new(flac))).unwrap();
        assert_eq!(art.size, [128, 64]);
        assert_eq!(art.pixels[0], Color32::from_rgb(0, 132, 61));
    }

    #[test]
    fn decodes_small_jpegs_and_rejects_oversized_or_invalid_images() {
        let jpeg = solid(12, 16, ImageFormat::Jpeg, [18, 52, 71]);
        assert_eq!(decode_image(&jpeg).unwrap().size, [12, 16]);

        let large = solid(MAX_ART_EDGE + 1, 1, ImageFormat::Png, [18, 52, 71]);
        assert!(decode_image(&large).is_none());
        assert!(decode_image(b"not an image").is_none());
    }
}
