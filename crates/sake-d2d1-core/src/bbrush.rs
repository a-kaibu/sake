//! ID2D1BitmapBrush の状態と、値を読み書きする方法。全て Windows 実機 (guest/d2dbbrush.golden) で測った。

use sake_geom::Point;
use sake_num::Clamped as _;
use sake_save::Save;
use sake_vector::image::{Area, Image};
use sake_vector::real::Real;
use sake_vector::brush::Look;
use sake_winapi::args::{ComObject, EnumNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::D2d1Case;
use crate::drawing::{given, put, words};

#[cfg(test)]
mod tests;

/// 範囲の外の塗り方の最後の番号 (D2D1_EXTEND_MODE_MIRROR)。
const LAST_EXTEND: u32 = 2;

/// 引き方の最後の番号 (D2D1_BITMAP_INTERPOLATION_MODE_LINEAR)。
const LAST_SAMPLING: u32 = 1;

/// 装置の文脈の引き方の最後の番号 (D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC)。
const LAST_INTERPOLATION: u32 = 5;

/// ブラシを作る方法ごとの、引き方の番号の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sampling {
    /// 描画先の CreateBitmapBrush (D2D1_BITMAP_INTERPOLATION_MODE)。
    Bitmap,
    /// 装置の文脈の CreateBitmapBrush (D2D1_INTERPOLATION_MODE)。
    Interpolation,
}

/// 引き方と範囲の外の塗り方 (D2D1_BITMAP_BRUSH_PROPERTIES)。番号のまま持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Modes {
    /// 横の範囲の外の塗り方。
    pub across: u32,
    /// 縦の範囲の外の塗り方。
    pub down: u32,
    /// 引き方 (D2D1_INTERPOLATION_MODE。0 と 1 は D2D1_BITMAP_INTERPOLATION_MODE と同じ)。
    pub sampling: u32,
}

impl Modes {
    /// 記述を渡さないブラシの値: 端の色を続けて、周りの画素と混ぜる。
    pub const PLAIN: Modes = Modes { across: 0, down: 0, sampling: LAST_SAMPLING };

    /// `by` の方法でこの値のブラシを作れるか。
    ///
    /// # 契約
    /// - 後: 塗り方が 0〜2、引き方が描画先の方法で 0 か 1、装置の文脈の方法で 0〜5 なら `true` @test(sake_d2d1_core::bbrush::tests::only_known_numbers_make_a_brush)
    #[must_use]
    pub const fn acceptable(self, by: Sampling) -> bool {
        let last = match by {
            Sampling::Bitmap => LAST_SAMPLING,
            Sampling::Interpolation => LAST_INTERPOLATION,
        };
        self.across <= LAST_EXTEND && self.down <= LAST_EXTEND && self.sampling <= last
    }
}

/// ビットマップのブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct BitmapBrush {
    /// 濃さと変換。
    pub look: Look,
    /// 引き方と範囲の外の塗り方。
    pub modes: Modes,
    /// ビットマップのポインタ (無ければ 0)。
    pub bitmap: u32,
    /// 画像のブラシ (ID2D1ImageBrush) が繰り返す元の範囲 (左、上、右、下の DIP)。ビットマップのブラシは `None`。
    pub source: Option<[Real; 4]>,
}

/// 画像のブラシの元の範囲の、画素にした座標を収める大きさ。一番大きいビットマップの一辺。
const FARTHEST: Real = Real::of(16_384.0);

/// 一画素の DIP の逆の数 `scale` のビットマップ `image` の、範囲 `source` を切り出した画像。画像の外は透けた黒。
/// ブラシはこの画像の左上を原点にして繰り返す (guest/d2dibrush.golden)。
///
/// # 契約
/// - 拒む: 端が画素の境でないか、遠すぎる範囲は `UnmeasuredOptions`
/// - 後: 幅か高さが無いか裏返った範囲は `None`。他は範囲の大きさの画像 @test(sake_d2d1_core::bbrush::tests::windows_take_the_source_texels)
pub fn windowed(image: &Image, scale: Scale, [left, top, right, bottom]: [Real; 4]) -> Result<Option<Image>, D2d1Case> {
    let Scale([across, down]) = scale;
    let edges = [left * across, top * down, right * across, bottom * down];
    if !edges.iter().all(|edge| edge.equals(Real::from_int(edge.nearest())) && edge.abs().at_most(FARTHEST)) {
        return Err(D2d1Case::UnmeasuredOptions);
    }
    let [left, top, right, bottom] = edges.map(Real::nearest);
    let size = |low: i32, high: i32| u32::try_from(high.saturating_sub(low)).ok().filter(|size| *size != 0);
    let (Some(width), Some(height)) = (size(left, right), size(top, bottom)) else { return Ok(None) };
    let mut made = Image::new([width, height], image.format()).ok_or(D2d1Case::UnmeasuredOptions)?;
    let [wide, tall] = image.pixels();
    // 画像の中にある部分だけを写す。
    let inside = |low: i32, high: i32, size: u32| (u32::clamped(low).min(size), u32::clamped(high).min(size));
    let ((from_x, to_x), (from_y, to_y)) = (inside(left, right, wide), inside(top, bottom, tall));
    let to = Point { x: u32::clamped(left.saturating_neg()), y: u32::clamped(top.saturating_neg()) };
    made.copy(to, image, Area { left: from_x, top: from_y, right: to_x, bottom: to_y });
    Ok(Some(made))
}

