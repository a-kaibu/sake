//! glu32 の行列・投影・文字列の関数。行列は今の文脈の呼び出しと同じ道で掛けるので、状態は opengl32 のもの。

use core::marker::PhantomData;

use sake_cpu::f80::{F80, Function, Rounding, Trig};
use sake_mem::guest::Va;
use sake_winapi::args::GlEnum;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Camera, GluString, Lens, Port, Region, Turn, View as Projection};
use crate::command::Command;
use crate::component::Component;
use crate::matrix::{Matrix, Planes};
use crate::view::View;

#[cfg(test)]
mod tests;

const DONE: Answer = Answer::new(0);

/// gluOrtho2D。手前 -1、奥 1 の glOrtho。
///
/// # 契約
/// - 後: いつも 0 @test(ortho_multiplies_the_current_matrix) @test(sake::guests glumatrix::the_default_host_matches_windows)
pub fn ortho(mut view: View<'_>, planes: Planes) -> Result<Answer, Halt> {
    view.set(Command::Ortho(planes));
    Ok(DONE)
}

/// x87 の FSIN・FCOS を倍精度に丸めた値 (Windows の glu32 の 32 ビットの三角関数)。範囲 (2^63 未満) の外の角は、命令が値を
/// 変えないので引数のまま。
///
/// # 契約
/// - 後: 66 ビットの π で簡約した値 @test(angles_use_the_x87_pi)
#[flux_rs::spec(fn(f64, Function) -> f64)]
fn x87(angle: f64, function: Function) -> f64 {
    match F80::from_f64_bits(angle.to_bits()).value.trig(function, Rounding::Nearest) {
        Trig::Values(answer, _) => f64::from_bits(answer.value.to_f64_bits(Rounding::Nearest).0),
        Trig::OutOfRange => angle,
    }
}

/// gluPerspective。[`Lens::matrix`] を掛ける。行列が無ければ何もしない。
///
/// # 契約
/// - 後: いつも 0 @test(a_flat_lens_multiplies_nothing) @test(sake::guests glumatrix::the_default_host_matches_windows)
pub fn perspective(mut view: View<'_>, lens: Lens) -> Result<Answer, Halt> {
    let turn = Turn { sine: x87(lens.radians(), Function::Sin), cosine: x87(lens.radians(), Function::Cos) };
    if let Some(parts) = lens.matrix(turn) {
        view.set(Command::MultMatrix(Matrix::columns(parts)));
    }
    Ok(DONE)
}

/// gluLookAt。向きの行列を掛けてから、目の位置の逆へ動かす。
///
/// # 契約
/// - 後: いつも 0 @test(looking_from_the_eye_moves_it_to_the_origin) @test(sake::guests glumatrix::the_default_host_matches_windows)
pub fn look_at(mut view: View<'_>, camera: Camera) -> Result<Answer, Halt> {
    view.set(Command::MultMatrix(Matrix::columns(camera.turn())));
    let [x, y, z] = camera.eye.map(|at| (-at).number());
    view.set(Command::MultMatrix(Matrix::translation(x, y, z)));
    Ok(DONE)
}

/// 番地 `at` の窓 (左下と大きさ)。
fn port(view: &mut View<'_>, at: Va) -> Result<Port, Halt> {
    let bytes = view.guest.read::<16>(at)?;
    let mut words = [0; 4];
    for (word, bytes) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = i32::from_le_bytes(*bytes);
    }
    let [x, y, width, height] = words;
    Ok(Port { x, y, width, height })
}

/// 番地 `at` の列ごとの行列。
fn columns(view: &mut View<'_>, at: Va) -> Result<[f64; 16], Halt> {
    let bytes = view.guest.read::<128>(at)?;
    let mut parts = [0.0; 16];
    for (part, bytes) in parts.iter_mut().zip(bytes.as_chunks::<8>().0) {
        *part = f64::from_le_bytes(*bytes);
    }
    Ok(parts)
}

