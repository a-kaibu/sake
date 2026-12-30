//! d2d1.dll の、オブジェクトを作らない関数の表。処理は `sake_d2d1_core::math` にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d2d1_core::math::{convert_color_space, invert_matrix, is_matrix_invertible, make_rotate_matrix, make_skew_matrix, sin_cos, tan, vec3_length};

use super::D2d1;

/// オブジェクトを作らない関数。
pub static APIS: [Api; 8] = [
    api!(D2d1, "D2D1ConvertColorSpace", narrow pure(guest) convert_color_space),
    api!(D2d1, "D2D1InvertMatrix", narrow pure(guest) invert_matrix),
    api!(D2d1, "D2D1IsMatrixInvertible", narrow pure(guest) is_matrix_invertible),
    api!(D2d1, "D2D1MakeRotateMatrix", narrow pure(guest) make_rotate_matrix),
    api!(D2d1, "D2D1MakeSkewMatrix", narrow pure(guest) make_skew_matrix),
    api!(D2d1, "D2D1SinCos", narrow pure(guest) sin_cos),
    api!(D2d1, "D2D1Tan", narrow pure(guest) tan),
    api!(D2d1, "D2D1Vec3Length", narrow pure(guest) vec3_length),
];

/// 呼んだプログラムのメモリ。
#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Guest)]
fn guest<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Guest<'a> {
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    Guest::new(env, process)
}