/// DIP あたりの画素の数 (横、縦)。
#[derive(Clone, Copy, Debug)]
pub struct Scale(pub [Real; 2]);

impl BitmapBrush {
    /// このブラシが繰り返す画像。`image` はビットマップの画素。
    ///
    /// # 契約
    /// - 拒む: [`windowed`] の拒むもの。ビットマップの一部を繰り返すブラシの、混ぜる引き方か 1 でない濃さは `UnmeasuredOptions`
    ///   (guest/d2dibrush.c で端数が合わなかった)
    /// - 後: ビットマップのブラシは `image`、画像のブラシは元の範囲の画像 @test(sake_d2d1_core::bbrush::tests::parts_are_taken_without_mixing)
    pub fn repeated(&self, image: &Image, scale: Scale) -> Result<Option<Image>, D2d1Case> {
        let Some(rect) = self.source else { return Ok(Some(image.clone())) };
        let made = windowed(image, scale, rect)?;
        if made.as_ref().is_some_and(|made| made != image) && (self.modes.sampling != 0 || !self.look.opacity.equals(Real::ONE)) {
            return Err(D2d1Case::UnmeasuredOptions);
        }
        Ok(made)
    }
}

/// ビットマップのブラシの物を番地で引く。
pub trait BitmapBrushes {
    /// 番地 `at` のブラシ。ビットマップのブラシでなければ `None`。
    fn bitmap_brush_mut(&mut self, at: u32) -> Option<&mut BitmapBrush>;
}

/// 値を読み書きする方法の借りる状態。
pub struct State<'a> {
    /// ビットマップのブラシの物。
    pub brushes: &'a mut dyn BitmapBrushes,
}

/// 引数のブラシの引き方と塗り方。
///
/// # 契約
/// - 拒む: ビットマップのブラシでなければ `NotObject` で止まる
/// - 後: その物の値 @test(sake_d2d1_core::bbrush::tests::other_objects_stop)
fn modes(state: State<'_>, this: ComObject) -> Result<&mut Modes, Halt> {
    state.brushes.bitmap_brush_mut(this.0).map(|brush| &mut brush.modes).ok_or(Halt::Refused(D2d1Case::NotObject.into()))
}

/// `last` までの番号を持つ。実機は範囲の外の番号を渡されても前の値を保つ。
const fn keep(held: &mut u32, mode: EnumNumber, last: u32) {
    if mode.0 <= last {
        *held = mode.0;
    }
}

/// ID2D1BitmapBrush::SetExtendModeX。
///
/// # 契約
/// - 拒む: [`modes`] の拒むもの
/// - 後: 0〜2 の番号は持ち、他の番号は何も変えない @test(sake_d2d1_core::bbrush::tests::only_known_numbers_are_kept)
pub fn set_extend_mode_x(state: State<'_>, (this, mode): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    keep(&mut modes(state, this)?.across, mode, LAST_EXTEND);
    Ok(Answer::new(0))
}

/// ID2D1BitmapBrush::SetExtendModeY。
///
/// # 契約
/// - 拒む: [`modes`] の拒むもの
/// - 後: 0〜2 の番号は持ち、他の番号は何も変えない @test(sake_d2d1_core::bbrush::tests::only_known_numbers_are_kept)
pub fn set_extend_mode_y(state: State<'_>, (this, mode): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    keep(&mut modes(state, this)?.down, mode, LAST_EXTEND);
    Ok(Answer::new(0))
}

