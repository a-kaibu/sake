//! 工場の作った図形と描画の状態の値を読み書きする方法。どれも作ったときの値をそのまま返す (guest/d2dfact.golden の
//! *.get・group.*・transformed.*・block.* の行)。

use sake_core::end::Broken;
use sake_vector::matrix::{IDENTITY, Matrix};
use sake_vector::real::Real;
use sake_vector::stroke::Stroke;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::References;
use crate::state::Block;
use crate::cases::D2d1Case;
use crate::drawing::{given, put, refused, words};
use crate::places::Table;

mod contains;
mod extent;
mod measure;
mod stroke;
#[cfg(test)]
mod tests;

pub use contains::fill_contains_point;
pub use extent::get_bounds;
pub use measure::{compute_area, compute_length};
pub use stroke::{get_dash_cap, get_dash_offset, get_dash_style, get_dashes, get_dashes_count, get_end_cap, get_line_join, get_miter_limit, get_start_cap, get_transform_type};

/// 工場の作った物の、読む値。
#[derive(Clone, Copy, Debug)]
pub enum Figure<'a> {
    /// 長方形 (左、上、右、下)。
    Rectangle(&'a [Real; 4]),
    /// 角の丸い長方形 (長方形と、横と縦の半径)。
    Rounded(&'a [Real; 6]),
    /// 楕円 (中心と、横と縦の半径)。
    Ellipse(&'a [Real; 4]),
    /// 図形の集まり: 塗り方と、元の図形のポインタ。
    Group(u32, &'a [u32]),
    /// 変換した図形: 元の図形のポインタと行列。
    Transformed(u32, &'a [Real; 6]),
    /// 線の書式。
    Stroke(&'a Stroke),
}

/// 工場の作った物を番地で引く。
pub trait Objects: References {
    /// 番地 `at` の図形か線の書式。
    fn figure(&self, at: u32) -> Option<Figure<'_>>;
    /// 番地 `at` の図形の輪郭。開いたままか書けなかった道は無し。
    fn shape(&self, at: u32) -> Result<Option<sake_vector::figure::Figure>, D2d1Case>;
    /// 番地 `at` の描画の状態の 12 語。
    fn block(&mut self, at: u32) -> Option<&mut Block>;
}

/// 図形の方法の借りる状態。
pub struct Figures<'a> {
    /// 工場の作った物。
    pub objects: &'a mut dyn Objects,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 番地 `out` に語の並びを書いて 0 を答える。
fn answered(mut figures: Figures<'_>, out: Va, values: &[u32]) -> Result<Answer, Halt> {
    put(&mut figures.guest, out, values)?;
    Ok(Answer::new(0))
}

/// 番地 `this` の図形の輪郭と、番地 `world` の行列 (NULL なら何もしない行列)。閉じていない道は無し。
fn placed(figures: &mut Figures<'_>, this: ComObject, world: Va) -> Result<Option<(sake_vector::figure::Figure, Matrix)>, Halt> {
    let Some(shape) = figures.objects.shape(this.0).map_err(refused)? else { return Ok(None) };
    let matrix = if world.get() == 0 { IDENTITY } else { words::<6>(&mut figures.guest, world)?.map(Real::from_bits) };
    Ok(Some((shape, matrix)))
}

/// 図形 `source` の参照を一つ増やして、番地 `out` に書く。
fn handed(figures: &mut Figures<'_>, source: u32, out: Va) -> Result<(), Halt> {
    figures.objects.add_ref(source)?;
    figures.guest.write(out, &source.to_le_bytes())
}

/// 並びの長さ `len` の語。
pub(crate) fn length(len: usize) -> Result<Answer, Halt> {
    u32::try_from(len).map(Answer::new).map_err(|_| Halt::Broken(Broken::State("Direct2D の並びが 32 ビットの数より長い")))
}

/// 番地 `this` の図形の集まりの、塗り方と元の図形。
fn group(objects: &dyn Objects, this: ComObject) -> Result<(u32, &[u32]), Halt> {
    let Some(Figure::Group(mode, sources)) = objects.figure(this.0) else { return Err(refused(D2d1Case::NotObject)) };
    Ok((mode, sources))
}

/// ID2D1RectangleGeometry::GetRect。
///
/// # 契約
/// - 拒む: その種類の図形でないか、NULL の番地
/// - 後: 作ったときの長方形を書いて 0 @test(sake_d2d1_core::figures::tests::values_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_rect(figures: Figures<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Some(Figure::Rectangle(values)) = figures.objects.figure(this.0) else { return Err(refused(D2d1Case::NotObject)) };
    let values = values.map(Real::bits);
    answered(figures, out, &values)
}

/// ID2D1RoundedRectangleGeometry::GetRoundedRect。
///
/// # 契約
/// - 拒む: その種類の図形でないか、NULL の番地
/// - 後: 作ったときの角の丸い長方形を書いて 0 @test(sake_d2d1_core::figures::tests::values_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_rounded_rect(figures: Figures<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Some(Figure::Rounded(values)) = figures.objects.figure(this.0) else { return Err(refused(D2d1Case::NotObject)) };
    let values = values.map(Real::bits);
    answered(figures, out, &values)
}

/// ID2D1EllipseGeometry::GetEllipse。
///
/// # 契約
/// - 拒む: その種類の図形でないか、NULL の番地
/// - 後: 作ったときの楕円を書いて 0 @test(sake_d2d1_core::figures::tests::values_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_ellipse(figures: Figures<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Some(Figure::Ellipse(values)) = figures.objects.figure(this.0) else { return Err(refused(D2d1Case::NotObject)) };
    let values = values.map(Real::bits);
    answered(figures, out, &values)
}

/// ID2D1TransformedGeometry::GetTransform。
///
/// # 契約
/// - 拒む: 変換した図形でないか、NULL の番地
/// - 後: 行列を書いて 0 @test(sake_d2d1_core::figures::tests::values_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_transform(figures: Figures<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Some(Figure::Transformed(_, matrix)) = figures.objects.figure(this.0) else { return Err(refused(D2d1Case::NotObject)) };
    let matrix = matrix.map(Real::bits);
    answered(figures, out, &matrix)
}

/// ID2D1TransformedGeometry::GetSourceGeometry。
///
/// # 契約
/// - 拒む: 変換した図形でないか、NULL の番地
/// - 後: 元の図形の参照を一つ増やしてポインタを書く @test(sake_d2d1_core::figures::tests::sources_are_handed) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_source_geometry(mut figures: Figures<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[out])?;
    let Some(Figure::Transformed(source, _)) = figures.objects.figure(this.0) else { return Err(refused(D2d1Case::NotObject)) };
    handed(&mut figures, source, out)?;
    Ok(Answer::new(0))
}

