//! Bardwidth 0.10.0 | Read game tags from Steam's local application cache.
//!
//! Cache layout reference: https://github.com/xPaw/SteamAppInfo

use std::{
    fs::{self, File},
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
};

const INLINE_KEYS: u32 = 0x0756_4427;
const INLINE_KEYS_WITH_HASH: u32 = 0x0756_4428;
const INDEXED_KEYS: u32 = 0x0756_4429;
const SHARDED_CACHE: u32 = 0x0756_442a;
const SHARD_COUNT: u32 = 256;
const SHARD_HEADER_BYTES: u64 = 44;
const MAX_CACHE_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_SHARD_BYTES: u64 = 128 * 1024 * 1024;
const MAX_APP_RECORDS: usize = 1_000_000;
const MAX_RECORD_BYTES: u64 = 8 * 1024 * 1024;
const MAX_KEY_TABLE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_KEYS: u32 = 160_000;
const MAX_TAGS: usize = 64;
const MAX_DEPTH: usize = 32;

fn invalid(detail: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, detail)
}

/// Call off the playback thread. Returns tag IDs in the order recorded by Steam.
pub(crate) fn store_tags(path: &Path, app_id: u32) -> io::Result<Option<Vec<u32>>> {
    if app_id == 0 {
        return Ok(None);
    }
    let shard = shard_for(app_id);
    let relative = format!("appinfo_{shard:02x}.vdf");
    let shard_path = path.with_file_name("appinfo").join(relative);
    if let Some((reader, size)) = open_cache(&shard_path, MAX_SHARD_BYTES)?
        && let Some(tags) = lookup_shard(reader, size, shard, app_id)?
    {
        return Ok(Some(tags));
    }
    match open_cache(path, MAX_CACHE_BYTES)? {
        Some((reader, size)) => lookup_monolith(reader, size, app_id),
        None => Ok(None),
    }
}

fn shard_for(app_id: u32) -> u32 {
    let mut hash = app_id;
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85eb_ca6b);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0xc2b2_ae35);
    (hash ^ (hash >> 16)) & 0xff
}

fn open_cache(path: &Path, limit: u64) -> io::Result<Option<(BufReader<File>, u64)>> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() || metadata.len() > limit {
        return Err(invalid("Unexpected Steam cache file"));
    }
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(invalid("Unexpected Steam cache file"));
    }
    Ok(Some((BufReader::new(file), metadata.len())))
}

