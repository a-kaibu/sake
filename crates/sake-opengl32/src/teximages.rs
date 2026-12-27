//! テクスチャの画像の関数 (glTexImage・glTexSubImage・glCopyTexImage・glCopyTexSubImage・glGetTexImage)。

use sake_geom::Span;
use sake_gl::texture::level::At;
use sake_gl::texture::upload::Elements;
use sake_gl::texture::upload::Spot;
use sake_num::{Absent, OrAbsent};
use sake_gl::error::GlError;
use sake_gl::frame::copy::window_rows;
use sake_gl::state::Area;
use sake_gl::image::{Image, Packing};
use sake_gl::context::Context;
use sake_gl::number::{index, word};
use sake_gl::order::{NewLevel, OldLevel, Order};
use sake_gl::texture::Target;
use sake_gl::texture::level::{Keep, Level, Offered};
use sake_gl::texture::level::{Base, Reading};
use sake_gl::texture::upload::{Part, Place, Rect, Shown, Size, Whole};
use sake_gl::pixel::Store;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use crate::cases::Opengl32Case;
use sake::win::args::{Coord, Extent, GlEnum, GlInt};
use sake::win::ctx::Ctx;

use super::Opengl32;
use super::commands::Do;
use super::images::{Pixels, bytes_of, drafted, hurried_bytes, pixels_at, place, write_part};
use super::orders::submit;
use super::paint::{Touch, checked, on_surface};
use super::query::{ask, ask_both};

mod copy;

pub(super) use copy::{copy_part, copy_whole};
use copy::{given_part, given_whole};

/// テクスチャの画像の関数。
pub static APIS: [Api; 9] = [
    api!(Opengl32, "glCopyTexImage1D", Do(|(GlEnum(word), GlInt(level), GlEnum(internal), Coord(x), Coord(y), Extent(width), GlInt(border)): (GlEnum, GlInt, GlEnum, Coord, Coord, Extent, GlInt)| Order::CopyTexture(line(word, level, internal, (width, border)), [x, y]))),
    api!(Opengl32, "glCopyTexImage2D", Do(|(GlEnum(word), GlInt(level), GlEnum(internal), Coord(x), Coord(y), Extent(width), Extent(height), GlInt(border)): (GlEnum, GlInt, GlEnum, Coord, Coord, Extent, Extent, GlInt)| Order::CopyTexture(NewLevel { target: Target::Plane, word, level, internal, size: Size { width, height, border } }, [x, y]))),
    api!(Opengl32, "glCopyTexSubImage1D", Do(|(GlEnum(word), GlInt(level), GlInt(to), Coord(x), Coord(y), Extent(width)): (GlEnum, GlInt, GlInt, Coord, Coord, Extent)| Order::CopyTexturePart(piece(word, level, to, width), [x, y]))),
    api!(Opengl32, "glCopyTexSubImage2D", Do(|(GlEnum(word), GlInt(level), GlInt(left), GlInt(bottom), Coord(x), Coord(y), Extent(width), Extent(height)): (GlEnum, GlInt, GlInt, GlInt, Coord, Coord, Extent, Extent)| Order::CopyTexturePart(OldLevel { target: Target::Plane, word, level, rect: Rect { x: left, y: bottom, width, height } }, [x, y]))),
    api!(Opengl32, "glGetTexImage", gl_get_tex_image),
    api!(Opengl32, "glTexImage1D", gl_tex_image_1d),
    api!(Opengl32, "glTexImage2D", gl_tex_image_2d),
    api!(Opengl32, "glTexSubImage1D", gl_tex_sub_image_1d),
    api!(Opengl32, "glTexSubImage2D", gl_tex_sub_image_2d),
];

/// 下の行からの、行ごとの色。
type Texels = Vec<Vec<[f32; 4]>>;

/// 画像の一行の、読んだバイトと、一ビットの画像の初めの画素の位置。
pub(super) type Line = (Vec<u8>, u8);

/// 持ち方が `keep` の段へ渡す、画素が `from` の画像 `image` の、下からの行のバイト。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation の答え
/// - 後: 下の行からのバイト @test(sake::guests gltexel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &Image, Keep, &Pixels) -> Result<Result<Vec<Line>, Reply>, End>)]
pub(super) fn lines_at(ctx: &mut Ctx<'_, '_, Opengl32>, image: &Image, keep: Keep, from: &Pixels<'_>) -> Result<Result<Vec<Line>, Reply>, End> {
    let store = from.store();
    let (order, mut rows) = (ask(ctx, |context| Ok(context.hurried(image, keep))).flatten(), Vec::new());
    for row in 0..if image.width == 0 { 0 } else { image.height } {
        let piece = image.piece(&store, row, Span { start: 0, len: image.width });
        let read = match &order {
            Some(order) => hurried_bytes(ctx, from, &piece, order)?,
            None => match bytes_of(ctx, from, &piece, image.unit(true))? {
                (bytes, None) => Ok(bytes),
                (_, Some(reply)) => Err(reply),
            },
        };
        match read {
            Ok(bytes) => rows.push((bytes, piece.bit)),
            Err(reply) => return Ok(Err(reply)),
        }
    }
    Ok(Ok(rows))
}