/// ID2D1GeometryGroup::GetFillMode。
///
/// # 契約
/// - 拒む: 図形の集まりでない
/// - 後: 塗り方 @test(sake_d2d1_core::figures::tests::values_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_fill_mode(figures: Figures<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(group(figures.objects, this)?.0))
}

/// ID2D1GeometryGroup::GetSourceGeometryCount。
///
/// # 契約
/// - 拒む: 図形の集まりでない
/// - 後: 元の図形の数 @test(sake_d2d1_core::figures::tests::values_are_answered) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_source_geometry_count(figures: Figures<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    length(group(figures.objects, this)?.1.len())
}

/// ID2D1GeometryGroup::GetSourceGeometries。
///
/// # 契約
/// - 拒む: 図形の集まりでないか、個数が 0 でないのに NULL の番地
/// - 後: 個数の欄に、元の図形は参照を一つ増やしてポインタを、足りない欄は NULL を書く @test(sake_d2d1_core::figures::tests::sources_are_handed) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_source_geometries(mut figures: Figures<'_>, (this, out, count): (ComObject, Va, DataLength)) -> Result<Answer, Halt> {
    let sources = group(figures.objects, this)?.1.to_vec();
    if count.0 != 0 {
        given(&[out])?;
    }
    let mut sources = sources.into_iter();
    for at in 0..count.0 {
        let place = Va::new(Table { base: out.get(), stride: 4 }.at(at));
        match sources.next() {
            Some(source) => handed(&mut figures, source, place)?,
            None => put(&mut figures.guest, place, &[0])?,
        }
    }
    Ok(Answer::new(0))
}

/// ID2D1DrawingStateBlock1::GetDescription。
///
/// # 契約
/// - 拒む: 描画の状態でないか、NULL の番地
/// - 後: 12 語の記述を書いて 0 @test(sake_d2d1_core::figures::tests::descriptions_round_trip) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn get_description(figures: Figures<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Some(state) = figures.objects.block(this.0) else { return Err(refused(D2d1Case::NotObject)) };
    let state = state.words;
    answered(figures, out, &state)
}

/// ID2D1DrawingStateBlock1::SetDescription。
///
/// # 契約
/// - 拒む: 描画の状態でないか、NULL の番地
/// - 後: 12 語の記述をそのまま持つ (列挙の値も確かめない) @test(sake_d2d1_core::figures::tests::descriptions_round_trip) @test(sake::guests d2dfact::the_default_host_matches_windows)
pub fn set_description(mut figures: Figures<'_>, (this, from): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[from])?;
    let state = words::<12>(&mut figures.guest, from)?;
    figures.objects.block(this.0).ok_or_else(|| refused(D2d1Case::NotObject))?.words = state;
    Ok(Answer::new(0))
}

/// ID2D1DrawingStateBlock1::GetDescription1。
///
/// # 契約
/// - 拒む: [`get_description`] と同じ
/// - 後: 14 語の記述を書いて 0 @test(sake_d2d1_core::figures::tests::descriptions_round_trip) @test(sake::guests d2dbounds::the_default_host_matches_windows)
pub fn get_description1(figures: Figures<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Some(state) = figures.objects.block(this.0) else { return Err(refused(D2d1Case::NotObject)) };
    let state = state.described();
    answered(figures, out, &state)
}

/// ID2D1DrawingStateBlock1::SetDescription1。
///
/// # 契約
/// - 拒む: [`set_description`] と同じ
/// - 後: 14 語の記述を持つ @test(sake_d2d1_core::figures::tests::descriptions_round_trip) @test(sake::guests d2dbounds::the_default_host_matches_windows)
pub fn set_description1(mut figures: Figures<'_>, (this, from): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[from])?;
    let state = Block::read(words::<14>(&mut figures.guest, from)?);
    *figures.objects.block(this.0).ok_or_else(|| refused(D2d1Case::NotObject))? = state;
    Ok(Answer::new(0))
}
