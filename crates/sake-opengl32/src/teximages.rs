//! テクスチャの画像の関数 (glTexImage・glTexSubImage・glCopyTexImage・glCopyTexSubImage・glGetTexImage)。

use sake_num::{Absent, OrAbsent};
use sake_gl::frame::copy::window_colors;
use sake_gl::image::{Image, Packing};
use sake_gl::number::{index, word};
use sake_gl::pixel::Store;
use sake_gl::texture::Target;
use sake_gl::texture::level::{Keep, Level, Offered};
use sake_gl::texture::upload::{Part, Place, Rect, Size, Whole};

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use crate::cases::Opengl32Case;
use sake::win::args::{GlEnum, GlInt};
use sake::win::ctx::Ctx;

use super::Opengl32;
use super::contexts::Stage;
use super::images::{bytes_of, hurried_bytes, place, write_part};
use super::paint::{Touch, checked, on_surface};
use super::query::{ask, ask_both};

/// テクスチャの画像の関数。
pub static APIS: [Api; 9] = [
    api!(Opengl32, "glCopyTexImage1D", gl_copy_tex_image_1d),
    api!(Opengl32, "glCopyTexImage2D", gl_copy_tex_image_2d),
    api!(Opengl32, "glCopyTexSubImage1D", gl_copy_tex_sub_image_1d),
    api!(Opengl32, "glCopyTexSubImage2D", gl_copy_tex_sub_image_2d),
    api!(Opengl32, "glGetTexImage", gl_get_tex_image),
    api!(Opengl32, "glTexImage1D", gl_tex_image_1d),
    api!(Opengl32, "glTexImage2D", gl_tex_image_2d),
    api!(Opengl32, "glTexSubImage1D", gl_tex_sub_image_1d),
    api!(Opengl32, "glTexSubImage2D", gl_tex_sub_image_2d),
];

/// 下の行からの、行ごとの色。
type Texels = Vec<Vec<[f32; 4]>>;

/// 持ち方が `keep` の段へ渡す、番地 `from` の画像 `image` の色の行。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation の答え
/// - 後: 下の行からの、画素の変え方を通した色 @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &Image, Keep, &Store, Va) -> Result<Result<Texels, Reply>, End>)]
fn texels_at(ctx: &mut Ctx<'_, '_, Opengl32>, image: &Image, keep: Keep, store: &Store, from: Va) -> Result<Result<Texels, Reply>, End> {
    let (order, mut rows) = (ask(ctx, |context| Ok(context.hurried(image, keep))).flatten(), Vec::new());
    for row in 0..if image.width == 0 { 0 } else { image.height } {
        let piece = image.piece(store, row, 0, image.width);
        let read = match &order {
            Some(order) => hurried_bytes(ctx, from, &piece, order)?,
            None => match bytes_of(ctx, from, &piece, image.unit(true))? {
                (bytes, None) => Ok(bytes),
                (_, Some(reply)) => Err(reply),
            },
        };
        let bytes = match read {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(Err(reply)),
        };
        rows.extend(ask(ctx, |context| Ok(context.change().texels(image, store, &bytes, piece.bit, image.width))));
    }
    Ok(Ok(rows))
}

/// 新しい段の引数。
struct New {
    /// 種類。
    target: Target,
    /// 先の語。
    word: u32,
    /// 段の番号。
    level: i32,
    /// 中の形式の語。
    internal: u32,
    /// 大きさ。
    size: Size,
}

/// 番号の面の番号から、幅と高さが `size` の画素の色を作る使い方で、`api` を止める。
///
/// # 契約
/// - 拒む: 画素が有り、[`sake_gl::context::Context::takes_numbers`] なら `Unsupported`
/// - 後: 他の使い方では何もしない @test(sake-gl texture::upload::tests::numbers_of_index_surfaces_are_told) @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 断る使い方で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, Option<&Image>, (u32, u32)) -> Result<(), End>)]
fn colored(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, image: Option<&Image>, (width, height): (u32, u32)) -> Result<(), End> {
    let numbered = width != 0 && height != 0 && ask(ctx, |context| Ok(context.takes_numbers(image))) == Some(true);
    if numbered { Err(unsupported(api, Opengl32Case::NumberedTexels)) } else { Ok(()) }
}

