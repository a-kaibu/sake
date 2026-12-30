//! glu32 の関数の表。行列・投影・文字列の処理は [`sake_gl::glu::calls`]。小数の引数は x64 の番地の幅で運べないので、行は殻が持つ。

use sake_gl::glu::calls::{self, ErrorString, GetString, GluAddress, Mapping, Text, WideErrorString};
use sake_gl::glu::{Camera, GluString, Lens, Region, View};
use sake_gl::matrix::Planes;
use sake_gl::view::View as State;
use sake_gl::image::{Element, Image, Packing, PixelFormat};
use sake_gl::glu::scale::{Extent as Size2, LEVEL_TYPE, Refusal, Sheet, Words, image_of, row_piece};
use sake_gl::order::{Kept, NewLevel, Order, Row};
use sake_gl::pixel::Store;
use sake_gl::texture::{LARGEST, Target};
use sake_gl::texture::upload::Size;

use core::fmt::Debug;

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::{Reply, state};

use sake::win::api::{Api, api};
use sake::win::args::{GlEnum, GlInt};
use sake::win::ctx::{Ctx, Then};
use sake::win::step::{Answer, Arrived, Carried, Carry, Halt, Keep, ended};

use super::Opengl32;
use super::images::write_part;
use super::query::ask;
use super::needs::place_strings;
use super::orders::submit;

mod images;

use images::{build_line, build_plane, scale_image};
use super::view::view;

sake::win::leaf::leaf!(Glu32);

/// この DLL の関数の表。
static TABLES: &[&[sake::win::api::Api]] = &[&APIS, &super::quadric::APIS];

/// glu32 の関数。
pub static APIS: [Api; 12] = [
    api!(Glu32, "gluBuild1DMipmaps", build_line),
    api!(Glu32, "gluBuild2DMipmaps", build_plane),
    api!(Glu32, "gluErrorString", narrow step(nothing) Text<ErrorString>),
    api!(Glu32, "gluErrorUnicodeStringEXT", narrow step(nothing) Text<WideErrorString>),
    api!(Glu32, "gluGetString", narrow step(nothing) Text<GetString>),
    api!(Glu32, "gluLookAt", look_at),
    api!(Glu32, "gluOrtho2D", ortho),
    api!(Glu32, "gluPerspective", perspective),
    api!(Glu32, "gluPickMatrix", pick_matrix),
    api!(Glu32, "gluProject", project),
    api!(Glu32, "gluScaleImage", scale_image),
    api!(Glu32, "gluUnProject", unproject),
];

/// 文字列の関数は状態を借りない。
const fn nothing(_: &mut Ctx<'_, '_, Opengl32>) {}

