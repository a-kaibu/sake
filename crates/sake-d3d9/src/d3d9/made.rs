//! 装置の子のオブジェクトを作る頼みの運び方。どれもその場で済む。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d3d9_core::d3d9::watching::Watching;
use sake_d3d9_core::d3d9::lending::{LendDc, TakeBack};
use sake_gdi32::Lent;
use sake_d3d9_core::d3d9::perf::Marking;
use sake_d3d9_core::d3d9::calling::{Buffered, Calling, NewChild, Wanted};
use sake_d3d9_core::d3d9::query::Clock;
use sake_d3d9_core::d3d9::query::calls::Issuing;
use sake_kernel32::clock::{PERFORMANCE_FREQUENCY, performance_count};
use sake_save::Save;

use super::D3d9;
use sake_d3d9_core::d3d9::framing::{Framing, Request as Need};
use sake_d3d9_core::d3d9::showing::{Face, Picture, Presenting};
use sake::host::Shown;
use sake_d3d9_core::d3d9::validator::Validator;
use sake_d3d9_core::d3d9::validator::calls::NewValidator;
use crate::counts::clean;
use sake_d3d9_core::common::reclaim::Reclaim;
use super::object::{Buffer, Kind, Surface, interface, new_child, new_object};
use sake_raster::geom::Size;
use sake_d3d9_core::d3d9::image::window::{Frame, Opening};
use sake_d3d9_core::d3d9::image::{Image, Pixels};
use sake_d3d9_core::d3d9::setting::vertex::NewImplied;
use sake_d3d9_core::d3d9::surface::Shape;
use sake_d3d9_core::d3d9::texture::{Request, Texture};
use sake_d3d9_core::d3d9::texturing::{Planning, images, room};

use super::adapter::TABLES;

