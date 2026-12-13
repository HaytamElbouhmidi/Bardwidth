// SPDX-License-Identifier: GPL-3.0-only
// Adapted from ytm-rs v0.4.2 by grapedjuice and its contributors.
// Source: https://github.com/grapedjuice/ytm-rs (src/m4a.rs and src/video.rs).

//! Bardwidth v0.14.0 | Validate and remux complete AAC for native audio playback.

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        b.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn be64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(
        b.get(at..at.checked_add(8)?)?.try_into().ok()?,
    ))
}

struct BoxSpan<'a> {
    kind: &'a [u8],
    body: &'a [u8],
    start: usize,
    header: usize,
    end: usize,
}

fn box_spans(b: &[u8]) -> impl Iterator<Item = BoxSpan<'_>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let (size, header) = match be32(b, at)? {
            0 => (b.len().checked_sub(at)?, 8),
            1 => (usize::try_from(be64(b, at.checked_add(8)?)?).ok()?, 16),
            size => (size as usize, 8),
        };
        if size < header {
            return None;
        }
        let end = at.checked_add(size)?;
        let body = b.get(at.checked_add(header)?..end)?;
        let kind = b.get(at.checked_add(4)?..at.checked_add(8)?)?;
        let start = at;
        at = end;
        Some(BoxSpan {
            kind,
            body,
            start,
            header,
            end,
        })
    })
}

/// The complete boxes in `b`: type, contents.
fn boxes(b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    box_spans(b).map(|item| (item.kind, item.body))
}

/// The first box along `path`.
fn find<'a>(b: &'a [u8], path: &[&str]) -> Option<&'a [u8]> {
    let (head, rest) = path.split_first()?;
    let body = boxes(b).find(|(kind, _)| *kind == head.as_bytes())?.1;
    if rest.is_empty() {
        Some(body)
    } else {
        find(body, rest)
    }
}

// Keep memory and work bounded even when fragment metadata repeats media offsets.
const MAX_INPUT: usize = 24 * 1024 * 1024;
const MAX_OUTPUT: usize = 32 * 1024 * 1024;
const MAX_HEADER: usize = 2 * 1024 * 1024;
const MAX_BOXES: usize = 8192;
const MAX_RUNS: usize = 8192;
const MAX_SAMPLES: usize = 256 * 1024;

/// Keep each resulting chunk under a second for AAC at the usual sample rates.
const MAX_CHUNK: usize = 32;

/// Reject a partial container before its first decodable packet can hide missing audio.
pub fn prepare(data: Vec<u8>) -> Result<Vec<u8>, &'static str> {
    const INCOMPLETE: &str = "YouTube returned incomplete audio. Try this track again.";
    if data.len() > MAX_INPUT {
        return Err("This YouTube track exceeds the 24 MiB audio limit. Choose a shorter track.");
    }
    let mut end = 0;
    let (mut header, mut movie, mut media, mut fragmented) = (false, false, false, false);
    for item in box_spans(&data).take(MAX_BOXES) {
        end = item.end;
        match item.kind {
            b"ftyp" => header = item.body.len() >= 8,
            b"moov" => movie = !item.body.is_empty(),
            b"mdat" => media |= !item.body.is_empty(),
            b"moof" => fragmented = true,
            _ => {}
        }
    }
    if end != data.len() || !header || !movie || !media {
        return Err(INCOMPLETE);
    }
    if fragmented {
        unfragment(&data).ok_or(
            "Bardwidth could not prepare this fragmented YouTube audio. Choose another track.",
        )
    } else {
        Ok(data)
    }
}

/// A run of samples that sit together in the file: one `trun`'s.
struct Chunk {
    /// Where its first sample starts in the fragmented file.
    at: usize,
    sizes: Vec<u32>,
    bytes: usize,
}

