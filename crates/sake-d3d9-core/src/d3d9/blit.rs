//! 面の画素を読む・写す。方法は [`surfaces`] (UpdateSurface・ColorFill・GetRenderTargetData・StretchRect) と [`textures`] (UpdateTexture)。

use std::rc::Rc;

use sake_core::end::Broken;
use sake_num::host_len;
use sake_raster::geom::{Rect, Size};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::bits::lockable;
use super::calling::{Calling, read_words, refused};
use super::cases::D3d9Case;
use super::copy::{Copying, Lines, Strip, Surfaces, extent, lay_rows};
use super::image::{POOL_DEFAULT, POOL_MANAGED, Pixels};
use super::locking::spot::Spot;
use super::object::{Kind, Private};
use super::surface::Shape;
use crate::common::table::Table;

pub mod surfaces;
pub mod textures;
#[cfg(test)]
mod tests;

/// 写す元: ゲストのメモリの面の矩形。
#[derive(Clone, Copy, Debug)]
struct Source {
    /// 面の形。
    shape: Shape,
    /// 画素の先頭の番地。
    base: Va,
    /// 写す矩形。
    part: Rect<u32>,
}

const fn broken(why: &'static str) -> Halt {
    Halt::Broken(Broken::State(why))
}

fn load(guest: &mut Guest<'_>, from: u32, into: &mut [u8]) -> Result<(), Halt> {
    guest.read_into(Va::new(from), into).map_err(|_| refused(D3d9Case::UnreadableArgs))
}

pub(super) fn load_vec(guest: &mut Guest<'_>, from: u32, len: u32) -> Result<Vec<u8>, Halt> {
    guest.read_vec(Va::new(from), host_len(len)).map_err(|_| refused(D3d9Case::UnreadableArgs))
}

pub(super) fn store(guest: &mut Guest<'_>, into: u32, bytes: &[u8]) -> Result<(), Halt> {
    guest.write(Va::new(into), bytes).map_err(|_| refused(D3d9Case::UnwritableOut))
}

fn row_bytes(shape: Shape) -> Result<u32, Halt> {
    shape.row_bytes().ok_or_else(|| broken("面の行の幅"))
}

fn total_bytes(shape: Shape) -> Result<u32, Halt> {
    shape.total_bytes().ok_or_else(|| broken("面のバイト数"))
}

/// ゲストのメモリの面の矩形の写しの帯。
#[derive(Debug)]
struct Guests {
    /// 帯の位置。
    strip: Strip,
    /// 写す元の面の番地。
    from: u32,
}

impl Guests {
    /// 元 `source` の矩形を、形 `to` の面の `corner` (左と上) へ写す帯。
    ///
    /// # 契約
    /// - 拒む: 位置が 32 ビットに収まらなければ止まる
    /// - 後: [`Strip::of`] の帯と元の番地 @test(tests::a_part_is_copied_between_surfaces)
    fn of(source: Source, to: Shape, corner: [u32; 2]) -> Result<Self, Halt> {
        let Source { shape, base, part } = source;
        let strip = Strip::of(Copying { from: shape, part, to, corner }).ok_or_else(|| broken("写す帯の位置"))?;
        Ok(Guests { strip, from: base.get() })
    }

    /// 写した先の面が `into` に在るときの、帯ごとの元と先の番地。
    fn pairs(&self, into: u32) -> Result<Vec<(u32, u32)>, Halt> {
        self.strip.addresses(Surfaces { from: self.from, into }).ok_or_else(|| broken("写す行の番地"))
    }

    /// 帯をゲストのメモリから、写した先の面の画素 `pixels` へ読む。
    ///
    /// # 契約
    /// - 前: `pixels` は [`Guests::of`] に渡した形の全ての画素 @caller
    /// - 拒む: 読めない画素なら止まる
    /// - 後: `pixels` の帯の画素は元の画素 @test(tests::a_part_is_copied_between_surfaces)
    fn read(&self, guest: &mut Guest<'_>, pixels: &mut [u8]) -> Result<(), Halt> {
        for (from, into) in self.pairs(0)? {
            let line = self.strip.band(pixels, into).ok_or_else(|| broken("写す先の行"))?;
            load(guest, from, line)?;
        }
        Ok(())
    }
}

/// 元 `source` の画素を、面 `to` の `corner` (左と上) からの同じ大きさの矩形へ写す。
///
/// # 契約
/// - 前: `source.part` は元の面の中、写した先の矩形は `to` の中 @caller
/// - 拒む: 読めないか書けない画素か、深度の面なら止まる
/// - 後: 写した先の矩形の画素は元の矩形の画素 @test(tests::a_part_is_copied_between_surfaces)
/// - 失敗: 変えうる objects — 幾つかの行を写した後で止まる
fn copy_part(state: Calling<'_>, source: Source, to: Spot, corner: [u32; 2]) -> Result<(), Halt> {
    let Calling { objects, mut guest } = state;
    let image = to.image_mut(objects)?;
    let shape = image.shape;
    let strip = Guests::of(source, shape, corner)?;
    match &mut image.pixels {
        Pixels::Host(drawing) => match shape.converted() {
            None => drawing.write(|pixels| strip.read(&mut guest, pixels)),
            Some(format) => {
                let mut raw = vec![0; host_len(total_bytes(shape)?)];
                strip.read(&mut guest, &mut raw)?;
                let part = Copying { from: source.shape, part: source.part, to: shape, corner }.destination();
                drawing.write(|pixels| shape.unpack_part(format, &raw, part, pixels).ok_or_else(|| broken("面の行の幅")))
            }
        },
        Pixels::Guest(memory) => {
            for (from, into) in strip.pairs(memory.get())? {
                let bytes = load_vec(&mut guest, from, strip.strip.line)?;
                store(&mut guest, into, &bytes)?;
            }
            Ok(())
        }
        Pixels::Depth(_) => Err(broken("画素を写す先が深度の面")),
    }
}

