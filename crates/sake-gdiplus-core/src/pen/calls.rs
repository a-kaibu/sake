//! ペンを作る・写す・消す関数と、色・太さ・単位を読み書きする関数。どの関数も最後のエラーを変えない (guest/gdippen.golden)。

use sake_gdiplus_rules::brush::Brush;
use sake_gdiplus_rules::cap::Cap;
use sake_gdiplus_rules::pen::{Pen, Spec};
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use sake_winapi::args::{Color, EnumNumber, GpBrush, GpPen};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::objects::{Shelf, answer, give_to, held, held_mut, refused};

pub mod compound;
pub mod custom;
pub mod dash;
pub mod ends;
#[cfg(test)]
mod tests;

/// ペンの関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// ペンの表。
    pub pens: &'a mut BTreeMap<u32, Pen>,
    /// 筆の表。
    pub brushes: &'a BTreeMap<u32, Brush>,
    /// 線の端の表。
    pub caps: &'a mut BTreeMap<u32, Cap>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `GdipCreatePen1(色, 太さ, 単位, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL か [`Pen::of`] が拒めば InvalidParameter で出力先に触れない。他はペンのポインタを書いて Ok @test(sake_gdiplus_core::pen::calls::tests::a_pen_is_made_and_deleted)
pub fn create_pen(mut state: State<'_>, (color, width, unit, out): (Color, Real, EnumNumber, HandleOut)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out.at()]) {
        return Ok(answer(status));
    }
    match Pen::of(Spec { color: color.0, width, unit: unit.0 }) {
        Some(pen) => give_to(Shelf { made: state.made, table: state.pens }, &mut state.guest, pen, out),
        None => Ok(answer(Status::InvalidParameter)),
    }
}

/// `GdipCreatePen2(筆, 太さ, 単位, 出力先)`。一色の筆の色を写す。後で筆の色を替えてもペンは変わらない (guest/gdippn2.golden)。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、一色でない筆は `PenBrush`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、筆か出力先が NULL か [`Pen::of`] が拒めば InvalidParameter で出力先に触れない。他はペンのポインタを書いて Ok @test(sake_gdiplus_core::pen::calls::tests::a_pen_of_a_solid_brush_is_a_pen_of_its_color)
pub fn create_pen_from_brush(state: State<'_>, (brush, width, unit, out): (GpBrush, Real, EnumNumber, HandleOut)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out.at()]) {
        return Ok(answer(status));
    }
    if brush.0 == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let color = match held(state.brushes, brush.0)? {
        Ok(Brush::Solid { color }) => Color(*color),
        Ok(_) => return Err(Halt::Refused(GdiplusCase::PenBrush.into())),
        Err(status) => return Ok(answer(status)),
    };
    create_pen(state, (color, width, unit, out))
}

/// `GdipDeletePen(ペン)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: ペンが NULL なら InvalidParameter、他は消して Ok @test(sake_gdiplus_core::pen::calls::tests::a_pen_is_made_and_deleted)
pub fn delete_pen(state: State<'_>, (pen,): (GpPen,)) -> Result<Answer, Halt> {
    if let Err(status) = held(state.pens, pen.0)? {
        return Ok(answer(status));
    }
    state.pens.remove(&pen.0);
    Ok(answer(Status::Ok))
}

/// `GdipClonePen(ペン, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: ペンか出力先が NULL なら InvalidParameter、他は同じ値の新しいペンを書いて Ok @proptest(sake_gdiplus_core::pen::calls::tests::a_pen_is_read_and_changed)
pub fn clone_pen(mut state: State<'_>, (pen, out): (GpPen, HandleOut)) -> Result<Answer, Halt> {
    let copy = match held(state.pens, pen.0)? {
        Ok(found) => found.clone(),
        Err(status) => return Ok(answer(status)),
    };
    if out.at().get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    give_to(Shelf { made: state.made, table: state.pens }, &mut state.guest, copy, out)
}

/// ペン `pen` を `change` で変える。
fn change(state: State<'_>, pen: GpPen, change: impl FnOnce(&mut Pen) -> Status) -> Result<Answer, Halt> {
    match held_mut(state.pens, pen.0)? {
        Ok(found) => Ok(answer(change(found))),
        Err(status) => Ok(answer(status)),
    }
}

/// 並びを受け取る関数の、受け取る数の最大。
const MOST_ITEMS: u32 = 0x1_0000;

