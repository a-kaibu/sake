//! 描く先の切り抜きの関数。切り抜きは装置の画素の集まりで持つ ([`sake_gdiplus_rules::clip`])。設定したときの変換と長さの単位で画素にし、
//! 後で変換を替えても動かない (guest/gdipclip.golden)。どの関数も最後のエラーを変えない。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::bounds::PerUnit;
use sake_gdiplus_rules::clip::{Area, Combine, bounds_of, placed};
use sake_gdiplus_rules::graphics::{Graphics, Settings};
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, EnumNumber, Extent, GpGraphics};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::objects::{answer, held, held_mut};

#[cfg(test)]
mod tests;

/// 切り抜きの関数の借りる状態。
pub struct State<'a> {
    /// 描く先の表。
    pub graphics: &'a mut BTreeMap<u32, Graphics>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 描く先 `graphics` の切り抜きを `change` で替える。
fn reclip(graphics: &mut BTreeMap<u32, Graphics>, handle: u32, change: impl FnOnce(&Settings) -> Result<Area, Halt>) -> Result<Answer, Halt> {
    let settings = match held(graphics, handle)? {
        Ok(found) => found.settings(),
        Err(status) => return Ok(answer(status)),
    };
    let clip = change(&settings)?;
    match held_mut(graphics, handle)? {
        Ok(found) => {
            found.clip = clip;
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}

/// 長方形 `rect` を組み合わせ方 `mode` で切り抜きに合わせる。
fn set_rect(state: State<'_>, graphics: GpGraphics, rect: [Real; 4], mode: EnumNumber) -> Result<Answer, Halt> {
    let Some(how) = Combine::of(mode.0) else { return Ok(answer(Status::InvalidParameter)) };
    reclip(state.graphics, graphics.0, |settings| {
        if settings.shifted() {
            return Err(Halt::Refused(GdiplusCase::ShiftedPixels.into()));
        }
        let Some(block) = placed(rect, &settings.placing(), settings.page.dots()) else { return Err(Halt::Refused(GdiplusCase::UnmeasuredClip.into())) };
        Ok(settings.clip.combined(&Area::of(block), how))
    })
}

/// `GdipSetClipRect(描く先, 左, 上, 幅, 高さ, 組み合わせ方)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、回転か傾きのある変換の下か、幅か高さが負の長方形は `UnmeasuredClip`
/// - 後: 描く先が NULL か、組み合わせ方が 0 から 5 の外なら InvalidParameter、他は合わせて Ok @test(sake_gdiplus_core::clip::calls::tests::a_clip_is_set_moved_and_told)
pub fn set_clip_rect(state: State<'_>, (graphics, x, y, width, height, mode): (GpGraphics, Real, Real, Real, Real, EnumNumber)) -> Result<Answer, Halt> {
    set_rect(state, graphics, [x, y, width, height], mode)
}

/// `GdipSetClipRectI(描く先, 左, 上, 幅, 高さ, 組み合わせ方)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、回転か傾きのある変換の下か、幅か高さが負の長方形は `UnmeasuredClip`
/// - 後: 四つの値を単精度の数に直した [`set_clip_rect`] の答え @test(sake_gdiplus_core::clip::calls::tests::a_clip_is_set_moved_and_told)
pub fn set_clip_rect_i(state: State<'_>, (graphics, x, y, width, height, mode): (GpGraphics, Coord, Coord, Extent, Extent, EnumNumber)) -> Result<Answer, Halt> {
    set_rect(state, graphics, [x.0, y.0, width.0, height.0].map(Real::from_int), mode)
}

/// `GdipResetClip(描く先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 描く先が NULL なら InvalidParameter、他は限りの無い切り抜きにして Ok。入れ物の外の切り抜きは残る @test(sake_gdiplus_core::clip::calls::tests::a_clip_is_set_moved_and_told)
pub fn reset_clip(state: State<'_>, (graphics,): (GpGraphics,)) -> Result<Answer, Halt> {
    reclip(state.graphics, graphics.0, |_| Ok(Area::everything()))
}

/// `GdipTranslateClip(描く先, x, y)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、回転か傾きのある変換の下は `UnmeasuredClip`
/// - 後: 描く先が NULL なら InvalidParameter、他は変換と長さの単位で画素にした量だけ切り抜きをずらして Ok。限りの無い切り抜きは変わらない @test(sake_gdiplus_core::clip::calls::tests::a_clip_is_set_moved_and_told)
pub fn translate_clip(state: State<'_>, (graphics, x, y): (GpGraphics, Real, Real)) -> Result<Answer, Halt> {
    reclip(state.graphics, graphics.0, |settings| {
        if settings.shifted() {
            return Err(Halt::Refused(GdiplusCase::ShiftedPixels.into()));
        }
        let world = settings.placing();
        let [_, m12, m21, ..] = world.elements();
        if !(m12.equals(Real::ZERO) && m21.equals(Real::ZERO)) {
            return Err(Halt::Refused(GdiplusCase::UnmeasuredClip.into()));
        }
        let step = PerUnit(settings.page.dots()).step(&world, Point { x, y });
        Ok(settings.clip.moved(step.x, step.y))
    })
}

/// `GdipGetClipBounds(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、回転か傾きのある変換の下は `UnmeasuredClip`、書けなければ access violation
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は切り抜きの範囲 ([`bounds_of`]) を四つの REAL で書いて Ok @test(sake_gdiplus_core::clip::calls::tests::a_clip_is_set_moved_and_told)
pub fn get_clip_bounds(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let settings = match held(state.graphics, graphics.0)? {
        Ok(found) => found.settings(),
        Err(status) => return Ok(answer(status)),
    };
    if settings.shifted() {
        return Err(Halt::Refused(GdiplusCase::ShiftedPixels.into()));
    }
    let Some(bounds) = bounds_of(settings.clip.bounds(), &settings.placing(), settings.page.dots()) else { return Err(Halt::Refused(GdiplusCase::UnmeasuredClip.into())) };
    state.guest.write(out, bounds.map(|value| value.bits().to_le_bytes()).as_flattened())?;
    Ok(answer(Status::Ok))
}

/// `GdipIsClipEmpty(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 描く先か出力先が NULL なら InvalidParameter、他は空なら 1、他は 0 を書いて Ok @test(sake_gdiplus_core::clip::calls::tests::a_clip_is_set_moved_and_told)
pub fn is_clip_empty(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let empty = match held(state.graphics, graphics.0)? {
        Ok(found) => u32::from(found.settings().clip.bounds().is_none()),
        Err(status) => return Ok(answer(status)),
    };
    state.guest.write(out, &empty.to_le_bytes())?;
    Ok(answer(Status::Ok))
}