/// 面 `spot` の今の画素と形。ゲストのメモリに在れば (動的なテクスチャ・MANAGED のテクスチャ・Lock できる面) 写す。
///
/// # 契約
/// - 拒む: 面かテクスチャでないか、読めない画素なら止まる。DEFAULT でも MANAGED でもないか、Lock か GetDC をしているか、深度の面なら `case` で止まる
/// - 後: 今の画素の全て。前に渡した写しと同じ中身なら、その写しを分け持つ @test(tests::texels_share_an_unchanged_copy)
/// - 失敗: 変えうる objects — 写しを覚える
pub fn texels(state: Calling<'_>, spot: Spot, case: D3d9Case) -> Result<(Shape, Rc<Vec<u8>>), Halt> {
    let Calling { objects, mut guest } = state;
    let image = spot.image(objects)?;
    let shape = image.shape;
    if !image.idle() || !matches!(shape.pool, POOL_DEFAULT | POOL_MANAGED) {
        return Err(refused(case));
    }
    let read = match image.memory() {
        None => None,
        Some(from) => Some(load_vec(&mut guest, from.get(), total_bytes(shape)?)?),
    };
    let image = spot.image_mut(objects)?;
    let texels = match read {
        None => image.pixels.host_mut().ok_or_else(|| refused(case))?.pixels(),
        Some(read) => match &image.sent {
            Some(sent) if **sent == read => Rc::clone(sent),
            Some(_) | None => Rc::clone(image.sent.insert(Rc::new(read))),
        },
    };
    Ok((shape, texels))
}

/// 面 `to` の矩形 `place` に、`stride` バイトごとに行の始まる画素 `rows` を上から順に書く。
///
/// # 契約
/// - 前: `place` は `to` の中、`rows` は `place` の全ての行を持つ @caller
/// - 拒む: 書けない画素か、深度の面なら止まる
/// - 後: `place` の各行の画素は `rows` の同じ番の行の始めの画素 @test(tests::rows_land_in_the_rect)
/// - 失敗: 変えうる objects — 幾つかの行を書いた後で止まる
fn paste(state: Calling<'_>, to: u32, place: Rect<u32>, (rows, stride): (&[u8], u32)) -> Result<(), Halt> {
    let Calling { objects, mut guest } = state;
    let image = Spot::Surface(to).image_mut(objects)?;
    let shape = image.shape;
    let [width, height] = extent(place);
    let pitch = row_bytes(shape)?;
    let line = host_len(shape.line_bytes(width).ok_or_else(|| broken("面の行の幅"))?);
    let start = shape.offset(place, pitch).ok_or_else(|| broken("書く矩形の位置"))?;
    let rows = rows.chunks(host_len(stride).max(1)).take(host_len(shape.rows(height)));
    let outside = || broken("書く矩形が面の外");
    if let (Pixels::Host(drawing), Some(format)) = (&mut image.pixels, shape.converted()) {
        let mut raw = vec![0; host_len(total_bytes(shape)?)];
        lay_rows(raw.get_mut(host_len(start)..).ok_or_else(outside)?, pitch, rows, line);
        return drawing.write(|pixels| shape.unpack_part(format, &raw, place, pixels).ok_or_else(|| broken("面の行の幅")));
    }
    match &mut image.pixels {
        Pixels::Host(drawing) => drawing.write(|pixels| pixels.get_mut(host_len(start)..).map(|into| lay_rows(into, pitch, rows, line))).ok_or_else(outside)?,
        Pixels::Guest(base) => {
            let lines = Lines { base: base.get(), start, pitch };
            for (index, row) in rows.enumerate() {
                let at = lines.at(index).ok_or_else(|| broken("書く行の番地"))?;
                store(&mut guest, at, row.get(..line).ok_or_else(|| broken("書く行が矩形の幅より短い"))?)?;
            }
        }
        Pixels::Depth(_) => return Err(broken("書く先が深度の面")),
    }
    Ok(())
}

/// 番地 `rect` の矩形を、形 `shape` の面の中の矩形として読む。
///
/// # 契約
/// - 拒む: 読めない矩形なら止まる
/// - 後: NULL なら面の全体、面からはみ出すか空なら `None`、他はその矩形 @test(tests::a_part_stays_inside_the_surface)
fn part_of(guest: &mut Guest<'_>, rect: Va, shape: Shape) -> Result<Option<Rect<u32>>, Halt> {
    if rect.get() == 0 {
        return Ok(Some(shape.bounds()));
    }
    let [left, top, right, bottom] = read_words(guest, rect)?.map(u32::cast_signed);
    Ok(lockable(&Rect { left, top, right, bottom }, Size { width: shape.width, height: shape.height }))
}

/// 装置 `device` の写しの元と先の面の形と、どちらも貸していないかと、元のゲストのメモリの画素。
fn copied(objects: &Table<Kind, Private>, device: u32, (from, to): (u32, u32)) -> Result<(Shape, Shape, bool, Option<Va>), Halt> {
    super::calling::device(objects, device)?;
    let (from, to) = (super::lookup::image(objects, from)?, super::lookup::image(objects, to)?);
    Ok((from.shape, to.shape, from.idle() && to.idle(), from.memory()))
}
