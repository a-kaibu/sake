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
use sake_gl::command::Command;
use sake_gl::extension::Extension;
use sake_gl::framebuffer::calls;
use sake_gl::shader::calls as shaders;
use sake_gl::frame::blit::{Blit, Corners};
use sake_gl::order::Order;
use sake_gl::hint::HintRect;
use sake_gl::list::Making;

use super::commands::{Do, Tell};
use super::fbo::fbo;
use super::uniforms;
use super::glsl::{gl_compile_shader, glsl};
use super::query::ask;
use super::{Opengl32, arrays, borrowed, buffers, multi, palette};

/// 名前を引く関数。
pub static APIS: [Api; 2] = [api!(Opengl32, "wglGetDefaultProcAddress", wgl_get_default_proc_address), api!(Opengl32, "wglGetProcAddress", wgl_get_proc_address)];

/// export しない入口: gdi32 が呼ぶ画素の形式の関数と、拡張の関数、[`MODERN`] からは 2.x の関数 (コアの名前と ARB の名前は同じ関数)。
pub static ENTRIES: [Api; 169] = [
    api!(Opengl32, "ChoosePixelFormat", borrowed::choose_pixel_format),
    api!(Opengl32, "DescribePixelFormat", borrowed::describe_pixel_format),
    api!(Opengl32, "GetPixelFormat", borrowed::get_pixel_format),
    api!(Opengl32, "SetPixelFormat", borrowed::set_pixel_format),
    api!(Opengl32, "SwapBuffers", borrowed::swap_buffers),
    api!(Opengl32, "glAddSwapHintRectWIN", gl_add_swap_hint_rect),
    api!(Opengl32, "glColorSubTableEXT", palette::gl_color_sub_table),
    api!(Opengl32, "glColorTableEXT", palette::gl_color_table),
    api!(Opengl32, "glDrawRangeElementsWIN", arrays::gl_draw_range_elements),
    api!(Opengl32, "glGetColorTableEXT", palette::gl_get_color_table),
    api!(Opengl32, "glGetColorTableParameterfvEXT", palette::gl_get_color_table_parameter::<f32>),
    api!(Opengl32, "glGetColorTableParameterivEXT", palette::gl_get_color_table_parameter::<i32>),
    api!(Opengl32, "glActiveTexture", Do(|(unit,): (GlEnum,)| Command::ActiveTexture(unit.0))),
    api!(Opengl32, "glClientActiveTexture", Tell(multi::client_active)),
    api!(Opengl32, "glMultiTexCoord1d", Do(multi::given::<f64, 1>)),
    api!(Opengl32, "glMultiTexCoord1dv", multi::behind::<f64, 1>),
    api!(Opengl32, "glMultiTexCoord1f", Do(multi::given::<f32, 1>)),
    api!(Opengl32, "glMultiTexCoord1fv", multi::behind::<f32, 1>),
    api!(Opengl32, "glMultiTexCoord1i", Do(multi::given::<i32, 1>)),
    api!(Opengl32, "glMultiTexCoord1iv", multi::behind::<i32, 1>),
    api!(Opengl32, "glMultiTexCoord1s", Do(multi::given::<i16, 1>)),
    api!(Opengl32, "glMultiTexCoord1sv", multi::behind::<i16, 1>),
    api!(Opengl32, "glMultiTexCoord2d", Do(multi::given::<f64, 2>)),
    api!(Opengl32, "glMultiTexCoord2dv", multi::behind::<f64, 2>),
    api!(Opengl32, "glMultiTexCoord2f", Do(multi::given::<f32, 2>)),
    api!(Opengl32, "glMultiTexCoord2fv", multi::behind::<f32, 2>),
    api!(Opengl32, "glMultiTexCoord2i", Do(multi::given::<i32, 2>)),
    api!(Opengl32, "glMultiTexCoord2iv", multi::behind::<i32, 2>),
    api!(Opengl32, "glMultiTexCoord2s", Do(multi::given::<i16, 2>)),
    api!(Opengl32, "glMultiTexCoord2sv", multi::behind::<i16, 2>),
    api!(Opengl32, "glMultiTexCoord3d", Do(multi::given::<f64, 3>)),
    api!(Opengl32, "glMultiTexCoord3dv", multi::behind::<f64, 3>),
    api!(Opengl32, "glMultiTexCoord3f", Do(multi::given::<f32, 3>)),
    api!(Opengl32, "glMultiTexCoord3fv", multi::behind::<f32, 3>),
    api!(Opengl32, "glMultiTexCoord3i", Do(multi::given::<i32, 3>)),
    api!(Opengl32, "glMultiTexCoord3iv", multi::behind::<i32, 3>),
    api!(Opengl32, "glMultiTexCoord3s", Do(multi::given::<i16, 3>)),
    api!(Opengl32, "glMultiTexCoord3sv", multi::behind::<i16, 3>),
    api!(Opengl32, "glMultiTexCoord4d", Do(multi::given::<f64, 4>)),
    api!(Opengl32, "glMultiTexCoord4dv", multi::behind::<f64, 4>),
    api!(Opengl32, "glMultiTexCoord4f", Do(multi::given::<f32, 4>)),
    api!(Opengl32, "glMultiTexCoord4fv", multi::behind::<f32, 4>),
    api!(Opengl32, "glMultiTexCoord4i", Do(multi::given::<i32, 4>)),
    api!(Opengl32, "glMultiTexCoord4iv", multi::behind::<i32, 4>),
    api!(Opengl32, "glMultiTexCoord4s", Do(multi::given::<i16, 4>)),
    api!(Opengl32, "glMultiTexCoord4sv", multi::behind::<i16, 4>),
    api!(Opengl32, "glActiveTextureARB", Do(|(unit,): (GlEnum,)| Command::ActiveTexture(unit.0))),
    api!(Opengl32, "glClientActiveTextureARB", Tell(multi::client_active)),
    api!(Opengl32, "glMultiTexCoord1dARB", Do(multi::given::<f64, 1>)),
    api!(Opengl32, "glMultiTexCoord1dvARB", multi::behind::<f64, 1>),
    api!(Opengl32, "glMultiTexCoord1fARB", Do(multi::given::<f32, 1>)),
    api!(Opengl32, "glMultiTexCoord1fvARB", multi::behind::<f32, 1>),
    api!(Opengl32, "glMultiTexCoord1iARB", Do(multi::given::<i32, 1>)),
    api!(Opengl32, "glMultiTexCoord1ivARB", multi::behind::<i32, 1>),
    api!(Opengl32, "glMultiTexCoord1sARB", Do(multi::given::<i16, 1>)),
    api!(Opengl32, "glMultiTexCoord1svARB", multi::behind::<i16, 1>),
    api!(Opengl32, "glMultiTexCoord2dARB", Do(multi::given::<f64, 2>)),
    api!(Opengl32, "glMultiTexCoord2dvARB", multi::behind::<f64, 2>),
    api!(Opengl32, "glMultiTexCoord2fARB", Do(multi::given::<f32, 2>)),
    api!(Opengl32, "glMultiTexCoord2fvARB", multi::behind::<f32, 2>),
    api!(Opengl32, "glMultiTexCoord2iARB", Do(multi::given::<i32, 2>)),
    api!(Opengl32, "glMultiTexCoord2ivARB", multi::behind::<i32, 2>),
    api!(Opengl32, "glMultiTexCoord2sARB", Do(multi::given::<i16, 2>)),
    api!(Opengl32, "glMultiTexCoord2svARB", multi::behind::<i16, 2>),
    api!(Opengl32, "glMultiTexCoord3dARB", Do(multi::given::<f64, 3>)),
    api!(Opengl32, "glMultiTexCoord3dvARB", multi::behind::<f64, 3>),
    api!(Opengl32, "glMultiTexCoord3fARB", Do(multi::given::<f32, 3>)),
    api!(Opengl32, "glMultiTexCoord3fvARB", multi::behind::<f32, 3>),
    api!(Opengl32, "glMultiTexCoord3iARB", Do(multi::given::<i32, 3>)),
    api!(Opengl32, "glMultiTexCoord3ivARB", multi::behind::<i32, 3>),
    api!(Opengl32, "glMultiTexCoord3sARB", Do(multi::given::<i16, 3>)),
    api!(Opengl32, "glMultiTexCoord3svARB", multi::behind::<i16, 3>),
    api!(Opengl32, "glMultiTexCoord4dARB", Do(multi::given::<f64, 4>)),
    api!(Opengl32, "glMultiTexCoord4dvARB", multi::behind::<f64, 4>),
    api!(Opengl32, "glMultiTexCoord4fARB", Do(multi::given::<f32, 4>)),
    api!(Opengl32, "glMultiTexCoord4fvARB", multi::behind::<f32, 4>),
    api!(Opengl32, "glMultiTexCoord4iARB", Do(multi::given::<i32, 4>)),
    api!(Opengl32, "glMultiTexCoord4ivARB", multi::behind::<i32, 4>),
    api!(Opengl32, "glMultiTexCoord4sARB", Do(multi::given::<i16, 4>)),
    api!(Opengl32, "glMultiTexCoord4svARB", multi::behind::<i16, 4>),
    api!(Opengl32, "glBlendColor", Do(Command::BlendColor)),
    api!(Opengl32, "glBlendEquation", Do(|(mode,): (GlEnum,)| Command::BlendEquation(mode.0, mode.0))),
    api!(Opengl32, "glBlendEquationSeparate", Do(|(color, alpha): (GlEnum, GlEnum)| Command::BlendEquation(color.0, alpha.0))),
    api!(Opengl32, "glBlendFuncSeparate", Do(|(source, dest, source_alpha, dest_alpha): (GlEnum, GlEnum, GlEnum, GlEnum)| Command::BlendFuncSeparate([source.0, dest.0, source_alpha.0, dest_alpha.0]))),
    api!(Opengl32, "glBindBuffer", buffers::gl_bind_buffer),
    api!(Opengl32, "glBindBufferARB", buffers::gl_bind_buffer),
    api!(Opengl32, "glBufferData", buffers::gl_buffer_data),
    api!(Opengl32, "glBufferDataARB", buffers::gl_buffer_data),
    api!(Opengl32, "glBufferSubData", buffers::gl_buffer_sub_data),
    api!(Opengl32, "glBufferSubDataARB", buffers::gl_buffer_sub_data),
    api!(Opengl32, "glDeleteBuffers", buffers::gl_delete_buffers),
    api!(Opengl32, "glDeleteBuffersARB", buffers::gl_delete_buffers),
    api!(Opengl32, "glGenBuffers", buffers::gl_gen_buffers),
    api!(Opengl32, "glGenBuffersARB", buffers::gl_gen_buffers),
    api!(Opengl32, "glGetBufferParameteriv", buffers::gl_get_buffer_parameter),
    api!(Opengl32, "glGetBufferParameterivARB", buffers::gl_get_buffer_parameter),
    api!(Opengl32, "glGetBufferPointerv", buffers::gl_get_buffer_pointer),
    api!(Opengl32, "glGetBufferPointervARB", buffers::gl_get_buffer_pointer),
    api!(Opengl32, "glGetBufferSubData", buffers::gl_get_buffer_sub_data),
    api!(Opengl32, "glGetBufferSubDataARB", buffers::gl_get_buffer_sub_data),
    api!(Opengl32, "glIsBuffer", buffers::gl_is_buffer),
    api!(Opengl32, "glIsBufferARB", buffers::gl_is_buffer),
    api!(Opengl32, "glMapBuffer", buffers::gl_map_buffer),
    api!(Opengl32, "glMapBufferARB", buffers::gl_map_buffer),
    api!(Opengl32, "glUnmapBuffer", buffers::gl_unmap_buffer),
    api!(Opengl32, "glUnmapBufferARB", buffers::gl_unmap_buffer),
    api!(Opengl32, "glBlitFramebuffer", Do(blit_order)),
    api!(Opengl32, "glBlitFramebufferEXT", Do(blit_order)),
    api!(Opengl32, "glGenFramebuffers", narrow pure(fbo) calls::gen_framebuffers),
    api!(Opengl32, "glGenFramebuffersEXT", narrow pure(fbo) calls::gen_framebuffers),
    api!(Opengl32, "glDeleteFramebuffers", narrow pure(fbo) calls::delete_framebuffers),
    api!(Opengl32, "glDeleteFramebuffersEXT", narrow pure(fbo) calls::delete_framebuffers),
    api!(Opengl32, "glBindFramebuffer", narrow pure(fbo) calls::bind_framebuffer),
    api!(Opengl32, "glBindFramebufferEXT", narrow pure(fbo) calls::bind_framebuffer),
    api!(Opengl32, "glIsFramebuffer", narrow pure(fbo) calls::is_framebuffer),
    api!(Opengl32, "glIsFramebufferEXT", narrow pure(fbo) calls::is_framebuffer),
    api!(Opengl32, "glCheckFramebufferStatus", narrow pure(fbo) calls::check_status),
    api!(Opengl32, "glCheckFramebufferStatusEXT", narrow pure(fbo) calls::check_status),
    api!(Opengl32, "glFramebufferTexture2D", narrow pure(fbo) calls::texture_2d),
    api!(Opengl32, "glFramebufferTexture2DEXT", narrow pure(fbo) calls::texture_2d),
    api!(Opengl32, "glFramebufferRenderbuffer", narrow pure(fbo) calls::framebuffer_renderbuffer),
    api!(Opengl32, "glFramebufferRenderbufferEXT", narrow pure(fbo) calls::framebuffer_renderbuffer),
    api!(Opengl32, "glGetFramebufferAttachmentParameteriv", narrow pure(fbo) calls::attachment_parameter),
    api!(Opengl32, "glGetFramebufferAttachmentParameterivEXT", narrow pure(fbo) calls::attachment_parameter),
    api!(Opengl32, "glGenRenderbuffers", narrow pure(fbo) calls::gen_renderbuffers),
    api!(Opengl32, "glGenRenderbuffersEXT", narrow pure(fbo) calls::gen_renderbuffers),
    api!(Opengl32, "glDeleteRenderbuffers", narrow pure(fbo) calls::delete_renderbuffers),
    api!(Opengl32, "glDeleteRenderbuffersEXT", narrow pure(fbo) calls::delete_renderbuffers),
    api!(Opengl32, "glBindRenderbuffer", narrow pure(fbo) calls::bind_renderbuffer),
    api!(Opengl32, "glBindRenderbufferEXT", narrow pure(fbo) calls::bind_renderbuffer),
    api!(Opengl32, "glIsRenderbuffer", narrow pure(fbo) calls::is_renderbuffer),
    api!(Opengl32, "glIsRenderbufferEXT", narrow pure(fbo) calls::is_renderbuffer),
    api!(Opengl32, "glRenderbufferStorage", narrow pure(fbo) calls::renderbuffer_storage),
    api!(Opengl32, "glRenderbufferStorageEXT", narrow pure(fbo) calls::renderbuffer_storage),
    api!(Opengl32, "glGetRenderbufferParameteriv", narrow pure(fbo) calls::renderbuffer_parameter),
    api!(Opengl32, "glGetRenderbufferParameterivEXT", narrow pure(fbo) calls::renderbuffer_parameter),
    api!(Opengl32, "glCreateShader", narrow pure(glsl) shaders::create_shader),
    api!(Opengl32, "glCreateProgram", narrow pure(glsl) shaders::create_program),
    api!(Opengl32, "glDeleteShader", narrow pure(glsl) shaders::delete_shader),
    api!(Opengl32, "glDeleteProgram", narrow pure(glsl) shaders::delete_program),
    api!(Opengl32, "glIsShader", narrow pure(glsl) shaders::is_shader),
    api!(Opengl32, "glIsProgram", narrow pure(glsl) shaders::is_program),
    api!(Opengl32, "glShaderSource", narrow pure(glsl) shaders::shader_source),
    api!(Opengl32, "glGetShaderSource", narrow pure(glsl) shaders::get_shader_source),
    api!(Opengl32, "glGetShaderInfoLog", narrow pure(glsl) shaders::shader_log),
    api!(Opengl32, "glGetProgramInfoLog", narrow pure(glsl) shaders::program_log),
    api!(Opengl32, "glGetShaderiv", narrow pure(glsl) shaders::get_shader),
    api!(Opengl32, "glGetProgramiv", narrow pure(glsl) shaders::get_program),
    api!(Opengl32, "glAttachShader", narrow pure(glsl) shaders::attach_shader),
    api!(Opengl32, "glDetachShader", narrow pure(glsl) shaders::detach_shader),
    api!(Opengl32, "glGetAttachedShaders", narrow pure(glsl) shaders::attached_shaders),
    api!(Opengl32, "glLinkProgram", narrow pure(glsl) shaders::link_program),
    api!(Opengl32, "glValidateProgram", narrow pure(glsl) shaders::validate_program),
    api!(Opengl32, "glUseProgram", uniforms::gl_use_program),
    api!(Opengl32, "glGetUniformLocation", narrow pure(glsl) shaders::uniform_location),
    api!(Opengl32, "glUniform1f", Do(uniforms::floats::<1>)),
    api!(Opengl32, "glUniform2f", Do(uniforms::floats::<2>)),
    api!(Opengl32, "glUniform3f", Do(uniforms::floats::<3>)),
    api!(Opengl32, "glUniform4f", Do(uniforms::floats::<4>)),
    api!(Opengl32, "glUniform1fv", uniforms::behind::<1>),
    api!(Opengl32, "glUniform2fv", uniforms::behind::<2>),
    api!(Opengl32, "glUniform3fv", uniforms::behind::<3>),
    api!(Opengl32, "glUniform4fv", uniforms::behind::<4>),
    api!(Opengl32, "glUniform1i", uniforms::integer),
    api!(Opengl32, "glUniform1iv", uniforms::integers_behind),
    api!(Opengl32, "glUniformMatrix2fv", uniforms::matrix::<2, 4>),
    api!(Opengl32, "glUniformMatrix3fv", uniforms::matrix::<3, 9>),
    api!(Opengl32, "glUniformMatrix4fv", uniforms::matrix::<4, 16>),
    api!(Opengl32, "glCompileShader", gl_compile_shader),
];

/// [`ENTRIES`] の中の、2.x の関数の始まり。
const MODERN: usize = 12;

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

/// `glBlitFramebuffer(srcX0, srcY0, srcX1, srcY1, dstX0, dstY0, dstX1, dstY1, mask, filter)` の引数。
type BlitArgs = (Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord, GlBits, GlEnum);

/// 引数から呼び出しを作る。
const fn blit_order((Coord(left), Coord(bottom), Coord(right), Coord(top), Coord(x0), Coord(y0), Coord(x1), Coord(y1), GlBits(mask), GlEnum(filter)): BlitArgs) -> Order {
    Order::Blit(Blit { from: Corners { left, bottom, right, top }, to: Corners { left: x0, bottom: y0, right: x1, top: y1 }, mask, filter })
}
