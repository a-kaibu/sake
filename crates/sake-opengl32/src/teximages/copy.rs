//! 画面から画像へ写し、渡された画像を受け取る。

use super::*;

/// 面の `corner` からの画素を、新しい段 `new` にする (glCopyTexImage)。
///
/// # 契約
/// - 拒む: 描く先の画素を読めなければ `End`
/// - 後: いつも 0。引数の誤りは [`Whole::copied`] @test(sake::guests gltexel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, NewLevel, [i32; 2]) -> Result<Reply, End>)]
pub(crate) fn copy_whole(ctx: &mut Ctx<'_, '_, Opengl32>, NewLevel { target, word, level, internal, size }: NewLevel, corner: [i32; 2]) -> Result<Reply, End> {
    let api = match target { Target::Line => "glCopyTexImage1D", Target::Plane => "glCopyTexImage2D" };
    if let Some(whole) = checked(ctx, |_| Whole::copied(target, Spot { word, level }, internal, size)) {
        colored(ctx, api, None, (whole.looks.width, whole.looks.height))?;
        on_surface(ctx, api, Touch::Read, |stage| {
            stage.context.settle_transfer();
            let rows = window_rows(stage.frame, &stage.context.groups, &stage.context.maps, Area { x: corner[0], y: corner[1], width: whole.looks.width, height: whole.looks.height });
            stage.context.load_texture(stage.shared, target, &whole, filled(&whole, &rows, stage.context.offered(None)));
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
        colored(ctx, api, None, (part.width, part.height))?;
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

/// 番地 `from` の画像を、新しい段 `new` にする呼び出しを行うか、リストに取っておく。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation
/// - 後: [`load`] の答え。NULL の画像と、確かめるだけの先の画像は読まない @test(sake::guests gllist::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, NewLevel, [u32; 2], Va) -> Result<Reply, End>)]
pub(super) fn given_whole(ctx: &mut Ctx<'_, '_, Opengl32>, new: NewLevel, kind: [u32; 2], from: Va) -> Result<Reply, End> {
    if from.get() == 0 || matches!(Place::new(new.word), Ok(Place::Proxy(_))) {
        return submit(ctx, Order::LoadTexture(new, kind, None));
    }
    // 大きさの決まらない引数はここで誤りになり、他の誤りは、画像を持たずに取っておいて行うときに確かめる。
    let image = |_: &Context| {
        Whole::sizing(&new, kind.into())?;
        match Whole::given(new.target, Spot { word: new.word, level: new.level }, new.internal, new.size, kind.into()) {
            Ok((_, image)) => Ok(image),
            Err(GlError::InvalidEnum | GlError::InvalidValue | GlError::InvalidOperation | GlError::StackOverflow | GlError::StackUnderflow | GlError::OutOfMemory | GlError::InvalidFramebufferOperation) => Ok(Image::NONE),
        }
    };
    match drafted(ctx, from, image)? {
        Ok(Some(kept)) => submit(ctx, Order::LoadTexture(new, kind, Some(kept))),
        Ok(None) => match pixels_at(ctx, from) {
            Some(from) => load(ctx, new, kind, Some(&from)),
            None => Ok(Reply::Return(0)),
        },
        Err(reply) => Ok(reply),
    }
}

/// 番地 `from` の画像で、段の一部 `old` を替える呼び出しを行うか、リストに取っておく。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation
/// - 後: [`replace`] の答え @test(sake::guests gllist::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, OldLevel, [u32; 2], Va) -> Result<Reply, End>)]
pub(super) fn given_part(ctx: &mut Ctx<'_, '_, Opengl32>, old: OldLevel, kind: [u32; 2], from: Va) -> Result<Reply, End> {
    match drafted(ctx, from, |_| old.rect.image(kind.into()))? {
        Ok(Some(kept)) => submit(ctx, Order::PutTexture(old, kind, kept)),
        Ok(None) => match pixels_at(ctx, from) {
            Some(from) => replace(ctx, old, kind, &from),
            None => Ok(Reply::Return(0)),
        },
        Err(reply) => Ok(reply),
    }
}
