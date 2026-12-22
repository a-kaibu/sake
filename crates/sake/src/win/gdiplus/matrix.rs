//! GDI+ の行列 (GpMatrix) の 21 個の関数。
//!
//! 計算は [`rules`] にある。ここはゲストの引数を確かめて、行列の表 ([`crate::win::gdiplus::Gdiplus`]) とゲストのメモリを読み書きする。
//! 起きていないことを確かめるのは新しく作る四つの形 (GdipCreateMatrix・2・3・3I) だけで、終了は全ての行列を消す (残ったポインタを使うと
//! Windows では落ちる)。どの関数も最後のエラーを変えない (guest/gdipmat.golden)。

mod rules;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::env::abi;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::real::Real;
use crate::win::gdiplus::status::Status;

pub(in crate::win) use self::rules::Matrix;
use self::rules::{Order, Point};

/// 行列の関数。
pub static APIS: [Api; 21] = [
    api!(Gdiplus, "GdipCloneMatrix", clone_matrix),
    api!(Gdiplus, "GdipCreateMatrix", create_matrix),
    api!(Gdiplus, "GdipCreateMatrix2", create_matrix2),
    api!(Gdiplus, "GdipCreateMatrix3", create_matrix3),
    api!(Gdiplus, "GdipCreateMatrix3I", create_matrix3i),
    api!(Gdiplus, "GdipDeleteMatrix", delete_matrix),
    api!(Gdiplus, "GdipGetMatrixElements", get_matrix_elements),
    api!(Gdiplus, "GdipInvertMatrix", invert_matrix),
    api!(Gdiplus, "GdipIsMatrixEqual", is_matrix_equal),
    api!(Gdiplus, "GdipIsMatrixIdentity", is_matrix_identity),
    api!(Gdiplus, "GdipIsMatrixInvertible", is_matrix_invertible),
    api!(Gdiplus, "GdipMultiplyMatrix", multiply_matrix),
    api!(Gdiplus, "GdipRotateMatrix", rotate_matrix),
    api!(Gdiplus, "GdipScaleMatrix", scale_matrix),
    api!(Gdiplus, "GdipSetMatrixElements", set_matrix_elements),
    api!(Gdiplus, "GdipShearMatrix", shear_matrix),
    api!(Gdiplus, "GdipTransformMatrixPoints", transform_matrix_points),
    api!(Gdiplus, "GdipTransformMatrixPointsI", transform_matrix_points_i),
    api!(Gdiplus, "GdipTranslateMatrix", translate_matrix),
    api!(Gdiplus, "GdipVectorTransformMatrixPoints", vector_transform_matrix_points),
    api!(Gdiplus, "GdipVectorTransformMatrixPointsI", vector_transform_matrix_points_i),
];

/// 最初に渡す行列のポインタの番号と、番号の間隔 (GDI+ のポインタは 8 の倍数)。
const FIRST_MATRIX: u32 = 0x0200_0000;
/// 番号の間隔。
const STRIDE: u32 = 8;
/// INT の点の関数が一度に受け取る点の数の上限 (256 MiB)。これより多い点の写しを GDI+ が確保できるかは、そのときの空きで決まる。
const MOST_POINTS: usize = 0x0200_0000;

/// `made` 個の行列を渡した後で、次に渡すポインタ。
///
/// # 契約
/// - 拒む: 番号が 32 ビットを超えれば `None`
/// - 後: 0 でない 8 の倍数で、`made` ごとに違う @kani(gdiplus_matrix_handles_differ)
///
/// 篩型で絞らない: 数はどの値でも (掛けて足すだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
const fn next_handle(made: u32) -> Option<u32> {
    match made.checked_mul(STRIDE) {
        Some(offset) => FIRST_MATRIX.checked_add(offset),
        None => None,
    }
}

/// GDI+ が起きていなければ、その状態。
///
/// # 契約
/// - 拒む: なし
/// - 後: 起動の数が 0 なら GdiplusNotInitialized、他は `None` @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: なし
fn stopped(ctx: &Ctx<'_, '_, Gdiplus>) -> Option<Status> {
    if ctx.dll().running == 0 { Some(Status::NotInitialized) } else { None }
}

