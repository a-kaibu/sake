//! d2d1.dll の、オブジェクトを作らない関数の入口。
//!
//! どれも最後のエラーを変えない (guest/d2dmath.golden の error の行)。触れられない番地は、呼んだ位置の access violation を
//! 上げる (guest/d2dnull.golden)。

use super::D2d1;
use super::color::{Route, converted};
use super::matrix::{Matrix, inverse, invertible, length, rotation, skew};
use sake_cpu::f80::Function;

use crate::end::End;
use crate::guest::{Va, le_bytes};
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::args::EnumNumber;
use crate::win::ctx::Ctx;
use crate::win::real::Real;

/// オブジェクトを作らない関数。
pub static APIS: [Api; 8] = [
    api!(D2d1, "D2D1ConvertColorSpace", typed convert_color_space),
    api!(D2d1, "D2D1InvertMatrix", typed invert_matrix),
    api!(D2d1, "D2D1IsMatrixInvertible", typed is_matrix_invertible),
    api!(D2d1, "D2D1MakeRotateMatrix", typed make_rotate_matrix),
    api!(D2d1, "D2D1MakeSkewMatrix", typed make_skew_matrix),
    api!(D2d1, "D2D1SinCos", typed sin_cos),
    api!(D2d1, "D2D1Tan", typed tan),
    api!(D2d1, "D2D1Vec3Length", typed vec3_length),
];

/// float を返さない関数の戻り値の無い (void) 戻り。
const VOID: Reply = Reply::Return(0);

/// 行列の m22 と色の不透明度の位置 (どちらも四つ目の float)。他の欄より先に読む関数がある (guest/d2dnull.golden)。
const LAST_FACTOR: u32 = 12;

/// 番地 `addr` へ値の並び `values` を書く。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ `Ok(())`、触れられなければ access violation の答え @test(sake::guests d2dmath::the_default_host_matches_windows) @test(sake::guests d2dnull::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Va, [Real; _]) -> Result<Result<(), Reply>, End>)]
fn write<const N: usize>(ctx: &mut Ctx<'_, '_, D2d1>, addr: Va, values: [Real; N]) -> Result<Result<(), Reply>, End> {
    ctx.write_or_raise(addr, &le_bytes(&values.map(Real::bits)))
}

/// 番地 `addr` の行列。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 読めれば行列、触れられなければ access violation の答え @test(sake::guests d2dmath::the_default_host_matches_windows) @test(sake::guests d2dnull::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Va) -> Result<Result<[Real; 6], Reply>, End>)]
fn read_matrix(ctx: &mut Ctx<'_, '_, D2d1>, addr: Va) -> Result<Result<Matrix, Reply>, End> {
    Ok(ctx.read_or_raise::<[u32; 6]>(addr)?.map(|words| words.map(Real::from_bits)))
}

/// `void D2D1SinCos(FLOAT angle, FLOAT *s, FLOAT *c)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 二つの番地を読んで確かめてから (guest/d2dnull.golden の sin・cos は読みの access violation で、何も書かない)、正弦、余弦の順に書く @test(sake::guests d2dmath::the_default_host_matches_windows) @test(sake::guests d2dnull::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (Real, Va, Va)) -> Result<Reply, End>)]
fn sin_cos(ctx: &mut Ctx<'_, '_, D2d1>, (angle, sine, cosine): (Real, Va, Va)) -> Result<Reply, End> {
    for result in [sine, cosine] {
        if let Err(raised) = ctx.read_or_raise::<u32>(result)? {
            return Ok(raised);
        }
    }
    let (sin, cos) = angle.trig(Function::SinCos);
    if let Err(raised) = write(ctx, sine, [sin])? {
        return Ok(raised);
    }
    if let Err(raised) = write(ctx, cosine, [cos])? {
        return Ok(raised);
    }
    Ok(VOID)
}

/// `FLOAT D2D1Tan(FLOAT angle)`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 正接を ST(0) で返す @test(sake::guests d2dmath::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 値は生のビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (Real,)) -> Result<Reply, End>)]
fn tan(_: &mut Ctx<'_, '_, D2d1>, (angle,): (Real,)) -> Result<Reply, End> {
    Ok(Reply::ReturnSingle(angle.trig(Function::Tan).0.bits()))
}

/// `FLOAT D2D1Vec3Length(FLOAT x, FLOAT y, FLOAT z)`。
///
/// # 契約
/// - 拒む: なし
/// - 後: [`length`] を ST(0) で返す @test(sake::guests d2dmath::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 値は生のビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (Real, Real, Real)) -> Result<Reply, End>)]
fn vec3_length(_: &mut Ctx<'_, '_, D2d1>, (x, y, z): (Real, Real, Real)) -> Result<Reply, End> {
    Ok(Reply::ReturnSingle(length(x, y, z).bits()))
}

