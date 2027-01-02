//! ビットマップ (ID2D1Bitmap) の値を読む方法と、画素を写す方法。全て Windows 実機 (guest/d2dbitmap.golden と、
//! guest/d2dpaint.golden の bitmap.changed・child.* の行) で測った。

use sake_geom::{Point, Rect};
use sake_num::{Absent, OrAbsent as _, host_len};
use sake_vector::form::{self, Format};
use sake_vector::image::{Area, Image};
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::{D2d1Case, E_INVALIDARG};
use crate::drawing::{given, put, put_dots, words};
use crate::places::{First, Line, Pixels, Table};
use mapping::Mapping;

/// CPU で読むビットマップへの CopyFromMemory の実機の答え (guest/d2dmap.golden)。
const UNWRITABLE: u32 = 0x8899_000A;

pub mod copying;
pub mod mapping;
#[cfg(test)]
mod tests;

/// ビットマップの答える大きさと形式と点の数。DXGI の面のビットマップにもある。
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    /// 画素の幅と高さ。
    pub pixels: [u32; 2],
    /// 形式と透けの扱い。
    pub format: Format,
    /// 1/96 インチあたりの画素の数。合わせた描画先のビットマップでは、点の数から出した値と違うことがある。
    pub scale: [Real; 2],
    /// 横と縦の一インチの点の数。
    pub dots: [Real; 2],
}

/// ビットマップを番地で引く。
pub trait Bitmaps {
    /// 番地 `at` のビットマップの値。
    ///
    /// # Errors
    ///
    /// ビットマップでなければ `NotObject`。
    fn shape(&self, at: u32) -> Result<Shape, Halt>;

    /// 番地 `at` のビットマップの画素。
    ///
    /// # Errors
    ///
    /// ビットマップでなければ `NotObject`、画素を読んでいない DXGI の面のビットマップなら `SurfacePixels`。
    fn image(&mut self, at: u32) -> Result<&mut Image, Halt>;

    /// 番地 `at` が、写すのに面の画素を読むビットマップか。
    ///
    /// # Errors
    ///
    /// 描けない面のビットマップは `SurfacePixels`。
    fn surfaced(&self, at: u32) -> Result<bool, Halt>;

    /// 読んだ面の画素を捨てる。
    fn forget(&mut self);

    /// 番地 `at` のビットマップの Map の状態。
    ///
    /// # Errors
    ///
    /// ビットマップでなければ `NotObject`。
    fn mapping(&self, at: u32) -> Result<Mapping, Halt>;

    /// CPU で読むビットマップ `at` の、画素を写した区画を覚える。`None` は Map していない。
    fn set_mapped(&mut self, at: u32, block: Option<u32>);
}

/// ビットマップの方法の借りる状態。
pub struct Held<'a> {
    /// ビットマップ。
    pub bitmaps: &'a mut dyn Bitmaps,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// ID2D1Bitmap::GetSize。
///
/// # 契約
/// - 拒む: ビットマップでないか、NULL の番地
/// - 後: 1/96 インチの幅と高さを書いて、書いた番地 @test(sake_d2d1_core::bitmaps::tests::values_are_answered) @test(sake::guests d2dbitmap::the_default_host_matches_windows)
pub fn get_size(mut held: Held<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let shape = held.bitmaps.shape(this.0)?;
    let size = Pixels(shape.pixels.map(form::count)).dips(shape.scale).map(Real::bits);
    put(&mut held.guest, out, &size)?;
    Ok(Answer::new(out.get()))
}

/// ID2D1Bitmap::GetPixelSize。
///
/// # 契約
/// - 拒む: ビットマップでないか、NULL の番地
/// - 後: 画素の幅と高さを書いて、書いた番地 @test(sake_d2d1_core::bitmaps::tests::values_are_answered) @test(sake::guests d2dbitmap::the_default_host_matches_windows)
pub fn get_pixel_size(mut held: Held<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let pixels = held.bitmaps.shape(this.0)?.pixels;
    put(&mut held.guest, out, &pixels)?;
    Ok(Answer::new(out.get()))
}

/// ID2D1Bitmap::GetPixelFormat。
///
/// # 契約
/// - 拒む: ビットマップでないか、NULL の番地
/// - 後: 形式と透けの扱いを書いて、書いた番地 @test(sake_d2d1_core::bitmaps::tests::values_are_answered) @test(sake::guests d2dbitmap::the_default_host_matches_windows)
pub fn get_pixel_format(mut held: Held<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let format = held.bitmaps.shape(this.0)?.format;
    put(&mut held.guest, out, &[format.code, format.alpha])?;
    Ok(Answer::new(out.get()))
}

/// ID2D1Bitmap::GetDpi。
///
/// # 契約
/// - 拒む: ビットマップでないか、どちらかが NULL の番地
/// - 後: 横、縦の順に一インチの点の数を書いて 0 @test(sake_d2d1_core::bitmaps::tests::values_are_answered) @test(sake::guests d2dbitmap::the_default_host_matches_windows)
pub fn get_dpi(mut held: Held<'_>, (this, across, down): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let dots = held.bitmaps.shape(this.0)?.dots;
    put_dots(&mut held.guest, [across, down], dots)
}

