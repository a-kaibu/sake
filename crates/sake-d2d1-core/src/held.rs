//! 物が持っている相手 (ファクトリー、ビットマップ、窓、描き手の描画先) を尋ねる方法。

use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::References;
use crate::cases::D2d1Case;
use crate::drawing::{given, put, refused};
use crate::places::per_dip;

#[cfg(test)]
mod tests;

/// 文字の描き手が、描く先から答える値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Painted {
    /// 画素に合わせないように呼ばれたか。
    pub unsnapped: bool,
    /// 描画先の変換。
    pub matrix: [u32; 6],
    /// 描画先の一インチの点の数 (横、縦)。
    pub dots: [Real; 2],
}

/// ビットマップの画素の元。`T` は、面のビットマップだけが持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backing<T> {
    /// ビットマップが自分で持つ。
    Own,
    /// Direct3D の面。
    Surface(T),
}

impl<T> Backing<T> {
    /// 面のビットマップだけが持つもの。
    ///
    /// # 契約
    /// - 拒む: 自分で持つビットマップは `None` @test(sake_d2d1_core::held::tests::options_and_windows)
    /// - 後: 面のもの @test(sake_d2d1_core::held::tests::options_and_windows)
    pub fn surface(self) -> Option<T> {
        match self {
            Backing::Surface(held) => Some(held),
            Backing::Own => None,
        }
    }
}

/// 物の持ち主と相手を番地で引く。
pub trait Owners: References {
    /// 番地 `at` の物を作ったファクトリー。
    fn factory(&self, at: u32) -> Option<u32>;
    /// 番地 `at` のビットマップの D2D1_BITMAP_OPTIONS。ビットマップでなければ `None`。
    fn bitmap_options(&self, at: u32) -> Option<Backing<u32>>;
    /// 番地 `at` の窓の描画先の窓。
    fn window(&self, at: u32) -> Option<u32>;
    /// 番地 `at` のビットマップの描画先が描くビットマップ。
    fn target_bitmap(&self, at: u32) -> Option<u32>;
    /// 番地 `at` のビットマップの筆が持つビットマップ。無ければ 0。
    fn brush_bitmap(&self, at: u32) -> Option<u32>;
    /// 番地 `at` の描き手の描く先。
    fn painted(&self, at: u32) -> Option<Painted>;
}

/// 相手を尋ねる方法の借りる状態。
pub struct Held<'a> {
    /// 物。
    pub owners: &'a mut dyn Owners,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 引いた値。無ければ、その方法を持つ物でないポインタ。
fn found<Value>(value: Option<Value>) -> Result<Value, Halt> {
    value.ok_or_else(|| refused(D2d1Case::NotObject))
}

/// 物 `held` の参照を一つ増やして、番地 `out` に書く。0 は数えずに書く。
fn handed(mut held: Held<'_>, object: u32, out: Va) -> Result<Answer, Halt> {
    if object != 0 {
        held.owners.add_ref(object)?;
    }
    held.guest.write(out, &object.to_le_bytes())?;
    Ok(Answer::new(0))
}

/// ID2D1Resource::GetFactory。
///
/// # 契約
/// - 拒む: Direct2D の物でないか、NULL の番地
/// - 後: ファクトリーの参照を一つ増やしてポインタを書く @test(sake_d2d1_core::held::tests::owners_are_handed_out) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn get_factory(held: Held<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[out])?;
    let factory = found(held.owners.factory(this.0))?;
    handed(held, factory, out)
}

/// ID2D1Bitmap::GetOptions。
///
/// # 契約
/// - 拒む: ビットマップでないか、面から作っていないビットマップ
/// - 後: 作ったときの D2D1_BITMAP_OPTIONS @test(sake_d2d1_core::held::tests::options_and_windows) @test(sake::guests d2ddevice::the_default_host_matches_windows)
pub fn get_options(held: Held<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let options = found(held.owners.bitmap_options(this.0))?.surface().ok_or_else(|| refused(D2d1Case::PlainBitmapSurface))?;
    Ok(Answer::new(options))
}

/// ID2D1HwndRenderTarget::GetHwnd。
///
/// # 契約
/// - 拒む: 窓の描画先でない
/// - 後: 描画先の窓 @test(sake_d2d1_core::held::tests::options_and_windows) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn get_hwnd(held: Held<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(found(held.owners.window(this.0))?))
}

/// ID2D1BitmapRenderTarget::GetBitmap。
///
/// # 契約
/// - 拒む: ビットマップの描画先でないか、NULL の番地
/// - 後: ビットマップの参照を一つ増やしてポインタを書く @test(sake_d2d1_core::held::tests::owners_are_handed_out) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn get_target_bitmap(held: Held<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[out])?;
    let bitmap = found(held.owners.target_bitmap(this.0))?;
    handed(held, bitmap, out)
}

/// ID2D1BitmapBrush::GetBitmap。
///
/// # 契約
/// - 拒む: ビットマップの筆でないか、NULL の番地
/// - 後: ビットマップの参照を一つ増やしてポインタを書く。無ければ NULL を書く @test(sake_d2d1_core::held::tests::owners_are_handed_out) @test(sake::guests d2dbbrush::the_default_host_matches_windows)
pub fn get_brush_bitmap(held: Held<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[out])?;
    let bitmap = found(held.owners.brush_bitmap(this.0))?;
    handed(held, bitmap, out)
}

/// IDWritePixelSnapping::IsPixelSnappingDisabled。
///
/// # 契約
/// - 拒む: 描き手でないポインタか NULL の出力先
/// - 後: 画素に合わせないなら 1 @test(sake_d2d1_core::held::tests::painters_answer) @test(sake::guests d2dlayout::the_default_host_matches_windows)
pub fn snapping_disabled(mut held: Held<'_>, (this, _context, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let painted = found(held.owners.painted(this.0))?;
    put(&mut held.guest, out, &[u32::from(painted.unsnapped)])?;
    Ok(Answer::new(0))
}

/// IDWritePixelSnapping::GetCurrentTransform。
///
/// # 契約
/// - 拒む: 描き手でないポインタか NULL の出力先
/// - 後: 描画先の変換 @test(sake_d2d1_core::held::tests::painters_answer) @test(sake::guests d2dlayout::the_default_host_matches_windows)
pub fn current_transform(mut held: Held<'_>, (this, _context, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let painted = found(held.owners.painted(this.0))?;
    put(&mut held.guest, out, &painted.matrix)?;
    Ok(Answer::new(0))
}

/// IDWritePixelSnapping::GetPixelsPerDip。
///
/// # 契約
/// - 拒む: 描き手でないポインタか NULL の出力先
/// - 後: 描画先の横の DPI ÷ 96 @test(sake_d2d1_core::held::tests::painters_answer) @test(sake::guests d2dlayout::the_default_host_matches_windows)
pub fn pixels_per_dip(mut held: Held<'_>, (this, _context, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let [across, _] = per_dip(found(held.owners.painted(this.0))?.dots);
    put(&mut held.guest, out, &[across.bits()])?;
    Ok(Answer::new(0))
}
