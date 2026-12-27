//! 世界の変換と点の変換 (gdi32 の `SetWorldTransform`・`LPtoDP` の類、guest/gdixform.golden)。

use sake_geom::Point;
use sake_raster::gdi::map::{Bits, IDENTITY, Mapping, Matrix, Modify, combine};
use sake_winapi::args::{Hdc, Number};
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::super::Dcs;
use super::super::calls::point_bytes;
use super::{Maps, NullDc, changed, map_of, told};
use crate::cases::Gdi32Case;

/// XFORM のバイト数。
pub const XFORM_LEN: usize = 24;

/// `at` の XFORM。読めない番地は扱わない。
fn read_matrix(guest: &mut Guest<'_>, at: Va) -> Result<Matrix, Halt> {
    let bytes = guest.read::<XFORM_LEN>(at).or_fault()?.map_err(|_| Halt::Refused(Gdi32Case::UnreadableItem.into()))?;
    let mut matrix = [0.0; 6];
    for (value, word) in matrix.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *value = f32::from_le_bytes(*word);
    }
    Ok(matrix)
}

/// XFORM のバイト列。
#[must_use]
pub fn matrix_bytes(matrix: Matrix) -> [u8; XFORM_LEN] {
    let mut bytes = [0; XFORM_LEN];
    for (word, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(matrix) {
        *word = value.to_le_bytes();
    }
    bytes
}

/// 真偽の答え。
const fn said(done: bool) -> Answer {
    Answer::new(if done { TRUE } else { FALSE })
}

/// `SetWorldTransform`
///
/// # Errors
///
/// DC でも NULL でもないハンドルと、読めない XFORM。
pub fn set_world_transform(mut state: Maps<'_>, (dc, at): (Hdc, Va)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(NullDc::Handle.answer(FALSE));
    }
    if at.get() == 0 {
        return Ok(said(false));
    }
    let matrix = read_matrix(&mut state.guest, at)?;
    Ok(said(changed(state.dcs, dc, |map| map.set_world(matrix))?))
}

/// `GetWorldTransform`
///
/// # Errors
///
/// DC でも NULL でもないハンドルと、書けない出力先。
pub fn get_world_transform(mut state: Maps<'_>, (dc, at): (Hdc, Va)) -> Result<Answer, Halt> {
    if dc.0 == 0 || at.get() == 0 {
        return Ok(said(false));
    }
    let world = map_of(state.dcs, dc)?.world();
    told(&mut state.guest, at, &matrix_bytes(world))?;
    Ok(said(true))
}

/// `ModifyWorldTransform`。MWT_IDENTITY は行列を読まない。4 (MWT_SET) は SetWorldTransform と同じに置く。
///
/// # Errors
///
/// DC でも NULL でもないハンドルと、読めない XFORM。
pub fn modify_world_transform(mut state: Maps<'_>, (dc, at, mode): (Hdc, Va, Number)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(NullDc::Handle.answer(FALSE));
    }
    let how = match mode.0 {
        1 => Some(Modify::Reset),
        2 => Some(Modify::Before),
        3 => Some(Modify::After),
        4 => None,
        _ => return Ok(said(false)),
    };
    if how != Some(Modify::Reset) && at.get() == 0 {
        return Ok(said(false));
    }
    let matrix = if how == Some(Modify::Reset) { IDENTITY } else { read_matrix(&mut state.guest, at)? };
    let set = changed(state.dcs, dc, |map| match how {
        Some(how) => map.modify_world(matrix, how),
        None => map.set_world(matrix),
    })?;
    Ok(said(set))
}

/// `CombineTransform`
///
/// # Errors
///
/// 読めない XFORM と、書けない出力先。
pub fn combine_transform(mut state: Maps<'_>, (out, first, then): (Va, Va, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 || first.get() == 0 || then.get() == 0 {
        return Ok(said(false));
    }
    let (first, then) = (read_matrix(&mut state.guest, first)?, read_matrix(&mut state.guest, then)?);
    told(&mut state.guest, out, &matrix_bytes(combine(first, then)))?;
    Ok(said(true))
}

/// `points` の `count` 個の POINT を `map` で写して書き戻す。写せない点があれば何も書かず偽。
fn convert(guest: &mut Guest<'_>, (points, count): (Va, Number), map: impl Fn(Point<i32>) -> Option<Point<i32>>) -> Result<bool, Halt> {
    let len = u32::try_from(count.0.cast_signed()).map_err(|_| Halt::Refused(Gdi32Case::NegativeLength.into()))?;
    let unreadable = || Halt::Refused(Gdi32Case::UnreadablePoint.into());
    let mut out = Vec::new();
    for index in 0..len {
        let at = index.checked_mul(8).and_then(|offset| points.get().checked_add(offset)).ok_or_else(unreadable)?;
        let [a, b, c, d, e, f, g, h] = guest.read::<8>(Va::new(at)).or_fault()?.map_err(|_| unreadable())?;
        let Some(mapped) = map(Point { x: i32::from_le_bytes([a, b, c, d]), y: i32::from_le_bytes([e, f, g, h]) }) else {
            return Ok(false);
        };
        out.extend(point_bytes(mapped));
    }
    told(guest, points, &out)?;
    Ok(true)
}

/// 点を変換する前に写像を整えて、その写し。
fn settled(dcs: &mut dyn Dcs, dc: Hdc) -> Result<Mapping, Halt> {
    changed(dcs, dc, |map| {
        map.settle();
        *map
    })
}

/// `LPtoDP`。32 ビットのプログラムの次の点は、切り捨てて写す (GDI.MAP.ROUNDX86)。
///
/// # Errors
///
/// DC でも NULL でもないハンドル、負の数、読み書きできない点。
pub fn lp_to_dp(mut state: Maps<'_>, (dc, points, count): (Hdc, Va, Number)) -> Result<Answer, Halt> {
    let bits = match state.width {
        Word::Narrow => Bits::Narrow,
        Word::Wide => Bits::Wide,
    };
    if dc.0 == 0 {
        return Ok(NullDc::Parameter.answer(FALSE));
    }
    let map = settled(state.dcs, dc)?;
    let converted = convert(&mut state.guest, (points, count), |point| Some(map.to_device(point, bits)))?;
    changed(state.dcs, dc, Mapping::warm)?;
    Ok(said(converted))
}

/// `DPtoLP`。写像が戻せなければ、点を変えず FALSE。
///
/// # Errors
///
/// DC でも NULL でもないハンドル、負の数、読み書きできない点。
pub fn dp_to_lp(mut state: Maps<'_>, (dc, points, count): (Hdc, Va, Number)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(NullDc::Parameter.answer(FALSE));
    }
    let map = settled(state.dcs, dc)?;
    let converted = convert(&mut state.guest, (points, count), |point| map.to_logical(point))?;
    Ok(said(converted))
}
