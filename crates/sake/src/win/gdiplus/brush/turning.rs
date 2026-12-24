//! 行列を持つ筆の、行列を読み書きする関数の共通の部分。

use crate::end::End;
use crate::win::Reply;
use crate::win::args::{EnumNumber, GpBrush, GpMatrix};
use crate::win::ctx::Ctx;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::brush::kind::{Kind, change_kind, held_kind};
use crate::win::gdiplus::matrix::{Matrix, Order};
use crate::win::gdiplus::objects;
use crate::win::gdiplus::status::Status;

/// 行列を持つ筆の種類。
pub(super) trait Turning: Kind {
    /// 筆の行列 (書き換える)。
    #[flux_rs::spec(fn(&mut Self) -> &mut Matrix)]
    fn turned(&mut self) -> &mut Matrix;
}

/// 筆の行列を、順の番号 `order` で `change` した行列にする。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: 筆が NULL か順が 0 でも 1 でもなければ InvalidParameter、他は行列だけを替えて Ok @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はゲストの値でどの値でも
#[flux_rs::spec(fn<K, F>(&mut Ctx<Gdiplus>, &str, (u32, u32), F) -> Result<Reply, End>)]
pub(super) fn turn_brush<K: Turning, F: FnOnce(&Matrix, Order) -> Matrix>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, order): (u32, u32), change: F) -> Result<Reply, End> {
    change_kind(ctx, api, brush, |part: &mut K| {
        let Some(order) = Order::of(order) else { return Err(Status::InvalidParameter) };
        let matrix = part.turned();
        *matrix = change(matrix, order);
        Ok(())
    })
}

/// 筆の行列を恒等にする。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: 筆が NULL なら InvalidParameter、他は行列だけを替えて Ok @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<K>(&mut Ctx<Gdiplus>, &str, u32) -> Result<Reply, End>)]
pub(super) fn straighten_brush<K: Turning>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, brush: u32) -> Result<Reply, End> {
    change_kind(ctx, api, brush, |part: &mut K| {
        *part.turned() = Matrix::IDENTITY;
        Ok(())
    })
}

/// ポインタ `matrix` の行列を、筆の行列に替える。
///
/// # 契約
/// - 拒む: [`held_kind`] と [`objects::held_mut`] の拒むもの
/// - 後: 筆か行列が NULL なら InvalidParameter、他は行列の要素を替えて Ok @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<K>(&mut Ctx<Gdiplus>, &str, (GpBrush, GpMatrix)) -> Result<Reply, End>)]
pub(super) fn give_turn<K: Turning>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, matrix): (GpBrush, GpMatrix)) -> Result<Reply, End> {
    let turned = match held_kind::<K>(ctx, api, brush.0)? {
        Ok(mut part) => *part.turned(),
        Err(status) => return Ok(status.reply()),
    };
    match objects::held_mut::<Matrix>(ctx, api, matrix.0)? {
        Ok(matrix) => {
            *matrix = turned;
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// 筆の行列を、自分の行列とポインタ `matrix` の行列の `product` にする。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`change_kind`] の拒むもの
/// - 後: 筆か行列が NULL か、逆の無い行列なら InvalidParameter で何も変えない。他は筆の行列だけを替えて Ok。積に逆が無くてもよい @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<K, F>(&mut Ctx<Gdiplus>, &str, (GpBrush, GpMatrix), F) -> Result<Reply, End>)]
pub(super) fn set_turn<K: Turning, F: FnOnce(&Matrix, &Matrix) -> Matrix>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, matrix): (GpBrush, GpMatrix), product: F) -> Result<Reply, End> {
    let by = match objects::held_object::<Matrix>(ctx, api, matrix.0)? {
        Ok(by) => by,
        Err(status) => return Ok(status.reply()),
    };
    change_kind(ctx, api, brush.0, |part: &mut K| {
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
/// - 後: 行列が NULL なら筆によらず何もせずに Ok、他は [`set_turn`] の答え。順は 0 の他の全ての値で後 @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタと番号はゲストの値でどの値でも
#[flux_rs::spec(fn<K>(&mut Ctx<Gdiplus>, &str, (GpBrush, GpMatrix, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn multiply_turn<K: Turning>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, matrix, order): (GpBrush, GpMatrix, EnumNumber)) -> Result<Reply, End> {
    if matrix.0 == 0 {
        return Ok(Status::Ok.reply());
    }
    let order = if order.0 == 0 { Order::Prepend } else { Order::Append };
    set_turn::<K, _>(ctx, api, (brush, matrix), |own, by| own.multiplied(by, order))
}
