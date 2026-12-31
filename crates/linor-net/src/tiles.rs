//! The tile stream: only the changed parts of a screen are sent (E.6).

use crate::frame::{read_bin_up_to, read_json, write_bin, write_json, FrameError};
use crate::img::{bgra_to_rgb, encode_jpeg, jpeg_size, ImgError};
use linor_core::consts::{FRAME_WAIT_MS, FULL_FRAME_EVERY_MS, TILE_SIZE};
use linor_core::crypto::{verify_raw, KeyPair, Pk};
use linor_core::proto::{TilesEv, TilesHeader};
use linor_core::screen::Frame;
use std::sync::Arc;
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncWrite};
use uuid::Uuid;
use xxhash_rust::xxh3::Xxh3Default;

/// Largest accepted side of a picture.
pub const MAX_SIDE: u32 = 8192;
/// A JPEG of one tile is far smaller, and so is a whole frame.
const MAX_TILE: usize = 256 * 1024;
const MAX_FRAME: usize = 32 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum TileError {
    #[error(transparent)]
    Frame(#[from] FrameError),
    #[error("damaged tile frame")]
    Damaged,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TileGrid {
    pub w: u32,
    pub h: u32,
    pub cols: u32,
    pub rows: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl TileGrid {
    pub fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            cols: w.div_ceil(TILE_SIZE),
            rows: h.div_ceil(TILE_SIZE),
        }
    }

    pub fn len(&self) -> usize {
        self.cols as usize * self.rows as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The tiles at the right and bottom edges may be smaller.
    pub fn tile_rect(&self, tx: u32, ty: u32) -> Rect {
        let (x, y) = (tx * TILE_SIZE, ty * TILE_SIZE);
        Rect {
            x,
            y,
            w: TILE_SIZE.min(self.w - x),
            h: TILE_SIZE.min(self.h - y),
        }
    }

    /// Positions row by row; this is also the order of the tiles in a `TileStore`.
    fn positions(self) -> impl Iterator<Item = (u32, u32)> {
        (0..self.rows).flat_map(move |ty| (0..self.cols).map(move |tx| (tx, ty)))
    }

    fn index(&self, tx: u32, ty: u32) -> Option<usize> {
        (tx < self.cols && ty < self.rows).then(|| (ty * self.cols + tx) as usize)
    }
}

/// The rows of one tile.
fn rows(frame: &Frame, r: Rect) -> impl Iterator<Item = &[u8]> {
    let line = frame.w as usize * 4;
    let (left, len) = (r.x as usize * 4, r.w as usize * 4);
    let lines = frame.bgra.chunks_exact(line);
    lines
        .skip(r.y as usize)
        .take(r.h as usize)
        .map(move |row| &row[left..left + len])
}

#[derive(Debug, Clone, Default)]
struct Stored {
    hash: u64,
    /// 0: nothing is stored yet.
    version: u64,
    seal: Option<Seal>,
    jpeg: Arc<Vec<u8>>,
}

/// The newest picture as encoded tiles.
#[derive(Debug, Default)]
pub struct TileStore {
    grid: TileGrid,
    tiles: Vec<Stored>,
    version: u64,
    ts_ms: i64,
    cursor: (i32, i32),
}

impl TileStore {
    fn resize(&mut self, w: u32, h: u32) {
        if (self.grid.w, self.grid.h) != (w, h) {
            self.grid = TileGrid::new(w, h);
            self.tiles = vec![Stored::default(); self.grid.len()];
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.grid.w, self.grid.h)
    }

    /// Encodes the tiles that are different from the last picture.
    pub fn update(
        &mut self,
        frame: &Frame,
        cursor: (i32, i32),
        ts_ms: i64,
        quality: u8,
    ) -> Result<(), ImgError> {
        if frame.bgra.len() as u64 != u64::from(frame.w) * u64::from(frame.h) * 4 {
            return Err(ImgError::Size);
        }
        self.resize(frame.w, frame.h);
        self.version += 1;
        self.ts_ms = ts_ms;
        self.cursor = cursor;
        let grid = self.grid;
        for (tile, (tx, ty)) in self.tiles.iter_mut().zip(grid.positions()) {
            let rect = grid.tile_rect(tx, ty);
            let mut hash = Xxh3Default::new();
            rows(frame, rect).for_each(|row| hash.update(row));
            let hash = hash.digest();
            if tile.version != 0 && tile.hash == hash {
                continue;
            }
            let bgra: Vec<u8> = rows(frame, rect).flatten().copied().collect();
            let jpeg = encode_jpeg(&bgra_to_rgb(&bgra), rect.w, rect.h, quality)?;
            *tile = Stored {
                hash,
                version: self.version,
                seal: None,
                jpeg: Arc::new(jpeg),
            };
        }
        Ok(())
    }

    /// Keeps the tiles of a received frame, to give a complete picture to a later receiver.
    pub fn apply_remote(&mut self, frame: &TileFrame) {
        let head = &frame.header;
        self.resize(head.w, head.h);
        self.version += 1;
        self.ts_ms = head.ts_ms;
        self.cursor = (head.cx, head.cy);
        for tile in &frame.tiles {
            if let Some(i) = self.grid.index(tile.tx.into(), tile.ty.into()) {
                // Who passes the tiles on must not bring back an older one.
                if tile.seal.as_ref().map(|s| s.seq) < self.tiles[i].seal.as_ref().map(|s| s.seq) {
                    continue;
                }
                self.tiles[i] = Stored {
                    hash: 0,
                    version: self.version,
                    seal: tile.seal.clone(),
                    jpeg: tile.jpeg.clone(),
                };
            }
        }
    }

    fn select(&self, wanted: impl Fn(usize, &Stored) -> bool) -> Vec<Tile> {
        let all = self.tiles.iter().zip(self.grid.positions()).enumerate();
        all.filter(|(i, (tile, _))| wanted(*i, tile))
            .filter_map(|(_, (tile, at))| to_tile(tile, at))
            .collect()
    }

    /// Every tile has a content.
    fn complete(&self) -> bool {
        !self.tiles.is_empty() && self.tiles.iter().all(|t| t.version != 0)
    }
}

/// Signature of the teacher for one tile. The computer in between chooses the tiles for every
/// receiver, so a signature of the frame would not survive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seal {
    /// Version of the teacher's picture; it grows during the whole demonstration.
    pub seq: u64,
    pub sig: [u8; 64],
}

impl Seal {
    const LEN: usize = 8 + 64;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    pub tx: u16,
    pub ty: u16,
    pub seal: Option<Seal>,
    pub jpeg: Arc<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileFrame {
    pub header: TilesHeader,
    pub tiles: Vec<Tile>,
}

fn sealed_bytes(demo_id: Uuid, size: (u32, u32), tile: &Tile, seq: u64) -> Vec<u8> {
    let mut bytes = b"linor-tile-1\0".to_vec();
    bytes.extend(demo_id.as_bytes());
    bytes.extend(seq.to_be_bytes());
    bytes.extend(size.0.to_be_bytes());
    bytes.extend(size.1.to_be_bytes());
    bytes.extend(tile.tx.to_be_bytes());
    bytes.extend(tile.ty.to_be_bytes());
    bytes.extend_from_slice(&tile.jpeg);
    bytes
}

impl TileFrame {
    /// Signs every tile for a demonstration that another computer passes on.
    pub fn seal(&mut self, key: &KeyPair, demo_id: Uuid, seq: u64) {
        let size = (self.header.w, self.header.h);
        for tile in &mut self.tiles {
            let sig = key.sign_raw(&sealed_bytes(demo_id, size, tile, seq));
            tile.seal = Some(Seal { seq, sig });
        }
        self.header.sealed = true;
    }

    /// Every tile was signed by `owner` for this demonstration.
    pub fn is_sealed_by(&self, owner: &Pk, demo_id: Uuid) -> bool {
        let size = (self.header.w, self.header.h);
        self.tiles.iter().all(|tile| {
            tile.seal.as_ref().is_some_and(|seal| {
                verify_raw(
                    owner,
                    &sealed_bytes(demo_id, size, tile, seal.seq),
                    &seal.sig,
                )
            })
        })
    }

    /// Bytes on the wire, without the headers.
    pub fn bytes(&self) -> usize {
        self.tiles.iter().map(|t| t.jpeg.len()).sum()
    }
}

/// What one receiver has got. A slow receiver skips versions but always comes to the newest
/// picture, so nothing is queued.
#[derive(Debug, Default)]
pub struct TileSender {
    size: (u32, u32),
    /// Version of the store that was sent last.
    version: u64,
    cursor: (i32, i32),
    seq: u64,
    full_at: Option<Instant>,
}

impl TileSender {
    /// The next frame will be complete.
    pub fn refresh(&mut self) {
        self.full_at = None;
    }

    /// Version of the picture that `next_frame` gave last.
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn next_frame(&mut self, store: &TileStore) -> Option<TileFrame> {
        self.next_at(store, Instant::now())
    }

    fn next_at(&mut self, store: &TileStore, now: Instant) -> Option<TileFrame> {
        if !store.complete() {
            return None;
        }
        let every = Duration::from_millis(FULL_FRAME_EVERY_MS);
        let in_time = |at: Instant| now.saturating_duration_since(at) < every;
        let full = self.size != store.size() || !self.full_at.is_some_and(in_time);
        let changed = |tile: &Stored| full || tile.version > self.version;
        let mut tiles = store.select(|_, tile| changed(tile));
        // A cursor that moves over a still picture brings the tile under it, because a
        // frame without tiles is not allowed (E.6.4).
        if tiles.is_empty() && self.cursor != store.cursor {
            let tile = |v: i32| u32::try_from(v).unwrap_or(0) / TILE_SIZE;
            let under = store.grid.index(tile(store.cursor.0), tile(store.cursor.1));
            let under = under.unwrap_or(0);
            tiles = store.select(|i, _| i == under);
        }
        if tiles.is_empty() {
            return None;
        }
        let full = full || tiles.len() == store.tiles.len();
        if full {
            self.full_at = Some(now);
        }
        self.size = store.size();
        self.version = store.version;
        self.cursor = store.cursor;
        self.seq += 1;
        let (w, h) = store.size();
        let (cx, cy) = store.cursor;
        let header = TilesHeader {
            ev: TilesEv::Tiles,
            seq: self.seq,
            w,
            h,
            full,
            n: u32::try_from(tiles.len()).ok()?,
            ts_ms: store.ts_ms,
            cx,
            cy,
            sealed: tiles.iter().all(|t| t.seal.is_some()),
        };
        Some(TileFrame { header, tiles })
    }
}

fn to_tile(tile: &Stored, (tx, ty): (u32, u32)) -> Option<Tile> {
    Some(Tile {
        tx: tx.try_into().ok()?,
        ty: ty.try_into().ok()?,
        seal: tile.seal.clone(),
        jpeg: tile.jpeg.clone(),
    })
}

pub async fn write_tile_frame<W>(w: &mut W, frame: &TileFrame) -> Result<(), TileError>
where
    W: AsyncWrite + Unpin + ?Sized,
{
    write_json(w, &frame.header).await?;
    for tile in &frame.tiles {
        let mut body = Vec::with_capacity(4 + Seal::LEN + tile.jpeg.len());
        body.extend(tile.tx.to_be_bytes());
        body.extend(tile.ty.to_be_bytes());
        if let Some(seal) = tile.seal.as_ref().filter(|_| frame.header.sealed) {
            body.extend(seal.seq.to_be_bytes());
            body.extend(seal.sig);
        }
        body.extend_from_slice(&tile.jpeg);
        write_bin(w, &body).await?;
    }
    Ok(())
}

pub async fn read_tile_frame<R>(r: &mut R) -> Result<TileFrame, TileError>
where
    R: AsyncRead + Unpin + ?Sized,
{
    Ok(read_timed_frame(r).await?.0)
}

/// Tells also how long the tiles were on their way: from the header to the last one.
pub async fn read_timed_frame<R>(r: &mut R) -> Result<(TileFrame, Duration), TileError>
where
    R: AsyncRead + Unpin + ?Sized,
{
    // The next picture may come at any time, but one that has begun must also end.
    let header = read_json(r).await?;
    let begun = Instant::now();
    let limit = Duration::from_millis(FRAME_WAIT_MS);
    let tiles = tokio::time::timeout(limit, read_tiles(r, header)).await;
    let frame = tiles.map_err(|_| FrameError::Io(std::io::ErrorKind::TimedOut.into()))??;
    Ok((frame, begun.elapsed()))
}

/// Reads the tiles of a header that was already taken from the stream.
pub async fn read_tiles<R>(r: &mut R, header: TilesHeader) -> Result<TileFrame, TileError>
where
    R: AsyncRead + Unpin + ?Sized,
{
    let side = 1..=MAX_SIDE;
    if !side.contains(&header.w) || !side.contains(&header.h) {
        return Err(TileError::Damaged);
    }
    let grid = TileGrid::new(header.w, header.h);
    let n = header.n as usize;
    if n == 0 || n > grid.len() || (header.full && n != grid.len()) {
        return Err(TileError::Damaged);
    }
    let mut tiles = Vec::new();
    let mut left = MAX_FRAME;
    for _ in 0..n {
        let mut body = read_bin_up_to(r, MAX_TILE.min(left)).await?;
        left -= body.len();
        let [a, b, c, d, _, ..] = body[..] else {
            return Err(TileError::Damaged);
        };
        let (tx, ty) = (u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d]));
        if grid.index(tx.into(), ty.into()).is_none() {
            return Err(TileError::Damaged);
        }
        let seal = match header.sealed {
            true => Some(read_seal(&body[4..]).ok_or(TileError::Damaged)?),
            false => None,
        };
        body.drain(..4 + seal.as_ref().map_or(0, |_| Seal::LEN));
        let small = |(w, h): (u16, u16)| u32::from(w.max(h)) <= TILE_SIZE;
        if !jpeg_size(&body).is_some_and(small) {
            return Err(TileError::Damaged);
        }
        tiles.push(Tile {
            tx,
            ty,
            seal,
            jpeg: Arc::new(body),
        });
    }
    Ok(TileFrame { header, tiles })
}

