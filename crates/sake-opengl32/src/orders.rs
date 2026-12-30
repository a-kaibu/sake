//! 呼び出しの一つの道: 今の文脈への呼び出し ([`Order`]) は、全てここを通って、リストに取っておかれるか、行われる。

use sake::run::OpenGl;
use sake_gl::memory::Places;
use sake_num::{Absent, OrAbsent};
use sake_gl::command::Command;
use sake_gl::context::Context;
use sake_gl::error::GlError;
use sake_gl::order::Order;
use sake_gl::order::perform::Perform;
use core::fmt::Debug;
use sake_save::Save;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;

use super::cases::Opengl32Case;
use super::{Opengl32, palette};
use sake::win::api::unsupported;
use super::images::{Pixels, draw_bits, draw_pixels};
use super::blit::{blit_frame, copy_pixels};
use super::paint::{accumulate, checked, clear};
use super::query::ask;
use super::shapes::{draw_rectangle, end_shape, raster_at};
use super::teximages::{copy_part, copy_whole, load, replace};

/// 呼び出し `order` を、作っているリストに取っておき、すぐ行うものなら行う。文脈が無ければ何もしない。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: 値の無い関数の答え。取っておくだけの呼び出しは何も変えない @test(sake::guests glset::the_default_host_matches_windows) @test(sake::guests gllist::the_default_host_matches_windows)
pub(super) fn submit(ctx: &mut Ctx<'_, '_, Opengl32>, order: Order) -> Result<Reply, End> {
    // GDI Generic は、2.x で足された合わせ方と面を知らない。
    let unknown = ctx.core().opengl == OpenGl::Generic && matches!(&order, Order::Set(command) if command.is_modern());
    let order = if unknown { Order::Raise(GlError::InvalidEnum) } else { order };
    let thread = ctx.thread();
    match ctx.dll_mut().current_state(thread).and_then(|(context, _)| context.keep(order)) {
        Some(order) => perform(ctx, &order),
        None => Ok(Reply::Return(0)),
    }
}

/// 値を読む前に引数を `check` で確かめる。リストを作っている間の誤りは、リストに取っておく。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。今の文脈が無いか、誤りなら `None`
/// - 後: `check` の答え @test(sake::guests glfault::the_default_host_matches_windows) @test(sake::guests gllist::the_default_host_matches_windows)
pub(super) fn taken<T>(ctx: &mut Ctx<'_, '_, Opengl32>, check: impl Fn(&Context) -> Result<T, GlError>) -> Result<Option<T>, End> {
    let thread = ctx.thread();
    let Some((context, _)) = ctx.dll_mut().current_state(thread) else { return Ok(None) };
    if context.draft.is_none() {
        return Ok(checked(ctx, check));
    }
    match check(context) {
        Ok(value) => Ok(Some(value)),
        Err(error) => submit(ctx, Order::Raise(error)).map(|_| None),
    }
}

/// 命令を持たないプログラムでは描けない呼び出しか、画素の画像をプログラムに通す呼び出しか。
const fn unrun(order: &Order, shapes: bool) -> bool {
    match order {
        Order::Rectangle(_) | Order::End | Order::Batch(..) => !shapes,
        Order::RasterAt(_) | Order::CopyPixels(..) | Order::DrawPixels(..) | Order::DrawBits(..) => true,
        Order::Set(_) | Order::Clear(_) | Order::Accum(..) | Order::Blit(_) | Order::Stipple(_) | Order::PixelMap(..) | Order::LoadTexture(..) | Order::PutTexture(..) | Order::ColorTable(..) | Order::ColorSubTable(..)
        | Order::CopyTexture(..) | Order::CopyTexturePart(..) | Order::Prioritize(..) | Order::ListBase(_) | Order::Call(_) | Order::Calls(_) | Order::Refuse(_) | Order::Raise(_) | Order::UseProgram(_) | Order::Uniform(_) => false,
    }
}

