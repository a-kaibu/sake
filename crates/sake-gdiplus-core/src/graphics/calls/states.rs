//! 保存と復元と、入れ物。

use sake_gdiplus_rules::graphics::Graphics;
use sake_gdiplus_rules::page::{Page, Unit};
use sake_gdiplus_rules::states::Kind;
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{EnumNumber, GpGraphics, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::State;
use crate::cases::GdiplusCase;
use crate::objects::{answer, held, refused, words};

/// 描く先 `graphics` の状態を新しい番号で `put` して、番号を `out` へ書く。
fn stack(state: &mut State<'_>, (graphics, out): (GpGraphics, Va), put: impl FnOnce(&mut Graphics, u32)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    if let Err(status) = held(state.graphics, graphics.0)? {
        return Ok(answer(status));
    }
    *state.states = state.states.wrapping_add(1);
    let id = *state.states;
    state.guest.write(out, &id.to_le_bytes())?;
    state.adjust(graphics, |held| {
        put(held, id);
        Ok(())
    })
}

/// `GdipSaveGraphics(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: 描く先か出力先が NULL なら InvalidParameter で何も変えない。他は今の設定を新しい番号で保存し、番号を書いて Ok @test(sake_gdiplus_core::graphics::calls::tests::a_restore_brings_back_what_was_saved)
pub fn save_graphics(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    stack(&mut state, (graphics, out), Graphics::save)
}

/// `GdipBeginContainer2(描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`save_graphics`] の拒むもの
/// - 後: [`save_graphics`] と同じで、保存の代わりに入れ物を開ける @test(sake_gdiplus_core::graphics::calls::tests::a_restore_brings_back_what_was_saved)
pub fn begin_container(mut state: State<'_>, (graphics, out): (GpGraphics, Va)) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    stack(&mut state, (graphics, out), |held, id| held.open(id, arithmetic))
}

/// 長方形 `src` (単位 `unit`) を `dst` へ移す入れ物を開ける。引数の長方形は四つの 32 ビットの値で、`real` で数にする。
fn open_mapped(mut state: State<'_>, (graphics, dst, src, unit, out): (GpGraphics, Va, Va, EnumNumber, Va), real: impl Fn(u32) -> Real) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out, dst, src]) {
        return Ok(answer(status));
    }
    let number = unit.0;
    let Some(unit) = Unit::of(number).filter(|&unit| unit != Unit::Display) else { return Ok(answer(Status::InvalidParameter)) };
    let settings = match held(state.graphics, graphics.0)? {
        Ok(held) if !held.converts(number) => return Err(Halt::Refused(GdiplusCase::ImageDpi.into())),
        Ok(held) => held.settings(),
        Err(status) => return Ok(answer(status)),
    };
    let dst = words::<4>(&mut state.guest, dst)?.map(&real);
    let src = words::<4>(&mut state.guest, src)?.map(&real);
    let lengths = [Page { unit, scale: Real::ONE }.dots_in(state.arithmetic), settings.page.dots_in(state.arithmetic)];
    let Some(base) = state.arithmetic.mapped([dst, src], lengths, &settings.world, &settings.base) else { return Err(Halt::Refused(GdiplusCase::TransformedDrawing.into())) };
    stack(&mut state, (graphics, out), |held, id| held.open_under(id, base))
}

/// `GdipBeginContainer(描く先, 移す先の長方形, 移す元の長方形, 単位, 出力先)`。
///
/// # 契約
/// - 拒む: [`save_graphics`] の拒むもの、潰れた移す先は `TransformedDrawing`
/// - 後: 起きていなければ GdiplusNotInitialized、どれかが NULL か、単位が画素、ポイント、インチ、ドキュメント、ミリメートルの外なら InvalidParameter。他は `Matrix::mapping` の変換の入れ物を開けて番号を書き Ok @test(sake_gdiplus_core::graphics::calls::tests::a_mapped_container_is_refused_in_order)
pub fn begin_rect_container(state: State<'_>, (graphics, dst, src, unit, out): (GpGraphics, Va, Va, EnumNumber, Va)) -> Result<Answer, Halt> {
    open_mapped(state, (graphics, dst, src, unit, out), Real::from_bits)
}

/// `GdipBeginContainerI(描く先, 移す先の長方形, 移す元の長方形, 単位, 出力先)`。
///
/// # 契約
/// - 拒む: [`begin_rect_container`] の拒むもの
/// - 後: [`begin_rect_container`] と同じで、長方形は整数 @test(sake_gdiplus_core::graphics::calls::tests::a_mapped_container_is_refused_in_order)
pub fn begin_rect_container_i(state: State<'_>, (graphics, dst, src, unit, out): (GpGraphics, Va, Va, EnumNumber, Va)) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    open_mapped(state, (graphics, dst, src, unit, out), move |value| arithmetic.whole(value.cast_signed()))
}

/// `GdipRestoreGraphics(描く先, 番号)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 保存の番号なら戻し、他は何もせず、描く先が NULL でなければ Ok @test(sake_gdiplus_core::graphics::calls::tests::a_restore_brings_back_what_was_saved)
pub fn restore_graphics(mut state: State<'_>, (graphics, id): (GpGraphics, Number)) -> Result<Answer, Halt> {
    state.adjust(graphics, |held| {
        held.close(id.0, Kind::Saved);
        Ok(())
    })
}

/// `GdipEndContainer(描く先, 番号)`。
///
/// # 契約
/// - 拒む: [`restore_graphics`] の拒むもの
/// - 後: 入れ物の番号なら閉じて外の設定に戻し、他は何もせず、描く先が NULL でなければ Ok @test(sake_gdiplus_core::graphics::calls::tests::a_restore_brings_back_what_was_saved)
pub fn end_container(mut state: State<'_>, (graphics, id): (GpGraphics, Number)) -> Result<Answer, Halt> {
    state.adjust(graphics, |held| {
        held.close(id.0, Kind::Contained);
        Ok(())
    })
}
