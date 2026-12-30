//! オブジェクトを作らない d2d1.dll の関数 (行列、三角関数、ベクトルの長さ、色空間)。
//!
//! どれも最後のエラーを変えない (guest/d2dmath.golden の error の行)。触れられない番地は、呼んだ位置の access violation を
//! 上げる (guest/d2dnull.golden)。

use sake_vector::color::{Route, Spaces, converted};
use sake_vector::matrix::{Matrix, inverse, invertible, length, radian_sine_cosine, radian_tangent, rotation, skew};
use sake_vector::real::Real;
use sake_winapi::args::EnumNumber;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::drawing::words;

#[cfg(test)]
mod tests;

/// float を返さない関数の戻り値の無い (void) 戻り。
const VOID: Answer = Answer::new(0);

/// 行列の m22 と色の不透明度の位置 (どちらも四つ目の float)。他の欄より先に読む関数がある (guest/d2dnull.golden)。
const LAST_FACTOR: u32 = 12;

/// 番地 `at` へ値の並び `values` を書く。NULL も他の番地と同じに書こうとする。
fn write<const N: usize>(guest: &mut Guest<'_>, at: Va, values: [Real; N]) -> Result<(), Halt> {
    let bytes: Vec<u8> = values.iter().flat_map(|value| value.bits().to_le_bytes()).collect();
    guest.write(at, &bytes)
}

/// 番地 `at` の行列。
fn matrix(guest: &mut Guest<'_>, at: Va) -> Result<Matrix, Halt> {
    Ok(words::<6>(guest, at)?.map(Real::from_bits))
}

/// 番地 `at` の四つ目の float を読んで確かめる。
fn probe_last(guest: &mut Guest<'_>, at: Va) -> Result<(), Halt> {
    guest.read::<4>(Va::new(at.get().wrapping_add(LAST_FACTOR))).map(|_| ())
}

/// `void D2D1SinCos(FLOAT angle, FLOAT *s, FLOAT *c)`。
///
/// # 契約
/// - 拒む: 読めない番地
/// - 後: 二つの番地を読んで確かめてから (guest/d2dnull.golden の sin・cos は読みの access violation で、何も書かない)、正弦、余弦の順に書く @test(sake_d2d1_core::math::tests::sine_and_cosine_are_written_in_order) @test(sake::guests d2dmath::the_default_host_matches_windows)
pub fn sin_cos(mut guest: Guest<'_>, (angle, sine, cosine): (Real, Va, Va)) -> Result<Answer, Halt> {
    for result in [sine, cosine] {
        guest.read::<4>(result)?;
    }
    let (sin, cos) = radian_sine_cosine(angle);
    write(&mut guest, sine, [sin])?;
    write(&mut guest, cosine, [cos])?;
    Ok(VOID)
}

/// `FLOAT D2D1Tan(FLOAT angle)`。
///
/// # 契約
/// - 後: 正接を ST(0) で返す @test(sake::guests d2dmath::the_default_host_matches_windows)
pub fn tan(_: Guest<'_>, (angle,): (Real,)) -> Result<Answer, Halt> {
    Ok(Answer::single(radian_tangent(angle).bits()))
}

/// `FLOAT D2D1Vec3Length(FLOAT x, FLOAT y, FLOAT z)`。
///
/// # 契約
/// - 後: [`length`] を ST(0) で返す @test(sake::guests d2dmath::the_default_host_matches_windows)
pub fn vec3_length(_: Guest<'_>, (x, y, z): (Real, Real, Real)) -> Result<Answer, Halt> {
    Ok(Answer::single(length(x, y, z).bits()))
}

/// `void D2D1MakeRotateMatrix(FLOAT angle, D2D1_POINT_2F center, D2D1_MATRIX_3X2_F *matrix)`。
///
/// # 契約
/// - 拒む: 書けない番地
/// - 後: [`rotation`] を書く @test(sake::guests d2dmath::the_default_host_matches_windows) @test(sake::guests d2dnull::the_default_host_matches_windows)
pub fn make_rotate_matrix(mut guest: Guest<'_>, (angle, x, y, out): (Real, Real, Real, Va)) -> Result<Answer, Halt> {
    write(&mut guest, out, rotation(angle, x, y))?;
    Ok(VOID)
}

/// `void D2D1MakeSkewMatrix(FLOAT angleX, FLOAT angleY, D2D1_POINT_2F center, D2D1_MATRIX_3X2_F *matrix)`。
///
/// # 契約
/// - 拒む: 書けない番地
/// - 後: [`skew`] を書く @test(sake::guests d2dmath::the_default_host_matches_windows) @test(sake::guests d2dnull::the_default_host_matches_windows)
pub fn make_skew_matrix(mut guest: Guest<'_>, (angle_x, angle_y, x, y, out): (Real, Real, Real, Real, Va)) -> Result<Answer, Halt> {
    write(&mut guest, out, skew(angle_x, angle_y, x, y))?;
    Ok(VOID)
}

/// `BOOL D2D1IsMatrixInvertible(const D2D1_MATRIX_3X2_F *matrix)`。
///
/// # 契約
/// - 拒む: 読めない番地 (先に読むのは m22)
/// - 後: [`invertible`] なら TRUE、でなければ FALSE @test(sake_d2d1_core::math::tests::inverting_round_trips) @test(sake::guests d2dnull::the_default_host_matches_windows)
pub fn is_matrix_invertible(mut guest: Guest<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    probe_last(&mut guest, at)?;
    let matrix = matrix(&mut guest, at)?;
    Ok(Answer::new(u32::from(invertible(matrix))))
}

/// `BOOL D2D1InvertMatrix(D2D1_MATRIX_3X2_F *matrix)`。
///
/// # 契約
/// - 拒む: 読めないか書けない番地
/// - 後: 逆行列があれば置き換えて TRUE、無ければ何も書かずに FALSE @test(sake_d2d1_core::math::tests::inverting_round_trips) @test(sake::guests d2dmath::the_default_host_matches_windows)
pub fn invert_matrix(mut guest: Guest<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    let matrix = matrix(&mut guest, at)?;
    match inverse(matrix) {
        Some(inverse) => {
            write(&mut guest, at, inverse)?;
            Ok(Answer::new(1))
        }
        None => Ok(Answer::new(0)),
    }
}

/// `D2D1_COLOR_F D2D1ConvertColorSpace(D2D1_COLOR_SPACE source, D2D1_COLOR_SPACE destination, const D2D1_COLOR_F *color)`。
/// 構造体の結果は、隠れた先頭の引数の番地へ書き、その番地を返す。
///
/// # 契約
/// - 拒む: 読めないか書けない番地
/// - 後: [`converted`] ([`Route::between`] が無ければ `color` を読まずに全て 0) を `result` へ書いて `result` を返す。変換するときは不透明度を先に読む @test(sake_d2d1_core::math::tests::unknown_spaces_give_black_without_reading) @test(sake::guests d2dmath::the_default_host_matches_windows)
pub fn convert_color_space(mut guest: Guest<'_>, (result, from, to, color): (Va, EnumNumber, EnumNumber, Va)) -> Result<Answer, Halt> {
    let Some(route) = Route::between(Spaces { from: from.0, to: to.0 }) else {
        write(&mut guest, result, [Real::ZERO; 4])?;
        return Ok(Answer::new(result.get()));
    };
    match route {
        Route::Same => {}
        Route::Decode | Route::Encode => probe_last(&mut guest, color)?,
    }
    let color = words::<4>(&mut guest, color)?.map(Real::from_bits);
    write(&mut guest, result, converted(route, color))?;
    Ok(Answer::new(result.get()))
}
