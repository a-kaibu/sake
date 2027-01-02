//! ペンの点線の関数 (guest/gdipdash.golden)。どの関数も最後のエラーを変えない。

use sake_gdiplus_rules::status::Status;
use sake_winapi::args::{EnumNumber, GpPen};
use sake_vector::real::Real;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{State, change, tell};
use crate::cases::GdiplusCase;
use crate::objects::{answer, held, held_mut};

/// 受け取る点線の長さの数の最大。
const MOST_DASHES: u32 = 0x1_0000;

/// `GdipSetPenDashStyle(ペン, 形)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: ペンが NULL なら InvalidParameter、他は Ok (0〜5 の他の形は何も変えない) @test(sake::guests gdipdash::the_default_host_matches_windows)
pub fn set_dash_style(state: State<'_>, (pen, style): (GpPen, EnumNumber)) -> Result<Answer, Halt> {
    change(state, pen, |pen| {
        pen.dash.set_style(style.0);
        Status::Ok
    })
}

/// `GdipGetPenDashStyle(ペン, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
/// - 後: ペンか出力先が NULL なら InvalidParameter、他は形を書いて Ok @test(sake::guests gdipdash::the_default_host_matches_windows)
pub fn get_dash_style(state: State<'_>, (pen, out): (GpPen, Va)) -> Result<Answer, Halt> {
    tell(state, pen, out, |pen| pen.dash.style())
}

/// `GdipGetPenDashCount(ペン, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_dash_style`] の拒むもの
/// - 後: ペンか出力先が NULL なら InvalidParameter、他は長さの数を書いて Ok @test(sake::guests gdipdash::the_default_host_matches_windows)
pub fn get_dash_count(state: State<'_>, (pen, out): (GpPen, Va)) -> Result<Answer, Halt> {
    tell(state, pen, out, |pen| sake_num::Clamped::clamped(pen.dash.lengths().len()))
}

/// `GdipGetPenDashOffset(ペン, 出力先)`。
///
/// # 契約
/// - 拒む: [`get_dash_style`] の拒むもの
/// - 後: ペンか出力先が NULL なら InvalidParameter、他は始めの位置を書いて Ok @test(sake::guests gdipdash::the_default_host_matches_windows)
pub fn get_dash_offset(state: State<'_>, (pen, out): (GpPen, Va)) -> Result<Answer, Halt> {
    tell(state, pen, out, |pen| pen.dash.offset().bits())
}

/// `GdipSetPenDashOffset(ペン, 位置)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: ペンが NULL なら InvalidParameter、他は位置を持って Ok (確かめない) @test(sake::guests gdipdash::the_default_host_matches_windows)
pub fn set_dash_offset(state: State<'_>, (pen, offset): (GpPen, Real)) -> Result<Answer, Halt> {
    change(state, pen, |pen| {
        pen.dash.set_offset(offset);
        Status::Ok
    })
}

/// `GdipSetPenDashArray(ペン, 長さの並び, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、65536 を超える数は `ManyPoints`、読めなければ access violation
/// - 後: ペンか並びが NULL、数が 0 以下、0 以下の長さがあれば InvalidParameter で変えない。他は形を 5 にして Ok @test(sake::guests gdipdash::the_default_host_matches_windows)
pub fn set_dash_array(mut state: State<'_>, (pen, lengths, count): (GpPen, Va, EnumNumber)) -> Result<Answer, Halt> {
    if let Err(status) = held(state.pens, pen.0)? {
        return Ok(answer(status));
    }
    if lengths.get() == 0 || count.0.cast_signed() <= 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    if count.0 > MOST_DASHES {
        return Err(Halt::Refused(GdiplusCase::ManyPoints.into()));
    }
    let bytes = state.guest.read_vec(lengths, usize::try_from(count.0.saturating_mul(4)).map_err(|_| Halt::Refused(GdiplusCase::ManyPoints.into()))?)?;
    let values = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    let pen = match held_mut(state.pens, pen.0)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    let status = if pen.dash.set_lengths(values) { Status::Ok } else { Status::InvalidParameter };
    Ok(answer(status))
}

/// `GdipGetPenDashArray(ペン, 出力先, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、負の数は `NegativeStops` (Windows は落ちる)、書けなければ access violation
/// - 後: ペンか出力先が NULL か、数が長さの数より多ければ InvalidParameter、他は始めの数だけ書いて Ok @test(sake::guests gdipdash::the_default_host_matches_windows)
pub fn get_dash_array(mut state: State<'_>, (pen, out, count): (GpPen, Va, EnumNumber)) -> Result<Answer, Halt> {
    let lengths = match held(state.pens, pen.0)? {
        Ok(found) => found.dash.lengths(),
        Err(status) => return Ok(answer(status)),
    };
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    if count.0.cast_signed() < 0 {
        return Err(Halt::Refused(GdiplusCase::NegativeCount.into()));
    }
    let Some(wanted) = usize::try_from(count.0).ok().and_then(|count| lengths.get(..count)) else { return Ok(answer(Status::InvalidParameter)) };
    let bytes: Vec<u8> = wanted.iter().flat_map(|length| length.to_le_bytes()).collect();
    state.guest.write(out, &bytes)?;
    Ok(answer(Status::Ok))
}