/// `void D2D1MakeRotateMatrix(FLOAT angle, D2D1_POINT_2F center, D2D1_MATRIX_3X2_F *matrix)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`rotation`] を書く。触れられなければ access violation @test(sake::guests d2dmath::the_default_host_matches_windows) @test(sake::guests d2dnull::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (Real, Real, Real, Va)) -> Result<Reply, End>)]
fn make_rotate_matrix(ctx: &mut Ctx<'_, '_, D2d1>, (angle, x, y, matrix): (Real, Real, Real, Va)) -> Result<Reply, End> {
    Ok(write(ctx, matrix, rotation(angle, x, y))?.err().unwrap_or(VOID))
}

/// `void D2D1MakeSkewMatrix(FLOAT angleX, FLOAT angleY, D2D1_POINT_2F center, D2D1_MATRIX_3X2_F *matrix)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`skew`] を書く。触れられなければ access violation @test(sake::guests d2dmath::the_default_host_matches_windows) @test(sake::guests d2dnull::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (Real, Real, Real, Real, Va)) -> Result<Reply, End>)]
fn make_skew_matrix(ctx: &mut Ctx<'_, '_, D2d1>, (angle_x, angle_y, x, y, matrix): (Real, Real, Real, Real, Va)) -> Result<Reply, End> {
    Ok(write(ctx, matrix, skew(angle_x, angle_y, x, y))?.err().unwrap_or(VOID))
}

/// `BOOL D2D1IsMatrixInvertible(const D2D1_MATRIX_3X2_F *matrix)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`invertible`] なら TRUE、でなければ FALSE。触れられなければ、先に読む m22 の access violation @test(sake::guests d2dmath::the_default_host_matches_windows) @test(sake::guests d2dnull::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (Va,)) -> Result<Reply, End>)]
fn is_matrix_invertible(ctx: &mut Ctx<'_, '_, D2d1>, (at,): (Va,)) -> Result<Reply, End> {
    if let Err(raised) = ctx.read_or_raise::<u32>(at.wrapping_add(LAST_FACTOR))? {
        return Ok(raised);
    }
    let matrix = match read_matrix(ctx, at)? {
        Ok(matrix) => matrix,
        Err(raised) => return Ok(raised),
    };
    Ok(Reply::Return(if invertible(matrix) { TRUE } else { FALSE }))
}

/// `BOOL D2D1InvertMatrix(D2D1_MATRIX_3X2_F *matrix)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 逆行列があれば置き換えて TRUE、無ければ何も書かずに FALSE。触れられなければ access violation @test(sake::guests d2dmath::the_default_host_matches_windows) @test(sake::guests d2dnull::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (Va,)) -> Result<Reply, End>)]
fn invert_matrix(ctx: &mut Ctx<'_, '_, D2d1>, (at,): (Va,)) -> Result<Reply, End> {
    let matrix = match read_matrix(ctx, at)? {
        Ok(matrix) => matrix,
        Err(raised) => return Ok(raised),
    };
    match inverse(matrix) {
        Some(inverse) => Ok(write(ctx, at, inverse)?.err().unwrap_or(Reply::Return(TRUE))),
        None => Ok(Reply::Return(FALSE)),
    }
}

/// `D2D1_COLOR_F D2D1ConvertColorSpace(D2D1_COLOR_SPACE source, D2D1_COLOR_SPACE destination, const D2D1_COLOR_F *color)`。
/// 構造体の結果は、隠れた先頭の引数の番地へ書き、その番地を返す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`converted`] ([`Route::between`] が無ければ `color` を読まずに全て 0) を `result` へ書いて `result` を返す。触れられなければ access violation (変換するときは不透明度を先に読む) @test(sake::guests d2dmath::the_default_host_matches_windows) @test(sake::guests d2dnull::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と番号はどの値でも (読み書きして比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (Va, EnumNumber, EnumNumber, Va)) -> Result<Reply, End>)]
fn convert_color_space(ctx: &mut Ctx<'_, '_, D2d1>, (result, from, to, color): (Va, EnumNumber, EnumNumber, Va)) -> Result<Reply, End> {
    let Some(route) = Route::between(from.0, to.0) else {
        return Ok(write(ctx, result, [Real::ZERO; 4])?.err().unwrap_or(Reply::Return(result.get())));
    };
    match route {
        Route::Same => {}
        Route::Decode | Route::Encode => {
            if let Err(raised) = ctx.read_or_raise::<u32>(color.wrapping_add(LAST_FACTOR))? {
                return Ok(raised);
            }
        }
    }
    let color = match ctx.read_or_raise::<[u32; 4]>(color)? {
        Ok(words) => words.map(Real::from_bits),
        Err(raised) => return Ok(raised),
    };
    Ok(write(ctx, result, converted(route, color))?.err().unwrap_or(Reply::Return(result.get())))
}
