//! 文脈を扱う wgl の関数。

use super::*;

/// # 契約
/// - 拒む: [`Opengl32::copy`] の拒む文脈なら `End`
/// - 後: [`Opengl32::copy`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hglrc, Hglrc, GlBits)) -> Result<Reply, End>)]
pub(super) fn wgl_copy_context(ctx: &mut Ctx<'_, '_, Opengl32>, (from, to, mask): (Hglrc, Hglrc, GlBits)) -> Result<Reply, End> {
    let thread = ctx.thread();
    ctx.dll_mut().copy(thread, from, to, Mask(mask.0))?.reply(ctx)
}

/// # 契約
/// - 拒む: 消した DC なら `End`。ハンドルが尽きれば `Limit(Objects)`
/// - 後: [`Opengl32::create`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi,)) -> Result<Reply, End>)]
pub(super) fn wgl_create_context(ctx: &mut Ctx<'_, '_, Opengl32>, (dc,): (Hgdi,)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, "wglCreateContext", dc)?;
    ctx.dll_mut().create(aim)?.reply(ctx)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`Opengl32::delete`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hglrc,)) -> Result<Reply, End>)]
pub(super) fn wgl_delete_context(ctx: &mut Ctx<'_, '_, Opengl32>, (context,): (Hglrc,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    ctx.dll_mut().delete(thread, context).reply(ctx)
}

/// # 契約
/// - 後: スレッドの今の文脈、無ければ NULL。最後のエラーは変えない @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, ()) -> Result<Reply, End>)]
pub(super) fn wgl_get_current_context(ctx: &mut Ctx<'_, '_, Opengl32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().current.get(&ctx.thread()).map(|current| current.context.0).absent(Absent::Unset, 0)))
}

/// # 契約
/// - 後: スレッドの今の文脈を今のものにしたときの DC、無ければ NULL。最後のエラーは変えない @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, ()) -> Result<Reply, End>)]
pub(super) fn wgl_get_current_dc(ctx: &mut Ctx<'_, '_, Opengl32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().current.get(&ctx.thread()).map(|current| current.dc.0).absent(Absent::Unset, 0)))
}

/// # 契約
/// - 拒む: [`Opengl32::make_current`] の拒む組なら `End`
/// - 後: [`Opengl32::make_current`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi, Hglrc)) -> Result<Reply, End>)]
pub(super) fn wgl_make_current(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, context): (Hgdi, Hglrc)) -> Result<Reply, End> {
    let (aim, thread) = (needs::aim(ctx, "wglMakeCurrent", dc)?, ctx.thread());
    let answer = ctx.dll_mut().make_current(thread, dc, aim, context)?;
    let exact = ctx.core().opengl == OpenGl::Driver;
    if let Some((state, _)) = ctx.dll_mut().current_state(thread) {
        state.groups.exact = exact;
    }
    answer.reply(ctx)
}

/// # 契約
/// - 拒む: 同じ文脈どうしなら `End`
/// - 後: [`Opengl32::share`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hglrc, Hglrc)) -> Result<Reply, End>)]
pub(super) fn wgl_share_lists(ctx: &mut Ctx<'_, '_, Opengl32>, (from, to): (Hglrc, Hglrc)) -> Result<Reply, End> {
    ctx.dll_mut().share(from, to)?.reply(ctx)
}
