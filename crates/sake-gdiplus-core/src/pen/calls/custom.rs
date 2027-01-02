//! ペンに道や矢じりの端を付ける関数 (guest/gdipcua.golden)。どの関数も最後のエラーを変えない。

use sake_gdiplus_rules::pen::Pen;
use sake_gdiplus_rules::status::Status;
use sake_winapi::args::{GpCap, GpPen};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use super::State;
use crate::objects::{Shelf, answer, give_to, held, held_mut};

/// 端の番号の、道や矢じりの端 (`LineCapCustom`)。
const CUSTOM: u32 = 0xff;

/// 始め (0) か終わり (1) の端に `cap` の写しを付ける。
fn attach(state: State<'_>, (pen, cap): (GpPen, GpCap), side: usize) -> Result<Answer, Halt> {
    if let Err(status) = held(state.pens, pen.0)? {
        return Ok(answer(status));
    }
    let copy = match held(state.caps, cap.0)? {
        Ok(found) => *found,
        Err(status) => return Ok(answer(status)),
    };
    let pen: &mut Pen = match held_mut(state.pens, pen.0)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    if side == 0 {
        pen.ends.start = CUSTOM;
        pen.customs[0] = Some(copy);
    } else {
        pen.ends.finish = CUSTOM;
        pen.customs[1] = Some(copy);
    }
    Ok(answer(Status::Ok))
}

/// 始め (0) か終わり (1) の端の写しを作って `out` に書く。端が無ければ NULL を書く。
fn copy(mut state: State<'_>, (pen, out): (GpPen, HandleOut), side: usize) -> Result<Answer, Halt> {
    let found = match held(state.pens, pen.0)? {
        Ok(found) => found.customs.get(side).copied().flatten(),
        Err(status) => return Ok(answer(status)),
    };
    if out.at().get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    if let Some(cap) = found {
        give_to(Shelf { made: state.made, table: state.caps }, &mut state.guest, cap, out)
    } else {
        state.guest.write(out.at(), &out.encoded(0))?;
        Ok(answer(Status::Ok))
    }
}

/// `GdipSetPenCustomStartCap(ペン, 端)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: ペンか端が NULL なら InvalidParameter、他は写しを持って Ok @proptest(sake_gdiplus_core::pen::calls::tests::the_custom_caps_are_copied)
pub fn set_custom_start_cap(state: State<'_>, args: (GpPen, GpCap)) -> Result<Answer, Halt> {
    attach(state, args, 0)
}

/// `GdipSetPenCustomEndCap(ペン, 端)`。
///
/// # 契約
/// - 拒む: [`set_custom_start_cap`] の拒むもの
/// - 後: [`set_custom_start_cap`] と同じ @proptest(sake_gdiplus_core::pen::calls::tests::the_custom_caps_are_copied)
pub fn set_custom_end_cap(state: State<'_>, args: (GpPen, GpCap)) -> Result<Answer, Halt> {
    attach(state, args, 1)
}

/// `GdipGetPenCustomStartCap(ペン, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: ペンか出力先が NULL なら InvalidParameter、他は端の写しのポインタ (無ければ NULL) を書いて Ok @proptest(sake_gdiplus_core::pen::calls::tests::the_custom_caps_are_copied)
pub fn get_custom_start_cap(state: State<'_>, args: (GpPen, HandleOut)) -> Result<Answer, Halt> {
    copy(state, args, 0)
}

/// `GdipGetPenCustomEndCap(ペン, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_custom_start_cap`] の拒むもの
/// - 後: [`get_custom_start_cap`] と同じ @proptest(sake_gdiplus_core::pen::calls::tests::the_custom_caps_are_copied)
pub fn get_custom_end_cap(state: State<'_>, args: (GpPen, HandleOut)) -> Result<Answer, Halt> {
    copy(state, args, 1)
}
