//! glu32 の行列・投影・文字列の関数。行列は今の文脈の opengl32 の呼び出しと同じ道で掛けるので、状態は opengl32 のもの。

use sake_gl::command::Command;
use sake_gl::component::Component;
use sake_cpu::f80::{F80, Function, Rounding, Trig};
use sake_gl::glu::{Camera, GluString, Lens, Port, Region, Turn, View};
use sake_gl::matrix::Matrix;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;

use sake::win::api::{Api, api};
use sake::win::args::GlEnum;
use sake::win::ctx::{Ctx, Then};

use super::Opengl32;
use super::needs::place_strings;
use super::orders::submit;
use super::transform::{matrix, sides};

sake::win::leaf::leaf!(Glu32);

/// この DLL の関数の表。
static TABLES: &[&[sake::win::api::Api]] = &[&APIS];

/// glu32 の関数。
pub static APIS: [Api; 9] = [
    api!(Glu32, "gluErrorString", error_string),
    api!(Glu32, "gluErrorUnicodeStringEXT", wide_error_string),
    api!(Glu32, "gluGetString", get_string),
    api!(Glu32, "gluLookAt", look_at),
    api!(Glu32, "gluOrtho2D", ortho),
    api!(Glu32, "gluPerspective", perspective),
    api!(Glu32, "gluPickMatrix", pick_matrix),
    api!(Glu32, "gluProject", project),
    api!(Glu32, "gluUnProject", unproject),
];

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。手前 -1、奥 1 の glOrtho @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, [f64; 4]) -> Result<Reply, End>)]
fn ortho(ctx: &mut Ctx<'_, '_, Opengl32>, [left, right, bottom, top]: [f64; 4]) -> Result<Reply, End> {
    submit(ctx, Command::Ortho(sides([left, right, bottom, top, -1.0, 1.0])).into())
}

/// x87 の FSIN・FCOS を倍精度に丸めた値 (Windows の glu32 の 32 ビットの三角関数)。範囲 (2^63 未満) の外の角は、命令が値を
/// 変えないので引数のまま。
///
/// # 契約
/// - 後: 66 ビットの π で簡約した値 @test(angles_use_the_x87_pi)
///
/// 篩型で絞らない: どの値でも
#[flux_rs::spec(fn(f64, Function) -> f64)]
fn x87(angle: f64, function: Function) -> f64 {
    match F80::from_f64_bits(angle.to_bits()).value.trig(function, Rounding::Nearest) {
        Trig::Values(answer, _) => f64::from_bits(answer.value.to_f64_bits(Rounding::Nearest).0),
        Trig::OutOfRange => angle,
    }
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。[`Lens::matrix`] を掛ける。行列が無ければ何もしない @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, [f64; 4]) -> Result<Reply, End>)]
fn perspective(ctx: &mut Ctx<'_, '_, Opengl32>, [fovy, aspect, near, far]: [f64; 4]) -> Result<Reply, End> {
    let lens = Lens { fovy, aspect, near, far };
    let turn = Turn { sine: x87(lens.radians(), Function::Sin), cosine: x87(lens.radians(), Function::Cos) };
    match lens.matrix(turn) {
        Some(parts) => submit(ctx, Command::MultMatrix(matrix(parts)).into()),
        None => Ok(Reply::Return(0)),
    }
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。向きの行列を掛けてから、目の位置の逆へ動かす @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読み書きする途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, [f64; 9]) -> Result<Reply, End>)]
fn look_at(ctx: &mut Ctx<'_, '_, Opengl32>, [ex, ey, ez, cx, cy, cz, ux, uy, uz]: [f64; 9]) -> Result<Reply, End> {
    let camera = Camera { eye: [ex, ey, ez], center: [cx, cy, cz], up: [ux, uy, uz] };
    submit(ctx, Command::MultMatrix(matrix(camera.turn())).into())?;
    let [x, y, z] = [-ex, -ey, -ez].map(Component::number);
    submit(ctx, Command::MultMatrix(Matrix::translation(x, y, z)).into())
}

/// # 契約
/// - 拒む: 読めない窓は access violation。描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。範囲に大きさがあれば、移動してから伸ばす @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか、描く先を読み書きする途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Then<[f64; 4], (Va,)>) -> Result<Reply, End>)]
fn pick_matrix(ctx: &mut Ctx<'_, '_, Opengl32>, Then([x, y, width, height], (port,)): Then<[f64; 4], (Va,)>) -> Result<Reply, End> {
    let region = Region { x, y, width, height };
    if !region.has_area() {
        return Ok(Reply::Return(0));
    }
    let [x, y, width, height] = match ctx.read_or_raise::<[i32; 4]>(port)? {
        Ok(port) => port,
        Err(reply) => return Ok(reply),
    };
    let (shift, grow) = region.steps(Port { x, y, width, height });
    let [x, y, z] = shift;
    submit(ctx, Command::MultMatrix(Matrix::translation(x, y, z)).into())?;
    submit(ctx, Command::Scale(grow).into())
}