/// `data` laid out as a plain MP4, or None when it isn't fragmented, or isn't laid out
/// the way YouTube's files are (one audio track, all of it there).
pub fn unfragment(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() > MAX_INPUT {
        return None;
    }
    let (mut moov, mut at, mut moofs, mut mdats) = (None, 0, Vec::new(), Vec::new());
    for item in box_spans(data).take(MAX_BOXES) {
        let body = item.body;
        match item.kind {
            b"moov" if moov.is_some() || body.len() > MAX_HEADER => return None,
            b"moov" => moov = Some(body),
            b"moof" => moofs.push((item.start, body)),
            b"mdat" => mdats.push(item.start + item.header..item.end),
            _ => {}
        }
        at = item.end;
    }
    // Reject any box that runs past the end of the buffered file.
    if at != data.len() || moofs.is_empty() {
        return None;
    }
    let moov = moov?;
    let trak = only(moov, b"trak")?;
    let mdia = only(trak, b"mdia")?;
    let hdlr = only(mdia, b"hdlr")?;
    let stbl = only(only(mdia, b"minf")?, b"stbl")?;
    let stsd = only(stbl, b"stsd")?;
    // This conversion handles one audio track and one AAC sample description.
    if hdlr.get(8..12)? != b"soun"
        || be32(stsd, 4)? != 1
        || !complete_boxes(stsd.get(8..)?)
        || boxes(stsd.get(8..)?).count() != 1
        || only(stsd.get(8..)?, b"mp4a").is_none()
        || be32(only(stbl, b"stsz")?, 8)? != 0
    {
        return None;
    }
    let (mut chunks, mut durations) = (Vec::new(), Vec::new());
    let mut media_duration = 0;
    let defaults = only(only(moov, b"mvex")?, b"trex")?;
    for (at, moof) in moofs {
        fragment(
            at,
            moof,
            defaults,
            &mut chunks,
            &mut durations,
            &mut media_duration,
        )?;
    }
    // Reject out-of-range or overlapping sample ranges before copying media bytes.
    let mut ranges = chunks
        .iter()
        .map(|c| (c.at, c.at + c.bytes))
        .collect::<Vec<_>>();
    ranges.sort_unstable();
    let mut last_end = 0;
    for (start, end) in ranges {
        let m = mdats.partition_point(|m| m.end <= start);
        if start < last_end
            || !mdats
                .get(m)
                .is_some_and(|m| m.start <= start && end <= m.end)
        {
            return None;
        }
        last_end = end;
    }
    if chunks.is_empty() {
        return None;
    }
    // Split the sample runs into short chunks while preserving byte order.
    let mut plain_chunks = Vec::new();
    let mut mdat_len = 0;
    for chunk in chunks {
        let mut at = chunk.at;
        mdat_len += chunk.bytes;
        for sizes in chunk.sizes.chunks(MAX_CHUNK) {
            let bytes = sizes.iter().map(|&size| size as usize).sum();
            plain_chunks.push(Chunk {
                at,
                sizes: sizes.to_vec(),
                bytes,
            });
            at += bytes;
        }
    }
    let ftyp = mp4_box(b"ftyp", b"M4A \0\0\0\0M4A mp42isom");
    // Offsets in the sample table count from the file's start, after `moov`.
    let moov_len = plain_moov(moov, &plain_chunks, &durations, media_duration, 0)?.len();
    let base = u32::try_from(ftyp.len() + moov_len + 8).ok()?;
    let output_size = (base as usize).checked_add(mdat_len)?;
    if output_size > MAX_OUTPUT {
        return None;
    }
    let moov = plain_moov(moov, &plain_chunks, &durations, media_duration, base)?;
    let mut out = Vec::with_capacity(output_size);
    out.extend_from_slice(&ftyp);
    out.extend_from_slice(&moov);
    out.extend_from_slice(&((mdat_len + 8) as u32).to_be_bytes());
    out.extend_from_slice(b"mdat");
    for chunk in &plain_chunks {
        out.extend_from_slice(data.get(chunk.at..chunk.at + chunk.bytes)?);
    }
    Some(out)
}

fn only<'a>(data: &'a [u8], kind: &[u8]) -> Option<&'a [u8]> {
    let mut matches = boxes(data).filter(|(candidate, _)| *candidate == kind);
    let first = matches.next()?.1;
    matches.next().is_none().then_some(first)
}