/// gluPickMatrix。範囲に大きさがあれば、番地 `viewport` の窓に合わせて移動してから伸ばす。
///
/// # Errors
///
/// 読めない窓。
///
/// # 契約
/// - 後: いつも 0 @test(picking_an_empty_region_reads_nothing) @test(sake::guests glumatrix::the_default_host_matches_windows)
pub fn pick_matrix(mut view: View<'_>, region: Region, viewport: Va) -> Result<Answer, Halt> {
    if !region.has_area() {
        return Ok(DONE);
    }
    let ([x, y, z], grow) = region.steps(port(&mut view, viewport)?);
    view.set(Command::MultMatrix(Matrix::translation(x, y, z)));
    view.set(Command::Scale(grow));
    Ok(DONE)
}

/// gluProject と gluUnProject の、移す点と、行列と窓と答えの番地。
#[derive(Clone, Copy, Debug)]
pub struct Mapping {
    /// 移す点。
    pub point: [f64; 3],
    /// モデルの行列。
    pub model: Va,
    /// 投影の行列。
    pub projection: Va,
    /// 窓。
    pub viewport: Va,
    /// 答えの三つの座標の番地。
    pub out: [Va; 3],
}

/// 行列と窓を読んで `map` した点を書く。書けば 1、点が無ければ何も書かず 0。
///
/// # Errors
///
/// 読めない行列と窓、書けない答え。
///
/// # 契約
/// - 後: 答えは 0 か 1 @test(a_mapped_point_comes_back) @test(sake::guests glumatrix::the_default_host_matches_windows)
pub fn map_point(mut view: View<'_>, mapping: Mapping, map: fn(&Projection, [f64; 3]) -> Option<[f64; 3]>) -> Result<Answer, Halt> {
    let model = columns(&mut view, mapping.model)?;
    let projection = columns(&mut view, mapping.projection)?;
    let port = port(&mut view, mapping.viewport)?;
    let Some(made) = map(&Projection { model, projection, port }, mapping.point) else { return Ok(DONE) };
    for (out, value) in mapping.out.into_iter().zip(made) {
        view.guest.write(out, &value.to_le_bytes())?;
    }
    Ok(Answer::new(1))
}

/// glu32 の文字列の番地を殻に尋ねる頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GluAddress(pub GluString);

impl Ask for GluAddress {
    type Reply = u32;
}

/// 番号から、答える文字列を決める関数。
pub trait Named: core::fmt::Debug + 'static {
    /// 番号 `code` の文字列。
    fn string(code: u32) -> GluString;
}

/// gluErrorString。
#[derive(Debug)]
pub struct ErrorString;

/// gluErrorUnicodeStringEXT。
#[derive(Debug)]
pub struct WideErrorString;

/// gluGetString。
#[derive(Debug)]
pub struct GetString;

impl Named for ErrorString {
    fn string(code: u32) -> GluString {
        GluString::Error(code)
    }
}

impl Named for WideErrorString {
    fn string(code: u32) -> GluString {
        GluString::Wide(code)
    }
}

impl Named for GetString {
    fn string(code: u32) -> GluString {
        GluString::Name(code)
    }
}

/// 文字列の番地を答える関数。
#[derive(Debug)]
pub struct Text<T: Named>(PhantomData<T>);

impl<T: Named> Operation for Text<T> {
    type Args = (GlEnum,);
    type State<'a> = ();
    type Ask = GluAddress;
    type Next = ();

    fn start((): (), (GlEnum(code),): (GlEnum,)) -> Result<Step<GluAddress, ()>, Halt> {
        Ok(Step::Ask(GluAddress(T::string(code)), ()))
    }

    fn resume((): (), (): (), at: u32) -> Result<Step<GluAddress, ()>, Halt> {
        Ok(Step::Done(Answer::new(at)))
    }
}