/// ポインタ `handle` の行列。
///
/// # 契約
/// - 拒む: 渡していないか、もう消したポインタなら `UnknownMatrix` の `End`
/// - 後: NULL なら InvalidParameter、他はその行列 @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&Ctx<Gdiplus>, &str, u32) -> Result<Result<Matrix, Status>, End>)]
fn held(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<Matrix, Status>, End> {
    if handle == 0 {
        return Ok(Err(Status::InvalidParameter));
    }
    match ctx.dll().matrices.get(&handle) {
        Some(matrix) => Ok(Ok(*matrix)),
        None => Err(unsupported(api, GdiplusCase::UnknownMatrix)),
    }
}

/// 新しい行列 `matrix` を作り、ポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: 番号が尽きれば `MatricesRunOut` の `End`
/// - 後: ポインタを書いて Ok。書けなければ access violation で、行列は作らない @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
fn give(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, matrix: Matrix, out: Va) -> Result<Reply, End> {
    let made = ctx.dll().matrices_made;
    let (Some(handle), Some(next)) = (next_handle(made), made.checked_add(1)) else { return Err(unsupported(api, GdiplusCase::MatricesRunOut)) };
    if let Err(reply) = ctx.write_or_raise(out, &handle.to_le_bytes())? {
        return Ok(reply);
    }
    let state = ctx.dll_mut();
    state.matrices_made = next;
    state.matrices.insert(handle, matrix);
    Ok(Status::Ok.reply())
}

/// ポインタ `handle` の行列を、順の番号 `order` で `change` した行列にする。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: NULL か順が 0 でも 1 でもなければ InvalidParameter で行列は変わらない。他は変えて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号とポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<F>(&mut Ctx<Gdiplus>, &str, u32, u32, F) -> Result<Reply, End>)]
fn change<F: FnOnce(&Matrix, Order) -> Matrix>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, order: u32, change: F) -> Result<Reply, End> {
    let matrix = match held(ctx, api, handle)? {
        Ok(matrix) => matrix,
        Err(status) => return Ok(status.reply()),
    };
    let Some(order) = Order::of(order) else { return Ok(Status::InvalidParameter.reply()) };
    ctx.dll_mut().matrices.insert(handle, change(&matrix, order));
    Ok(Status::Ok.reply())
}

/// 出力先 `out` へ書く関数の、ポインタ `handle` の行列。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: 出力先が NULL なら InvalidParameter、他は [`held`] の答え @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&Ctx<Gdiplus>, &str, u32, Va) -> Result<Result<Matrix, Status>, End>)]
fn held_for_output(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, out: Va) -> Result<Result<Matrix, Status>, End> {
    if out.get() == 0 { Ok(Err(Status::InvalidParameter)) } else { held(ctx, api, handle) }
}

/// ポインタ `handle` の行列についての答え `ask` を BOOL で `out` へ書く。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: 行列か `out` が NULL なら InvalidParameter、他は 0 か 1 を書いて Ok。書けなければ access violation @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<F>(&mut Ctx<Gdiplus>, &str, u32, Va, F) -> Result<Reply, End>)]
fn answer<F: FnOnce(&Matrix) -> bool>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, out: Va, ask: F) -> Result<Reply, End> {
    let matrix = match held_for_output(ctx, api, handle, out)? {
        Ok(matrix) => matrix,
        Err(status) => return Ok(status.reply()),
    };
    if let Err(reply) = ctx.write_or_raise(out, &u32::from(ask(&matrix)).to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Status::Ok.reply())
}