fn complete_boxes(data: &[u8]) -> bool {
    box_spans(data).last().map_or(0, |item| item.end) == data.len()
}

/// The samples of the fragment `moof` (at `moof_at` in the file), as chunks.
fn fragment(
    moof_at: usize,
    moof: &[u8],
    trex: &[u8],
    chunks: &mut Vec<Chunk>,
    durations: &mut Vec<u32>,
    media_duration: &mut u64,
) -> Option<()> {
    let traf = only(moof, b"traf")?;
    if !complete_boxes(moof) || !complete_boxes(traf) {
        return None;
    }
    // One sample description, the one `stsc` names.
    if be32(trex, 8)? != 1 {
        return None;
    }
    // Starts where the fragments before it end: no gap the sample table can't keep.
    if let Some(tfdt) = find(traf, &["tfdt"]) {
        let start = match tfdt.first()? {
            0 => u64::from(be32(tfdt, 4)?),
            1 => be64(tfdt, 4)?,
            _ => return None,
        };
        if start != *media_duration {
            return None;
        }
    }
    let tfhd = only(traf, b"tfhd")?;
    let flags = be32(tfhd, 0)? & 0xff_ffff;
    if be32(tfhd, 4)? != be32(trex, 4)? {
        return None;
    }
    let mut o = 8;
    let mut field = |on: bool, len: usize| -> Option<Option<u64>> {
        if !on {
            return Some(None);
        }
        let v = if len == 8 {
            be64(tfhd, o)?
        } else {
            be32(tfhd, o)? as u64
        };
        o += len;
        Some(Some(v))
    };
    // Without a base offset, offsets count from the `moof` (as YouTube's say they do).
    let base = field(flags & 0x1 != 0, 8)?.map_or(Some(moof_at), |b| usize::try_from(b).ok())?;
    if field(flags & 0x2 != 0, 4)?.is_some_and(|d| d != 1) {
        return None;
    }
    let default_duration = field(flags & 0x8 != 0, 4)?.map_or(be32(trex, 12)?, |d| d as u32);
    let default_size = field(flags & 0x10 != 0, 4)?.map_or(be32(trex, 16)?, |n| n as u32);
    let mut next = base;
    for (_, trun) in boxes(traf).filter(|(k, _)| *k == b"trun") {
        let flags = be32(trun, 0)? & 0xff_ffff;
        if flags & 0x800 != 0 || chunks.len() >= MAX_RUNS {
            return None;
        }
        let count = be32(trun, 4)? as usize;
        if durations.len().checked_add(count)? > MAX_SAMPLES {
            return None;
        }
        let mut o = 8;
        if flags & 0x1 != 0 {
            next = base.checked_add_signed(be32(trun, o)? as i32 as isize)?;
            o += 4;
        }
        if flags & 0x4 != 0 {
            o += 4;
        }
        let record = 4 * (flags & 0x700).count_ones() as usize;
        if o.checked_add(count.checked_mul(record)?)? > trun.len() {
            return None;
        }
        if count == 0 {
            continue;
        }
        let mut sizes = Vec::with_capacity(count);
        let mut bytes: usize = 0;
        for _ in 0..count {
            let mut take = |on: bool, default: u32| -> Option<u32> {
                if !on {
                    return Some(default);
                }
                o += 4;
                be32(trun, o - 4)
            };
            let duration = take(flags & 0x100 != 0, default_duration)?;
            let size = take(flags & 0x200 != 0, default_size)?;
            take(flags & 0x400 != 0, 0)?;
            if duration == 0 || size == 0 {
                return None;
            }
            bytes = bytes.checked_add(size as usize)?;
            *media_duration = media_duration.checked_add(u64::from(duration))?;
            durations.push(duration);
            sizes.push(size);
        }
        let at = next;
        next = next.checked_add(bytes)?;
        if next > MAX_INPUT {
            return None;
        }
        chunks.push(Chunk { at, sizes, bytes });
    }
    Some(())
}

