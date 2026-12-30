//! 描画先の状態 (変換、滑らかさ、印、一インチの点の数、大きさ) を読み書きする方法。
//!
//! 状態を変える方法は、描いている間でなくてもよく、誤りを返さない。知らない番号は黙って捨てる (guest/d2dtarget.golden の
//! antialias・dots・matrix の行と、guest/d2dbegin.golden の saved・restored の行)。

use sake_num::{Absent, OrAbsent as _};
use sake_vector::form::{self, Format};
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, EnumNumber, Offset};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::Refused;
use crate::cases::{D2d1Case, E_INVALIDARG};
use crate::state::{Shape, State};

#[cfg(test)]
mod tests;

/// 既定の一インチの点の数。
const DPI: Real = Real::from_bits(0x42C0_0000);

/// 描画先の、変わらない大きさと形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// ウィンドウか DC の描画先の頼まれた種類。他の描画先は `None`。
    pub kind: Option<u32>,
    /// 画素の形式と透けの扱い。
    pub format: Format,
    /// 画素の幅と高さ。
    pub pixels: [u32; 2],
    /// 横と縦の一インチの点の数。
    pub dots: [Real; 2],
}

/// 描画先を番地で引く。どの方法も、描画先でなければ `None`。
pub trait Targets {
    /// 番地 `at` の描画先の大きさと形式。
    fn facts(&self, at: u32) -> Option<Facts>;
    /// 番地 `at` の描画先の描画の状態。
    fn state(&mut self, at: u32) -> Option<&mut State>;
    /// 番地 `at` の描画先の一インチの点の数。
    fn dots(&mut self, at: u32) -> Option<&mut [Real; 2]>;
}

/// 描画先の状態の方法の借りる状態。
pub struct Drawing<'a> {
    /// 描画先。
    pub targets: &'a mut dyn Targets,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 扱わない使い方 `case` で止まる。
pub(crate) fn refused(case: D2d1Case) -> Halt {
    Halt::Refused(case.into())
}

