//! gluScaleImage と gluBuild*Mipmaps。画像を読んで大きさを変え、ゲストに書くか、テクスチャの段にする。

use sake_mem::guest::Va;
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use crate::driver::calls::Wgl;
use crate::glu::scale::{Extent, LEVEL_TYPE, Refusal, Sheet, Words, image_of, row_piece};
use crate::image::read::Pixels;
use crate::image::{Element, Image, Packing, Piece, PixelFormat};
use crate::order::{Kept, NewLevel, Order, Row};
use crate::pixel::Store;
use crate::render;
use crate::texture::upload::Size;
use crate::texture::{LARGEST, Target};
use crate::view::View;

#[cfg(test)]
mod tests;

const DONE: Answer = Answer::new(0);

/// 失敗を知らせる答え。
const fn refused(refusal: Refusal) -> Result<Answer, Halt> {
    Ok(Answer::new(refusal.code()))
}

/// 負でない幅と高さ。
fn extent(width: i32, height: i32) -> Option<Extent> {
    let (Ok(width), Ok(height)) = (u32::try_from(width), u32::try_from(height)) else { return None };
    Some(Extent { width, height })
}

/// glBegin と glEnd の外で、今の画素の並び (GL_UNPACK_*・GL_PACK_*)。覚えていた GL の誤りは、取り出されて無くなる。
fn stores(view: &mut View<'_>) -> Option<[Store; 2]> {
    view.ask(|context, _| {
        context.outside()?;
        context.ask_error();
        Ok([context.unpack, context.pack])
    })
}

/// 並び `store` の番地 `from` の画像の、一行の一部 `piece` のバイト。触れられない番地は、そこで止まる。
fn bytes_of(guest: &mut Guest<'_>, (store, from): (Store, Va), piece: &Piece, group: u32) -> Result<Vec<u8>, Halt> {
    match Pixels::Guest(store, from, guest).part(piece, group)? {
        (bytes, None) => Ok(bytes),
        (_, Some(halt)) => Err(halt),
    }
}

/// 番地 `from` の画像 `image` を、並び `store` で読む。持てない大きさなら `None`。
fn sheet_at(guest: &mut Guest<'_>, image: &Image, store: Store, from: Va) -> Result<Option<Sheet>, Halt> {
    if (Extent { width: image.width, height: image.height }).values(image.format.parts().len()).is_none() {
        return Ok(None);
    }
    let mut rows = Vec::new();
    for row in 0..image.height {
        let piece = row_piece(image, &store, row);
        rows.push(bytes_of(guest, (store, from), &piece, image.unit(false))?);
    }
    Ok(Some(Sheet::read(image, &store, &rows)))
}

/// gluScaleImage の引数: 形式、入力の幅と高さと型と番地、出力の幅と高さと型と番地。
pub type Scaling = (GlEnum, GlInt, GlInt, GlEnum, Va, GlInt, GlInt, GlEnum, Va);

/// gluScaleImage。大きさのどれかが 0 なら何もしない。
///
/// # Errors
///
/// 触れられない番地。
///
/// # 契約
/// - 後: 0 か [`Refusal::code`] @test(an_image_scaled_to_its_size_is_copied) @test(sake::guests gluimage::the_default_host_matches_windows)
pub fn scale_image(mut view: View<'_>, (GlEnum(format), GlInt(wide), GlInt(high), GlEnum(given), from, GlInt(width), GlInt(height), GlEnum(made), to): Scaling) -> Result<Answer, Halt> {
    if [wide, high, width, height].contains(&0) {
        return Ok(DONE);
    }
    let (Some(source), Some(target)) = (extent(wide, high), extent(width, height)) else { return refused(Refusal::Value) };
    let (source, target) = match (image_of(Words { format, kind: given }, source), image_of(Words { format, kind: made }, target)) {
        (Ok(source), Ok(target)) => (source, target),
        (Err(refusal), _) | (_, Err(refusal)) => return refused(refusal),
    };
    let Some([unpack, pack]) = stores(&mut view) else { return refused(Refusal::Unready) };
    let size = Extent { width: target.width, height: target.height };
    let Some(read) = sheet_at(&mut view.guest, &source, unpack, from)? else { return refused(Refusal::Memory) };
    let Some(scaled) = read.scaled(size) else { return refused(Refusal::Memory) };
    for row in 0..target.height {
        let piece = row_piece(&target, &pack, row);
        let start = piece.address(to);
        // 一画素が一ビットの画像は、他のビットを残すので、今のバイトを読む。
        let old = if target.packing == Packing::Bits { bytes_of(&mut view.guest, (pack, to), &piece, 1)? } else { Vec::new() };
        view.put_whole(start, &scaled.written(&target, &pack, row, &old), target.unit(false))?;
    }
    Ok(DONE)
}