/// `moov` without its fragments' defaults (`mvex`), its track's sample table listing
/// every sample, their chunks starting `base` bytes into the file.
fn plain_moov(
    moov: &[u8],
    chunks: &[Chunk],
    durations: &[u32],
    media_duration: u64,
    base: u32,
) -> Option<Vec<u8>> {
    if boxes(moov).filter(|(k, _)| *k == b"trak").count() != 1 {
        return None;
    }
    let stbl = |stbl: &[u8]| {
        let stsd = find(stbl, &["stsd"])?;
        Some(
            [
                mp4_box(b"stsd", stsd),
                stts(durations),
                stsc(chunks),
                stsz(chunks),
                stco(chunks, base)?,
            ]
            .concat(),
        )
    };
    let minf = |minf: &[u8]| {
        rebuild(minf, |kind, body| {
            Some(Some(if kind == b"stbl" {
                mp4_box(b"stbl", &stbl(body)?)
            } else {
                mp4_box(kind, body)
            }))
        })
    };
    let mdia = |mdia: &[u8]| {
        rebuild(mdia, |kind, body| {
            Some(Some(match kind {
                b"mdhd" => mp4_box(b"mdhd", &with_duration(body, media_duration)?),
                b"minf" => mp4_box(b"minf", &minf(body)?),
                _ => mp4_box(kind, body),
            }))
        })
    };
    // `mdia` last: its sample table is what grows, and playback looks for the edit list
    // (`edts`) in the file's first 64 KB.
    let trak = |trak: &[u8]| {
        let mut media = None;
        let mut out = rebuild(trak, |kind, body| {
            Some(match kind {
                b"mdia" => {
                    media = Some(mp4_box(b"mdia", &mdia(body)?));
                    None
                }
                _ => Some(mp4_box(kind, body)),
            })
        })?;
        out.extend_from_slice(&media?);
        Some(out)
    };
    let body = rebuild(moov, |kind, body| {
        Some(match kind {
            b"mvex" => None,
            b"trak" => Some(mp4_box(b"trak", &trak(body)?)),
            _ => Some(mp4_box(kind, body)),
        })
    })?;
    Some(mp4_box(b"moov", &body))
}

/// `body`'s boxes, each as `f` has it: `Some(None)` drops it, `None` gives up, as it
/// does on a box it can't read (one that would be lost).
fn rebuild(
    body: &[u8],
    mut f: impl FnMut(&[u8], &[u8]) -> Option<Option<Vec<u8>>>,
) -> Option<Vec<u8>> {
    let (mut out, mut read) = (Vec::with_capacity(body.len()), 0);
    for item in box_spans(body) {
        read = item.end;
        if let Some(b) = f(item.kind, item.body)? {
            out.extend_from_slice(&b);
        }
    }
    (read == body.len()).then_some(out)
}

/// An `mdhd` that says the track lasts `duration` (in its own timescale): the samples'
/// sum, which a fragmented file's needn't be.
fn with_duration(mdhd: &[u8], duration: u64) -> Option<Vec<u8>> {
    let mut b = mdhd.to_vec();
    match b.first()? {
        // All ones is "unknown".
        0 if b.len() >= 20 && be32(mdhd, 12)? > 0 && duration < u32::MAX as u64 => {
            b[16..20].copy_from_slice(&(duration as u32).to_be_bytes())
        }
        1 if b.len() >= 32 && be32(mdhd, 20)? > 0 => {
            b[24..32].copy_from_slice(&duration.to_be_bytes())
        }
        _ => return None,
    }
    Some(b)
}

fn mp4_box(kind: &[u8], body: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(body.len() + 8);
    b.extend_from_slice(&(body.len() as u32 + 8).to_be_bytes());
    b.extend_from_slice(kind);
    b.extend_from_slice(body);
    b
}

/// A full box (version 0, no flags) of `entries` 32-bit fields after `head`.
fn table(kind: &[u8], head: &[u32], entries: impl IntoIterator<Item = u32>) -> Vec<u8> {
    let body: Vec<u8> = [0]
        .into_iter()
        .chain(head.iter().copied())
        .chain(entries)
        .flat_map(u32::to_be_bytes)
        .collect();
    mp4_box(kind, &body)
}