/// REAL の点の並びの変換 `transform` を、`points` の `count` 個の点へその場で当てる。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの、kome の失敗なら `End`
/// - 後: 行列か並びが NULL か数が 0 以下なら InvalidParameter、恒等の行列なら点に触れずに Ok、他は点を初めから順に変えて Ok。触れられない点で access violation (その前の点は変わっている) @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点を書く途中で止まる
///
/// 篩型で絞らない: 数とポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va, i32), fn(&Matrix, Point) -> Point) -> Result<Reply, End>)]
fn move_points(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (handle, points, count): (u32, Va, i32), transform: fn(&Matrix, Point) -> Point) -> Result<Reply, End> {
    let matrix = match held(ctx, api, handle)? {
        Ok(matrix) => matrix,
        Err(status) => return Ok(status.reply()),
    };
    if points.get() == 0 || count <= 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    if matrix.is_identity() {
        return Ok(Status::Ok.reply());
    }
    let moved = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut at = points;
        for _ in 0..count {
            let down = at.wrapping_add(4);
            let point = Point { x: Real::from_bits(memory.read_u32(at)?), y: Real::from_bits(memory.read_u32(down)?) };
            let Point { x, y } = transform(&matrix, point);
            memory.write_u32(at, x.bits())?;
            memory.write_u32(down, y.bits())?;
            at = at.wrapping_add(8);
        }
        Ok(())
    })?;
    Ok(ctx.or_raise(moved).err().unwrap_or(Status::Ok.reply()))
}

/// INT の点の並びの変換 `transform` を、`points` の `count` 個の点へ当てる。GDI+ は全ての点を REAL の写しに読んでから変換し、丸めて書き戻す。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの、点が [`MOST_POINTS`] より多ければ `ManyPoints`、kome の失敗なら `End`
/// - 後: 読めない点があれば access violation で何も書かない。行列が NULL か数が 0 なら InvalidParameter、他は変換した点を [`Real::to_int`] で丸めて書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点を書く途中で止まる
///
/// 篩型で絞らない: 数とポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va, usize), fn(&Matrix, Point) -> Point) -> Result<Reply, End>)]
fn move_whole_points(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (handle, points, count): (u32, Va, usize), transform: fn(&Matrix, Point) -> Point) -> Result<Reply, End> {
    if count > MOST_POINTS {
        return Err(unsupported(api, GdiplusCase::ManyPoints));
    }
    let read = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut copy = Vec::new();
        let mut at = points;
        for _ in 0..count {
            let x = memory.read_u32(at)?.cast_signed();
            let y = memory.read_u32(at.wrapping_add(4))?.cast_signed();
            copy.push(Point { x: Real::from_int(x), y: Real::from_int(y) });
            at = at.wrapping_add(8);
        }
        Ok(copy)
    })?;
    let copy = match ctx.or_raise(read) {
        Ok(copy) => copy,
        Err(reply) => return Ok(reply),
    };
    let matrix = match held(ctx, api, handle)? {
        Ok(matrix) => matrix,
        Err(status) => return Ok(status.reply()),
    };
    if count == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let written = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut at = points;
        for point in &copy {
            let Point { x, y } = transform(&matrix, *point);
            memory.write_u32(at, x.to_int())?;
            memory.write_u32(at.wrapping_add(4), y.to_int())?;
            at = at.wrapping_add(8);
        }
        Ok(())
    })?;
    Ok(ctx.or_raise(written).err().unwrap_or(Status::Ok.reply()))
}

/// `GdipCreateMatrix(出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `End`
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は恒等の行列のポインタを書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn create_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    const API: &str = "GdipCreateMatrix";
    if let Some(status) = stopped(ctx) {
        return Ok(status.reply());
    }
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    give(ctx, API, Matrix::IDENTITY, out)
}