/// ゲストの画像 `from` (形式と型は `kind`) を、新しい段 `new` にする (glTexImage)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation
/// - 後: いつも 0。引数の誤りは [`Whole::given`]。確かめるだけの先は画像を読まない。NULL の画像の画素は 0 @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, New, (u32, u32), Va) -> Result<Reply, End>)]
fn load(ctx: &mut Ctx<'_, '_, Opengl32>, New { target, word, level, internal, size }: New, kind: (u32, u32), from: Va) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let Some((whole, image, store)) = ask(ctx, |context| {
        context.outside()?;
        // 画素の変え方は、引数を断る前に確かめる。
        context.settle_transfer();
        Whole::given(target, word, level, internal, size, kind).map(|(whole, image)| (whole, image, context.unpack))
    }) else { return done };
    let rows = if matches!(whole.place, Place::Proxy(_)) || from.get() == 0 {
        Vec::new()
    } else {
        colored(ctx, match target { Target::Line => "glTexImage1D", Target::Plane => "glTexImage2D" }, Some(&image), (whole.looks.width, whole.looks.height))?;
        match texels_at(ctx, &image, whole.looks.internal.keep, &store, from)? {
            Ok(rows) => rows,
            Err(reply) => return Ok(reply),
        }
    };
    ask_both(ctx, |context, shared| {
        context.settle_transfer();
        match whole.place {
            Place::Proxy(proxy) => context.try_texture(proxy, &whole),
            Place::Bound(target) => context.load_texture(shared, target, &whole, filled(&whole, &rows, context.offered(Some(&image)))),
        }
        Ok(())
    });
    done
}

/// 行 `rows` の色の、段 `whole` の画像。
///
/// # 契約
/// - 後: 行の無い所は 0 @test(sake::guests gltexel::the_default_host_matches_windows)
fn filled(whole: &Whole, rows: &[Vec<[f32; 4]>], given: Offered) -> Level {
    let mut level = Level::new(whole.looks);
    for (row, colors) in (0..).zip(rows) {
        level.put(0, row, colors, given);
    }
    level
}

/// ゲストの画像 `from` (形式と型は `kind`) で、段 `at` の一部 `rect` を替える (glTexSubImage)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation
/// - 後: いつも 0。引数の誤りは [`sake_gl::context::Context::given_part`] @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Target, (u32, i32), Rect, (u32, u32), Va) -> Result<Reply, End>)]
fn replace(ctx: &mut Ctx<'_, '_, Opengl32>, target: Target, at: (u32, i32), rect: Rect, kind: (u32, u32), from: Va) -> Result<Reply, End> {
    let part = ask_both(ctx, |context, shared| {
        context.outside()?;
        context.given_part(shared, target, at, rect, kind).map(|(part, image)| (part, image, context.unpack))
    });
    let Some((part, image, store)) = part else { return Ok(Reply::Return(0)) };
    colored(ctx, match target { Target::Line => "glTexSubImage1D", Target::Plane => "glTexSubImage2D" }, Some(&image), (part.width, part.height))?;
    let rows = match texels_at(ctx, &image, part.keep, &store, from)? {
        Ok(rows) => rows,
        Err(reply) => return Ok(reply),
    };
    ask_both(ctx, |context, shared| {
        context.settle_transfer();
        let given = context.offered(Some(&image));
        for (row, colors) in (0..).zip(&rows) {
            context.put_texture(shared, &part, row, colors, given);
        }
        Ok(())
    });
    Ok(Reply::Return(0))
}

/// 面の `corner` からの画素を、新しい段 `new` にする (glCopyTexImage)。
///
/// # 契約
/// - 拒む: 描く先の画素を読めなければ `End`
/// - 後: いつも 0。引数の誤りは [`Whole::copied`] @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読む途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, New, (i32, i32)) -> Result<Reply, End>)]
fn copy_whole(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, New { target, word, level, internal, size }: New, corner: (i32, i32)) -> Result<Reply, End> {
    if let Some(whole) = checked(ctx, |_| Whole::copied(target, word, level, internal, size)) {
        colored(ctx, api, None, (whole.looks.width, whole.looks.height))?;
        on_surface(ctx, api, Touch::Read, |stage| {
            stage.context.settle_transfer();
            let rows = window_rows(&stage, corner, (whole.looks.width, whole.looks.height));
            stage.context.load_texture(stage.shared, target, &whole, filled(&whole, &rows, stage.context.offered(None)));
        })?;
    }
    Ok(Reply::Return(0))
}

/// 面の `corner` からの、幅と高さが `size` の画素の色。
///
/// # 契約
/// - 後: 下の行からの色 @test(sake::guests gltexel::the_default_host_matches_windows)
fn window_rows(Stage { context, frame, .. }: &Stage<'_>, (x, y): (i32, i32), (width, height): (u32, u32)) -> Texels {
    (0..height).map(|row| window_colors(frame, &context.groups, &context.maps, (x, y.saturating_add_unsigned(row)), width)).collect()
}