fn read_u32(input: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_u64(input: &mut impl Read) -> io::Result<u64> {
    let mut bytes = [0; 8];
    input.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

fn lookup_monolith(
    mut input: BufReader<File>,
    size: u64,
    app_id: u32,
) -> io::Result<Option<Vec<u32>>> {
    let version = read_u32(&mut input)?;
    if read_u32(&mut input)? != 1 {
        return Err(invalid("Unexpected Steam cache universe"));
    }
    let (record_start, record_end, header_size) = match version {
        INLINE_KEYS => (8, size, 40),
        INLINE_KEYS_WITH_HASH => (8, size, 60),
        INDEXED_KEYS => (16, read_u64(&mut input)?, 60),
        _ => return Err(invalid("Unrecognized Steam cache version")),
    };
    if record_end > size || record_end < record_start + 4 {
        return Err(invalid("Invalid Steam cache record bounds"));
    }

    let mut pos = record_start;
    for _ in 0..MAX_APP_RECORDS {
        if record_end - pos < 4 {
            return Err(invalid("Steam cache ends before its app marker"));
        }
        let id = read_u32(&mut input)?;
        if id == 0 {
            return Ok(None);
        }
        if record_end - pos < 8 {
            return Err(invalid("Truncated Steam cache record"));
        }
        let len = u64::from(read_u32(&mut input)?);
        let next = pos + 8 + len;
        if len < header_size || next > record_end {
            return Err(invalid("Invalid Steam cache record length"));
        }
        if id == app_id {
            if len == header_size {
                return Ok(None);
            }
            let keys = if version == INDEXED_KEYS {
                if size - record_end < 4 {
                    return Err(invalid("Truncated Steam cache string table"));
                }
                input.seek(SeekFrom::Start(record_end))?;
                let count = read_u32(&mut input)?;
                Some(read_key_table(&mut input, count, size - record_end - 4)?)
            } else {
                None
            };
            return read_tags(
                &mut input,
                pos + 8 + header_size,
                len - header_size,
                keys.as_deref(),
            );
        }
        input.seek_relative(len as i64)?;
        pos = next;
    }
    Err(invalid("Too many Steam cache records"))
}

fn lookup_shard(
    mut input: BufReader<File>,
    size: u64,
    shard: u32,
    app_id: u32,
) -> io::Result<Option<Vec<u32>>> {
    if read_u32(&mut input)? != SHARDED_CACHE
        || read_u32(&mut input)? != 1
        || read_u32(&mut input)? != shard
        || read_u32(&mut input)? != SHARD_COUNT
    {
        return Err(invalid("Unrecognized Steam cache shard"));
    }
    let count = u64::from(read_u32(&mut input)?);
    let index_len = u64::from(read_u32(&mut input)?);
    let key_count = read_u32(&mut input)?;
    let key_len = u64::from(read_u32(&mut input)?);
    let data_len = u64::from(read_u32(&mut input)?);
    // Steam may be replacing the cache. Check all spans before reading them.
    let key_pos = SHARD_HEADER_BYTES + index_len;
    let data_pos = key_pos + key_len;
    if count > index_len / 16 || count > MAX_APP_RECORDS as u64 || data_pos + data_len != size {
        return Err(invalid("Invalid Steam cache shard index"));
    }
    input.seek(SeekFrom::Start(SHARD_HEADER_BYTES))?;
    let mut remaining = index_len;
    for _ in 0..count {
        if remaining < 16 {
            return Err(invalid("Truncated Steam cache shard index"));
        }
        let id = read_u32(&mut input)?;
        let data_offset = u64::from(read_u32(&mut input)?);
        let len = u64::from(read_u32(&mut input)?);
        let summary_len = u64::from(read_u32(&mut input)?);
        if summary_len > remaining - 16 {
            return Err(invalid("Invalid Steam cache shard summary"));
        }
        if id == app_id {
            if len <= 20 || data_offset + len > data_len {
                return Err(invalid("Invalid Steam cache shard record"));
            }
            input.seek(SeekFrom::Start(key_pos))?;
            let keys = read_key_table(&mut input, key_count, key_len)?;
            return read_tags(
                &mut input,
                data_pos + data_offset + 20,
                len - 20,
                Some(&keys),
            );
        }
        input.seek_relative(summary_len as i64)?;
        remaining -= 16 + summary_len;
    }
    Ok(None)
}

fn read_bytes(input: &mut impl Read, len: u64, limit: u64) -> io::Result<Vec<u8>> {
    if len > limit {
        return Err(invalid("Steam cache section exceeds its read limit"));
    }
    let mut bytes = vec![0; len as usize];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

#[derive(Clone, Copy, PartialEq)]
enum Key {
    AppInfo,
    Common,
    StoreTags,
    Rank(usize),
    Ignore,
}

impl Key {
    fn from_bytes(bytes: &[u8]) -> Self {
        match bytes {
            b"appinfo" => Self::AppInfo,
            b"common" => Self::Common,
            b"store_tags" => Self::StoreTags,
            _ => ascii_number(bytes)
                .and_then(|number| usize::try_from(number).ok())
                .filter(|&rank| rank < MAX_TAGS)
                .map_or(Self::Ignore, Self::Rank),
        }
    }
}

fn read_key_table(input: &mut impl Read, count: u32, len: u64) -> io::Result<Vec<Key>> {
    if count > MAX_KEYS || u64::from(count) > len {
        return Err(invalid("Invalid Steam cache key count"));
    }
    let bytes = read_bytes(input, len, MAX_KEY_TABLE_BYTES)?;
    let mut table = Vec::with_capacity(count as usize);
    let mut data = bytes.as_slice();
    for _ in 0..count {
        table.push(Key::from_bytes(c_string(&mut data)?));
    }
    if data.iter().any(|&byte| byte != 0) {
        return Err(invalid("Unexpected data after Steam cache keys"));
    }
    Ok(table)
}

fn ascii_number(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || bytes.len() > 10 || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

fn c_string<'a>(input: &mut &'a [u8]) -> io::Result<&'a [u8]> {
    let end = input
        .iter()
        .position(|&value| value == 0)
        .ok_or_else(|| invalid("Unterminated Steam cache string"))?;
    let (text, next) = input.split_at(end);
    *input = &next[1..];
    Ok(text)
}

fn take<'a>(input: &mut &'a [u8], count: usize) -> io::Result<&'a [u8]> {
    let (bytes, next) = input
        .split_at_checked(count)
        .ok_or_else(|| invalid("Truncated Steam cache value"))?;
    *input = next;
    Ok(bytes)
}

#[derive(Clone, Copy)]
enum Scope {
    AppInfo,
    Common,
    StoreTags,
    Ignore,
}

impl Scope {
    fn child(self, key: Key) -> Self {
        match (self, key) {
            (Self::AppInfo, Key::Common) => Self::Common,
            (Self::Common, Key::StoreTags) => Self::StoreTags,
            _ => Self::Ignore,
        }
    }
}

