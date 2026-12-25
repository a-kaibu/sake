//! 行列を作る関数の処理。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::SingleBits;
use crate::d3dx9::cases::D3dx9Case;
use sake::win::ctx::Ctx;
use crate::d3dx9::{D3dx9, needs};

pub use sake_float::{Angle, Floats, Raised};
pub use sake::win::float::thread;
use sake_d3dx9_core::matrix::{self, Inverse};
use sake_d3dx9_core::projection::{self, Depth, Hand, Span};
use sake_d3dx9_core::rotation::{self, Planar, Turn};
use super::super::target::Target;
use super::{answer, compute, guest, store};

/// 二次元の変換の後半の引数。
///
/// # 契約
/// - 後: 同じ値の、回転の中心・角・平行移動 @test(sake::guests dxmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: ビットはどの値でも (載せるだけ)
pub(super) fn turn(floats: Floats, center: Option<[u32; 2]>, angle: u32, shift: Option<[u32; 2]>) -> Turn {
    Turn { center: center.map(|words| floats.singles(words)), angle: floats.single(angle), shift: shift.map(|words| floats.singles(words)) }
}

/// D3DXMatrixAffineTransformation2D。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 倍率 (x と y に同じ)・回転の中心・角・平行移動を順に合わせた行列を書き、その番地。NULL の部分は無いものとする。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, Va, SingleBits, Va)) -> Result<Reply, End>)]
pub(super) fn matrix_affine2d(ctx: &mut Ctx<'_, '_, D3dx9>, (out, scale, center, angle, shift): (Va, SingleBits, Va, SingleBits, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixAffineTransformation2D", out);
    let (center, shift) = (guest!(out.read_alone_or_none(ctx, center)), guest!(out.read_alone_or_none(ctx, shift)));
    compute(ctx, out, |floats| {
        let start = matrix::scaling(floats, floats.single(scale.0), floats.single(scale.0), floats.one());
        matrix::flat(rotation::turned(floats, start, &turn(floats, center, angle.0, shift), Planar::Affine))
    })
}

/// D3DXMatrixDeterminant。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力に触れられなければ access violation
/// - 後: 行列式を x87 の ST(0) に積む。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va,)) -> Result<Reply, End>)]
pub(super) fn matrix_determinant(ctx: &mut Ctx<'_, '_, D3dx9>, (matrix,): (Va,)) -> Result<Reply, End> {
    let matrix = guest!(ctx.read_or_raise(matrix));
    let floats = needs::floats(ctx, "D3DXMatrixDeterminant")?;
    let determinant = matrix::determinant(matrix::read(floats, matrix));
    thread::settle(ctx, Raised::of(&[determinant]))?;
    needs::push_single(ctx, determinant.bits())?;
    Ok(Reply::Return(0))
}

/// D3DXMatrixInverse。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 逆行列を答えの場所へ、行列式を (出力先が NULL でなければ) 書き、答えの番地。行列式が 0 か NaN なら何も書かず 0。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn matrix_inverse(ctx: &mut Ctx<'_, '_, D3dx9>, (out, determinant, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixInverse", out);
    let matrix = guest!(out.read(ctx, matrix));
    let floats = needs::floats(ctx, "D3DXMatrixInverse")?;
    let Inverse { matrix: inverse, determinant: value } = matrix::inverse(matrix::read(floats, matrix));
    let Some(inverse) = inverse else {
        thread::settle(ctx, Raised::of(&[value]))?;
        return Ok(Reply::Return(0));
    };
    if determinant.get() != 0 && out.covers::<1>(determinant) {
        return Err(unsupported(out.api(), D3dx9Case::OverlappedOut));
    }
    if determinant.get() != 0 && let Err(reply) = store(ctx, determinant, [value])? {
        return Ok(reply);
    }
    answer(ctx, out, matrix::flat(inverse))
}

/// 視点の行列の二つの関数の処理。実機は視点の位置だけを、答えの行を書いた後で読み直す。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外と、視点の位置か始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) なら `End`。入力か答えに触れられなければ access violation
/// - 後: 向き `hand` の視点の行列を答えの場所へ書き、その番地 @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, Hand, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn look_at(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, hand: Hand, (out, eye, at, up): (Va, Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new(api, out);
    let eye = guest!(out.read_alone(ctx, eye));
    let at = guest!(out.read(ctx, at));
    let up = guest!(out.read(ctx, up));
    compute(ctx, out, |floats| matrix::flat(projection::look_at(floats, hand, floats.singles(eye), floats.singles(at), floats.singles(up))))
}