/// 面の `corner` からの画素で、段 `at` の一部 `rect` を替える (glCopyTexSubImage)。
///
/// # 契約
/// - 拒む: 描く先の画素を読めなければ `End`
/// - 後: いつも 0。引数の誤りは [`sake_gl::context::Context::texture_part`] @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く先を読む途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, Target, (u32, i32), Rect, (i32, i32)) -> Result<Reply, End>)]
fn copy_part(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, target: Target, (word, level): (u32, i32), rect: Rect, corner: (i32, i32)) -> Result<Reply, End> {
    let part = ask_both(ctx, |context, shared| {
        context.outside()?;
        context.texture_part(shared, target, word, level, rect)
    });
    if let Some(part) = part {
        colored(ctx, api, None, (part.width, part.height))?;
        on_surface(ctx, api, Touch::Read, |stage| {
            let Part { width, height, .. } = part;
            stage.context.settle_transfer();
            let given = stage.context.offered(None);
            for (row, colors) in (0..).zip(window_rows(&stage, corner, (width, height))) {
                stage.context.put_texture(stage.shared, &part, row, &colors, given);
            }
        })?;
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`load`] の一次元の形 @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlEnum, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_tex_image_1d(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(level), GlEnum(internal), GlInt(width), GlInt(border), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlEnum, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    load(ctx, New { target: Target::Line, word, level, internal, size: Size { width, height: 1, border } }, (format, kind), from)
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`load`] の二次元の形 @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlEnum, GlInt, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_tex_image_2d(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(level), GlEnum(internal), GlInt(width), GlInt(height), GlInt(border), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlEnum, GlInt, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    load(ctx, New { target: Target::Plane, word, level, internal, size: Size { width, height, border } }, (format, kind), from)
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`replace`] の一次元の形 @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_tex_sub_image_1d(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(level), GlInt(x), GlInt(width), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    replace(ctx, Target::Line, (word, level), Rect { x, y: 0, width, height: 1 }, (format, kind), from)
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`replace`] の二次元の形 @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlInt, GlInt, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_tex_sub_image_2d(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(level), GlInt(x), GlInt(y), GlInt(width), GlInt(height), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlInt, GlInt, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    replace(ctx, Target::Plane, (word, level), Rect { x, y, width, height }, (format, kind), from)
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`copy_whole`] の一次元の形 @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlEnum, GlInt, GlInt, GlInt, GlInt)) -> Result<Reply, End>)]
fn gl_copy_tex_image_1d(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(level), GlEnum(internal), GlInt(x), GlInt(y), GlInt(width), GlInt(border)): (GlEnum, GlInt, GlEnum, GlInt, GlInt, GlInt, GlInt)) -> Result<Reply, End> {
    copy_whole(ctx, "glCopyTexImage1D", New { target: Target::Line, word, level, internal, size: Size { width, height: 1, border } }, (x, y))
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`copy_whole`] の二次元の形 @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlEnum, GlInt, GlInt, GlInt, GlInt, GlInt)) -> Result<Reply, End>)]
fn gl_copy_tex_image_2d(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(level), GlEnum(internal), GlInt(x), GlInt(y), GlInt(width), GlInt(height), GlInt(border)): (GlEnum, GlInt, GlEnum, GlInt, GlInt, GlInt, GlInt, GlInt)) -> Result<Reply, End> {
    copy_whole(ctx, "glCopyTexImage2D", New { target: Target::Plane, word, level, internal, size: Size { width, height, border } }, (x, y))
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`copy_part`] の一次元の形 @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlInt, GlInt, GlInt, GlInt)) -> Result<Reply, End>)]
fn gl_copy_tex_sub_image_1d(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(level), GlInt(to), GlInt(x), GlInt(y), GlInt(width)): (GlEnum, GlInt, GlInt, GlInt, GlInt, GlInt)) -> Result<Reply, End> {
    copy_part(ctx, "glCopyTexSubImage1D", Target::Line, (word, level), Rect { x: to, y: 0, width, height: 1 }, (x, y))
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`copy_part`] の二次元の形 @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlInt, GlInt, GlInt, GlInt, GlInt, GlInt)) -> Result<Reply, End>)]
fn gl_copy_tex_sub_image_2d(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(level), GlInt(left), GlInt(bottom), GlInt(x), GlInt(y), GlInt(width), GlInt(height)): (GlEnum, GlInt, GlInt, GlInt, GlInt, GlInt, GlInt, GlInt)) -> Result<Reply, End> {
    copy_part(ctx, "glCopyTexSubImage2D", Target::Plane, (word, level), Rect { x: left, y: bottom, width, height }, (x, y))
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。引数の誤りは [`sake_gl::context::Context::shown_texture`]、他は段の画像を glPixelStore の並びで書く @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_get_tex_image(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlInt(level), GlEnum(format), GlEnum(kind), out): (GlEnum, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let made = ask_both(ctx, |context, shared| {
        let Some((level, image)) = context.shown_texture(shared, target, level, (format, kind))? else { return Ok(Vec::new()) };
        let Packing::Elements(element) = image.packing else { return Ok(Vec::new()) };
        let (store, reading) = (context.pack, context.reading());
        let rows = (0..if image.width == 0 { 0 } else { image.height }).map(|row| {
            let piece = image.piece(&store, row, 0, image.width);
            let mut bytes = vec![0; index(word(piece.len))];
            level.read(&reading, &image.format, element, store.swap, row, &mut bytes);
            (piece, bytes, image.unit(false))
        });
        Ok(rows.collect())
    });
    for (piece, bytes, unit) in made.absent_default(Absent::Unset) {
        if let Some(reply) = write_part(ctx, place(out, &piece), &bytes, unit)? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(0))
}