/// ペン `pen` へ渡す `count` 個の 4 バイトの並び `at` を読む。ペンか並びが NULL か、数が 0 以下なら InvalidParameter。
fn array(state: &mut State<'_>, pen: GpPen, (at, count): (Va, EnumNumber)) -> Result<Result<Vec<u32>, Status>, Halt> {
    if let Err(status) = held(state.pens, pen.0)? {
        return Ok(Err(status));
    }
    if at.get() == 0 || count.0.cast_signed() <= 0 {
        return Ok(Err(Status::InvalidParameter));
    }
    if count.0 > MOST_ITEMS {
        return Err(Halt::Refused(GdiplusCase::ManyPoints.into()));
    }
    let bytes = state.guest.read_vec(at, usize::try_from(count.0.saturating_mul(4)).map_err(|_| Halt::Refused(GdiplusCase::ManyPoints.into()))?)?;
    Ok(Ok(bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect()))
}

/// ペン `pen` の `value` を `out` に書く。
fn tell(mut state: State<'_>, pen: GpPen, out: Va, value: fn(&Pen) -> u32) -> Result<Answer, Halt> {
    let found = match held(state.pens, pen.0)? {
        Ok(found) => value(found),
        Err(status) => return Ok(answer(status)),
    };
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    state.guest.write(out, &found.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipSetPenColor(ペン, 色)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: ペンが NULL なら InvalidParameter、他は色を持って Ok @proptest(sake_gdiplus_core::pen::calls::tests::a_pen_is_read_and_changed)
pub fn set_pen_color(state: State<'_>, (pen, color): (GpPen, Color)) -> Result<Answer, Halt> {
    change(state, pen, |pen| {
        pen.set_color(color.0);
        Status::Ok
    })
}

/// `GdipSetPenWidth(ペン, 太さ)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: ペンが NULL なら InvalidParameter、他は太さをそのまま持って Ok @proptest(sake_gdiplus_core::pen::calls::tests::a_pen_is_read_and_changed)
pub fn set_pen_width(state: State<'_>, (pen, width): (GpPen, Real)) -> Result<Answer, Halt> {
    change(state, pen, |pen| {
        pen.set_width(width);
        Status::Ok
    })
}

/// `GdipSetPenUnit(ペン, 単位)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: ペンが NULL か、作るときに拒む単位なら InvalidParameter で変えない。他は単位を持って Ok @proptest(sake_gdiplus_core::pen::calls::tests::a_pen_is_read_and_changed)
pub fn set_pen_unit(state: State<'_>, (pen, unit): (GpPen, EnumNumber)) -> Result<Answer, Halt> {
    change(state, pen, |pen| if pen.set_unit(unit.0) { Status::Ok } else { Status::InvalidParameter })
}

/// `GdipGetPenColor(ペン, 出力先)`。
///
/// # 契約
/// - 後: ペンか出力先が NULL なら InvalidParameter、他は色を書く @proptest(sake_gdiplus_core::pen::calls::tests::a_pen_is_read_and_changed)
pub fn get_pen_color(state: State<'_>, (pen, out): (GpPen, Va)) -> Result<Answer, Halt> {
    tell(state, pen, out, Pen::color)
}

/// `GdipGetPenWidth(ペン, 出力先)`。
///
/// # 契約
/// - 後: ペンか出力先が NULL なら InvalidParameter、他は持っている太さのビットを書く @proptest(sake_gdiplus_core::pen::calls::tests::a_pen_is_read_and_changed)
pub fn get_pen_width(state: State<'_>, (pen, out): (GpPen, Va)) -> Result<Answer, Halt> {
    tell(state, pen, out, |pen| pen.stored_width().bits())
}

/// `GdipGetPenUnit(ペン, 出力先)`。
///
/// # 契約
/// - 後: ペンか出力先が NULL なら InvalidParameter、他は単位の番号を書く @proptest(sake_gdiplus_core::pen::calls::tests::a_pen_is_read_and_changed)
pub fn get_pen_unit(state: State<'_>, (pen, out): (GpPen, Va)) -> Result<Answer, Halt> {
    tell(state, pen, out, Pen::unit)
}

/// `GdipGetPenFillType(ペン, 出力先)`。
///
/// # 契約
/// - 後: ペンか出力先が NULL なら InvalidParameter、他は PenTypeSolidColor (0) を書く。作れるのは単色のペンだけ @proptest(sake_gdiplus_core::pen::calls::tests::a_pen_is_read_and_changed)
pub fn get_pen_fill_type(state: State<'_>, (pen, out): (GpPen, Va)) -> Result<Answer, Halt> {
    tell(state, pen, out, |_| 0)
}
