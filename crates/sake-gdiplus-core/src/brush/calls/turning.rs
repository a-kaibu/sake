//! 行列を持つ筆の、行列を読み書きする関数の共通の部分。

use sake_gdiplus_rules::brush::Texture;
use sake_gdiplus_rules::line::Line;
use sake_gdiplus_rules::matrix::{Matrix, Order};
use sake_gdiplus_rules::path_gradient::PathGradient;
use sake_gdiplus_rules::status::Status;
use sake_winapi::args::{EnumNumber, GpBrush, GpMatrix};
use sake_winapi::step::{Answer, Halt};

use super::{Kind, State, change_kind, held_kind};
use crate::objects::{answer, held, held_mut};

/// 行列を持つ筆の種類。
pub(super) trait Turning: Kind {
    /// 筆の行列 (書き換える)。
    fn turned(&mut self) -> &mut Matrix;
}

impl Turning for Line {
    fn turned(&mut self) -> &mut Matrix {
        &mut self.matrix
    }
}

impl Turning for PathGradient {
    fn turned(&mut self) -> &mut Matrix {
        &mut self.matrix
    }
}

impl Turning for Texture {
    fn turned(&mut self) -> &mut Matrix {
        &mut self.matrix
    }
}

/// 筆の行列を、順の番号 `order` で `change` した行列にする。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: 筆が NULL か順が 0 でも 1 でもなければ InvalidParameter、他は行列だけを替えて Ok
pub(super) fn turn<K: Turning>(state: &mut State<'_>, (brush, order): (GpBrush, EnumNumber), change: impl FnOnce(&Matrix, Order) -> Matrix) -> Result<Answer, Halt> {
    change_kind(state.brushes, brush.0, |part: &mut K| {
        let Some(order) = Order::of(order.0) else { return Err(Status::InvalidParameter) };
        let matrix = part.turned();
        *matrix = change(matrix, order);
        Ok(())
    })
}

/// 筆の行列を恒等にする。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: 筆が NULL なら InvalidParameter、他は行列だけを替えて Ok
pub(super) fn straighten<K: Turning>(state: &mut State<'_>, brush: GpBrush) -> Result<Answer, Halt> {
    change_kind(state.brushes, brush.0, |part: &mut K| {
        *part.turned() = Matrix::IDENTITY;
        Ok(())
    })
}

/// 筆の行列を、ポインタ `matrix` の行列に書く。
///
/// # 契約
/// - 拒む: [`held_kind`] と [`held_mut`] の拒むもの
/// - 後: 筆か行列が NULL なら InvalidParameter、他は行列の要素を替えて Ok
pub(super) fn give_turn<K: Turning>(state: &mut State<'_>, (brush, matrix): (GpBrush, GpMatrix)) -> Result<Answer, Halt> {
    let turned = match held_kind::<K>(state.brushes, brush.0)? {
        Ok(part) => *part.clone().turned(),
        Err(status) => return Ok(answer(status)),
    };
    match held_mut(state.matrices, matrix.0)? {
        Ok(matrix) => {
            *matrix = turned;
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}

/// 筆の行列を、自分の行列とポインタ `matrix` の行列の `product` にする。
///
/// # 契約
/// - 拒む: [`held`] と [`change_kind`] の拒むもの
/// - 後: 筆か行列が NULL か、逆の無い行列なら InvalidParameter で何も変えない。他は筆の行列だけを替えて Ok。積に逆が無くてもよい
pub(super) fn set_turn<K: Turning>(state: &mut State<'_>, (brush, matrix): (GpBrush, GpMatrix), product: impl FnOnce(&Matrix, &Matrix) -> Matrix) -> Result<Answer, Halt> {
    let by = match held(state.matrices, matrix.0)? {
        Ok(by) => *by,
        Err(status) => return Ok(answer(status)),
    };
    change_kind(state.brushes, brush.0, |part: &mut K| {
        if by.inverted().is_none() {
            return Err(Status::InvalidParameter);
        }
        let matrix = part.turned();
        *matrix = product(matrix, &by);
        Ok(())
    })
}

/// 筆の行列にポインタ `matrix` の行列を掛ける。
///
/// # 契約
/// - 拒む: [`set_turn`] の拒むもの
/// - 後: 行列が NULL なら筆によらず何もせずに Ok、他は [`set_turn`] の答え。順は 0 の他の全ての値で後
pub(super) fn multiply<K: Turning>(state: &mut State<'_>, (brush, matrix, order): (GpBrush, GpMatrix, EnumNumber)) -> Result<Answer, Halt> {
    if matrix.0 == 0 {
        return Ok(answer(Status::Ok));
    }
    let order = if order.0 == 0 { Order::Prepend } else { Order::Append };
    set_turn::<K>(state, (brush, matrix), |own, by| own.multiplied(by, order))
}
