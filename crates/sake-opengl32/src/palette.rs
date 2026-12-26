//! 色の表の関数 (GL_EXT_paletted_texture)。wglGetProcAddress が番地を返す。測ったことは guest/glcoltab.golden と guest/glpalidx.golden。

use sake_geom::Span;
use sake_gl::texture::level::At;
use sake_gl::texture::palette::Run;
use sake_gl::texture::palette::Shaped;
use sake_gl::query::Ask;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{GlEnum, GlInt};
use sake::win::ctx::Ctx;
use sake_gl::error::GlError;
use sake_gl::image::{Image, Packing};
use sake_gl::number::{index, word};
use sake_gl::order::{NewTable, OldTable, Order};
use sake_gl::texture::level::Keep;
use sake_gl::texture::palette::{Palette, Rewrite, table_image};
use sake_gl::texture::upload::{Elements, Place};
use sake_gl::value::Value;
use sake_num::{Absent, OrAbsent};

use super::Opengl32;
use super::cases::Opengl32Case;
use super::images::{Pixels, drafted, pixels_at, place, write_part};
use super::orders::submit;
use super::query::{ask, ask_both, store};
use super::teximages::{colors_of, lines_at};

/// 色の数の限り。これより多い表は、置くバイトが 64 MiB を超える。
const MOST: i32 = 1 << 24;

/// 画像 `from` (形式と型は `kind`) の表を、`new` の所に置く (glColorTableEXT)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation。色の数が多すぎれば [`Opengl32Case::TableTooWide`]
/// - 後: いつも 0。引数の誤りは [`sake_gl::context::Context::given_table`]。確かめるだけの先は画像を読まない @test(sake::guests glcoltab::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, NewTable, [u32; 2], Option<&Pixels>) -> Result<Reply, End>)]
pub(super) fn load(ctx: &mut Ctx<'_, '_, Opengl32>, NewTable { word, internal, width }: NewTable, kind: [u32; 2], from: Option<&Pixels<'_>>) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let whole = ask(ctx, |context| {
        context.outside()?;
        context.settle_transfer();
        context.given_table(word, Shaped { internal, width }, Elements::from(kind))
    });
    let Some(whole) = whole else { return done };
    match whole.place {
        Place::Proxy(proxy) => {
            ask(ctx, |context| {
                context.try_table(proxy, whole.shape);
                Ok(())
            });
        }
        Place::Bound(target) => {
            if width > MOST {
                return Err(unsupported("glColorTableEXT", Opengl32Case::TableTooWide));
            }
            let Some(from) = from else { return done };
            let lines = match lines_at(ctx, &whole.image, Keep::Bytes, from)? {
                Ok(lines) => lines,
                Err(reply) => return Ok(reply),
            };
            let store = from.store();
            ask_both(ctx, |context, shared| {
                context.settle_transfer();
                let mut colors = whole.shape.blank();
                let given = context.offered(Some(&whole.image));
                for (row, line) in (0..).zip(colors_of(context, &whole.image, &store, &lines)) {
                    colors.put(At { column: 0, row }, &line, given);
                }
                context.load_table(shared, target, Palette::new(whole.shape.word, colors));
                Ok(())
            });
        }
    }
    done
}

