//! 矢印の線の端の関数。

use super::*;

/// `GdipGetAdjustableArrowCapHeight(端, 出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、矢じりでなければ `NotAnArrow`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は高さを書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn get_adjustable_arrow_cap_height(mut state: State<'_>, (cap, out): (GpCap, Va)) -> Result<Answer, Halt> {
    state.tell(cap, out, |cap| cap.shape.arrow().map(|arrow| arrow.height.bits()).ok_or_else(not_an_arrow))
}

/// `GdipSetAdjustableArrowCapHeight(端, 高さ)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、矢じりでなければ `NotAnArrow`
/// - 後: 端が NULL なら InvalidParameter、今の値と等しければ何も変えず (底の端と底の引っ込みも)、他は値を替えて底の端と底の引っ込みを矢じりのものに戻し、どちらも Ok ([`Arrow::with`]) @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn set_adjustable_arrow_cap_height(state: State<'_>, (cap, value): (GpCap, Real)) -> Result<Answer, Halt> {
    reshape(state, cap, Part::Height(value))
}

/// `GdipGetAdjustableArrowCapWidth(端, 出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、矢じりでなければ `NotAnArrow`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は幅を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn get_adjustable_arrow_cap_width(mut state: State<'_>, (cap, out): (GpCap, Va)) -> Result<Answer, Halt> {
    state.tell(cap, out, |cap| cap.shape.arrow().map(|arrow| arrow.width.bits()).ok_or_else(not_an_arrow))
}

/// `GdipSetAdjustableArrowCapWidth(端, 幅)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、矢じりでなければ `NotAnArrow`
/// - 後: 端が NULL なら InvalidParameter、今の値と等しければ何も変えず (底の端と底の引っ込みも)、他は値を替えて底の端と底の引っ込みを矢じりのものに戻し、どちらも Ok ([`Arrow::with`]) @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn set_adjustable_arrow_cap_width(state: State<'_>, (cap, value): (GpCap, Real)) -> Result<Answer, Halt> {
    reshape(state, cap, Part::Width(value))
}

/// `GdipGetAdjustableArrowCapMiddleInset(端, 出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、矢じりでなければ `NotAnArrow`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は中の切れ込みを書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn get_adjustable_arrow_cap_middle_inset(mut state: State<'_>, (cap, out): (GpCap, Va)) -> Result<Answer, Halt> {
    state.tell(cap, out, |cap| cap.shape.arrow().map(|arrow| arrow.middle.bits()).ok_or_else(not_an_arrow))
}

/// `GdipSetAdjustableArrowCapMiddleInset(端, 中の切れ込み)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、矢じりでなければ `NotAnArrow`
/// - 後: 端が NULL なら InvalidParameter、今の値と等しければ何も変えず (底の端と底の引っ込みも)、他は値を替えて底の端と底の引っ込みを矢じりのものに戻し、どちらも Ok ([`Arrow::with`]) @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn set_adjustable_arrow_cap_middle_inset(state: State<'_>, (cap, value): (GpCap, Real)) -> Result<Answer, Halt> {
    reshape(state, cap, Part::Middle(value))
}

/// `GdipGetAdjustableArrowCapFillState(端, 出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、矢じりでなければ `NotAnArrow`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は塗るかの値 (渡した 32 ビットのまま)を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn get_adjustable_arrow_cap_fill_state(mut state: State<'_>, (cap, out): (GpCap, Va)) -> Result<Answer, Halt> {
    state.tell(cap, out, |cap| cap.shape.arrow().map(|arrow| arrow.filled).ok_or_else(not_an_arrow))
}

/// `GdipSetAdjustableArrowCapFillState(端, 塗るかの値)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、矢じりでなければ `NotAnArrow`
/// - 後: 端が NULL なら InvalidParameter、今の値と等しければ何も変えず (底の端と底の引っ込みも)、他は値を替えて底の端と底の引っ込みを矢じりのものに戻し、どちらも Ok ([`Arrow::with`]) @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn set_adjustable_arrow_cap_fill_state(state: State<'_>, (cap, value): (GpCap, Bool32)) -> Result<Answer, Halt> {
    reshape(state, cap, Part::Filled(value.0))
}

/// 矢じりの一つの値を `part` にする。
fn reshape(mut state: State<'_>, cap: GpCap, part: Part) -> Result<Answer, Halt> {
    let arithmetic = state.arithmetic;
    state.change(cap, |cap| {
        let Some(arrow) = cap.shape.arrow() else { return Err(not_an_arrow()) };
        if let Some(arrow) = arrow.with(part) {
            cap.reshape(arrow, arithmetic);
        }
        Ok(Status::Ok)
    })
}