/// 今の文脈で呼び出し `order` を行う。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。引数の誤りと、glBegin と glEnd の間の誤りは、ここで記録する @test(sake::guests gllist::the_default_host_matches_windows)
fn perform(ctx: &mut Ctx<'_, '_, Opengl32>, order: &Order) -> Result<Reply, End> {
    let thread = ctx.thread();
    if ctx.dll_mut().current_state(thread).is_some_and(|(context, shared)| context.program != 0 && unrun(order, context.draws_shapes(shared))) {
        return Err(unsupported("glEnd", Opengl32Case::ProgramDraw));
    }
    match order {
        Order::Set(_) | Order::Stipple(_) | Order::PixelMap(..) | Order::Prioritize(..) | Order::UseProgram(_) | Order::Uniform(_) | Order::ListBase(_) | Order::Calls(Err(_)) | Order::Raise(_) | Order::Refuse(_) => {
            let thread = ctx.thread();
            if let Some((context, shared)) = ctx.dll_mut().current_state(thread) {
                context.apply_order(shared, order);
            }
        }
        Order::RasterAt(place) => return Ok(raster_at(ctx, *place)),
        Order::Rectangle(corners) => return draw_rectangle(ctx, *corners),
        Order::End => return end_shape(ctx),
        Order::Batch(primitive, commands) => {
            let thread = ctx.thread();
            if checked(ctx, |_| Ok(())).is_some() && let Some((context, shared)) = ctx.dll_mut().current_state(thread) {
                context.run(shared, &Command::Begin(*primitive));
                for command in commands {
                    context.run(shared, command);
                }
                return end_shape(ctx);
            }
        }
        Order::Clear(bits) => return clear(ctx, *bits),
        Order::Accum(operation, value) => return accumulate(ctx, *operation, *value),
        Order::CopyPixels(area, source) => return copy_pixels(ctx, *area, *source),
        Order::Blit(blit) => return blit_frame(ctx, *blit),
        Order::DrawPixels(picture, kept) => return draw_pixels(ctx, *picture, &Pixels::Kept(kept)),
        Order::DrawBits(bitmap, kept) => return draw_bits(ctx, *bitmap, &Pixels::Kept(kept)),
        Order::LoadTexture(new, kind, kept) => return load(ctx, *new, *kind, kept.as_ref().map(Pixels::Kept).as_ref()),
        Order::PutTexture(old, kind, kept) => return replace(ctx, *old, *kind, &Pixels::Kept(kept)),
        Order::ColorTable(new, kind, kept) => return palette::load(ctx, *new, *kind, kept.as_ref().map(Pixels::Kept).as_ref()),
        Order::ColorSubTable(old, kind, kept) => return palette::replace(ctx, *old, *kind, &Pixels::Kept(kept)),
        Order::CopyTexture(new, corner) => return copy_whole(ctx, *new, *corner),
        Order::CopyTexturePart(old, corner) => return copy_part(ctx, *old, *corner),
        Order::Call(name) => {
            ask(ctx, |context| Ok(context.calling_base()));
            call(ctx, *name)?;
        }
        Order::Calls(Ok(names)) => {
            let base = ask(ctx, |context| Ok(context.calling_base())).absent(Absent::Unset, 0);
            for name in names {
                call(ctx, Places::bytes(base).at(*name))?;
            }
        }
    }
    Ok(Reply::Return(0))
}

/// リスト `name` の呼び出しを行う。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: リストの無い名前と、深すぎる呼び出しは何もしない @test(sake::guests gllist::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, u32) -> Result<(), End>)]
fn call(ctx: &mut Ctx<'_, '_, Opengl32>, name: u32) -> Result<(), End> {
    let thread = ctx.thread();
    let Some(orders) = ctx.dll_mut().current_state(thread).and_then(|(context, shared)| context.enter_list(shared, name)) else { return Ok(()) };
    for order in orders.iter() {
        perform(ctx, order)?;
    }
    if let Some((context, _)) = ctx.dll_mut().current_state(thread) {
        context.leave_list();
    }
    Ok(())
}

impl Carry<Opengl32> for Perform {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Opengl32>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let reply = submit(ctx, self.0)?;
        Ok(if matches!(reply, Reply::Return(0)) { Carried::Now((), keep) } else { Carried::Later(reply) })
    }

    fn received(_arrived: Arrived<'_>) -> Result<(), End> {
        Err(state("描く呼び出しの頼みは、その場で済む"))
    }
}
