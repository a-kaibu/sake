//! 面を使う仕事の本体: ゲストのメモリから描く行を読み、面に描き、読んだ画素をゲストへ書く。

use sake_geom::{Point, Size, Span};
use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::Va;
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::job::{Job, Reading, Source, bits_of, drawn, read_image};
use super::surface::Active;
use super::{Refusal, checked, refusal};
use crate::context::Context;
use crate::driver::Stage;
use crate::driver::calls::Wgl;
use crate::frame::Bounds;
use crate::frame::blit::Read;
use crate::frame::clear::Buffers;
use crate::frame::copy::{Copy, window_rows};
use crate::frame::draw::{Brush, Stamp};
use crate::frame::pen::writable;
use crate::frame::read::{Overlap, Reader, Stretch};
use crate::frame::Frame;
use crate::framebuffer::{self};
use crate::image::{Image, Packing, Piece, PixelFormat, read};
use crate::memory::{Twice, span_length};
use crate::number::{index, word};
use crate::pixel::Store;
use crate::state::Area;
use crate::texture::upload::{Part, Spot, Whole};
use crate::transfer::Change;
use crate::view::View;

/// 描く所のある行と、触れられなかった番地。
#[derive(Clone, Debug, Default, Save)]
pub struct Rows {
    /// 行の番号、バイト、初めの画素のビット。
    pub(super) list: Vec<(u32, Vec<u8>, u8)>,
    /// 触れられなかった番地。
    pub(super) stopped: Option<u32>,
}

/// 面に触れる前の準備。
pub(super) enum Prepared {
    /// 面に触れずに終える。
    Skip,
    /// 描く (画像の仕事は描く行を持つ)。
    Ready(Option<Rows>),
}

/// 画像を描く所。
struct Spotted {
    /// ラスタの位置の、窓の座標。
    window: [f64; 3],
    /// ラスタの位置の、単精度の窓の座標と切り取りの w。
    shown: [f32; 4],
    /// 画素の拡大。
    zoom: [f32; 2],
    /// 面の書ける範囲。
    bounds: Bounds,
}

/// 今の文脈の、画像を描く所。ラスタの位置が使えなければ `None`。
fn brushed(state: &mut Wgl<'_>) -> Option<Spotted> {
    let Stage { context, shared, frame } = state.driver.stage(state.thread)?;
    let offscreen = framebuffer::blank(context, shared);
    let frame = offscreen.as_ref().absent(Absent::Unset, frame);
    let raster = context.groups.current.raster;
    let (_, height) = frame.size();
    raster.valid.then(|| Spotted { window: raster.window(height), shown: raster.shown(height), zoom: context.groups.transfer.zoom, bounds: writable(frame, &context.groups) })
}

/// glDrawPixels の画像の置き方。
fn placed(image: &Image, Spotted { window: [_, y, _], shown: [x, ..], zoom, bounds }: &Spotted) -> Stamp {
    Stamp::new([f64::from(*x), *y], *zoom, image.format == PixelFormat::DepthComponent, *bounds)
}

/// 読んだバイトと、触れられなかった番地。
fn bytes_of(guest: &mut Guest<'_>, from: &Source, piece: &Piece, group: u32) -> Result<(Vec<u8>, Option<u32>), Halt> {
    let mut pixels = match from {
        Source::Guest(store, base) => read::Pixels::Guest(*store, *base, guest),
        Source::Kept(kept) => read::Pixels::Kept(kept),
    };
    let (bytes, fault) = pixels.part(piece, group)?;
    match fault {
        Some(Halt::Fault(fault)) => Ok((bytes, Some(fault.addr))),
        Some(halt) => Err(halt),
        None => Ok((bytes, None)),
    }
}

/// 画像 `image` の、置き方 `stamp` で描く所のある行と、その行の画素の続きのバイト。触れられなければ、そこまで。
fn image_rows(guest: &mut Guest<'_>, image: &Image, stamp: &Stamp, from: &Source) -> Result<Rows, Halt> {
    let (store, columns) = (from.store(), stamp.across.reach(image.width));
    let mut rows = Rows::default();
    if columns.is_empty() {
        return Ok(rows);
    }
    for row in stamp.up.reach(image.height).filter(|row| !stamp.up.cells(*row).is_empty()) {
        let piece = image.piece(&store, row, Span { start: columns.start, len: span_length(&columns) });
        let (bytes, stopped) = bytes_of(guest, from, &piece, image.unit(true))?;
        rows.list.push((row, bytes, piece.bit));
        if stopped.is_some() {
            rows.stopped = stopped;
            break;
        }
    }
    Ok(rows)
}