/// gluProject と gluUnProject の引数。三つの座標の後の、行列と窓と答えの番地。
type Mapping = Then<[f64; 3], (Va, Va, Va, Va, Va, Va)>;

/// 行列と窓を読んで `map` した点を書く。書けば 1、点が無ければ何も書かず 0。
///
/// # 契約
/// - 拒む: 読めない行列と窓、書けない答えは access violation
/// - 後: 答えは 0 か 1 @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn mapped(ctx: &mut Ctx<'_, '_, Opengl32>, Then(point, (model, projection, port, x, y, z)): Mapping, map: fn(&View, [f64; 3]) -> Option<[f64; 3]>) -> Result<Reply, End> {
    let model = match ctx.read_or_raise::<[f64; 16]>(model)? {
        Ok(model) => model,
        Err(reply) => return Ok(reply),
    };
    let projection = match ctx.read_or_raise::<[f64; 16]>(projection)? {
        Ok(projection) => projection,
        Err(reply) => return Ok(reply),
    };
    let [left, bottom, width, height] = match ctx.read_or_raise::<[i32; 4]>(port)? {
        Ok(port) => port,
        Err(reply) => return Ok(reply),
    };
    let view = View { model, projection, port: Port { x: left, y: bottom, width, height } };
    let Some(made) = map(&view, point) else { return Ok(Reply::Return(0)) };
    for (out, value) in [x, y, z].into_iter().zip(made) {
        if let Err(reply) = ctx.write_or_raise(out, &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 拒む: [`mapped`] と同じ
/// - 後: [`View::project`] の点 @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Mapping) -> Result<Reply, End>)]
fn project(ctx: &mut Ctx<'_, '_, Opengl32>, mapping: Mapping) -> Result<Reply, End> {
    mapped(ctx, mapping, View::project)
}

/// # 契約
/// - 拒む: [`mapped`] と同じ
/// - 後: [`View::unproject`] の点 @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Mapping) -> Result<Reply, End>)]
fn unproject(ctx: &mut Ctx<'_, '_, Opengl32>, mapping: Mapping) -> Result<Reply, End> {
    mapped(ctx, mapping, View::unproject)
}

/// 文字列 `name` の番地。無い名前は 0。初めて求められたときに全ての文字列を一つの領域に置く。
///
/// # 契約
/// - 拒む: 確保できないか書けなければ `End` (尽きれば `Limit`)
/// - 後: 同じ名前は同じ番地 @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保か書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, GluString) -> Result<Reply, End>)]
fn address(ctx: &mut Ctx<'_, '_, Opengl32>, name: GluString) -> Result<Reply, End> {
    if ctx.dll().glu_texts.is_empty() {
        let placed = place_strings(ctx, GluString::all().filter_map(|name| name.bytes().map(|bytes| (name, bytes))))?;
        ctx.dll_mut().glu_texts = placed;
    }
    let found = ctx.dll().glu_texts.iter().find(|(known, _)| *known == name);
    Ok(Reply::Return(match found {
        Some((_, at)) => at.get(),
        None => 0,
    }))
}

/// # 契約
/// - 拒む: [`address`] と同じ
/// - 後: 誤りの文の番地、知らない番号は NULL @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保か書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum,)) -> Result<Reply, End>)]
fn error_string(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(code),): (GlEnum,)) -> Result<Reply, End> {
    address(ctx, GluString::Error(code))
}

/// # 契約
/// - 拒む: [`address`] と同じ
/// - 後: 誤りの広い文字の文の番地、知らない番号は NULL @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保か書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum,)) -> Result<Reply, End>)]
fn wide_error_string(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(code),): (GlEnum,)) -> Result<Reply, End> {
    address(ctx, GluString::Wide(code))
}

/// # 契約
/// - 拒む: [`address`] と同じ
/// - 後: glu32 の文字列の番地、知らない名前は NULL @test(sake::guests glumatrix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保か書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum,)) -> Result<Reply, End>)]
fn get_string(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name),): (GlEnum,)) -> Result<Reply, End> {
    address(ctx, GluString::Name(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_use_the_x87_pi() {
        assert_eq!(x87(core::f64::consts::FRAC_PI_2, Function::Cos).to_bits(), 0x3c91_a600_0000_0000);
    }
}