fn read_tags(
    input: &mut (impl Read + Seek),
    pos: u64,
    len: u64,
    keys: Option<&[Key]>,
) -> io::Result<Option<Vec<u32>>> {
    input.seek(SeekFrom::Start(pos))?;
    let bytes = read_bytes(input, len, MAX_RECORD_BYTES)?;
    let mut data = bytes.as_slice();
    let mut ranked = [None; MAX_TAGS];
    let root = take(&mut data, 1)?[0];
    match root {
        8 | 11 if data.is_empty() => return Ok(None),
        0 => {}
        _ => return Err(invalid("Invalid Steam cache root object")),
    }
    let scope = match read_key(&mut data, keys)? {
        Key::AppInfo => Scope::AppInfo,
        Key::Common => Scope::Common,
        _ => Scope::Ignore,
    };
    read_object(&mut data, keys, scope, &mut ranked, 0)?;
    if !matches!(data, [8] | [11]) {
        return Err(invalid("Invalid Steam cache record ending"));
    }
    let mut result = Vec::new();
    for id in ranked.into_iter().flatten() {
        if !result.contains(&id) {
            result.push(id);
        }
    }
    Ok((!result.is_empty()).then_some(result))
}

fn read_key(input: &mut &[u8], keys: Option<&[Key]>) -> io::Result<Key> {
    match keys {
        Some(table) => table
            .get(read_u32(input)? as usize)
            .copied()
            .ok_or_else(|| invalid("Steam cache key index is out of range")),
        None => Ok(Key::from_bytes(c_string(input)?)),
    }
}

fn read_object(
    input: &mut &[u8],
    keys: Option<&[Key]>,
    scope: Scope,
    ranked: &mut [Option<u32>; MAX_TAGS],
    depth: usize,
) -> io::Result<()> {
    if depth > MAX_DEPTH {
        return Err(invalid("Steam cache objects are nested too deeply"));
    }
    loop {
        let kind = take(input, 1)?[0];
        if matches!(kind, 8 | 11) {
            return Ok(());
        }
        let key = read_key(input, keys)?;
        if kind == 0 {
            read_object(input, keys, scope.child(key), ranked, depth + 1)?;
        } else {
            let id = read_value(input, kind)?;
            if let (Scope::StoreTags, Key::Rank(rank), Some(id)) = (scope, key, id)
                && id != 0
            {
                ranked[rank].get_or_insert(id);
            }
        }
    }
}

