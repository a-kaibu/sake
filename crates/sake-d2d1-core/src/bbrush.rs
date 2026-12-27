//! ID2D1BitmapBrush の状態と、値を読み書きする方法。全て Windows 実機 (guest/d2dbbrush.golden) で測った。

use sake_save::Save;
use sake_vector::brush::Look;
use sake_winapi::args::{ComObject, EnumNumber};
use sake_winapi::step::{Answer, Halt};

use crate::cases::D2d1Case;

#[cfg(test)]
mod tests;

/// 範囲の外の塗り方の最後の番号 (D2D1_EXTEND_MODE_MIRROR)。
const LAST_EXTEND: u32 = 2;

/// 引き方の最後の番号 (D2D1_BITMAP_INTERPOLATION_MODE_LINEAR)。
const LAST_SAMPLING: u32 = 1;

/// 引き方と範囲の外の塗り方 (D2D1_BITMAP_BRUSH_PROPERTIES)。番号のまま持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Modes {
    /// 横の範囲の外の塗り方。
    pub across: u32,
    /// 縦の範囲の外の塗り方。
    pub down: u32,
    /// 引き方。
    pub sampling: u32,
}

impl Modes {
    /// 記述を渡さないブラシの値: 端の色を続けて、周りの画素と混ぜる。
    pub const PLAIN: Modes = Modes { across: 0, down: 0, sampling: LAST_SAMPLING };

    /// この値でブラシを作れるか。
    ///
    /// # 契約
    /// - 後: 塗り方が 0〜2、引き方が 0 か 1 なら `true` @test(sake_d2d1_core::bbrush::tests::only_known_numbers_make_a_brush)
    #[must_use]
    pub const fn acceptable(self) -> bool {
        self.across <= LAST_EXTEND && self.down <= LAST_EXTEND && self.sampling <= LAST_SAMPLING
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
/// - 後: 持っている番号 @test(sake_d2d1_core::bbrush::tests::only_known_numbers_are_kept)
pub fn get_interpolation_mode(state: State<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(modes(state, this)?.sampling))
}
