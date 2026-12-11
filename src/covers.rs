//! Bardwidth v0.4.0 | On-demand local covers and YouTube video thumbnails.

use crate::{http, import::Track};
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
    time::{Duration, Instant},
};

const MAX_PENDING: usize = 8;
const MAX_CACHED: usize = 96;
const THUMBNAIL_EDGE: u32 = 128;
const MAX_TAG_BYTES: usize = 12 * 1024 * 1024;
const MAX_ART_BYTES: usize = 4 * 1024 * 1024;
const MAX_ART_EDGE: u32 = 3072;
const MAX_IMAGE_ALLOCATION: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Artwork {
    File(PathBuf),
    Video(String),
}

impl Artwork {
    fn for_song(song: &Track) -> Option<Self> {
        if song.id.starts_with("yt:") {
            return song.video_id().map(|id| Self::Video(id.to_owned()));
        }
        (!song.path.as_os_str().is_empty()).then(|| Self::File(song.path.clone()))
    }

    fn load(&self) -> Option<ColorImage> {
        match self {
            Self::File(path) => read_cover(path),
            Self::Video(id) => decode_image(&http::thumbnail(id)?),
        }
    }
}

#[derive(Default)]
pub struct Covers {
    entries: HashMap<Artwork, Entry>,
    pending: HashSet<Artwork>,
    local: Option<Worker>,
    videos: Option<Worker>,
    generation: u64,
    access: u64,
}

struct Entry {
    texture: Option<TextureHandle>,
    last_used: u64,
    retry: Option<Instant>,
}

struct Job {
    key: Artwork,
    generation: u64,
}

struct Worker {
    requests: SyncSender<Job>,
    completed: Receiver<(Job, Option<ColorImage>)>,
}

impl Worker {
    fn start(ctx: Context, name: &str) -> Option<Self> {
        let (requests, jobs) = mpsc::sync_channel::<Job>(MAX_PENDING);
        let (results, completed) = mpsc::channel();
        thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                while let Ok(job) = jobs.recv() {
                    let image = job.key.load();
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
    pub fn get(&mut self, ctx: &Context, song: &Track) -> Option<(TextureId, eframe::egui::Vec2)> {
        self.collect(ctx);
        let key = Artwork::for_song(song)?;
        if let Some(entry) = self.entries.get_mut(&key)
            && entry.retry.is_none_or(|until| Instant::now() < until)
        {
            self.access += 1;
            entry.last_used = self.access;
            return entry
                .texture
                .as_ref()
                .map(|tex| (tex.id(), tex.size_vec2()));
        }

        let video = matches!(key, Artwork::Video(_));
        if self.pending.contains(&key)
            || self
                .pending
                .iter()
                .filter(|k| matches!(k, Artwork::Video(_)) == video)
                .count()
                >= MAX_PENDING
        {
            return None;
        }
        // A slow network must never delay a file read or the audio thread.
        let (slot, name) = if video {
            (&mut self.videos, "bardwidth-video-art")
        } else {
            (&mut self.local, "bardwidth-covers")
        };
        if slot.is_none() {
            *slot = Worker::start(ctx.clone(), name);
        }
        let worker = slot.as_ref()?;
        let job = Job {
            key: key.clone(),
            generation: self.generation,
        };
        if worker.requests.try_send(job).is_ok() {
            self.pending.insert(key);
        }
        None
    }

    pub fn clear_files(&mut self) {
        self.generation += 1;
        self.entries
            .retain(|key, _| matches!(key, Artwork::Video(_)));
    }

    pub fn stop_video_requests(&mut self) {
        if self.videos.take().is_some() {
            self.pending.retain(|key| matches!(key, Artwork::File(_)));
        }
    }

    fn collect(&mut self, ctx: &Context) {
        for worker in [&self.local, &self.videos].into_iter().flatten() {
            while let Ok((job, image)) = worker.completed.try_recv() {
                self.pending.remove(&job.key);
                let video = matches!(job.key, Artwork::Video(_));
                if !video && job.generation != self.generation {
                    continue;
                }
                if self.entries.len() == MAX_CACHED
                    && let Some(oldest) =
                        self.entries.iter().min_by_key(|(_, entry)| entry.last_used)
                {
                    let key = oldest.0.clone();
                    self.entries.remove(&key);
                }
                self.access += 1;
                let retry =
                    (video && image.is_none()).then(|| Instant::now() + Duration::from_secs(120));
                let texture = image
                    .map(|data| ctx.load_texture("Song thumbnail", data, TextureOptions::LINEAR));
                self.entries.insert(
                    job.key,
                    Entry {
                        texture,
                        last_used: self.access,
                        retry,
                    },
                );
            }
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

    #[test]
    fn artwork_uses_the_exact_video_or_local_path_even_for_identical_song_titles() {
        let first = Track::from_link(
            "https://music.youtube.com/watch?v=abcdef12345&list=ignored",
            "Title",
            "Artist",
            "",
            1,
        )
        .unwrap();
        let second =
            Track::from_link("https://youtu.be/xyzXYZ_1234?t=1", "Title", "Artist", "", 1).unwrap();
        let file = Track {
            id: "local".into(),
            path: "D:/Music/Sample.flac".into(),
            title: first.title.clone(),
            artist: first.artist.clone(),
            ..Track::default()
        };
        assert_eq!(
            Artwork::for_song(&first),
            Some(Artwork::Video("abcdef12345".into()))
        );
        assert_eq!(
            Artwork::for_song(&second),
            Some(Artwork::Video("xyzXYZ_1234".into()))
        );
        assert_eq!(
            Artwork::for_song(&file),
            Some(Artwork::File(file.path.clone()))
        );
        let bad = Track {
            id: "yt:../../error".into(),
            ..file
        };
        assert!(Artwork::for_song(&bad).is_none());
    }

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