/// Each sample's duration, as runs of the same.
fn stts(durations: &[u32]) -> Vec<u8> {
    let runs = runs(durations.iter().copied());
    table(
        b"stts",
        &[runs.len() as u32],
        runs.into_iter().flat_map(|(n, d)| [n, d]),
    )
}

/// How many samples each chunk has, as runs of the same (`first_chunk` counts from 1).
fn stsc(chunks: &[Chunk]) -> Vec<u8> {
    let mut first = 1;
    let runs: Vec<_> = runs(chunks.iter().map(|c| c.sizes.len() as u32))
        .into_iter()
        .map(|(n, samples)| {
            let entry = [first, samples, 1];
            first += n;
            entry
        })
        .collect();
    table(b"stsc", &[runs.len() as u32], runs.into_iter().flatten())
}

fn stsz(chunks: &[Chunk]) -> Vec<u8> {
    let sizes = chunks.iter().flat_map(|c| c.sizes.iter().copied());
    table(b"stsz", &[0, sizes.clone().count() as u32], sizes)
}

/// Where each chunk starts: one after another in `mdat`, from `base`.
fn stco(chunks: &[Chunk], base: u32) -> Option<Vec<u8>> {
    let mut at = base;
    let mut offsets = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        offsets.push(at);
        at = at.checked_add(u32::try_from(chunk.bytes).ok()?)?;
    }
    Some(table(b"stco", &[chunks.len() as u32], offsets))
}