/// D3DXMatrixLookAtLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 左手系の視点の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn look_at_left(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, Va, Va, Va)) -> Result<Reply, End> {
    look_at(ctx, "D3DXMatrixLookAtLH", Hand::Left, args)
}

/// D3DXMatrixLookAtRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 右手系の視点の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn look_at_right(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, Va, Va, Va)) -> Result<Reply, End> {
    look_at(ctx, "D3DXMatrixLookAtRH", Hand::Right, args)
}

/// D3DXMatrixMultiply。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 二つの行列の積を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn matrix_multiply(ctx: &mut Ctx<'_, '_, D3dx9>, (out, first, second): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixMultiply", out);
    let first = guest!(out.read(ctx, first));
    let second = guest!(out.read(ctx, second));
    compute(ctx, out, |floats| matrix::flat(matrix::multiply(&matrix::read(floats, first), &matrix::read(floats, second))))
}

/// D3DXMatrixMultiplyTranspose。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 二つの行列の積を転置した行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn matrix_multiply_transpose(ctx: &mut Ctx<'_, '_, D3dx9>, (out, first, second): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixMultiplyTranspose", out);
    let first = guest!(out.read(ctx, first));
    let second = guest!(out.read(ctx, second));
    compute(ctx, out, |floats| matrix::flat(matrix::transpose(matrix::multiply(&matrix::read(floats, first), &matrix::read(floats, second)))))
}

/// D3DXMatrixOrthoLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める左手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn parallel_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, width, height, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixOrthoLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::parallel_sized(floats, Hand::Left, [floats.single(width.0), floats.single(height.0)], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixOrthoOffCenterLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める左手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn parallel_off_center_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, left, right, bottom, top, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixOrthoOffCenterLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::parallel_sides(floats, Hand::Left, [Span { low: floats.single(left.0), high: floats.single(right.0) }, Span { low: floats.single(bottom.0), high: floats.single(top.0) }], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixOrthoOffCenterRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める右手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn parallel_off_center_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, left, right, bottom, top, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixOrthoOffCenterRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::parallel_sides(floats, Hand::Right, [Span { low: floats.single(left.0), high: floats.single(right.0) }, Span { low: floats.single(bottom.0), high: floats.single(top.0) }], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixOrthoRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める右手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn parallel_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, width, height, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixOrthoRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::parallel_sized(floats, Hand::Right, [floats.single(width.0), floats.single(height.0)], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveFovLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 縦の視野の角と比で決める左手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn perspective_fov_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, fov, aspect, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveFovLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_fov(floats, Hand::Left, floats.single(fov.0), floats.single(aspect.0), Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveFovRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 縦の視野の角と比で決める右手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn perspective_fov_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, fov, aspect, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveFovRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_fov(floats, Hand::Right, floats.single(fov.0), floats.single(aspect.0), Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める左手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn perspective_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, width, height, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_sized(floats, Hand::Left, [floats.single(width.0), floats.single(height.0)], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveOffCenterLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める左手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn perspective_off_center_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, left, right, bottom, top, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveOffCenterLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_sides(floats, Hand::Left, [Span { low: floats.single(left.0), high: floats.single(right.0) }, Span { low: floats.single(bottom.0), high: floats.single(top.0) }], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveOffCenterRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める右手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn perspective_off_center_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, left, right, bottom, top, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveOffCenterRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_sides(floats, Hand::Right, [Span { low: floats.single(left.0), high: floats.single(right.0) }, Span { low: floats.single(bottom.0), high: floats.single(top.0) }], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める右手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn perspective_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, width, height, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_sized(floats, Hand::Right, [floats.single(width.0), floats.single(height.0)], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixRotationAxis。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 軸の回りの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, SingleBits)) -> Result<Reply, End>)]
pub(super) fn matrix_rotation_axis(ctx: &mut Ctx<'_, '_, D3dx9>, (out, axis, angle): (Va, Va, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixRotationAxis", out);
    let axis = guest!(out.read(ctx, axis));
    compute(ctx, out, |floats| matrix::flat(rotation::rotation_axis(floats, floats.singles(axis), floats.single(angle.0))))
}

/// D3DXMatrixRotationQuaternion。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 四元数の回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn matrix_rotation_quaternion(ctx: &mut Ctx<'_, '_, D3dx9>, (out, quaternion): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixRotationQuaternion", out);
    let quaternion = guest!(out.read(ctx, quaternion));
    compute(ctx, out, |floats| matrix::flat(rotation::rotation_quaternion(floats, floats.singles(quaternion))))
}

