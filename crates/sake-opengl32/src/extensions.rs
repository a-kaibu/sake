//! wglGetProcAddress・wglGetDefaultProcAddress と、それらが番地を返す拡張の関数。名前は [`Extension`]、測ったことは guest/wglproc.golden と
//! guest/wglext.golden。

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{Guest, read_c_string};
use sake::win::api::{Api, Dll, api, unsupported};
use sake::win::args::{Coord, Extent, GlEnum, GlInt};
use sake::win::ctx::Ctx;
use sake::win::{Reply, WinError};
use sake_gl::extension::Extension;
use sake_gl::hint::HintRect;
use sake_gl::list::Making;

use super::cases::Opengl32Case;
use super::query::ask;
use super::{Opengl32, arrays, borrowed};

/// 名前を引く関数。
pub static APIS: [Api; 2] = [api!(Opengl32, "wglGetDefaultProcAddress", wgl_get_default_proc_address), api!(Opengl32, "wglGetProcAddress", wgl_get_proc_address)];

/// export しない入口: gdi32 が呼ぶ画素の形式の関数と、拡張の関数。
pub static ENTRIES: [Api; 12] = [
    api!(Opengl32, "ChoosePixelFormat", borrowed::choose_pixel_format),
    api!(Opengl32, "DescribePixelFormat", borrowed::describe_pixel_format),
    api!(Opengl32, "GetPixelFormat", borrowed::get_pixel_format),
    api!(Opengl32, "SetPixelFormat", borrowed::set_pixel_format),
    api!(Opengl32, "SwapBuffers", borrowed::swap_buffers),
    api!(Opengl32, "glAddSwapHintRectWIN", gl_add_swap_hint_rect),
    api!(Opengl32, "glColorSubTableEXT", gl_color_sub_table),
    api!(Opengl32, "glColorTableEXT", gl_color_table),
    api!(Opengl32, "glDrawRangeElementsWIN", arrays::gl_draw_range_elements),
    api!(Opengl32, "glGetColorTableEXT", gl_get_color_table),
    api!(Opengl32, "glGetColorTableParameterfvEXT", gl_get_color_table_parameter_float),
    api!(Opengl32, "glGetColorTableParameterivEXT", gl_get_color_table_parameter_int),
];

/// 拡張の名前の最も長いもの (29 文字) より長ければ、どの名前でもない。
const LONGEST: usize = 64;

/// ゲストの名前 `name` の拡張の関数。
///
/// # 契約
/// - 拒む: 読めない名前 (NULL を含む) は access violation の答え
/// - 後: 名前の関数。無ければ `None` @test(sake::guests wglproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va) -> Result<Result<Option<Extension>, Reply>, End>)]
fn asked(ctx: &mut Ctx<'_, '_, Opengl32>, name: Va) -> Result<Result<Option<Extension>, Reply>, End> {
    let at = ctx.at();
    let read = read_c_string(ctx.process(), ctx.env(), name, LONGEST).or_raise(at)?;
    Ok(read.map(|name| name.and_then(|name| Extension::named(&name))))
}

/// 名前の関数の入口の番地。
///
/// # 契約
/// - 拒む: 入口が尽きたら `End`
/// - 後: 同じ名前なら同じ番地 @test(sake::guests wglproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口を作る途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Extension) -> Result<Reply, End>)]
fn entry(ctx: &mut Ctx<'_, '_, Opengl32>, extension: Extension) -> Result<Reply, End> {
    ctx.entry_address(Dll::Opengl32, extension.name()).map(Reply::Return)
}

/// 名前 `name` の拡張の関数の番地の答え。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: 拡張の関数の名前なら番地で、最後のエラーは変えない。他は NULL と ERROR_PROC_NOT_FOUND @test(sake::guests wglproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va) -> Result<Reply, End>)]
fn found(ctx: &mut Ctx<'_, '_, Opengl32>, name: Va) -> Result<Reply, End> {
    match asked(ctx, name)? {
        Ok(Some(extension)) => entry(ctx, extension),
        Ok(None) => ctx.fail(WinError::code::<127>(), 0),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: 今の文脈が無ければ NULL と ERROR_INVALID_HANDLE。拡張の関数の名前なら番地で、最後のエラーは変えない。他は NULL と ERROR_PROC_NOT_FOUND @test(sake::guests wglproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Va,)) -> Result<Reply, End>)]
fn wgl_get_default_proc_address(ctx: &mut Ctx<'_, '_, Opengl32>, (name,): (Va,)) -> Result<Reply, End> {
    found(ctx, name)
}

/// # 契約
/// - 後: いつも 0。四角を次の入れ替えに知らせる。glBegin と glEnd の間は GL_INVALID_OPERATION、取っておくだけのリストを作っている間は何もせず、リストにも入らない @test(sake::guests wglext::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
fn gl_add_swap_hint_rect(ctx: &mut Ctx<'_, '_, Opengl32>, (Coord(x), Coord(y), Extent(width), Extent(height)): (Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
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

/// # 契約
/// - 拒む: いつも [`Opengl32Case::PalettedTexture`]
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_color_table(_: &mut Ctx<'_, '_, Opengl32>, _: (GlEnum, GlEnum, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    Err(unsupported("glColorTableEXT", Opengl32Case::PalettedTexture))
}

/// # 契約
/// - 拒む: いつも [`Opengl32Case::PalettedTexture`]
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_color_sub_table(_: &mut Ctx<'_, '_, Opengl32>, _: (GlEnum, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    Err(unsupported("glColorSubTableEXT", Opengl32Case::PalettedTexture))
}

/// # 契約
/// - 拒む: いつも [`Opengl32Case::PalettedTexture`]
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_get_color_table(_: &mut Ctx<'_, '_, Opengl32>, _: (GlEnum, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    Err(unsupported("glGetColorTableEXT", Opengl32Case::PalettedTexture))
}

/// # 契約
/// - 拒む: いつも [`Opengl32Case::PalettedTexture`]
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_get_color_table_parameter_float(_: &mut Ctx<'_, '_, Opengl32>, _: (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    Err(unsupported("glGetColorTableParameterfvEXT", Opengl32Case::PalettedTexture))
}

/// # 契約
/// - 拒む: いつも [`Opengl32Case::PalettedTexture`]
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_get_color_table_parameter_int(_: &mut Ctx<'_, '_, Opengl32>, _: (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    Err(unsupported("glGetColorTableParameterivEXT", Opengl32Case::PalettedTexture))
}