/// `GdipCreateMatrix2(m11, m12, m21, m22, dx, dy, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `End`
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は要素のビットのままの行列のポインタを書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Real, Real, Real, Real, Real, Real, Va)) -> Result<Reply, End>)]
fn create_matrix2(ctx: &mut Ctx<'_, '_, Gdiplus>, (m11, m12, m21, m22, dx, dy, out): (Real, Real, Real, Real, Real, Real, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateMatrix2";
    if let Some(status) = stopped(ctx) {
        return Ok(status.reply());
    }
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    give(ctx, API, Matrix::of([m11, m12, m21, m22, dx, dy]), out)
}

/// 長方形 `rect` の左上・右上・左下を三点 `places` へ移す行列を作り、ポインタを `out` へ書く。数は `real` で読む。
///
/// # 契約
/// - 拒む: 番号が尽きれば `End`
/// - 後: 起きていなければ GdiplusNotInitialized、どれかが NULL なら InvalidParameter で出力先に触れない。潰れた長方形なら NULL を書いて OutOfMemory、他はポインタを書いて Ok。読み書きできなければ access violation @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, Va, Va), fn(u32) -> Real) -> Result<Reply, End>)]
fn give_onto(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (rect, places, out): (Va, Va, Va), real: fn(u32) -> Real) -> Result<Reply, End> {
    if let Some(status) = stopped(ctx) {
        return Ok(status.reply());
    }
    if rect.get() == 0 || places.get() == 0 || out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let rect = match ctx.read_or_raise::<[u32; 4]>(rect)? {
        Ok(rect) => rect.map(real),
        Err(reply) => return Ok(reply),
    };
    let [a, b, c, d, e, f] = match ctx.read_or_raise::<[u32; 6]>(places)? {
        Ok(places) => places.map(real),
        Err(reply) => return Ok(reply),
    };
    if let Some(matrix) = Matrix::onto(rect, [Point { x: a, y: b }, Point { x: c, y: d }, Point { x: e, y: f }]) {
        return give(ctx, api, matrix, out);
    }
    Ok(ctx.write_or_raise(out, &[0; 4])?.err().unwrap_or(Status::OutOfMemory.reply()))
}

/// `GdipCreateMatrix3(長方形, 三点, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_onto`] の拒むもの
/// - 後: [`give_onto`] の答え @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va, Va)) -> Result<Reply, End>)]
fn create_matrix3(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va, Va)) -> Result<Reply, End> {
    give_onto(ctx, "GdipCreateMatrix3", args, Real::from_bits)
}

/// `GdipCreateMatrix3I(整数の長方形, 整数の三点, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_onto`] の拒むもの
/// - 後: [`give_onto`] の答え。整数は最も近い REAL に直してから計算する @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va, Va)) -> Result<Reply, End>)]
fn create_matrix3i(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va, Va)) -> Result<Reply, End> {
    give_onto(ctx, "GdipCreateMatrix3I", args, |value| Real::from_int(value.cast_signed()))
}

/// `GdipCloneMatrix(行列, 出力先)`。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの、番号が尽きれば `End`
/// - 後: 行列か出力先が NULL なら InvalidParameter で出力先に触れない。他は同じ要素の新しい行列のポインタを書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn clone_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCloneMatrix";
    let matrix = match held_for_output(ctx, API, matrix, out)? {
        Ok(matrix) => matrix,
        Err(status) => return Ok(status.reply()),
    };
    give(ctx, API, matrix, out)
}

/// `GdipDeleteMatrix(行列)`。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: 行列が NULL なら InvalidParameter、他は行列を消して Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32,)) -> Result<Reply, End>)]
fn delete_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (handle,): (u32,)) -> Result<Reply, End> {
    const API: &str = "GdipDeleteMatrix";
    if let Err(status) = held(ctx, API, handle)? {
        return Ok(status.reply());
    }
    ctx.dll_mut().matrices.remove(&handle);
    Ok(Status::Ok.reply())
}

/// `GdipSetMatrixElements(行列, m11, m12, m21, m22, dx, dy)`。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: 行列が NULL なら InvalidParameter、他は要素を全て替えて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Real, Real, Real, Real, Real, Real)) -> Result<Reply, End>)]
fn set_matrix_elements(ctx: &mut Ctx<'_, '_, Gdiplus>, (handle, m11, m12, m21, m22, dx, dy): (u32, Real, Real, Real, Real, Real, Real)) -> Result<Reply, End> {
    const API: &str = "GdipSetMatrixElements";
    if let Err(status) = held(ctx, API, handle)? {
        return Ok(status.reply());
    }
    ctx.dll_mut().matrices.insert(handle, Matrix::of([m11, m12, m21, m22, dx, dy]));
    Ok(Status::Ok.reply())
}