impl Carry<D3d9> for NewChild {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d9>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let NewChild { api, device, kind } = self;
        let kind = match kind {
            Wanted::Ready(kind) => kind,
            Wanted::Vertices(shape) => Kind::VertexBuffer(placed(ctx, device, shape)?),
            Wanted::Indices(shape) => Kind::IndexBuffer(placed(ctx, device, shape)?),
            Wanted::Textured { request, shapes } => Kind::Texture(textured(ctx, api, device, request, &shapes)?),
            Wanted::Plain(shape) => {
                let base = ctx.surface_memory(shape.total_bytes().ok_or(state("面のバイト数"))?)?;
                Kind::Surface(Surface::Own { device, image: Image::new(shape, Pixels::Guest(base)) })
            }
            Wanted::Windowed(shape) => {
                let frame = Frame::of(Size { width: shape.width, height: shape.height }).ok_or(state("面の窓の大きさ"))?;
                let mut image = Image::hosted(shape).ok_or(state("CPU が Lock できない面の大きさ"))?;
                image.opening = Opening::Window(ctx.surface_memory(frame.bytes())?);
                Kind::Surface(Surface::Own { device, image })
            }
        };
        Ok(Carried::Now(new_child(ctx, api, device, kind)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む作る頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d9> for NewValidator {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d9>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let kind = Kind::Validator(Box::new(Validator::new()));
        Ok(Carried::Now(new_object(ctx, 1, kind)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む検査器の頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d9> for LendDc {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d9>, keep: Keep<N>) -> Result<Carried<Lent, N>, End> {
        Ok(Carried::Now(super::needs::surface_dc(ctx, self.0)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Lent, End> {
        Err(state("その場で済む DC を借りる頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d9> for TakeBack {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d9>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        super::needs::drop_surface_dc(ctx, &self.0);
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む DC を返す頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d9> for Face {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d9>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let (_, desk, _, env) = ctx.layers();
        match self.picture {
            Picture::Whole(drawing) => desk.show_face(env, self.window, Shown::Drawing(Box::new(drawing)))?,
            Picture::Part(part) => desk.draw_face(env, self.window, |canvas| {
                part.paint(canvas);
                Ok(())
            })?,
        }
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む出す頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d9> for Need {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d9>, keep: Keep<N>) -> Result<Carried<Vec<u32>, N>, End> {
        let made = match self {
            Need::Objects(kinds) => kinds.into_iter().map(|kind| ctx.com_object(interface(kind))).collect::<Result<Vec<u32>, End>>()?,
            Need::SinglePrecision => {
                super::needs::single_precision(ctx)?;
                Vec::new()
            }
            Need::Reclaim(cleanup) => {
                clean(ctx, cleanup)?;
                Vec::new()
            }
        };
        Ok(Carried::Now(made, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Vec<u32>, End> {
        Err(state("その場で済む装置の頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d9> for Reclaim {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d9>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        clean(ctx, self.0)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む返す頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d9> for NewImplied {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d9>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(new_object(ctx, 0, self.0)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む作る頼みに、後からの知らせが届いた"))
    }
}

/// 装置 `device` の、段の形 `shapes` の画素の全て 0 のテクスチャ。Lock できるものは一つの領域に段を置く。
fn textured(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, device: u32, request: Request, shapes: &[Shape]) -> Result<Texture, End> {
    let placed = match room(request.form, shapes).map_err(|halt| ended(api, halt))? {
        Some(layout) => Some((ctx.surface_memory(layout.size)?, layout)),
        None => None,
    };
    let levels = images(request.form, shapes, placed.as_ref().map(|(base, layout)| (*base, layout))).map_err(|halt| ended(api, halt))?;
    Ok(Texture::new((device, placed.map(|(base, _)| base)), request, levels))
}

/// 装置 `device` の、中身の全て 0 の領域を取ったバッファ。
fn placed(ctx: &mut Ctx<'_, '_, D3d9>, device: u32, Buffered { length, usage, form, pool }: Buffered) -> Result<Buffer, End> {
    Ok(Buffer { device, length, usage, form, pool, base: ctx.surface_memory(length)? })
}

/// オブジェクトの表とゲストのメモリを貸す。
pub(super) fn calling<'a>(ctx: &'a mut Ctx<'_, '_, D3d9>) -> Calling<'a> {
    let process = ctx.process();
    let (d3d, _, _, env) = ctx.layers();
    Calling { objects: &mut d3d.objects, guest: Guest::new(env, process) }
}

/// テクスチャを作る方法の借りる状態。
pub(super) fn planning<'a>(ctx: &'a mut Ctx<'_, '_, D3d9>) -> Planning<'a> {
    Planning { calling: calling(ctx), tables: &TABLES }
}

/// 答えの表と今の時刻も読む方法の借りる状態。
pub(super) fn watching<'a>(ctx: &'a mut Ctx<'_, '_, D3d9>) -> Watching<'a> {
    let now = ctx.now().nanos();
    Watching { calling: calling(ctx), tables: &TABLES, now }
}

/// クエリの Issue の借りる状態。
pub(super) fn issuing<'a>(ctx: &'a mut Ctx<'_, '_, D3d9>) -> Issuing<'a> {
    let clock = Clock { now: performance_count(ctx.now()), frequency: PERFORMANCE_FREQUENCY };
    Issuing { objects: &mut ctx.dll_mut().objects, clock }
}

pub(super) use sake::win::step::ended;

/// 計測の方法の借りる状態。
pub(super) fn marking<'a>(ctx: &'a mut Ctx<'_, '_, D3d9>) -> Marking<'a> {
    Marking { sought: &mut ctx.dll_mut().tool_sought }
}

/// Present の借りる状態。
pub(super) fn presenting<'a>(ctx: &'a mut Ctx<'_, '_, D3d9>) -> Presenting<'a> {
    let process = ctx.process();
    let (d3d, desk, _, env) = ctx.layers();
    Presenting { objects: &mut d3d.objects, windows: &desk.user.windows, guest: Guest::new(env, process) }
}

/// 装置を作る方法と作り直す方法の借りる状態。
pub(super) fn framing<'a>(ctx: &'a mut Ctx<'_, '_, D3d9>) -> Framing<'a> {
    let process = ctx.process();
    let (d3d, desk, _, env) = ctx.layers();
    let calling = Calling { objects: &mut d3d.objects, guest: Guest::new(env, process) };
    Framing { calling, tables: &TABLES, windows: &desk.user.windows, device_made: &mut d3d.device_made }
}