/// 行 `lines` の、画素の変え方を通した色。
///
/// # 契約
/// - 後: 下の行からの色 @test(sake::guests gltexel::the_default_host_matches_windows)
pub(super) fn colors_of(context: &Context, image: &Image, store: &Store, lines: &[Line]) -> Texels {
    lines.iter().map(|(bytes, bit)| context.change().texels(image, store, bytes, *bit, image.width)).collect()
}

/// 番号の面の番号から、幅と高さが `size` の画素の色を作る使い方で、`api` を止める。
///
/// # 契約
/// - 拒む: 画素が有り、[`sake_gl::context::Context::takes_numbers`] なら `Unsupported`
/// - 後: 他の使い方では何もしない @test(sake-gl texture::upload::tests::numbers_of_index_surfaces_are_told) @test(sake::guests gltexel::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 断る使い方で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, Option<&Image>, (u32, u32)) -> Result<(), End>)]
fn colored(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, image: Option<&Image>, (width, height): (u32, u32)) -> Result<(), End> {
    let numbered = width != 0 && height != 0 && ask(ctx, |context| Ok(context.takes_numbers(image))) == Some(true);
    if numbered { Err(unsupported(api, Opengl32Case::NumberedTexels)) } else { Ok(()) }
}

/// 画像 `from` (形式と型は `kind`) を、新しい段 `new` にする (glTexImage)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation
/// - 後: いつも 0。引数の誤りは [`Whole::given`]。確かめるだけの先は画像を読まない。NULL の画像の画素は 0 @test(sake::guests gltexel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, NewLevel, [u32; 2], Option<&Pixels>) -> Result<Reply, End>)]
pub(super) fn load(ctx: &mut Ctx<'_, '_, Opengl32>, NewLevel { target, word, level, internal, size }: NewLevel, kind: [u32; 2], from: Option<&Pixels<'_>>) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let Some((whole, image)) = ask(ctx, |context| {
        context.outside()?;
        // 画素の変え方は、引数を断る前に確かめる。
        context.settle_transfer();
        Whole::given(target, Spot { word, level }, internal, size, kind.into())
    }) else { return done };
    let mut lines = Vec::new();
    if let Some(from) = from.filter(|_| matches!(whole.place, Place::Bound(_))) {
        colored(ctx, match target { Target::Line => "glTexImage1D", Target::Plane => "glTexImage2D" }, Some(&image), (whole.looks.width, whole.looks.height))?;
        match lines_at(ctx, &image, whole.looks.internal.keep, from)? {
            Ok(read) => lines = read,
            Err(reply) => return Ok(reply),
        }
    }
    let store = from.map(Pixels::store).absent(Absent::Omitted, Store::START);
    ask_both(ctx, |context, shared| {
        context.settle_transfer();
        match whole.place {
            Place::Proxy(proxy) => context.try_texture(proxy, &whole),
            Place::Bound(target) => {
                let level = if whole.looks.internal.base == Base::Index {
                    numbered_level(context, &whole, &image, &store, &lines)
                } else {
                    filled(&whole, &colors_of(context, &image, &store, &lines), context.offered(Some(&image)))
                };
                context.load_texture(shared, target, &whole, level);
            }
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
        level.put(At { column: 0, row }, colors, given);
    }
    level
}

/// 行 `lines` の番号の、番号の段 `whole` の画像。
///
/// # 契約
/// - 後: 行の無い所は 0 @test(sake::guests glpalidx::the_default_host_matches_windows)
fn numbered_level(context: &Context, whole: &Whole, image: &Image, store: &Store, lines: &[Line]) -> Level {
    let mut level = Level::new(whole.looks);
    for (row, (bytes, bit)) in (0..).zip(lines) {
        level.put_indices(At { column: 0, row }, &context.change().indices(image, store, bytes, *bit, image.width));
    }
    level
}

/// 画像 `from` (形式と型は `kind`) で、段の一部を替える (glTexSubImage)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation
/// - 後: いつも 0。引数の誤りは [`sake_gl::context::Context::given_part`] @test(sake::guests gltexel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, OldLevel, [u32; 2], &Pixels) -> Result<Reply, End>)]
pub(super) fn replace(ctx: &mut Ctx<'_, '_, Opengl32>, OldLevel { target, word, level, rect }: OldLevel, kind: [u32; 2], from: &Pixels<'_>) -> Result<Reply, End> {
    let part = ask_both(ctx, |context, shared| {
        context.outside()?;
        context.given_part(shared, target, Spot { word, level }, rect, kind.into())
    });
    let Some((part, image)) = part else { return Ok(Reply::Return(0)) };
    colored(ctx, match target { Target::Line => "glTexSubImage1D", Target::Plane => "glTexSubImage2D" }, Some(&image), (part.width, part.height))?;
    let lines = match lines_at(ctx, &image, part.keep, from)? {
        Ok(lines) => lines,
        Err(reply) => return Ok(reply),
    };
    let store = from.store();
    ask_both(ctx, |context, shared| {
        context.settle_transfer();
        if part.indexed {
            for (row, (bytes, bit)) in (0..).zip(&lines) {
                let indices = context.change().indices(&image, &store, bytes, *bit, image.width);
                context.put_texture_indices(shared, &part, row, &indices);
            }
        } else {
            let given = context.offered(Some(&image));
            for (row, colors) in (0..).zip(colors_of(context, &image, &store, &lines)) {
                context.put_texture(shared, &part, row, &colors, given);
            }
        }
        Ok(())
    });
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`given_whole`] の一次元の形 @test(sake::guests gltexel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlEnum, Extent, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_tex_image_1d(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(level), GlEnum(internal), Extent(width), GlInt(border), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlEnum, Extent, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    given_whole(ctx, line(word, level, internal, (width, border)), [format, kind], from)
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`given_whole`] の二次元の形 @test(sake::guests gltexel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlEnum, Extent, Extent, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_tex_image_2d(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(level), GlEnum(internal), Extent(width), Extent(height), GlInt(border), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlEnum, Extent, Extent, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    given_whole(ctx, NewLevel { target: Target::Plane, word, level, internal, size: Size { width, height, border } }, [format, kind], from)
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`given_part`] の一次元の形 @test(sake::guests gltexel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, Coord, Extent, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_tex_sub_image_1d(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(level), Coord(x), Extent(width), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, Coord, Extent, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    given_part(ctx, piece(word, level, x, width), [format, kind], from)
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`given_part`] の二次元の形 @test(sake::guests gltexel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, Coord, Coord, Extent, Extent, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_tex_sub_image_2d(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(level), Coord(x), Coord(y), Extent(width), Extent(height), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, Coord, Coord, Extent, Extent, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    given_part(ctx, OldLevel { target: Target::Plane, word, level, rect: Rect { x, y, width, height } }, [format, kind], from)
}

/// 一次元の新しい段。
///
/// # 契約
/// - 後: 高さが 1 で縁の無い行 @test(sake::guests gltexel::the_default_host_matches_windows)
const fn line(word: u32, level: i32, internal: u32, (width, border): (i32, i32)) -> NewLevel {
    NewLevel { target: Target::Line, word, level, internal, size: Size { width, height: 1, border } }
}

/// 一次元の段の一部。
///
/// # 契約
/// - 後: 高さが 1 の所 @test(sake::guests gltexel::the_default_host_matches_windows)
const fn piece(word: u32, level: i32, x: i32, width: i32) -> OldLevel {
    OldLevel { target: Target::Line, word, level, rect: Rect { x, y: 0, width, height: 1 } }
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。引数の誤りは [`sake_gl::context::Context::shown_texture`]、他は段の画像を glPixelStore の並びで書く @test(sake::guests gltexel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_get_tex_image(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlInt(level), GlEnum(format), GlEnum(kind), out): (GlEnum, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let made = ask_both(ctx, |context, shared| {
        let (level, palette, image) = match context.shown_texture(shared, Spot { word: target, level }, Elements { format, kind })? {
            Shown::Empty => return Ok(Some(Vec::new())),
            Shown::Past => return Ok(None),
            Shown::Read(level, palette, image) => (level, palette, image),
        };
        let Packing::Elements(element) = image.packing else { return Ok(Some(Vec::new())) };
        let (store, reading) = (context.pack, Reading { palette, ..context.reading() });
        let rows = (0..if image.width == 0 { 0 } else { image.height }).map(|row| {
            let piece = image.piece(&store, row, Span { start: 0, len: image.width });
            let mut bytes = vec![0; index(word(piece.len))];
            level.read(&reading, &image.format, element, store.swap, row, &mut bytes);
            (piece, bytes, image.unit(false))
        });
        Ok(Some(rows.collect::<Vec<_>>()))
    });
    let Some(made) = made.absent_with(Absent::Unset, || Some(Vec::new())) else { return Err(unsupported("glGetTexImage", Opengl32Case::IndexPastTable)) };
    for (piece, bytes, unit) in made {
        if let Some(reply) = write_part(ctx, place(out, &piece), &bytes, unit)? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(0))
}