/// `(how many in a row, value)`.
fn runs(values: impl Iterator<Item = u32>) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for v in values {
        match out.last_mut() {
            Some((n, last)) if *last == v => *n += 1,
            _ => out.push((1, v)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const AAC_FRAGMENTED: &[u8] = include_bytes!("../tests/audio/aac-lc-fragmented.m4a");

    fn assert_real_aac_decodes(data: Vec<u8>) {
        use rodio::Source;
        let data = prepare(data).unwrap();
        let decoder = rodio::Decoder::builder()
            .with_byte_len(data.len() as u64)
            .with_seekable(true)
            .with_data(std::io::Cursor::new(data))
            .build()
            .unwrap();
        let channels = usize::from(decoder.channels());
        let samples: Vec<_> = decoder.step_by(channels).collect();
        assert!((88_000..94_000).contains(&samples.len()));
        assert!(samples.iter().all(|sample| sample.is_finite()));
        assert!(samples.iter().any(|sample| sample.abs() > 0.05));
    }

    #[test]
    fn extended_size_fragment_boxes_preserve_actual_aac_and_offsets() {
        let mut extended = Vec::new();
        for item in box_spans(AAC_FRAGMENTED) {
            let mut body = item.body.to_vec();
            if item.kind == b"moof" {
                let offsets = box_spans(item.body)
                    .filter(|child| child.kind == b"traf")
                    .flat_map(|traf| {
                        box_spans(traf.body)
                            .filter(|child| child.kind == b"trun")
                            .map(move |run| traf.start + traf.header + run.start + run.header)
                    })
                    .collect::<Vec<_>>();
                for offset in offsets {
                    assert_ne!(be32(&body, offset).unwrap() & 1, 0);
                    // Both the moof and its mdat gain an eight-byte extended header.
                    let location = be32(&body, offset + 8).unwrap() + 16;
                    body[offset + 8..offset + 12].copy_from_slice(&location.to_be_bytes());
                }
            }
            extended.extend_from_slice(&1_u32.to_be_bytes());
            extended.extend_from_slice(item.kind);
            extended.extend_from_slice(&((body.len() + 16) as u64).to_be_bytes());
            extended.extend_from_slice(&body);
        }
        assert!(complete_boxes(&extended));
        assert_real_aac_decodes(extended);
    }

    #[test]
    fn final_size_to_end_media_box_preserves_actual_aac() {
        let final_media = box_spans(AAC_FRAGMENTED)
            .filter(|item| item.kind == b"mdat")
            .last()
            .unwrap();
        let mut data = AAC_FRAGMENTED[..final_media.end].to_vec();
        data[final_media.start..final_media.start + 4].fill(0);
        assert_real_aac_decodes(data);
    }

    #[test]
    fn incomplete_or_unbounded_box_headers_cannot_be_prepared() {
        for bytes in [
            [
                1_u32.to_be_bytes().as_slice(),
                b"mdat",
                &u64::MAX.to_be_bytes(),
            ]
            .concat(),
            [
                1_u32.to_be_bytes().as_slice(),
                b"mdat",
                &12_u64.to_be_bytes(),
            ]
            .concat(),
            [100_u32.to_be_bytes().as_slice(), b"mdat", &[0; 3]].concat(),
        ] {
            assert!(!complete_boxes(&bytes));
            assert!(prepare(bytes).is_err());
        }
    }

    fn fields(kind: &[u8], words: &[u32]) -> Vec<u8> {
        let body: Vec<_> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
        mp4_box(kind, &body)
    }

    fn container(kind: &[u8], bodies: Vec<Vec<u8>>) -> Vec<u8> {
        mp4_box(kind, &bodies.concat())
    }

    fn fragments() -> Vec<u8> {
        let mut description = vec![0, 0, 0, 0, 0, 0, 0, 1];
        description.extend(mp4_box(b"mp4a", &[0; 28]));
        let stbl = container(
            b"stbl",
            vec![mp4_box(b"stsd", &description), fields(b"stsz", &[0, 0, 0])],
        );
        let mdia = container(
            b"mdia",
            vec![
                fields(b"mdhd", &[0, 0, 0, 48_000, 0, 0]),
                mp4_box(b"hdlr", b"\0\0\0\0\0\0\0\0soun"),
                container(b"minf", vec![stbl]),
            ],
        );
        let moov = container(
            b"moov",
            vec![
                container(b"trak", vec![mdia]),
                container(b"mvex", vec![fields(b"trex", &[0, 1, 1, 1024, 3, 0])]),
            ],
        );
        let mut output = moov;
        for (start, payload) in [(0, b"abcdef"), (2 * 1024, b"ghijkl")] {
            let make_moof = |offset| {
                container(
                    b"moof",
                    vec![container(
                        b"traf",
                        vec![
                            fields(b"tfhd", &[0x0002_0000, 1]),
                            fields(b"tfdt", &[0, start]),
                            fields(b"trun", &[1, 2, offset]),
                        ],
                    )],
                )
            };
            let offset = u32::try_from(make_moof(0).len() + 8).unwrap();
            output.extend(make_moof(offset));
            output.extend(mp4_box(b"mdat", payload));
        }
        output
    }

    #[test]
    fn reconstructs_timeline_and_preserves_sample_bytes() {
        let original = fragments();
        let flat = unfragment(&original).unwrap();
        assert_eq!(find(&flat, &["mdat"]), Some(b"abcdefghijkl".as_slice()));
        let mdia = find(&flat, &["moov", "trak", "mdia"]).unwrap();
        assert_eq!(be32(find(mdia, &["mdhd"]).unwrap(), 16), Some(4096));
        let table = find(mdia, &["minf", "stbl", "stco"]).unwrap();
        let first = be32(table, 8).unwrap() as usize;
        let second = be32(table, 12).unwrap() as usize;
        assert_eq!(&flat[first..first + 6], b"abcdef");
        assert_eq!(&flat[second..second + 6], b"ghijkl");
        assert!(unfragment(&flat).is_none());
    }

    #[test]
    fn rejects_truncation_malicious_counts_and_non_audio_tracks() {
        let input = fragments();
        assert!(unfragment(&input[..input.len() - 1]).is_none());
        let mut input = input;
        let handler = input.windows(4).position(|kind| kind == b"soun").unwrap();
        input[handler..handler + 4].copy_from_slice(b"vide");
        assert!(unfragment(&input).is_none());
        input[handler..handler + 4].copy_from_slice(b"soun");
        let trun = input.windows(4).position(|kind| kind == b"trun").unwrap();
        input[trun + 8..trun + 12].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(unfragment(&input).is_none());
    }
}
