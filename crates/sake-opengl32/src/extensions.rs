//! wglGetProcAddress・wglGetDefaultProcAddress と、それらが番地を返す拡張の関数。名前は [`Extension`]、測ったことは guest/wglproc.golden と
//! guest/wglext.golden。

use sake::end::End;
use sake::guest::Va;
use sake::run::OpenGl;
use sake::win::abi::{Guest, read_c_string};
use sake::win::api::{Api, Dll, api};
use sake::win::args::{Coord, Extent, GlBits, GlEnum};
use sake::win::ctx::Ctx;
use sake::win::{Reply, WinError};
use sake_gl::extension::Extension;
use sake_gl::frame::blit::{Blit, Corners};
use sake_gl::order::Order;
use sake_gl::hint::HintRect;
use sake_gl::list::Making;

use super::query::ask;
use super::entries::{ENTRIES, MODERN};
use super::Opengl32;

/// 名前を引く関数。
pub static APIS: [Api; 2] = [api!(Opengl32, "wglGetDefaultProcAddress", wgl_get_default_proc_address), api!(Opengl32, "wglGetProcAddress", wgl_get_proc_address)];

/// 拡張の名前の最も長いもの (29 文字) より長ければ、どの名前でもない。
const LONGEST: usize = 64;

/// ゲストの名前 `name` の、番地を返す関数の名前。2.x の名前は、ドライバーのある機械の OpenGL だけが持つ。
///
/// # 契約
/// - 拒む: 読めない名前 (NULL を含む) は access violation の答え
/// - 後: 拡張の関数か、ドライバーのある機械なら 2.x の関数の名前。どれでもなければ `None` @test(sake::guests wglproc::the_default_host_matches_windows) @test(sake::guests gl2buffer::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va) -> Result<Result<Option<&str>, Reply>, End>)]
fn asked(ctx: &mut Ctx<'_, '_, Opengl32>, name: Va) -> Result<Result<Option<&'static str>, Reply>, End> {
    let at = ctx.at();
    let read = read_c_string(ctx.process(), ctx.env(), name, LONGEST).or_raise(at)?;
    let driver = ctx.core().opengl == OpenGl::Driver;
    Ok(read.map(|name| name.and_then(|name| Extension::named(&name).map(Extension::name).or_else(|| modern(&name).filter(|_| driver)))))
}

/// 2.x の関数のうち、名前が `name` のもの。
///
/// # 契約
/// - 後: 2.x の関数の名前か `None` @test(sake::guests gl2buffer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[u8]) -> Option<&str>)]
fn modern(name: &[u8]) -> Option<&'static str> {
    ENTRIES.iter().skip(MODERN).find(|api| api.name.as_bytes() == name).map(|api| api.name)
}

/// 名前 `name` の拡張の関数の番地の答え。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: 拡張の関数の名前なら番地で、最後のエラーは変えない。他は NULL と ERROR_PROC_NOT_FOUND @test(sake::guests wglproc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va) -> Result<Reply, End>)]
fn found(ctx: &mut Ctx<'_, '_, Opengl32>, name: Va) -> Result<Reply, End> {
    match asked(ctx, name)? {
        Ok(Some(name)) => ctx.entry_address(Dll::Opengl32, name).map(Reply::Return),
        Ok(None) => ctx.fail(WinError::code::<127>(), 0),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: 今の文脈が無ければ NULL と ERROR_INVALID_HANDLE。拡張の関数の名前なら番地で、最後のエラーは変えない。他は NULL と ERROR_PROC_NOT_FOUND @test(sake::guests wglproc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Va,)) -> Result<Reply, End>)]
fn wgl_get_proc_address(ctx: &mut Ctx<'_, '_, Opengl32>, (name,): (Va,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    if !ctx.dll().is_current(thread) {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    found(ctx, name)
}

/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: 拡張の関数の名前なら文脈が無くても番地。他は NULL と ERROR_PROC_NOT_FOUND @test(sake::guests wglext::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Va,)) -> Result<Reply, End>)]
fn wgl_get_default_proc_address(ctx: &mut Ctx<'_, '_, Opengl32>, (name,): (Va,)) -> Result<Reply, End> {
    found(ctx, name)
}

/// # 契約
/// - 後: いつも 0。四角を次の入れ替えに知らせる。glBegin と glEnd の間は GL_INVALID_OPERATION、取っておくだけのリストを作っている間は何もせず、リストにも入らない @test(sake::guests wglext::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
pub(super) fn gl_add_swap_hint_rect(ctx: &mut Ctx<'_, '_, Opengl32>, (Coord(x), Coord(y), Extent(width), Extent(height)): (Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
    // 知らせはリストに入らない。取っておくだけのリストを作っている間は、行いもしない。
    let now = ask(ctx, |context| {
        context.outside()?;
        Ok(context.draft.as_ref().is_none_or(|draft| draft.detached || matches!(draft.making, Making::Perform)))
    });
    if now == Some(true) {
        let thread = ctx.thread();
        ctx.dll_mut().hint(thread, HintRect { x, y, width, height });
    }
    Ok(Reply::Return(0))
}

/// `glBlitFramebuffer(srcX0, srcY0, srcX1, srcY1, dstX0, dstY0, dstX1, dstY1, mask, filter)` の引数。
pub(super) type BlitArgs = (Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord, GlBits, GlEnum);

/// 引数から呼び出しを作る。
pub(super) const fn blit_order((Coord(left), Coord(bottom), Coord(right), Coord(top), Coord(x0), Coord(y0), Coord(x1), Coord(y1), GlBits(mask), GlEnum(filter)): BlitArgs) -> Order {
    Order::Blit(Blit { from: Corners { left, bottom, right, top }, to: Corners { left: x0, bottom: y0, right: x1, top: y1 }, mask, filter })
}