/// 描画先 `this` の大きさと形式。
///
/// # 契約
/// - 拒む: 描画先でなければ `NotObject` で止まる
/// - 後: その描画先のもの @test(sake_d2d1_core::drawing::tests::other_objects_stop)
fn facts(drawing: &Drawing<'_>, this: ComObject) -> Result<Facts, Halt> {
    drawing.targets.facts(this.0).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// 描画先 `this` の描画の状態。
///
/// # 契約
/// - 拒む: 描画先でなければ `NotObject` で止まる
/// - 後: その描画先のもの @test(sake_d2d1_core::drawing::tests::other_objects_stop)
fn state<'b>(drawing: &'b mut Drawing<'_>, this: ComObject) -> Result<&'b mut State, Halt> {
    drawing.targets.state(this.0).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// core の判定が作れないと言った理由 `why` の HRESULT。
///
/// # 契約
/// - 拒む: 測っていない組は、その場合の名前で止まる
/// - 後: 引数の誤りは E_INVALIDARG、形式は WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT、大きさは E_OUTOFMEMORY @test(sake_d2d1_core::drawing::tests::refusals_have_their_codes)
pub(crate) fn hresult(why: Refused) -> Result<u32, Halt> {
    match why {
        Refused::Argument => Ok(E_INVALIDARG),
        Refused::PixelFormat => Ok(0x8898_2F80),
        Refused::Memory => Ok(0x8007_000E),
        Refused::Unmeasured(what) => Err(refused(D2d1Case::from(what))),
    }
}

/// DirectWrite の方法の答え `result` が成功か。
///
/// # 契約
/// - 拒む: 失敗した HRESULT は測っていない文字の描き方
/// - 後: 最上位のビットが立っていなければ `Ok` @test(sake_d2d1_core::drawing::tests::only_the_top_bit_fails)
pub(crate) fn succeeded(result: u32) -> Result<(), Halt> {
    if result & 0x8000_0000 == 0 { Ok(()) } else { Err(refused(D2d1Case::UnmeasuredText)) }
}

/// 番地の並び `pointers` のどれかが NULL なら止まる。
pub(crate) fn given(pointers: &[Va]) -> Result<(), Halt> {
    if pointers.iter().any(|pointer| pointer.get() == 0) { Err(refused(D2d1Case::NullPointer)) } else { Ok(()) }
}

/// 番地 `from` の `WORDS` 語。
pub(crate) fn words<const WORDS: usize>(guest: &mut Guest<'_>, from: Va) -> Result<[u32; WORDS], Halt> {
    let mut read = [0; WORDS];
    let mut at = from.get();
    for word in &mut read {
        *word = u32::from_le_bytes(guest.read::<4>(Va::new(at))?);
        at = at.wrapping_add(4);
    }
    Ok(read)
}

/// 番地 `out` に語の並び `values` を一度に書く。
///
/// # 契約
/// - 拒む: NULL の番地は `NullPointer`
/// - 後: 全て書くか、触れられなければ何も書かずに止まる @test(sake_d2d1_core::drawing::tests::answers_are_written_whole)
pub(crate) fn put(guest: &mut Guest<'_>, out: Va, values: &[u32]) -> Result<(), Halt> {
    given(&[out])?;
    let bytes: Vec<u8> = values.iter().flat_map(|value| value.to_le_bytes()).collect();
    guest.write(out, &bytes)
}

/// 一インチの点の数 `dots` (横、縦) を、二つの番地 `outs` に順に書いて 0 を答える。
///
/// # 契約
/// - 拒む: どちらかが NULL の番地は `NullPointer`
/// - 後: 横、縦の順に書く @test(sake_d2d1_core::drawing::tests::facts_are_answered)
pub(crate) fn put_dots(guest: &mut Guest<'_>, outs: [Va; 2], dots: [Real; 2]) -> Result<Answer, Halt> {
    given(&outs)?;
    for (out, dots) in outs.into_iter().zip(dots) {
        guest.write(out, &dots.bits().to_le_bytes())?;
    }
    Ok(Answer::new(0))
}

/// ID2D1RenderTarget::SetTransform。
///
/// # 契約
/// - 拒む: 描画先でないか、NULL の番地
/// - 後: 行列をそのまま持つ (NaN や無限大も) @test(sake_d2d1_core::drawing::tests::matrices_round_trip) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn set_transform(mut drawing: Drawing<'_>, (this, matrix): (ComObject, Va)) -> Result<Answer, Halt> {
    facts(&drawing, this)?;
    given(&[matrix])?;
    let matrix = words::<6>(&mut drawing.guest, matrix)?;
    state(&mut drawing, this)?.matrix = matrix;
    Ok(Answer::new(0))
}

/// ID2D1RenderTarget::GetTransform。
///
/// # 契約
/// - 拒む: 描画先でないか、NULL の番地
/// - 後: 6 個の数を書いて 0 @test(sake_d2d1_core::drawing::tests::matrices_round_trip) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn get_transform(mut drawing: Drawing<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let matrix = state(&mut drawing, this)?.matrix;
    put(&mut drawing.guest, out, &matrix)?;
    Ok(Answer::new(0))
}

/// ID2D1RenderTarget::SetAntialiasMode。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: [`State::smoothed`] @test(sake_d2d1_core::drawing::tests::modes_keep_known_numbers) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn set_antialias_mode(mut drawing: Drawing<'_>, (this, mode): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    let state = state(&mut drawing, this)?;
    *state = state.smoothed(mode.0);
    Ok(Answer::new(0))
}

/// ID2D1RenderTarget::GetAntialiasMode。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: 滑らかさ @test(sake_d2d1_core::drawing::tests::modes_keep_known_numbers) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn get_antialias_mode(mut drawing: Drawing<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(state(&mut drawing, this)?.smoothing))
}

/// ID2D1RenderTarget::SetTextAntialiasMode。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: [`State::lettered`] @test(sake_d2d1_core::drawing::tests::modes_keep_known_numbers) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn set_text_antialias_mode(mut drawing: Drawing<'_>, (this, mode): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    let state = state(&mut drawing, this)?;
    *state = state.lettered(mode.0);
    Ok(Answer::new(0))
}

/// ID2D1RenderTarget::GetTextAntialiasMode。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: 文字の滑らかさ @test(sake_d2d1_core::drawing::tests::modes_keep_known_numbers) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn get_text_antialias_mode(mut drawing: Drawing<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(state(&mut drawing, this)?.text))
}

/// ID2D1RenderTarget::SetTags。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: 二つの 64 ビットの印を持つ @test(sake_d2d1_core::drawing::tests::tags_round_trip) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn set_tags(mut drawing: Drawing<'_>, (this, a, b, c, d): (ComObject, Offset, Offset, Offset, Offset)) -> Result<Answer, Halt> {
    state(&mut drawing, this)?.tags = [a.0, b.0, c.0, d.0];
    Ok(Answer::new(0))
}