/// `GdipGetMatrixElements(行列, 六つの REAL の出力先)`。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: 行列か出力先が NULL なら InvalidParameter、他は m11, m12, m21, m22, dx, dy を書いて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn get_matrix_elements(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetMatrixElements";
    let matrix = match held_for_output(ctx, API, matrix, out)? {
        Ok(matrix) => matrix,
        Err(status) => return Ok(status.reply()),
    };
    let elements = matrix.elements().map(|element| element.bits().to_le_bytes());
    Ok(ctx.write_or_raise(out, elements.as_flattened())?.err().unwrap_or(Status::Ok.reply()))
}

/// `GdipMultiplyMatrix(行列, 掛ける行列, 順)`。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: どちらかが NULL なら InvalidParameter、同じ行列なら順によらず ObjectBusy、順が 0 でも 1 でもなければ InvalidParameter で、どれも行列を変えない。他は積にして Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32, u32)) -> Result<Reply, End>)]
fn multiply_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, by, order): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GdipMultiplyMatrix";
    let factor = match held(ctx, API, by)? {
        Ok(factor) => factor,
        Err(status) => return Ok(status.reply()),
    };
    if matrix == by {
        return Ok(Status::ObjectBusy.reply());
    }
    change(ctx, API, matrix, order, |matrix, order| matrix.multiplied(&factor, order))
}

/// `GdipTranslateMatrix(行列, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: 行列が NULL か順が 0 でも 1 でもなければ InvalidParameter で何も変えない。他は移動を掛けて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Real, Real, u32)) -> Result<Reply, End>)]
fn translate_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, x, y, order): (u32, Real, Real, u32)) -> Result<Reply, End> {
    const API: &str = "GdipTranslateMatrix";
    change(ctx, API, matrix, order, |matrix, order| matrix.translated(x, y, order))
}

/// `GdipScaleMatrix(行列, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: 行列が NULL か順が 0 でも 1 でもなければ InvalidParameter で何も変えない。他は拡大を掛けて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Real, Real, u32)) -> Result<Reply, End>)]
fn scale_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, x, y, order): (u32, Real, Real, u32)) -> Result<Reply, End> {
    const API: &str = "GdipScaleMatrix";
    change(ctx, API, matrix, order, |matrix, order| matrix.scaled(x, y, order))
}

/// `GdipShearMatrix(行列, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: 行列が NULL か順が 0 でも 1 でもなければ InvalidParameter で何も変えない。他はせん断を掛けて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Real, Real, u32)) -> Result<Reply, End>)]
fn shear_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, x, y, order): (u32, Real, Real, u32)) -> Result<Reply, End> {
    const API: &str = "GdipShearMatrix";
    change(ctx, API, matrix, order, |matrix, order| matrix.sheared(x, y, order))
}

/// `GdipRotateMatrix(行列, 度, 順)`。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: 行列が NULL か順が 0 でも 1 でもなければ InvalidParameter で何も変えない。他は回転を掛けて Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Real, u32)) -> Result<Reply, End>)]
fn rotate_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, degrees, order): (u32, Real, u32)) -> Result<Reply, End> {
    const API: &str = "GdipRotateMatrix";
    change(ctx, API, matrix, order, |matrix, order| matrix.rotated(degrees, order))
}

/// `GdipInvertMatrix(行列)`。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: 行列が NULL か逆が無ければ InvalidParameter で何も変えない。他は逆にして Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32,)) -> Result<Reply, End>)]
fn invert_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (handle,): (u32,)) -> Result<Reply, End> {
    const API: &str = "GdipInvertMatrix";
    let matrix = match held(ctx, API, handle)? {
        Ok(matrix) => matrix,
        Err(status) => return Ok(status.reply()),
    };
    let Some(inverse) = matrix.inverted() else { return Ok(Status::InvalidParameter.reply()) };
    ctx.dll_mut().matrices.insert(handle, inverse);
    Ok(Status::Ok.reply())
}

