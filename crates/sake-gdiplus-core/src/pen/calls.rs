//! ペンを作る関数と消す関数。どの関数も最後のエラーを変えない (guest/gdippen.golden)。

use sake_gdiplus_rules::pen::{Pen, Spec};
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use sake_winapi::args::{Color, EnumNumber, GpPen};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::objects::{Shelf, answer, give, held, refused};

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
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `GdipCreatePen1(色, 太さ, 単位, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL か [`Pen::of`] が拒めば InvalidParameter で出力先に触れない。他はペンのポインタを書いて Ok @test(sake_gdiplus_core::pen::calls::tests::a_pen_is_made_and_deleted)
pub fn create_pen(mut state: State<'_>, (color, width, unit, out): (Color, Real, EnumNumber, Va)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out]) {
        return Ok(answer(status));
    }
    match Pen::of(Spec { color: color.0, width, unit: unit.0 }) {
        Some(pen) => give(Shelf { made: state.made, table: state.pens }, &mut state.guest, pen, out),
        None => Ok(answer(Status::InvalidParameter)),
    }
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