/// 面を合わせた後の準備: ラスタの位置を動かすか、描く行を読む。
pub(super) fn prepare(state: &mut Wgl<'_>, job: &Job) -> Result<Prepared, Refusal> {
    let api = job.api();
    Ok(match job {
        Job::Raster(place) => {
            if let Some(Stage { context, shared, frame }) = state.driver.stage(state.thread) {
                let (_, height) = match framebuffer::blank(context, shared) {
                    Some(offscreen) => offscreen.size(),
                    None => frame.size(),
                };
                context.move_raster(*place, height);
            }
            Prepared::Skip
        }
        Job::Pixels(picture, from) => {
            let Some(image) = state.driver.current_state(state.thread).and_then(|(context, _)| checked(context, |context| drawn(context, *picture))) else { return Ok(Prepared::Skip) };
            let Some(spot) = brushed(state) else { return Ok(Prepared::Skip) };
            Prepared::Ready(Some(image_rows(&mut state.guest, &image, &placed(&image, &spot), from).map_err(|halt| refusal(api, halt))?))
        }
        Job::Bits(bitmap, from) => {
            let Ok(image) = bits_of(bitmap.size) else { return Ok(Prepared::Skip) };
            let Some(Spotted { shown: [x, y, ..], bounds, .. }) = brushed(state) else { return Ok(Prepared::Skip) };
            let rows = image_rows(&mut state.guest, &image, &bitmap.stamp([x, y], bounds), from).map_err(|halt| refusal(api, halt))?;
            // 一ビットずつの画像は、触れられない所があれば何も描かない。
            if let Some(at) = rows.stopped {
                state.guest.read::<1>(Va::new(at)).map_err(|halt| refusal(api, halt))?;
            }
            Prepared::Ready(Some(rows))
        }
        Job::Rectangle(_) | Job::Shape(..) | Job::Clear(_) | Job::Accum(..) | Job::Copy { .. } | Job::Blit(_) | Job::Read(_) | Job::Whole(..) | Job::Part(..) => Prepared::Ready(None),
    })
}

/// 読んだ画素の、書く所ごとのバイトと、残すビットのある画素の値。
type Written = Vec<(Piece, Vec<u8>, Vec<u8>)>;

/// 描いて得たもの。
pub(super) enum Made {
    Nothing,
    /// glReadPixels で書くもの。
    Pixels(Written),
    /// 読む側の面の写しと、色を読む面。
    Snapshot(Frame, crate::names::Side),
}

/// 仕事を面に行う。
pub(super) fn draw(active: &Active, Stage { context, shared, frame }: Stage<'_>) -> Made {
    let job = active.job();
    if active.taken().is_none() && matches!(job, Job::Copy { apart: true, .. } | Job::Blit(_)) {
        return Made::Snapshot(frame.clone(), context.groups.read);
    }
    match job {
        Job::Raster(_) => {}
        Job::Rectangle([from, to]) => context.rectangle(shared, frame, *from, *to),
        Job::Shape(primitive, vertices) => context.draw(shared, frame, *primitive, vertices),
        Job::Clear(bits) => {
            if let Ok(buffers) = Buffers::new(*bits) {
                frame.clear(&context.groups, buffers);
            }
        }
        Job::Accum(operation, value) => {
            if let Err(error) = frame.accumulate(&context.groups, *operation, *value) {
                context.record(error);
            }
        }
        Job::Copy { area: [x, y, width, height], source, apart: _ } => {
            if let Ok(copy) = Copy::new(Point { x: *x, y: *y }, Size { width: *width, height: *height }, *source) {
                context.settle(shared);
                let read = active.taken().map(|(frame, color)| Read { frame, color: *color });
                copy.run(read, frame, &context.groups, &context.maps, &context.cloths(shared));
            }
        }
        Job::Blit(blit) => {
            if let (Ok(planes), Some((source, color))) = (blit.planes(), active.taken()) {
                let chosen = context.framebuffers.blitted(planes);
                if let Err(error) = blit.run(Read { frame: source, color: *color }, frame, &context.groups, chosen) {
                    context.record(error);
                }
            }
        }
        Job::Pixels(picture, from) => {
            if let (Ok(image), Some(rows)) = (drawn(context, *picture), active.rows()) {
                brush_pixels(Stage { context, shared, frame }, &image, from.store(), rows);
            }
        }
        Job::Bits(bitmap, from) => {
            if let (Ok(image), Some(rows)) = (bits_of(bitmap.size), active.rows()) {
                let store = from.store();
                context.settle(shared);
                let raster = context.groups.current.raster;
                let [x, y, ..] = raster.shown(frame.size().1);
                let stamp = bitmap.stamp([x, y], writable(frame, &context.groups));
                let mut brush = Brush::new(frame, &context.groups, context.cloths(shared));
                for (row, bytes, bit) in &rows.list {
                    brush.bits(&stamp, &store, stamp.across.reach(image.width), (bytes, *bit), stamp.up.cells(*row));
                }
            }
        }
        Job::Read(reading) => return Made::Pixels(read_pixels(context, frame, *reading)),
        Job::Whole(new, corner) => {
            if let Ok(whole) = Whole::copied(new.target, Spot { word: new.word, level: new.level }, new.internal, new.size) {
                context.settle_transfer();
                let rows = window_rows(frame, &context.groups, &context.maps, Area { x: corner[0], y: corner[1], width: whole.looks.width, height: whole.looks.height });
                context.copy_into(shared, new.target, &whole, &rows);
            }
        }
        Job::Part(old, corner) => {
            if let Ok(part) = context.copied_part(shared, old.target, old.word, old.level, old.rect) {
                let Part { width, height, .. } = part;
                context.settle_transfer();
                let given = context.offered(None);
                for (row, colors) in (0..).zip(window_rows(frame, &context.groups, &context.maps, Area { x: corner[0], y: corner[1], width, height })) {
                    context.put_texture(shared, &part, row, &colors, given);
                }
            }
        }
    }
    Made::Nothing
}