fn read_value(input: &mut &[u8], kind: u8) -> io::Result<Option<u32>> {
    match kind {
        1 => return Ok(ascii_number(c_string(input)?)),
        2 => {
            let raw = read_u32(input)? as i32;
            return Ok(u32::try_from(raw).ok());
        }
        3 | 4 | 6 => {
            take(input, 4)?;
        }
        5 => {
            let chars = read_u32(input)? as usize;
            let bytes = chars
                .checked_mul(2)
                .ok_or_else(|| invalid("Invalid Steam cache wide string"))?;
            take(input, bytes)?;
        }
        7 | 10 => return Ok(u32::try_from(read_u64(input)?).ok()),
        9 => {
            let len = read_u32(input)? as usize;
            take(input, len)?;
        }
        _ => return Err(invalid("Unrecognized Steam cache value type")),
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP_ID: u32 = 730;
    const KEYS: &[&str] = &[
        "appinfo",
        "common",
        "unrelated",
        "store_tags",
        "0",
        "1",
        "2",
        "3",
        "4",
        "5",
    ];

    fn number(bytes: &mut Vec<u8>, value: u32) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn payload(indexed: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut entry = |kind: u8, key, value: &[u8]| {
            bytes.push(kind);
            if let Some(key) = key {
                if indexed {
                    number(&mut bytes, key);
                } else {
                    bytes.extend_from_slice(KEYS[key as usize].as_bytes());
                    bytes.push(0);
                }
            }
            bytes.extend_from_slice(value);
        };
        entry(0, Some(0), &[]);
        entry(0, Some(2), &[]);
        // Only appinfo.common.store_tags can contribute values.
        entry(0, Some(1), &[]);
        entry(0, Some(3), &[]);
        entry(1, Some(4), b"999\0");
        entry(8, None, &[]);
        entry(8, None, &[]);
        entry(8, None, &[]);
        entry(0, Some(1), &[]);
        entry(0, Some(3), &[]);
        entry(1, Some(6), b"9\0");
        entry(1, Some(4), b"19\0");
        entry(2, Some(5), &492_u32.to_le_bytes());
        entry(7, Some(7), &19_u64.to_le_bytes());
        entry(1, Some(8), b"non-numeric\0");
        entry(2, Some(9), &u32::MAX.to_le_bytes());
        entry(8, None, &[]);
        entry(8, None, &[]);
        entry(8, None, &[]);
        entry(8, None, &[]);
        bytes
    }

    fn keys() -> Vec<u8> {
        KEYS.join("\0")
            .into_bytes()
            .into_iter()
            .chain([0])
            .collect()
    }

    fn monolith(version: u32) -> Vec<u8> {
        let header_len = if version == INLINE_KEYS { 40 } else { 60 };
        let mut file = Vec::new();
        number(&mut file, version);
        number(&mut file, 1);
        if version == INDEXED_KEYS {
            file.extend_from_slice(&0_u64.to_le_bytes());
        }
        for id in [120, APP_ID, 999] {
            let data = payload(version == INDEXED_KEYS);
            number(&mut file, id);
            number(&mut file, (data.len() + header_len) as u32);
            file.resize(file.len() + header_len, 0);
            file.extend_from_slice(&data);
        }
        number(&mut file, 0);
        if version == INDEXED_KEYS {
            let position = file.len() as u64;
            file[8..16].copy_from_slice(&position.to_le_bytes());
            number(&mut file, KEYS.len() as u32);
            file.extend_from_slice(&keys());
        }
        file
    }

    fn shard() -> Vec<u8> {
        let keys = keys();
        let data = payload(true);
        let summary_len = 45;
        let index_len = (16 + summary_len) * 2;
        let mut file = Vec::new();
        for value in [
            SHARDED_CACHE,
            1,
            shard_for(APP_ID),
            SHARD_COUNT,
            2,
            index_len,
            KEYS.len() as u32,
            keys.len() as u32,
            data.len() as u32 + 20 + 13,
            0,
            0,
        ] {
            number(&mut file, value);
        }
        for (id, offset, len) in [(120, 0, 13), (APP_ID, 13, data.len() as u32 + 20)] {
            for value in [id, offset, len, summary_len] {
                number(&mut file, value);
            }
            file.resize(file.len() + summary_len as usize, 0);
        }
        file.extend_from_slice(&keys);
        file.resize(file.len() + 13 + 20, 0);
        file.extend_from_slice(&data);
        file
    }

    #[test]
    fn monolithic_formats_find_one_app_and_order_unique_tags() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("appinfo.vdf");
        for magic in [INLINE_KEYS, INLINE_KEYS_WITH_HASH, INDEXED_KEYS] {
            fs::write(&path, monolith(magic)).unwrap();
            assert_eq!(store_tags(&path, APP_ID).unwrap(), Some(vec![19, 492, 9]));
            assert_eq!(store_tags(&path, 250).unwrap(), None);
        }
    }

    #[test]
    fn split_cache_finds_the_expected_shard_without_legacy_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("appinfo.vdf");
        let shards = dir.path().join("appinfo");
        fs::create_dir(&shards).unwrap();
        let filename = shards.join(format!("appinfo_{:02x}.vdf", shard_for(APP_ID)));
        assert_eq!(store_tags(&path, APP_ID).unwrap(), None);
        fs::write(&filename, shard()).unwrap();
        assert_eq!(store_tags(&path, APP_ID).unwrap(), Some(vec![19, 492, 9]));
    }

    #[test]
    fn malformed_cache_spans_and_unterminated_keys_reject_lookup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("appinfo.vdf");
        let mut bytes = monolith(INDEXED_KEYS);
        bytes[20..24].copy_from_slice(&u32::MAX.to_le_bytes());
        fs::write(&path, bytes).unwrap();
        assert!(store_tags(&path, APP_ID).is_err());

        let mut bytes = monolith(INDEXED_KEYS);
        bytes.pop();
        fs::write(&path, bytes).unwrap();
        assert!(store_tags(&path, APP_ID).is_err());

        let shards = dir.path().join("appinfo");
        fs::create_dir(&shards).unwrap();
        let filename = shards.join(format!("appinfo_{:02x}.vdf", shard_for(APP_ID)));
        let mut bytes = shard();
        bytes[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
        fs::write(&filename, bytes).unwrap();
        assert!(store_tags(&path, APP_ID).is_err());
    }

    #[test]
    fn malformed_binary_keys_and_objects_reject_lookup() {
        let table: Vec<_> = KEYS
            .iter()
            .map(|key| Key::from_bytes(key.as_bytes()))
            .collect();
        let mut bytes = payload(true);
        bytes[1..5].copy_from_slice(&u32::MAX.to_le_bytes());
        let mut stream = io::Cursor::new(&bytes);
        assert!(read_tags(&mut stream, 0, bytes.len() as u64, Some(&table)).is_err());

        let mut bytes = payload(true);
        bytes.pop();
        let mut stream = io::Cursor::new(&bytes);
        assert!(read_tags(&mut stream, 0, bytes.len() as u64, Some(&table)).is_err());
    }
}