/// NULL でもよい範囲 (D2D1_RECT_U) の番地 `from` を読む。NULL なら `pixels` の全て。
fn area(guest: &mut Guest<'_>, from: Va, pixels: [u32; 2]) -> Result<Area, Halt> {
    if from.get() == 0 {
        return Ok(Area::whole(pixels.into()));
    }
    let [left, top, right, bottom] = words::<4>(guest, from)?;
    Ok(Rect { left, top, right, bottom })
}

/// 一行 `pitch` バイトで番地 `from` から並ぶ画素を、`image` の範囲 `area` に写す。
///
/// # 契約
/// - 後: 範囲と画素の重なる所だけを行ごとに読んで写す。触れられなければ、そこまでの行を写して止まる
///   @test(sake_d2d1_core::bitmaps::tests::memory_rows_are_copied) @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// # Errors
///
/// 触れられなければ [`Halt::Fault`]。
pub fn fill_rows(guest: &mut Guest<'_>, image: &mut Image, area: Area, (from, pitch): (Va, u32)) -> Result<(), Halt> {
    let area = area.intersect(Area::whole(image.pixels().into()));
    let sides = area.sides();
    if sides.width == 0 {
        return Ok(());
    }
    let mut bytes = vec![0; Line { across: host_len(sides.width), each: image.format().bytes() }.bytes()];
    for row in 0..sides.height {
        guest.read_into(Va::new(Table { base: from.get(), stride: pitch }.at(row)), &mut bytes)?;
        image.put_row(Point { x: area.left, y: First(area.top).row(row) }, &bytes);
    }
    Ok(())
}

/// ID2D1Bitmap::CopyFromBitmap。
///
/// # 契約
/// - 拒む: どちらかがビットマップでない
/// - 後: 元の範囲 (NULL なら全て) を位置 (NULL なら左上) へ写し、どちらかの画素の外は写さずに S_OK。自分自身か、形式の違うビットマップからは E_INVALIDARG。Map 中の写し先は断る @test(sake_d2d1_core::bitmaps::tests::bitmaps_are_copied) @test(sake::guests d2dbitmap::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub fn copy_from_bitmap(held: Held<'_>, (this, point, from, source): (ComObject, Va, ComObject, Va)) -> Result<Answer, Halt> {
    held.bitmaps.image(this.0)?;
    let image = held.bitmaps.image(from.0)?.clone();
    if this == from {
        return Ok(Answer::new(E_INVALIDARG));
    }
    copy(held, (this, point), &image, source)
}

/// 画素 `image` の範囲 `source` を、ビットマップ `this` の位置 `point` へ写す。
///
/// # 契約
/// - 拒む: ビットマップでない
/// - 後: 重なる所だけを写して S_OK。形式が違えば E_INVALIDARG @test(sake_d2d1_core::bitmaps::tests::bitmaps_are_copied) @test(sake::guests d2dbitmap::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合か、番地に触れられなければ [`Halt::Fault`]。
pub fn copy(mut held: Held<'_>, (this, point): (ComObject, Va), image: &Image, source: Va) -> Result<Answer, Halt> {
    let point = (point.get() != 0).then(|| words::<2>(&mut held.guest, point)).transpose()?.absent(Absent::Omitted, [0, 0]);
    let area = area(&mut held.guest, source, image.pixels())?;
    // Map 中の区画の画素がいつ変わるかは、実機でも決まらない (guest/d2dmap.c)。
    if matches!(held.bitmaps.mapping(this.0)?, Mapping::Mapped(_)) {
        return Err(Halt::Refused(D2d1Case::UnmeasuredOptions.into()));
    }
    let target = held.bitmaps.image(this.0)?;
    if target.format() != image.format() {
        return Ok(Answer::new(E_INVALIDARG));
    }
    target.copy(point.into(), image, area);
    Ok(Answer::new(0))
}

/// ID2D1Bitmap::CopyFromMemory。
///
/// # 契約
/// - 拒む: ビットマップでないか、NULL の画素
/// - 後: 番地からの画素を範囲 (NULL なら全て) の左上から写し、ビットマップの外は読まずに S_OK。CPU で読むビットマップには何も写さず 0x8899000A @test(sake_d2d1_core::bitmaps::tests::memory_rows_are_copied) @test(sake::guests d2dbitmap::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub fn copy_from_memory(mut held: Held<'_>, (this, place, from, pitch): (ComObject, Va, Va, DataLength)) -> Result<Answer, Halt> {
    given(&[from])?;
    if held.bitmaps.mapping(this.0)? != Mapping::Unmappable {
        return Ok(Answer::new(UNWRITABLE));
    }
    let image = held.bitmaps.image(this.0)?;
    let area = area(&mut held.guest, place, image.pixels())?;
    fill_rows(&mut held.guest, image, area, (from, pitch.0))?;
    Ok(Answer::new(0))
}
