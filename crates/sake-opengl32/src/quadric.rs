//! glu32 の立体の関数の表。処理は [`sake_gl::glu::quadric::calls`]。小数の引数は x64 の番地の幅で運べないので、立体を描く行は殻が持つ。

use sake_gl::glu::quadric::calls::{self, Delete, Drawing, Facing, New, Normal, Reporter, Set, Style, Texture};
use sake_gl::glu::quadric::{Cylinder, Disk, Shape, Sphere};

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::GlInt;
use sake::win::ctx::{Ctx, Then};
use sake::win::step::{Halt, ended, told};

use super::Opengl32;
use super::contexts::wgl;
use super::orders::drive;
use super::view::guest;

/// 立体の関数。
pub static APIS: [Api; 11] = [
    api!(Glu32, "gluCylinder", cylinder),
    api!(Glu32, "gluDeleteQuadric", narrow step(nothing) Delete),
    api!(Glu32, "gluDisk", disk),
    api!(Glu32, "gluNewQuadric", narrow step(guest) New),
    api!(Glu32, "gluPartialDisk", partial_disk),
    api!(Glu32, "gluQuadricCallback", narrow step(guest) Set<Reporter>),
    api!(Glu32, "gluQuadricDrawStyle", narrow step(guest) Set<Style>),
    api!(Glu32, "gluQuadricNormals", narrow step(guest) Set<Normal>),
    api!(Glu32, "gluQuadricOrientation", narrow step(guest) Set<Facing>),
    api!(Glu32, "gluQuadricTexture", narrow step(guest) Set<Texture>),
    api!(Glu32, "gluSphere", sphere),
];

/// 状態を借りない処理の関数のビュー。
const fn nothing(_: &mut Ctx<'_, '_, Opengl32>) {}

/// GLUquadric `quad` の設定で立体を描く。
///
/// # 契約
/// - 拒む: 扱わない使い方と、描く先の画素を読み書きできなければ `End`
/// - 後: 0 か、範囲の外の引数を知らせる呼び出し @test(sake::guests gluquad::the_default_host_matches_windows)
fn drawn(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, quad: Va, shape: Shape) -> Result<Reply, End> {
    match calls::solid(wgl(ctx), quad, shape) {
        Ok(Drawing::Render(stepped)) => drive(ctx, *stepped),
        Ok(Drawing::Report(invoke)) => Ok(told(invoke)),
        Ok(Drawing::Nothing) => Ok(Reply::Return(0)),
        Err(Halt::Fault(fault)) => Ok(match ctx.or_raise(Err::<(), _>(fault)) {
            Ok(()) => Reply::Return(0),
            Err(reply) => reply,
        }),
        Err(halt) => Err(ended(api, halt)),
    }
}

/// # 契約
/// - 拒む: [`drawn`] と同じ
/// - 後: 球 @test(sake::guests gluquad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Then<(Va,), Then<[f64; 1], (GlInt, GlInt)>>) -> Result<Reply, End>)]
fn sphere(ctx: &mut Ctx<'_, '_, Opengl32>, Then((quad,), Then([radius], (slices, stacks))): Then<(Va,), Then<[f64; 1], (GlInt, GlInt)>>) -> Result<Reply, End> {
    drawn(ctx, "gluSphere", quad, Shape::Sphere(Sphere { radius, slices: slices.0, stacks: stacks.0 }))
}

/// # 契約
/// - 拒む: [`drawn`] と同じ
/// - 後: 円柱 @test(sake::guests gluquad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Then<(Va,), Then<[f64; 3], (GlInt, GlInt)>>) -> Result<Reply, End>)]
fn cylinder(ctx: &mut Ctx<'_, '_, Opengl32>, Then((quad,), Then([base, top, height], (slices, stacks))): Then<(Va,), Then<[f64; 3], (GlInt, GlInt)>>) -> Result<Reply, End> {
    drawn(ctx, "gluCylinder", quad, Shape::Cylinder(Cylinder { base, top, height, slices: slices.0, stacks: stacks.0 }))
}

/// # 契約
/// - 拒む: [`drawn`] と同じ
/// - 後: 一周の円盤 @test(sake::guests gluquad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Then<(Va,), Then<[f64; 2], (GlInt, GlInt)>>) -> Result<Reply, End>)]
fn disk(ctx: &mut Ctx<'_, '_, Opengl32>, Then((quad,), Then([inner, outer], (slices, loops))): Then<(Va,), Then<[f64; 2], (GlInt, GlInt)>>) -> Result<Reply, End> {
    drawn(ctx, "gluDisk", quad, Shape::Disk(Disk { inner, outer, slices: slices.0, loops: loops.0, start: 0.0, sweep: 360.0 }))
}

/// gluPartialDisk の引数。
type Partial = Then<(Va,), Then<[f64; 2], Then<(GlInt, GlInt), [f64; 2]>>>;

/// # 契約
/// - 拒む: [`drawn`] と同じ
/// - 後: 円盤の一部 @test(sake::guests gluquad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Partial) -> Result<Reply, End>)]
fn partial_disk(ctx: &mut Ctx<'_, '_, Opengl32>, Then((quad,), Then([inner, outer], Then((slices, loops), [start, sweep]))): Partial) -> Result<Reply, End> {
    drawn(ctx, "gluPartialDisk", quad, Shape::Disk(Disk { inner, outer, slices: slices.0, loops: loops.0, start, sweep }))
}