/// gluBuild*Mipmaps の呼び出し。
#[derive(Clone, Copy)]
struct Build {
    /// テクスチャの次元。
    target: Target,
    /// テクスチャの語。
    word: u32,
    /// 中の形式 (成分の数)。
    internal: i32,
    /// 渡す画像の幅と高さ。
    size: [i32; 2],
    /// 形式と型の語。
    kind: [u32; 2],
    /// 画像の番地。
    from: Va,
}

/// 画像を一番近い 2 のべき乗の大きさにして、一画素まで半分にした段を glTexImage で渡す。段の引数の誤りは glTexImage の誤り。
fn build(mut state: Wgl<'_>, Build { target, word, internal, size: [wide, high], kind, from }: Build) -> Result<Answer, Halt> {
    let [format, given] = kind;
    let source = match extent(wide, high) {
        Some(size) if size.width > 0 && size.height > 0 => size,
        Some(_) | None => return refused(Refusal::Value),
    };
    let source = match image_of(Words { format, kind: given }, source) {
        Ok(image) if !matches!(image.format, PixelFormat::DepthComponent | PixelFormat::StencilIndex) => image,
        Ok(_) => return refused(Refusal::Enum),
        Err(refusal) => return refused(refusal),
    };
    let mut view = View { current: state.driver.current_state(state.thread), guest: state.guest.reborrow() };
    let Some([unpack, _]) = stores(&mut view) else { return refused(Refusal::Unready) };
    let whole = Extent { width: source.width, height: source.height };
    let Some(read) = sheet_at(&mut view.guest, &source, unpack, from)? else { return refused(Refusal::Memory) };
    let mut level = read.scaled(whole.rounded(LARGEST));
    let mut levels = Vec::new();
    for number in 0.. {
        let Some(sheet) = level else { break };
        let image = Image { width: sheet.size.width, height: sheet.size.height, packing: Packing::Elements(Element::UnsignedShort), ..source };
        let rows = (0..).zip(sheet.packed(&image)).map(|(row, bytes)| Row { at: row_piece(&image, &Sheet::PACKED, row).at, bytes }).collect();
        let new = NewLevel { target, word, level: number, internal: internal.cast_unsigned(), size: Size { width: image.width.cast_signed(), height: image.height.cast_signed(), border: 0 } };
        levels.push(Order::LoadTexture(new, [format, LEVEL_TYPE], Some(Kept::new(Sheet::PACKED, rows))));
        level = sheet.next();
    }
    match render::run(state, levels) {
        Ok(_) => Ok(DONE),
        Err(refusal) => Err(refusal.halt),
    }
}

/// gluBuild1DMipmaps の引数。
pub type Line = (GlEnum, GlInt, GlInt, GlEnum, GlEnum, Va);

/// gluBuild2DMipmaps の引数。
pub type Plane = (GlEnum, GlInt, GlInt, GlInt, GlEnum, GlEnum, Va);

/// gluBuild1DMipmaps。高さが 1 の一次元の形。
///
/// # Errors
///
/// 触れられない番地と、扱わない使い方。
///
/// # 契約
/// - 後: 0 か [`Refusal::code`] @test(mipmaps_halve_down_to_one_texel) @test(sake::guests gluimage::the_default_host_matches_windows)
pub fn build_line(state: Wgl<'_>, (GlEnum(word), GlInt(internal), GlInt(width), GlEnum(format), GlEnum(kind), from): Line) -> Result<Answer, Halt> {
    build(state, Build { target: Target::Line, word, internal, size: [width, 1], kind: [format, kind], from })
}

/// gluBuild2DMipmaps。
///
/// # Errors
///
/// 触れられない番地と、扱わない使い方。
///
/// # 契約
/// - 後: 0 か [`Refusal::code`] @test(mipmaps_halve_down_to_one_texel) @test(sake::guests gluimage::the_default_host_matches_windows)
pub fn build_plane(state: Wgl<'_>, (GlEnum(word), GlInt(internal), GlInt(width), GlInt(height), GlEnum(format), GlEnum(kind), from): Plane) -> Result<Answer, Halt> {
    build(state, Build { target: Target::Plane, word, internal, size: [width, height], kind: [format, kind], from })
}