/// ID2D1RenderTarget::GetTags。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: NULL でない出力先に、二つの印を順にそれぞれ書く @test(sake_d2d1_core::drawing::tests::tags_round_trip) @test(sake::guests d2dbegin::the_default_host_matches_windows)
pub fn get_tags(mut drawing: Drawing<'_>, (this, first, second): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let [a, b, c, d] = state(&mut drawing, this)?.tags;
    for (out, tag) in [(first, [a, b]), (second, [c, d])] {
        if out.get() != 0 {
            put(&mut drawing.guest, out, &tag)?;
        }
    }
    Ok(Answer::new(0))
}

/// ID2D1RenderTarget::GetPixelFormat。
///
/// # 契約
/// - 拒む: 描画先でないか、NULL の番地
/// - 後: 形式と透けの扱いを書いて、書いた番地 @test(sake_d2d1_core::drawing::tests::facts_are_answered) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn get_pixel_format(mut drawing: Drawing<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let format = facts(&drawing, this)?.format;
    put(&mut drawing.guest, out, &[format.code, format.alpha])?;
    Ok(Answer::new(out.get()))
}

/// ID2D1RenderTarget::SetDpi。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: どちらも 0 なら 96、どちらも正なら渡した一インチの点の数を持ち、他は変えない @test(sake_d2d1_core::drawing::tests::only_positive_dots_are_taken) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn set_dpi(drawing: Drawing<'_>, (this, across, down): (ComObject, Real, Real)) -> Result<Answer, Halt> {
    let dots = drawing.targets.dots(this.0).ok_or_else(|| refused(D2d1Case::NotObject))?;
    *dots = form::dots([across, down], [DPI; 2]).absent(Absent::OutOfRange, *dots);
    Ok(Answer::new(0))
}

/// ID2D1RenderTarget::GetDpi。
///
/// # 契約
/// - 拒む: 描画先でないか、どちらかが NULL の番地
/// - 後: 横、縦の順に一インチの点の数を書いて 0 @test(sake_d2d1_core::drawing::tests::facts_are_answered) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn get_dpi(mut drawing: Drawing<'_>, (this, across, down): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let dots = facts(&drawing, this)?.dots;
    put_dots(&mut drawing.guest, [across, down], dots)
}

/// ID2D1RenderTarget::GetSize。
///
/// # 契約
/// - 拒む: 描画先でないか、NULL の番地
/// - 後: 1/96 インチの幅と高さを書いて、書いた番地 @test(sake_d2d1_core::drawing::tests::facts_are_answered) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn get_size(mut drawing: Drawing<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Facts { pixels: [width, height], dots: [across, down], .. } = facts(&drawing, this)?;
    let size = [form::dips(width, across).bits(), form::dips(height, down).bits()];
    put(&mut drawing.guest, out, &size)?;
    Ok(Answer::new(out.get()))
}

/// ID2D1RenderTarget::GetPixelSize。
///
/// # 契約
/// - 拒む: 描画先でないか、NULL の番地
/// - 後: 画素の幅と高さを書いて、書いた番地 @test(sake_d2d1_core::drawing::tests::facts_are_answered) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn get_pixel_size(mut drawing: Drawing<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let pixels = facts(&drawing, this)?.pixels;
    put(&mut drawing.guest, out, &pixels)?;
    Ok(Answer::new(out.get()))
}

/// ID2D1RenderTarget::GetMaximumBitmapSize。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: [`form::LARGEST`] @test(sake_d2d1_core::drawing::tests::facts_are_answered) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn get_maximum_bitmap_size(drawing: Drawing<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    facts(&drawing, this)?;
    Ok(Answer::new(form::LARGEST))
}

/// ID2D1RenderTarget::IsSupported。
///
/// # 契約
/// - 拒む: NULL の記述、描画先でない、合わせた描画先 (`UnmeasuredSupport`)、使い方か機能の度合いを頼む記述 (`UnmeasuredSupport`)
/// - 後: [`Shape::supports`] なら 1、他は 0 @test(sake_d2d1_core::drawing::tests::support_follows_the_shape) @test(sake::guests d2dtarget::the_default_host_matches_windows)
pub fn is_supported(mut drawing: Drawing<'_>, (this, properties): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[properties])?;
    let held = facts(&drawing, this)?;
    let Some(kind) = held.kind else { return Err(refused(D2d1Case::UnmeasuredSupport)) };
    let held = Shape { kind, format: held.format };
    match words::<7>(&mut drawing.guest, properties)? {
        [kind, code, alpha, _, _, 0, 0] => Ok(Answer::new(u32::from(held.supports(Shape { kind, format: Format { code, alpha } })))),
        _ => Err(refused(D2d1Case::UnmeasuredSupport)),
    }
}