/// 画像 `from` (形式と型は `kind`) で、表の一部 `old` を替える (glColorSubTableEXT)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation。表の外に書くなら [`Opengl32Case::TableOutside`]
/// - 後: いつも 0。引数の誤りは [`sake_gl::context::Context::table_part`] @test(sake::guests glcoltab::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, OldTable, [u32; 2], &Pixels) -> Result<Reply, End>)]
pub(super) fn replace(ctx: &mut Ctx<'_, '_, Opengl32>, OldTable { word, start, count }: OldTable, kind: [u32; 2], from: &Pixels<'_>) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let part = ask_both(ctx, |context, shared| {
        context.settle_transfer();
        context.table_part(shared, word, Run { start, count }, Elements::from(kind))
    });
    let (target, start, image) = match part {
        None | Some(Rewrite::Nothing) => return done,
        Some(Rewrite::Outside) => return Err(unsupported("glColorSubTableEXT", Opengl32Case::TableOutside)),
        Some(Rewrite::Put { target, start, image }) => (target, start, image),
    };
    let lines = match lines_at(ctx, &image, Keep::Bytes, from)? {
        Ok(lines) => lines,
        Err(reply) => return Ok(reply),
    };
    let store = from.store();
    ask_both(ctx, |context, shared| {
        context.settle_transfer();
        let given = context.offered(Some(&image));
        for line in colors_of(context, &image, &store, &lines) {
            context.put_table(shared, target, start, &line, given);
        }
        Ok(())
    });
    done
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`load`] を行うか、リストに取っておく @test(sake::guests glcoltab::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
pub(super) fn gl_color_table(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlEnum(internal), GlInt(width), GlEnum(format), GlEnum(kind), from): (GlEnum, GlEnum, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let (new, kind) = (NewTable { word, internal, width }, [format, kind]);
    if matches!(Place::new(word), Ok(Place::Proxy(_))) {
        return submit(ctx, Order::ColorTable(new, kind, None));
    }
    let image = |_: &sake_gl::context::Context| Ok(readable(kind, width));
    match drafted(ctx, from, image)? {
        Ok(Some(kept)) => submit(ctx, Order::ColorTable(new, kind, Some(kept))),
        Ok(None) => match pixels_at(ctx, from) {
            Some(from) => load(ctx, new, kind, Some(&from)),
            None => Ok(Reply::Return(0)),
        },
        Err(reply) => Ok(reply),
    }
}

/// リストに取っておく、形式と型が `kind` で色の数が `count` の画像。
///
/// # 契約
/// - 後: 読めない引数と多すぎる数は、何も読まない画像 @test(sake::guests glcoltab::the_default_host_matches_windows)
fn readable(kind: [u32; 2], count: i32) -> Image {
    match table_image(Elements::from(kind), if count > MOST { 0 } else { count }) {
        Ok(image) => image,
        Err(GlError::InvalidEnum | GlError::InvalidValue | GlError::InvalidOperation | GlError::StackOverflow | GlError::StackUnderflow) => Image::NONE,
    }
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。[`replace`] を行うか、リストに取っておく @test(sake::guests glcoltab::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
pub(super) fn gl_color_sub_table(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(start), GlInt(count), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let (old, kind) = (OldTable { word, start, count }, [format, kind]);
    let image = |_: &sake_gl::context::Context| Ok(readable(kind, count));
    match drafted(ctx, from, image)? {
        Ok(Some(kept)) => submit(ctx, Order::ColorSubTable(old, kind, kept)),
        Ok(None) => match pixels_at(ctx, from) {
            Some(from) => replace(ctx, old, kind, &from),
            None => Ok(Reply::Return(0)),
        },
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 触れられない番地は access violation
/// - 後: いつも 0。引数の誤りは [`sake_gl::context::Context::shown_table`]、他は表の色を glPixelStore の並びで書く @test(sake::guests glcoltab::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
pub(super) fn gl_get_color_table(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlEnum(format), GlEnum(kind), out): (GlEnum, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let made = ask_both(ctx, |context, shared| {
        context.settle_transfer();
        let (colors, image) = context.shown_table(shared, target, Elements::from([format, kind]))?;
        let Packing::Elements(element) = image.packing else { return Ok(None) };
        let (store, reading) = (context.pack, context.reading());
        let piece = image.piece(&store, 0, Span { start: 0, len: image.width });
        let mut bytes = vec![0; index(word(piece.len))];
        colors.read(&reading, &image.format, element, store.swap, 0, &mut bytes);
        Ok(Some((piece, bytes, image.unit(false))))
    });
    if let Some((piece, bytes, unit)) = made.absent(Absent::Unset, None)
        && let Some(reply) = write_part(ctx, place(out, &piece), &bytes, unit)?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

/// 表の値 `name` を型 `T` で書く (glGetColorTableParameter)。
///
/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 表の値。誤りと、文脈の無いときは何も書かない @test(sake::guests glcoltab::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::spec(fn<T>(&mut Ctx<Opengl32>, (GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
pub(super) fn gl_get_color_table_parameter<T: super::query::Written>(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlEnum(name), at): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let values = ask_both(ctx, |context, shared| context.table_value(shared, Ask { of: target, name }).map(|value| vec![Value::Int(value)]));
    store::<T>(ctx, at, values)
}