/// ID2D1BitmapBrush::SetInterpolationMode。
///
/// # 契約
/// - 拒む: [`modes`] の拒むもの
/// - 後: 0 か 1 の番号は持ち、他の番号は何も変えない @test(sake_d2d1_core::bbrush::tests::only_known_numbers_are_kept)
pub fn set_interpolation_mode(state: State<'_>, (this, mode): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    keep(&mut modes(state, this)?.sampling, mode, LAST_SAMPLING);
    Ok(Answer::new(0))
}

/// ID2D1BitmapBrush1::SetInterpolationMode1。
///
/// # 契約
/// - 拒む: [`modes`] の拒むもの
/// - 後: 0〜5 の番号は持ち、他の番号は何も変えない @test(sake_d2d1_core::bbrush::tests::only_known_numbers_are_kept)
pub fn set_interpolation_mode1(state: State<'_>, (this, mode): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    keep(&mut modes(state, this)?.sampling, mode, LAST_INTERPOLATION);
    Ok(Answer::new(0))
}

/// ID2D1BitmapBrush1::GetInterpolationMode1。
///
/// # 契約
/// - 拒む: [`modes`] の拒むもの
/// - 後: 持っている番号 @test(sake_d2d1_core::bbrush::tests::only_known_numbers_are_kept)
pub fn get_interpolation_mode1(state: State<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(modes(state, this)?.sampling))
}

/// ID2D1BitmapBrush::GetExtendModeX。
///
/// # 契約
/// - 拒む: [`modes`] の拒むもの
/// - 後: 持っている番号 @test(sake_d2d1_core::bbrush::tests::only_known_numbers_are_kept)
pub fn get_extend_mode_x(state: State<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(modes(state, this)?.across))
}

/// ID2D1BitmapBrush::GetExtendModeY。
///
/// # 契約
/// - 拒む: [`modes`] の拒むもの
/// - 後: 持っている番号 @test(sake_d2d1_core::bbrush::tests::only_known_numbers_are_kept)
pub fn get_extend_mode_y(state: State<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(modes(state, this)?.down))
}

/// ID2D1BitmapBrush::GetInterpolationMode。
///
/// # 契約
/// - 拒む: [`modes`] の拒むもの
/// - 後: 持っている番号。2 以上の引き方は 1 と答える @test(sake_d2d1_core::bbrush::tests::only_known_numbers_are_kept) @test(sake::guests d2dbbrush::the_default_host_matches_windows)
pub fn get_interpolation_mode(state: State<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(modes(state, this)?.sampling.min(LAST_SAMPLING)))
}

/// 画像のブラシの元の範囲を借りる状態。
pub struct Sourced<'a> {
    /// ビットマップのブラシの物。
    pub brushes: &'a mut dyn BitmapBrushes,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 画像のブラシ `this` の元の範囲。
///
/// # 契約
/// - 拒む: 画像のブラシでなければ `NotObject` で止まる
/// - 後: その物の値 @test(sake_d2d1_core::bbrush::tests::the_source_is_read_back)
fn source(brushes: &mut dyn BitmapBrushes, this: ComObject) -> Result<&mut [Real; 4], Halt> {
    brushes.bitmap_brush_mut(this.0).and_then(|brush| brush.source.as_mut()).ok_or_else(|| Halt::Refused(D2d1Case::NotObject.into()))
}

/// ID2D1ImageBrush::SetSourceRectangle。
///
/// # 契約
/// - 拒む: [`source`] の拒むもの。NULL の範囲
/// - 後: 渡した範囲をそのまま持つ @test(sake_d2d1_core::bbrush::tests::the_source_is_read_back)
pub fn set_source_rectangle(mut state: Sourced<'_>, (this, rect): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[rect])?;
    let read = words::<4>(&mut state.guest, rect)?;
    *source(state.brushes, this)? = read.map(Real::from_bits);
    Ok(Answer::new(0))
}

/// ID2D1ImageBrush::GetSourceRectangle。
///
/// # 契約
/// - 拒む: [`source`] の拒むもの。NULL の出力先
/// - 後: 持っている範囲を書く @test(sake_d2d1_core::bbrush::tests::the_source_is_read_back) @test(sake::guests d2dibrush::the_default_host_matches_windows)
pub fn get_source_rectangle(mut state: Sourced<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[out])?;
    let held = source(state.brushes, this)?.map(Real::bits);
    put(&mut state.guest, out, &held)?;
    Ok(Answer::new(0))
}
