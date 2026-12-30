//! 画面から画像へ写し、渡された画像を受け取る。

use sake_geom::Size;
use sake_gl::frame::copy::window_rows;
use sake_gl::order::{NewLevel, OldLevel};
use sake_gl::state::Area;
use sake_gl::texture::Target;
use sake_gl::texture::upload::{Part, Spot, Whole};

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::step::ended;

use super::super::Opengl32;
use super::super::paint::{Touch, checked, on_surface};
use super::super::query::ask_both;

/// 番号の面の文脈で、幅と高さが `size` の画素を番号にする使い方なら、`api` を止める。
///
/// # 契約
/// - 拒む: [`sake_gl::context::Context::colored`] @test(sake-gl texture::upload::tests::numbers_of_index_surfaces_are_told)
fn colored(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, size: Size<u32>) -> Result<(), End> {
    let thread = ctx.thread();
    match ctx.dll_mut().driver.current_state(thread) {
        Some((context, _)) => context.colored(None, size).map_err(|halt| ended(api, halt)),
        None => Ok(()),
    }
}

/// 面の `corner` からの画素を、新しい段 `new` にする (glCopyTexImage)。
///
/// # 契約
/// - 拒む: 描く先の画素を読めなければ `End`
/// - 後: いつも 0。引数の誤りは [`Whole::copied`] @test(sake::guests gltexel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, NewLevel, [i32; 2]) -> Result<Reply, End>)]
pub(crate) fn copy_whole(ctx: &mut Ctx<'_, '_, Opengl32>, NewLevel { target, word, level, internal, size }: NewLevel, corner: [i32; 2]) -> Result<Reply, End> {
    let api = match target { Target::Line => "glCopyTexImage1D", Target::Plane => "glCopyTexImage2D" };
    if let Some(whole) = checked(ctx, |_| Whole::copied(target, Spot { word, level }, internal, size)) {
        colored(ctx, api, Size { width: whole.looks.width, height: whole.looks.height })?;
        on_surface(ctx, api, Touch::Read, |stage| {
            stage.context.settle_transfer();
            let rows = window_rows(stage.frame, &stage.context.groups, &stage.context.maps, Area { x: corner[0], y: corner[1], width: whole.looks.width, height: whole.looks.height });
            stage.context.copy_into(stage.shared, target, &whole, &rows);
        })?;
    }
    Ok(Reply::Return(0))
}

/// 面の `corner` からの画素で、段の一部を替える (glCopyTexSubImage)。
///
/// # 契約
/// - 拒む: 描く先の画素を読めなければ `End`
/// - 後: いつも 0。引数の誤りは [`sake_gl::context::Context::texture_part`] @test(sake::guests gltexel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, OldLevel, [i32; 2]) -> Result<Reply, End>)]
pub(crate) fn copy_part(ctx: &mut Ctx<'_, '_, Opengl32>, OldLevel { target, word, level, rect }: OldLevel, corner: [i32; 2]) -> Result<Reply, End> {
    let api = match target { Target::Line => "glCopyTexSubImage1D", Target::Plane => "glCopyTexSubImage2D" };
    let part = ask_both(ctx, |context, shared| {
        context.outside()?;
        context.copied_part(shared, target, word, level, rect)
    });
    if let Some(part) = part {
        colored(ctx, api, Size { width: part.width, height: part.height })?;
        on_surface(ctx, api, Touch::Read, |stage| {
            let Part { width, height, .. } = part;
            stage.context.settle_transfer();
            let given = stage.context.offered(None);
            for (row, colors) in (0..).zip(window_rows(stage.frame, &stage.context.groups, &stage.context.maps, Area { x: corner[0], y: corner[1], width, height })) {
                stage.context.put_texture(stage.shared, &part, row, &colors, given);
            }
        })?;
    }
    Ok(Reply::Return(0))
}