/// D3DXMatrixRotationX。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: x 軸の回りの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits)) -> Result<Reply, End>)]
pub(super) fn matrix_rotation_x(ctx: &mut Ctx<'_, '_, D3dx9>, (out, angle): (Va, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixRotationX", out);
    compute(ctx, out, |floats| matrix::flat(rotation::rotation_x(floats, floats.single(angle.0))))
}

/// D3DXMatrixRotationY。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: y 軸の回りの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits)) -> Result<Reply, End>)]
pub(super) fn matrix_rotation_y(ctx: &mut Ctx<'_, '_, D3dx9>, (out, angle): (Va, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixRotationY", out);
    compute(ctx, out, |floats| matrix::flat(rotation::rotation_y(floats, floats.single(angle.0))))
}

/// D3DXMatrixRotationYawPitchRoll。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 偏揺れ・縦揺れ・横揺れの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn matrix_yaw_pitch_roll(ctx: &mut Ctx<'_, '_, D3dx9>, (out, yaw, pitch, roll): (Va, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixRotationYawPitchRoll", out);
    compute(ctx, out, |floats| matrix::flat(rotation::rotation_quaternion(floats, rotation::quaternion_yaw_pitch_roll(floats.single(yaw.0).copied(), floats.single(pitch.0).copied(), floats.single(roll.0).copied()))))
}

/// D3DXMatrixRotationZ。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: z 軸の回りの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits)) -> Result<Reply, End>)]
pub(super) fn matrix_rotation_z(ctx: &mut Ctx<'_, '_, D3dx9>, (out, angle): (Va, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixRotationZ", out);
    compute(ctx, out, |floats| matrix::flat(rotation::rotation_z(floats, floats.single(angle.0), Angle::First)))
}

/// D3DXMatrixScaling。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 拡大の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn matrix_scaling(ctx: &mut Ctx<'_, '_, D3dx9>, (out, x, y, z): (Va, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixScaling", out);
    compute(ctx, out, |floats| matrix::flat(matrix::scaling(floats, floats.single(x.0), floats.single(y.0), floats.single(z.0))))
}

/// D3DXMatrixTransformation2D。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 拡大の中心・向き・倍率、回転の中心・角、平行移動を順に合わせた行列を書き、その番地。NULL の部分は無いものとする。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, SingleBits, Va, Va, SingleBits, Va)) -> Result<Reply, End>)]
pub(super) fn matrix_transformation2d(ctx: &mut Ctx<'_, '_, D3dx9>, (out, stretch_center, stretch_angle, scale, center, angle, shift): (Va, Va, SingleBits, Va, Va, SingleBits, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixTransformation2D", out);
    let (stretch_center, scale) = (guest!(out.read_alone_or_none(ctx, stretch_center)), guest!(out.read_alone_or_none(ctx, scale)));
    let (center, shift) = (guest!(out.read_alone_or_none(ctx, center)), guest!(out.read_alone_or_none(ctx, shift)));
    compute(ctx, out, |floats| {
        let start = match scale {
            Some(scale) => rotation::stretched(floats, &rotation::Stretch {
                center: stretch_center.map(|words| floats.singles(words)),
                angle: floats.single(stretch_angle.0),
                scale: floats.singles(scale),
            }),
            None => matrix::identity(floats),
        };
        matrix::flat(rotation::turned(floats, start, &turn(floats, center, angle.0, shift), Planar::Full))
    })
}

/// D3DXMatrixTranslation。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 平行移動の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn matrix_translation(ctx: &mut Ctx<'_, '_, D3dx9>, (out, x, y, z): (Va, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixTranslation", out);
    compute(ctx, out, |floats| matrix::flat(matrix::translation(floats, floats.single(x.0), floats.single(y.0), floats.single(z.0))))
}

/// D3DXMatrixTranspose。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 転置した行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn matrix_transpose(ctx: &mut Ctx<'_, '_, D3dx9>, (out, from): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixTranspose", out);
    let words = guest!(out.read(ctx, from));
    compute(ctx, out, |floats| {
        let matrix = matrix::read(floats, words);
        matrix::flat(if from == out.at() { matrix::transpose_in_place(matrix) } else { matrix::copied(matrix::transpose(matrix)) })
    })
}