/// 処理の関数 `act` を今の文脈で呼ぶ。
///
/// # 契約
/// - 拒む: 扱わない使い方は `End`
/// - 後: `act` の答え。読み書きできない番地は access violation @test(sake::guests glfault::the_default_host_matches_windows)
fn viewed(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, act: impl FnOnce(State<'_>) -> Result<Answer, Halt>) -> Result<Reply, End> {
    match act(view(ctx)) {
        Ok(answer) => Ok(Reply::Return(answer.value)),
        Err(Halt::Fault(fault)) => Ok(match ctx.or_raise(Err::<(), _>(fault)) {
            Ok(()) => Reply::Return(0),
            Err(reply) => reply,
        }),
        Err(halt) => Err(ended(api, halt)),
    }
}

/// # 契約
/// - 拒む: [`viewed`] と同じ
/// - 後: [`calls::ortho`] の手前 -1、奥 1 の面 @test(sake::guests glumatrix::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, [f64; 4]) -> Result<Reply, End>)]
fn ortho(ctx: &mut Ctx<'_, '_, Opengl32>, [left, right, bottom, top]: [f64; 4]) -> Result<Reply, End> {
    viewed(ctx, "gluOrtho2D", |state| calls::ortho(state, Planes { left, right, bottom, top, near: -1.0, far: 1.0 }))
}

/// # 契約
/// - 拒む: [`viewed`] と同じ
/// - 後: [`calls::perspective`] @test(sake::guests glumatrix::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, [f64; 4]) -> Result<Reply, End>)]
fn perspective(ctx: &mut Ctx<'_, '_, Opengl32>, [fovy, aspect, near, far]: [f64; 4]) -> Result<Reply, End> {
    viewed(ctx, "gluPerspective", |state| calls::perspective(state, Lens { fovy, aspect, near, far }))
}

/// # 契約
/// - 拒む: [`viewed`] と同じ
/// - 後: [`calls::look_at`] @test(sake::guests glumatrix::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, [f64; 9]) -> Result<Reply, End>)]
fn look_at(ctx: &mut Ctx<'_, '_, Opengl32>, [ex, ey, ez, cx, cy, cz, ux, uy, uz]: [f64; 9]) -> Result<Reply, End> {
    viewed(ctx, "gluLookAt", |state| calls::look_at(state, Camera { eye: [ex, ey, ez], center: [cx, cy, cz], up: [ux, uy, uz] }))
}

/// # 契約
/// - 拒む: [`viewed`] と同じ
/// - 後: [`calls::pick_matrix`] @test(sake::guests glumatrix::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Then<[f64; 4], (Va,)>) -> Result<Reply, End>)]
fn pick_matrix(ctx: &mut Ctx<'_, '_, Opengl32>, Then([x, y, width, height], (port,)): Then<[f64; 4], (Va,)>) -> Result<Reply, End> {
    viewed(ctx, "gluPickMatrix", |state| calls::pick_matrix(state, Region { x, y, width, height }, port))
}

/// gluProject と gluUnProject の引数。三つの座標の後の、行列と窓と答えの番地。
type Arguments = Then<[f64; 3], (Va, Va, Va, Va, Va, Va)>;

/// # 契約
/// - 拒む: [`viewed`] と同じ
/// - 後: [`calls::map_point`] を `map` で行う @test(sake::guests glumatrix::the_default_host_matches_windows)
fn mapped(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, Then(point, (model, projection, viewport, x, y, z)): Arguments, map: fn(&View, [f64; 3]) -> Option<[f64; 3]>) -> Result<Reply, End> {
    viewed(ctx, api, |state| calls::map_point(state, Mapping { point, model, projection, viewport, out: [x, y, z] }, map))
}

/// # 契約
/// - 拒む: [`viewed`] と同じ
/// - 後: [`View::project`] の点 @test(sake::guests glumatrix::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Arguments) -> Result<Reply, End>)]
fn project(ctx: &mut Ctx<'_, '_, Opengl32>, arguments: Arguments) -> Result<Reply, End> {
    mapped(ctx, "gluProject", arguments, View::project)
}

/// # 契約
/// - 拒む: [`viewed`] と同じ
/// - 後: [`View::unproject`] の点 @test(sake::guests glumatrix::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Arguments) -> Result<Reply, End>)]
fn unproject(ctx: &mut Ctx<'_, '_, Opengl32>, arguments: Arguments) -> Result<Reply, End> {
    mapped(ctx, "gluUnProject", arguments, View::unproject)
}

impl Carry<Opengl32> for GluAddress {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Opengl32>, keep: Keep<N>) -> Result<Carried<Self::Reply, N>, End> {
        Ok(Carried::Now(address(ctx, self.0)?, keep))
    }

    fn received(_arrived: Arrived<'_>) -> Result<Self::Reply, End> {
        Err(state("文字列の番地の頼みは、その場で済む"))
    }
}

/// 文字列 `name` の番地。無い名前は 0。初めて求められたときに全ての文字列を一つの領域に置く。
///
/// # 契約
/// - 拒む: 確保できないか書けなければ `End` (尽きれば `Limit`)
/// - 後: 同じ名前は同じ番地 @test(sake::guests glumatrix::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, GluString) -> Result<u32, End>)]
fn address(ctx: &mut Ctx<'_, '_, Opengl32>, name: GluString) -> Result<u32, End> {
    if ctx.dll().glu_texts.is_empty() {
        let placed = place_strings(ctx, GluString::all().filter_map(|name| name.bytes().map(|bytes| (name, bytes))))?;
        ctx.dll_mut().glu_texts = placed;
    }
    let found = ctx.dll().glu_texts.iter().find(|(known, _)| *known == name);
    Ok(match found {
        Some((_, at)) => at.get(),
        None => 0,
    })
}