/// glDrawPixels の行を面に描く。
fn brush_pixels(Stage { context, shared, frame }: Stage<'_>, image: &Image, store: Store, rows: &Rows) {
    context.settle(shared);
    let raster = context.groups.current.raster;
    let (_, height) = frame.size();
    let ([_, y, _], [x, ..]) = (raster.window(height), raster.shown(height));
    let spot = Spotted { window: [0.0, y, 0.0], shown: [x, 0.0, 0.0, 0.0], zoom: context.groups.transfer.zoom, bounds: writable(frame, &context.groups) };
    let stamp = placed(image, &spot);
    let columns = stamp.across.reach(image.width);
    let change = context.change();
    let mut brush = Brush::new(frame, &context.groups, context.cloths(shared));
    for (row, bytes, bit) in &rows.list {
        let paints = change.paints(image, &store, context.format.kind, bytes, *bit, span_length(&columns));
        brush.row(&stamp, columns.start, &paints, stamp.up.cells(*row));
    }
}

/// glReadPixels の書くもの。窓の中の画素だけ。
fn read_pixels(context: &Context, frame: &Frame, reading: Reading) -> Written {
    let Ok(image) = read_image(context, reading) else { return Vec::new() };
    let store = context.pack;
    let ([x, y], (wide, high)) = (reading.corner, frame.size());
    let (columns, rows) = (Overlap::new(Stretch { origin: x, size: image.width }, wide), Overlap::new(Stretch { origin: y, size: image.height }, high));
    let reader = Reader { frame, side: context.groups.read, change: Change { transfer: &context.groups.transfer, maps: &context.maps } };
    let window = columns.windows();
    (0..if columns.count == 0 { 0 } else { rows.count })
        .map(|row| {
            let piece = image.piece(&store, rows.image_at(row), Span { start: columns.image, len: columns.count });
            // 一画素が一ビットの画像は、同じバイトの他のビットを残すので、書いてよい所と値の二つを作る。
            let fill = |byte: u8| {
                let mut bytes = vec![byte; index(word(piece.len))];
                reader.row(&image, &store, rows.window_at(row), window.clone(), &mut bytes, piece.bit);
                bytes
            };
            (piece, fill(0), if image.packing == Packing::Bits { fill(u8::MAX) } else { Vec::new() })
        })
        .collect()
}

/// 描いて得たものを始末する: 読んだ画素はゲストへ書き、写しは仕事に持たせる。
pub(super) fn finish(state: &mut Wgl<'_>, active: &mut Active, made: Made) -> Result<(), Halt> {
    match made {
        Made::Nothing => Ok(()),
        Made::Snapshot(frame, color) => {
            active.take(frame, color);
            Ok(())
        }
        Made::Pixels(written) => {
            let Job::Read(reading) = active.job() else { return Ok(()) };
            let Some(image) = state.driver.current_state(state.thread).and_then(|(context, _)| read_image(context, *reading).ok()) else { return Ok(()) };
            let out = reading.out;
            for (piece, bytes, kept) in written {
                let start = piece.address(out);
                if kept.is_empty() {
                    View { current: None, guest: state.guest.reborrow() }.put_whole(start, &bytes, image.unit(false))?;
                } else {
                    // 二つの値の違うビットは、画素の無いビット。
                    write_bits(&mut state.guest, start, bytes.into_iter().zip(kept).map(|(zeros, ones)| Twice { zeros, ones }.bits()))?;
                }
            }
            Ok(())
        }
    }
}

/// ゲストの `start` へ `bits` を、一バイトずつ先頭から書く。初めのバイトと、残すビットのあるバイトだけを、書く前に読む。
fn write_bits(guest: &mut Guest<'_>, start: Va, bits: impl Iterator<Item = crate::memory::Bits>) -> Result<(), Halt> {
    for (at, bits) in (0..).zip(bits) {
        let kept = bits.kept;
        let to = Va::new(crate::memory::Places::bytes(start.get()).at(at));
        let held = if kept == 0 && at != 0 { 0 } else { u8::from_le_bytes(guest.read::<1>(to)?) };
        guest.write(to, &[bits.over(held)])?;
    }
    Ok(())
}