/// A picture must follow the seal.
fn read_seal(body: &[u8]) -> Option<Seal> {
    let (seq, rest) = body.split_first_chunk::<8>()?;
    let (sig, jpeg) = rest.split_first_chunk::<64>()?;
    (!jpeg.is_empty()).then(|| Seal {
        seq: u64::from_be_bytes(*seq),
        sig: *sig,
    })
}

/// One buffer for `TileCanvas`: length of the header (u32, big-endian), the header as JSON,
/// then for every tile `tx`, `ty` (u16), length (u32) and the JPEG.
pub fn pack_for_ui(frame: &TileFrame) -> Vec<u8> {
    let header = serde_json::to_vec(&frame.header).unwrap_or_default();
    let mut out = Vec::with_capacity(4 + header.len() + frame.tiles.len() * 8 + frame.bytes());
    let len = |v: usize| u32::try_from(v).unwrap_or(0).to_be_bytes();
    out.extend(len(header.len()));
    out.extend(header);
    for tile in &frame.tiles {
        out.extend(tile.tx.to_be_bytes());
        out.extend(tile.ty.to_be_bytes());
        out.extend(len(tile.jpeg.len()));
        out.extend_from_slice(&tile.jpeg);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::img::tests::gradient;
    use image::RgbImage;

    fn store(frame: &Frame) -> TileStore {
        let mut store = TileStore::default();
        store.update(frame, (-1, -1), 0, 70).unwrap();
        store
    }

    /// Changes one pixel clearly.
    fn paint(frame: &mut Frame, x: u32, y: u32) {
        let at = ((y * frame.w + x) * 4) as usize;
        frame.bgra[at] ^= 0xFF;
    }

    /// Fills a square with a colour.
    fn fill(frame: &mut Frame, x: u32, y: u32, colour: u8) {
        for row in y..(y + 40).min(frame.h) {
            for col in x..(x + 40).min(frame.w) {
                let at = ((row * frame.w + col) * 4) as usize;
                frame.bgra[at..at + 3].fill(colour);
            }
        }
    }

    fn draw(picture: &mut RgbImage, frame: &TileFrame) {
        let head = &frame.header;
        if picture.dimensions() != (head.w, head.h) {
            *picture = RgbImage::new(head.w, head.h);
        }
        for tile in &frame.tiles {
            let open = image::load_from_memory(&tile.jpeg).unwrap().to_rgb8();
            let rect = TileGrid::new(head.w, head.h).tile_rect(tile.tx.into(), tile.ty.into());
            assert_eq!(open.dimensions(), (rect.w, rect.h));
            for (x, y, pixel) in open.enumerate_pixels() {
                picture.put_pixel(rect.x + x, rect.y + y, *pixel);
            }
        }
    }

    #[test]
    fn edges() {
        let grid = TileGrid::new(300, 256);
        assert_eq!((grid.cols, grid.rows), (3, 2));
        let rect = |x, y, w, h| Rect { x, y, w, h };
        assert_eq!(grid.tile_rect(2, 1), rect(256, 128, 44, 128));
        assert_eq!(grid.tile_rect(0, 0), rect(0, 0, 128, 128));
    }

    #[test]
    fn only_changes_are_sent() {
        let mut frame = gradient(300, 200);
        let mut store = store(&frame);
        let mut sender = TileSender::default();
        let first = sender.next_frame(&store).unwrap();
        assert!(first.header.full && first.tiles.len() == 6 && first.header.seq == 1);

        store.update(&frame, (-1, -1), 1, 70).unwrap();
        assert!(sender.next_frame(&store).is_none());

        paint(&mut frame, 299, 199);
        store.update(&frame, (-1, -1), 2, 70).unwrap();
        let next = sender.next_frame(&store).unwrap();
        let place = (next.tiles[0].tx, next.tiles[0].ty);
        assert_eq!((next.tiles.len(), place), (1, (2, 1)));
        assert_eq!((next.header.full, next.header.seq), (false, 2));
        assert_eq!((next.header.n, next.header.ts_ms), (1, 2));
        assert!(sender.next_frame(&store).is_none());
    }

    #[test]
    fn moving_cursor_brings_one_tile() {
        let frame = gradient(300, 200);
        let mut store = store(&frame);
        let mut sender = TileSender::default();
        sender.next_frame(&store).unwrap();
        store.update(&frame, (290, 10), 1, 70).unwrap();
        let next = sender.next_frame(&store).unwrap();
        assert_eq!((next.header.cx, next.header.cy), (290, 10));
        assert_eq!((next.tiles.len(), next.tiles[0].tx), (1, 2));
        // It left the monitor.
        store.update(&frame, (-1, -1), 2, 70).unwrap();
        assert_eq!(sender.next_frame(&store).unwrap().header.cx, -1);
        assert!(sender.next_frame(&store).is_none());
    }

    #[test]
    fn complete_frames() {
        let store_1 = store(&gradient(300, 200));
        let mut sender = TileSender::default();
        let start = Instant::now();
        assert!(sender.next_at(&store_1, start).unwrap().header.full);
        let every = Duration::from_millis(FULL_FRAME_EVERY_MS);
        let before = start + every - Duration::from_millis(1);
        assert!(sender.next_at(&store_1, before).is_none());
        assert!(sender.next_at(&store_1, start + every).unwrap().header.full);
        sender.refresh();
        assert!(sender.next_at(&store_1, start + every).unwrap().header.full);
        // Another size.
        let mut store_2 = store_1;
        store_2
            .update(&gradient(200, 100), (-1, -1), 0, 70)
            .unwrap();
        let next = sender.next_at(&store_2, start + every).unwrap();
        assert!(next.header.full && next.tiles.len() == 2 && next.header.w == 200);
        // Nothing to show yet.
        assert!(sender.next_frame(&TileStore::default()).is_none());
    }

    #[test]
    fn slow_receiver_comes_to_the_same_picture() {
        let mut frame = gradient(640, 360);
        let mut store = store(&frame);
        let (mut fast, mut slow) = (TileSender::default(), TileSender::default());
        let mut pictures = [RgbImage::new(0, 0), RgbImage::new(0, 0)];
        let mut relayed = TileStore::default();
        for i in 0..20u32 {
            let colour = u8::try_from(i * 12).unwrap();
            fill(&mut frame, i * 31 % 600, i * 17 % 320, colour);
            store.update(&frame, (-1, -1), i.into(), 70).unwrap();
            if let Some(next) = fast.next_frame(&store) {
                draw(&mut pictures[0], &next);
                relayed.apply_remote(&next);
            }
            if i % 5 == 4 {
                draw(&mut pictures[1], &slow.next_frame(&store).unwrap());
            }
        }
        assert_eq!(pictures[0], pictures[1]);
        let source = bgra_to_rgb(&frame.bgra);
        let diff = |(a, b): (&u8, &u8)| u64::from(a.abs_diff(*b));
        let sum: u64 = source.iter().zip(pictures[0].iter()).map(diff).sum();
        assert!(sum / (source.len() as u64) < 6, "{sum}");
        // A receiver behind a relay gets the same.
        let mut third = RgbImage::new(0, 0);
        let full = TileSender::default().next_frame(&relayed).unwrap();
        draw(&mut third, &full);
        assert!(full.header.full && third == pictures[0]);
    }

    #[tokio::test]
    async fn writing_and_reading() {
        let store = store(&gradient(300, 200));
        let frame = TileSender::default().next_frame(&store).unwrap();
        let mut wire = Vec::new();
        write_tile_frame(&mut wire, &frame).await.unwrap();
        let read = read_tile_frame(&mut wire.as_slice()).await.unwrap();
        assert_eq!(read, frame);
        // Cut in the middle.
        let cut = &wire[..wire.len() - 1];
        assert!(read_tile_frame(&mut &*cut).await.is_err());

        for bad in [
            TilesHeader {
                n: 7,
                ..frame.header.clone()
            },
            TilesHeader {
                n: 5,
                ..frame.header.clone()
            },
            TilesHeader {
                w: 0,
                ..frame.header.clone()
            },
        ] {
            let result = read_tiles(&mut wire.as_slice(), bad).await;
            assert!(matches!(result, Err(TileError::Damaged)));
        }
        let mut huge = frame.clone();
        huge.tiles[0].jpeg = Arc::new(vec![0; MAX_TILE]);
        let mut long = Vec::new();
        write_tile_frame(&mut long, &huge).await.unwrap();
        let result = read_tile_frame(&mut long.as_slice()).await;
        assert!(matches!(
            result,
            Err(TileError::Frame(FrameError::TooLarge))
        ));
        let mut outside = frame.clone();
        outside.tiles[0].tx = 3;
        let mut wire = Vec::new();
        write_tile_frame(&mut wire, &outside).await.unwrap();
        let result = read_tile_frame(&mut wire.as_slice()).await;
        assert!(matches!(result, Err(TileError::Damaged)));
    }

    #[tokio::test]
    async fn a_seal_survives_the_computer_in_between() {
        let key = KeyPair::generate().unwrap();
        let demo = Uuid::new_v4();
        let mut picture = gradient(300, 200);
        let mut source = store(&picture);
        let mut sender = TileSender::default();
        let mut first = sender.next_frame(&source).unwrap();
        first.seal(&key, demo, sender.version());
        paint(&mut picture, 5, 5);
        source.update(&picture, (0, 0), 2, 80).unwrap();
        let mut second = sender.next_frame(&source).unwrap();
        second.seal(&key, demo, sender.version());

        // It has skipped a frame and sends all tiles at once.
        let mut between = TileStore::default();
        between.apply_remote(&first);
        between.apply_remote(&second);
        let passed = TileSender::default().next_frame(&between).unwrap();
        let mut wire = Vec::new();
        write_tile_frame(&mut wire, &passed).await.unwrap();
        let got = read_tile_frame(&mut wire.as_slice()).await.unwrap();
        assert!(got.is_sealed_by(&key.public(), demo));
        assert!(!got.is_sealed_by(&key.public(), Uuid::new_v4()));
        assert!(!got.is_sealed_by(&KeyPair::generate().unwrap().public(), demo));

        let mut own = got.clone();
        own.tiles[2].jpeg = own.tiles[1].jpeg.clone();
        assert!(!own.is_sealed_by(&key.public(), demo));
        own.tiles[2].seal = None;
        assert!(!own.is_sealed_by(&key.public(), demo));

        // An older tile is not taken back.
        let mut last = TileStore::default();
        last.apply_remote(&got);
        last.apply_remote(&first);
        assert_eq!(last.tiles[0].jpeg, second.tiles[0].jpeg);
    }

    #[test]
    fn buffer_for_the_interface() {
        let store = store(&gradient(130, 10));
        let frame = TileSender::default().next_frame(&store).unwrap();
        let buffer = pack_for_ui(&frame);
        let head = u32::from_be_bytes(buffer[..4].try_into().unwrap()) as usize;
        let header: TilesHeader = serde_json::from_slice(&buffer[4..4 + head]).unwrap();
        assert_eq!(header, frame.header);
        let tiles = &buffer[4 + head..];
        let first = &frame.tiles[0].jpeg;
        assert_eq!(tiles[..4], [0, 0, 0, 0]);
        let len = u32::from_be_bytes(tiles[4..8].try_into().unwrap()) as usize;
        assert_eq!(len, first.len());
        assert_eq!(tiles[8..8 + len], first[..]);
        assert_eq!(tiles[8 + len..12 + len], [0, 1, 0, 0]);
        assert_eq!(buffer.len(), 4 + head + 16 + frame.bytes());
    }
}