/// `GdipTransformMatrixPoints(行列, REAL の点, 数)`。
///
/// # 契約
/// - 拒む: [`move_points`] の拒むもの
/// - 後: [`move_points`] の答えで、点を変換する @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va, i32)) -> Result<Reply, End>)]
fn transform_matrix_points(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, points, count): (u32, Va, i32)) -> Result<Reply, End> {
    const API: &str = "GdipTransformMatrixPoints";
    move_points(ctx, API, (matrix, points, count), Matrix::point)
}

/// `GdipTransformMatrixPointsI(行列, INT の点, 数)`。
///
/// # 契約
/// - 拒む: [`move_whole_points`] の拒むもの
/// - 後: 数が負なら他の引数によらず OutOfMemory、他は [`move_whole_points`] の答えで、点を変換する。点が NULL でも確かめずに読む @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va, i32)) -> Result<Reply, End>)]
fn transform_matrix_points_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, points, count): (u32, Va, i32)) -> Result<Reply, End> {
    const API: &str = "GdipTransformMatrixPointsI";
    let Ok(count) = usize::try_from(count) else { return Ok(Status::OutOfMemory.reply()) };
    move_whole_points(ctx, API, (matrix, points, count), Matrix::point)
}

/// `GdipVectorTransformMatrixPoints(行列, REAL の点, 数)`。
///
/// # 契約
/// - 拒む: [`move_points`] の拒むもの
/// - 後: [`move_points`] の答えで、ベクトルを変換する @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va, i32)) -> Result<Reply, End>)]
fn vector_transform_matrix_points(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, points, count): (u32, Va, i32)) -> Result<Reply, End> {
    const API: &str = "GdipVectorTransformMatrixPoints";
    move_points(ctx, API, (matrix, points, count), Matrix::vector)
}

/// `GdipVectorTransformMatrixPointsI(行列, INT の点, 数)`。
///
/// # 契約
/// - 拒む: [`move_whole_points`] の拒むもの
/// - 後: 行列か点が NULL か数が負なら InvalidParameter、他は [`move_whole_points`] の答えで、ベクトルを変換する @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va, i32)) -> Result<Reply, End>)]
fn vector_transform_matrix_points_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, points, count): (u32, Va, i32)) -> Result<Reply, End> {
    const API: &str = "GdipVectorTransformMatrixPointsI";
    let count = match usize::try_from(count) {
        Ok(count) if matrix != 0 && points.get() != 0 => count,
        _ => return Ok(Status::InvalidParameter.reply()),
    };
    move_whole_points(ctx, API, (matrix, points, count), Matrix::vector)
}

/// `GdipIsMatrixInvertible(行列, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: [`answer`] の答えで、逆があるか ([`Matrix::inverted`]) @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn is_matrix_invertible(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "GdipIsMatrixInvertible";
    answer(ctx, API, matrix, out, |matrix| matrix.inverted().is_some())
}

/// `GdipIsMatrixIdentity(行列, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: [`answer`] の答えで、恒等とされるか ([`Matrix::is_identity`]) @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn is_matrix_identity(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "GdipIsMatrixIdentity";
    answer(ctx, API, matrix, out, Matrix::is_identity)
}

/// `GdipIsMatrixEqual(行列, 比べる行列, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: [`held`] の拒むもの
/// - 後: どちらかの行列が NULL なら InvalidParameter、他は [`answer`] の答えで、同じポインタか [`Matrix::equals`] なら真 @test(sake::guests gdipmat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32, Va)) -> Result<Reply, End>)]
fn is_matrix_equal(ctx: &mut Ctx<'_, '_, Gdiplus>, (matrix, other, out): (u32, u32, Va)) -> Result<Reply, End> {
    const API: &str = "GdipIsMatrixEqual";
    let against = match held(ctx, API, other)? {
        Ok(against) => against,
        Err(status) => return Ok(status.reply()),
    };
    answer(ctx, API, matrix, out, |elements| matrix == other || elements.equals(&against))
}
