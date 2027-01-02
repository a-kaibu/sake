//! ペンの線の分け方の関数 (guest/gdippca.golden)。どの関数も最後のエラーを変えない。

use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{EnumNumber, GpPen};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{State, array, tell};
use crate::cases::GdiplusCase;
use crate::objects::{answer, held, held_mut};

/// `GdipSetPenCompoundArray(ペン, 位置, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、数が多すぎれば `ManyPoints`
/// - 後: ペンか位置が NULL、数が 0 以下、位置が偶数個でないか順でないか 0 から 1 の外なら InvalidParameter、他は持って Ok @proptest(sake_gdiplus_core::pen::calls::tests::the_compound_is_read_and_changed)
pub fn set_compound_array(mut state: State<'_>, (pen, marks, count): (GpPen, Va, EnumNumber)) -> Result<Answer, Halt> {
    let values = match array(&mut state, pen, (marks, count))? {
        Ok(words) => words.into_iter().map(Real::from_bits).collect(),
        Err(status) => return Ok(answer(status)),
    };
    let pen = match held_mut(state.pens, pen.0)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    let status = if pen.compound.set(values) { Status::Ok } else { Status::InvalidParameter };
    Ok(answer(status))
}

/// `GdipGetPenCompoundCount(ペン, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: ペンか出力先が NULL なら InvalidParameter、他は位置の数を書いて Ok @proptest(sake_gdiplus_core::pen::calls::tests::the_compound_is_read_and_changed)
pub fn get_compound_count(state: State<'_>, (pen, out): (GpPen, Va)) -> Result<Answer, Halt> {
    tell(state, pen, out, |pen| sake_num::Clamped::clamped(pen.compound.marks().len()))
}

/// `GdipGetPenCompoundArray(ペン, 出力先, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: ペンか出力先が NULL か、数が持つ位置の数より多ければ InvalidParameter、他は始めの数だけ書いて Ok (負の数は何も書かない) @proptest(sake_gdiplus_core::pen::calls::tests::the_compound_is_read_and_changed)
pub fn get_compound_array(mut state: State<'_>, (pen, out, count): (GpPen, Va, EnumNumber)) -> Result<Answer, Halt> {
    let marks = match held(state.pens, pen.0)? {
        Ok(found) => found.compound.marks(),
        Err(status) => return Ok(answer(status)),
    };
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let wanted = usize::try_from(count.0.cast_signed().max(0)).map_err(|_| Halt::Refused(GdiplusCase::ManyPoints.into()))?;
    let Some(wanted) = marks.get(..wanted) else { return Ok(answer(Status::InvalidParameter)) };
    let bytes: Vec<u8> = wanted.iter().flat_map(|mark| mark.bits().to_le_bytes()).collect();
    state.guest.write(out, &bytes)?;
    Ok(answer(Status::Ok))
}
