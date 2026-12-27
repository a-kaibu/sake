//! 面の間で画素を写す呼び出し (glCopyPixels と glBlitFramebuffer)。読む側と描く側は、違うフレームバッファーのことがある。

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake_geom::{Point, Size};
use sake_gl::framebuffer::Way;
use sake_gl::frame::blit::{Blit, Read};
use sake_gl::frame::copy::Copy;
use sake_gl::frame::{Frame, Plane, read_plane};
use sake_gl::names::Side;

use super::Opengl32;
use super::contexts::Stage;
use super::paint::{Touch, checked, on_surface};

/// 読む側の面の写しと、色を読む所。
///
/// # 契約
/// - 拒む: 描く先の画素を読めなければ `End`。今の文脈が無いか、読む側が描けない形なら `None`
/// - 後: 読む側の面 @test(sake::guests gl2blit::the_default_host_matches_windows)
fn snapshot(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str) -> Result<Option<(Frame, Option<Plane>)>, End> {
    on_surface(ctx, api, Touch::Read, |Stage { context, frame, .. }| (frame.clone(), (context.groups.read != Side::None).then(|| read_plane(context.groups.read))))
}

/// 面 `source` の矩形 `area` を、ラスタの位置に写す (glCopyPixels)。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。負の大きさは GL_INVALID_VALUE、知らない面は GL_INVALID_ENUM、他は [`Copy::run`] @test(sake::guests gldib::the_default_host_matches_windows) @test(sake::guests gl2blit::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, [i32; 4], u32) -> Result<Reply, End>)]
pub(super) fn copy_pixels(ctx: &mut Ctx<'_, '_, Opengl32>, area: [i32; 4], source: u32) -> Result<Reply, End> {
    let Some(copy) = checked(ctx, |_| {
        let [x, y, width, height] = area;
        Copy::new(Point { x, y }, Size { width, height }, source)
    }) else {
        return Ok(Reply::Return(0));
    };
    let apart = checked(ctx, |context| Ok(context.framebuffers.bound(Way::Draw) != context.framebuffers.bound(Way::Read)));
    let from = if apart == Some(true) {
        let Some(taken) = snapshot(ctx, "glCopyPixels")? else { return Ok(Reply::Return(0)) };
        Some(taken)
    } else {
        None
    };
    let touch = if from.is_some() { Touch::Draw } else { Touch::Both };
    on_surface(ctx, "glCopyPixels", touch, |Stage { context, shared, frame }| {
        context.settle(shared);
        let read = from.as_ref().map(|(frame, color)| Read { frame, color: *color });
        copy.run(read, frame, &context.groups, &context.maps, &context.cloths(shared));
    })?;
    Ok(Reply::Return(0))
}

/// 読む側の矩形を描く側の矩形へ写す (glBlitFramebuffer)。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`
/// - 後: いつも 0。引数の誤りは [`Blit::planes`]、描けない形は GL_INVALID_FRAMEBUFFER_OPERATION。どちらかの側に無い面は写さない @test(sake::guests gl2blit::the_default_host_matches_windows)
pub(super) fn blit_frame(ctx: &mut Ctx<'_, '_, Opengl32>, blit: Blit) -> Result<Reply, End> {
    let Some(chosen) = checked(ctx, |context| {
        Ok(context.framebuffers.blitted(blit.planes()?))
    }) else {
        return Ok(Reply::Return(0));
    };
    let Some((source, color)) = snapshot(ctx, "glBlitFramebuffer")? else { return Ok(Reply::Return(0)) };
    on_surface(ctx, "glBlitFramebuffer", Touch::Draw, |Stage { context, frame, .. }| {
        if let Err(error) = blit.run(Read { frame: &source, color }, frame, &context.groups, chosen) {
            context.record(error);
        }
    })?;
    Ok(Reply::Return(0))
}
