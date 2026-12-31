//! テクスチャの画像を渡す関数の引数 (glTexImage・glTexSubImage・glCopyTexImage・glCopyTexSubImage・glGetTexImage。kikizake の
//! opengl の tex-open-errors・tex-open-sub・tex-open-copy・tex-open-more-proxy、Windows 実機)。

use crate::texture::level::At;
use crate::order::NewLevel;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::context::Context;
use crate::error::GlError;
use crate::frame::indexed;
use crate::image::{Element, Image, Packing, PixelFormat, TypeName};
use crate::light::Scales;
use crate::shared::Shared;
use crate::texture::level::{Base, Internal, Keep, Level, Looks, Offered, Reading, Tried};
use crate::texture::palette::{Palette, Shape};
use crate::texture::{LARGEST, LEVELS, Proxy, Target};
pub use self::sides::Sides;

mod context;
mod sides;

/// 画像を渡す先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// 今のテクスチャ。
    Bound(Target),
    /// 作れるかを確かめるだけ。
    Proxy(Proxy),
}

impl Place {
    /// 語 `word` の先。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]
    /// - 後: 語の先 @test(sake-gl texture::upload::tests::proxies_answer_without_an_image)
    pub fn new(word: u32) -> Result<Place, GlError> {
        Target::new(word).map(Place::Bound).or_else(|| Proxy::new(word).map(Place::Proxy)).ok_or(GlError::InvalidEnum)
    }

    /// 種類。
    ///
    /// # 契約
    /// - 後: 確かめるだけの先でも、その種類 @test(sake-gl texture::upload::tests::proxies_answer_without_an_image)
    #[must_use]
    pub const fn target(self) -> Target {
        match self {
            Place::Bound(target) => target,
            Place::Proxy(proxy) => proxy.target(),
        }
    }
}

/// 種類 `target` の今のテクスチャを指す語 `word` の種類。
///
/// # 契約
/// - 拒む: 他の種類と知らない語は [`GlError::InvalidEnum`]
/// - 後: `target` @test(sake-gl texture::upload::tests::images_are_checked_in_order)
const fn only(word: u32, target: Target) -> Result<(), GlError> {
    if word == target.word() { Ok(()) } else { Err(GlError::InvalidEnum) }
}

/// 段の番号 `level`。
///
/// # 契約
/// - 拒む: 0 から 10 でなければ [`GlError::InvalidValue`]
/// - 後: 同じ番号 @test(sake-gl texture::upload::tests::images_are_checked_in_order) @kani(gl_texture_levels)
pub(super) fn numbered(level: i32) -> Result<usize, GlError> {
    usize::try_from(level).ok().filter(|level| *level < LEVELS).ok_or(GlError::InvalidValue)
}

/// 縁 `border` を含む一辺 `side` の、縁を除いた長さ。
///
/// # 契約
/// - 拒む: 両側の縁より短い辺と、[`Sides::Powers`] で 2 の累乗でも 0 でもない長さは [`GlError::InvalidValue`]
/// - 後: 両側の縁を引いた長さ @test(sake-gl texture::upload::tests::images_are_checked_in_order) @kani(gl_texture_sides)
pub(super) fn inside(side: i32, border: u32, sides: Sides) -> Result<u32, GlError> {
    u32::try_from(side).ok().and_then(|side| side.checked_sub(border.saturating_mul(2))).filter(|side| sides == Sides::Any || *side == 0 || side.is_power_of_two()).ok_or(GlError::InvalidValue)
}

/// ゲストの画像の形式 `format` と型 `kind`。
///
/// # 契約
/// - 拒む: 知らない語と、奥行きとステンシルと、番号でない一ビットずつの画像は [`GlError::InvalidEnum`]
/// - 後: 形式と、要素の置き方 @test(sake-gl texture::upload::tests::images_are_checked_in_order)
pub(super) fn source(format: u32, kind: u32) -> Result<(PixelFormat, Packing), GlError> {
    let format = PixelFormat::new(format).ok_or(GlError::InvalidEnum)?;
    let packing = TypeName::new(kind).map(Packing::from).ok_or(GlError::InvalidEnum)?;
    let refused = matches!(format, PixelFormat::DepthComponent | PixelFormat::StencilIndex) || (packing == Packing::Bits && format != PixelFormat::ColorIndex);
    if refused { Err(GlError::InvalidEnum) } else { Ok((format, packing)) }
}

/// 画像を置く所: 先の語と段の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// 先の語。
    pub word: u32,
    /// 段の番号。
    pub level: i32,
}

/// 渡す画像の、画素の形式と要素の型の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Elements {
    /// 画素の形式の語。
    pub format: u32,
    /// 要素の型の語。
    pub kind: u32,
}

impl From<[u32; 2]> for Elements {
    fn from([format, kind]: [u32; 2]) -> Elements {
        Elements { format, kind }
    }
}

/// 新しい段の画像の渡し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Whole {
    /// 先。
    pub place: Place,
    /// 段の番号。
    level: usize,
    /// 大きさと形式。
    pub looks: Looks,
    /// 段に持たずに捨てる、ゲストの画像の左右と上下の縁の画素の数。
    pub margin: [u32; 2],
}

/// 段の大きさの引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Size {
    /// 縁を含む幅。
    pub width: i32,
    /// 縁を含む高さ。一次元では使わない。
    pub height: i32,
    /// 縁の幅。
    pub border: i32,
}

impl Whole {
    /// ゲストの画像を渡す引数 (glTexImage)。
    ///
    /// # 契約
    /// - 拒む: 先・型・形式・段・中の形式・縁・大きさの順に、合わない引数の誤り。確かめるだけの先の大き過ぎる画像は拒まない
    /// - 後: 渡し方と、ゲストの画像の置き方 @test(sake-gl texture::upload::tests::images_are_checked_in_order) @test(sake::guests gltexlev::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&NewLevel, Elements) -> Result<(), GlError>)]
    pub fn sizing(&NewLevel { target, word, size: Size { width, height, border }, .. }: &NewLevel, Elements { format, kind }: Elements) -> Result<(), GlError> {
        if Place::new(word)?.target() != target {
            return Err(GlError::InvalidEnum);
        }
        source(format, kind)?;
        if !(0..=1).contains(&border) || width < 0 || height < 0 {
            return Err(GlError::InvalidValue);
        }
        Ok(())
    }

    /// 画像を渡して作る段と、渡される画像。
    pub fn given(target: Target, Spot { word, level }: Spot, internal: u32, size: Size, Elements { format, kind }: Elements, sides: Sides) -> Result<(Whole, Image), GlError> {
        let place = Place::new(word)?;
        if place.target() != target {
            return Err(GlError::InvalidEnum);
        }
        let (format, packing) = source(format, kind)?;
        let whole = Whole::checked(place, level, internal, format == PixelFormat::ColorIndex, size, sides)?;
        let ([across, up], Looks { width, height, .. }) = (whole.margin, whole.looks);
        let (width, height) = (width.saturating_add(across.saturating_mul(2)), height.saturating_add(up.saturating_mul(2)));
        Ok((whole, Image { width, height, format, packing }))
    }

    /// 面の画素を写す引数 (glCopyTexImage)。
    ///
    /// # 契約
    /// - 拒む: 先・段・大き過ぎる辺・中の形式・縁・残りの大きさの順に、合わない引数の誤り。成分の数だけの中の形式は、段より先に [`GlError::InvalidEnum`]
    /// - 後: 渡し方 @test(sake-gl texture::upload::tests::images_are_checked_in_order) @test(sake::guests gltexlev::the_default_host_matches_windows)
    pub fn copied(target: Target, Spot { word, level }: Spot, internal: u32, size: Size, sides: Sides) -> Result<Whole, GlError> {
        only(word, target)?;
        if matches!(internal, 1..=4) {
            return Err(GlError::InvalidEnum);
        }
        numbered(level)?;
        if size.width.max(size.height).cast_unsigned() > LARGEST.saturating_add(2) {
            return Err(GlError::InvalidValue);
        }
        Whole::checked(Place::Bound(target), level, internal, false, size, sides)
    }

    /// 段と形式と大きさの引数。
    ///
    /// # 契約
    /// - 拒む: 段・中の形式・縁・大きさの順に、合わない引数の誤り
    /// - 後: 一次元の高さは 1 と両側の縁。[`Sides::Any`] は縁を持たず、ゲストの画像の縁を捨てる @test(sake-gl texture::upload::tests::images_are_checked_in_order) @test(sake::guests gl2npot::the_default_host_matches_windows)
    fn checked(place: Place, level: i32, internal: u32, from_index: bool, Size { width, height, border }: Size, sides: Sides) -> Result<Whole, GlError> {
        let level = numbered(level)?;
        let internal = Internal::new(internal, from_index)?;
        let border = u32::try_from(border).ok().filter(|border| *border <= 1).ok_or(GlError::InvalidValue)?;
        let wide = inside(width, border, sides)?;
        let high = match place.target() {
            Target::Line => 1,
            Target::Plane => inside(height, border, sides)?,
        };
        if matches!(place, Place::Bound(_)) && wide.max(high) > LARGEST {
            return Err(GlError::InvalidValue);
        }
        // ドライバーのある機械は縁を捨てて、内側だけの段を作る。確かめるだけの先は渡したまま (guest/gl2npot.golden)。
        let stripped = if sides == Sides::Any && matches!(place, Place::Bound(_)) { border } else { 0 };
        let margin = [stripped, if place.target() == Target::Line { 0 } else { stripped }];
        let border = border.saturating_sub(stripped);
        let edges = border.saturating_mul(2);
        Ok(Whole { place, level, looks: Looks { width: wide.saturating_add(edges), height: high.saturating_add(edges), border, internal }, margin })
    }
}

/// 段の一部。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// 種類。
    target: Target,
    /// 段の番号。
    level: usize,
    /// 縁も数えた、左下の画素。
    corner: [u32; 2],
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 段の持ち方。
    pub keep: Keep,
    /// 番号の段か。
    pub indexed: bool,
}

/// 段の一部の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Rect {
    /// 縁の内側から数えた、左から。
    pub x: i32,
    /// 縁の内側から数えた、下から。
    pub y: i32,
    /// 幅。
    pub width: i32,
    /// 高さ。
    pub height: i32,
}

impl Rect {
    /// この部分に渡す、形式 `format` と型 `kind` のゲストの画像。
    ///
    /// # 契約
    /// - 拒む: 合わない形式と型は [`GlError::InvalidEnum`]、負の大きさは [`GlError::InvalidValue`]
    /// - 後: 部分と同じ大きさの画像 @test(sake-gl texture::upload::tests::parts_of_images_are_replaced)
    pub fn image(&self, Elements { format, kind }: Elements) -> Result<Image, GlError> {
        let (format, packing) = source(format, kind)?;
        let (Ok(width), Ok(height)) = (u32::try_from(self.width), u32::try_from(self.height)) else { return Err(GlError::InvalidValue) };
        Ok(Image { width, height, format, packing })
    }
}

/// 縁 `border` を含む一辺 `side` の中の、`from` から `count` 個の、縁も数えた始まりと数。
///
/// # 契約
/// - 拒む: 縁の外に出れば [`GlError::InvalidValue`]
/// - 後: 辺の中に収まる始まりと数 @test(sake-gl texture::upload::tests::parts_of_images_are_replaced) @kani(gl_texture_spans)
pub(super) fn span(from: i32, count: i32, side: u32, border: u32) -> Result<(u32, u32), GlError> {
    let start = u32::try_from(i64::from(from).saturating_add(i64::from(border))).map_err(|_| GlError::InvalidValue)?;
    let count = u32::try_from(count).map_err(|_| GlError::InvalidValue)?;
    if start.checked_add(count).is_some_and(|end| end <= side) { Ok((start, count)) } else { Err(GlError::InvalidValue) }
}

impl Part {
    /// 下から `row` 行目の、画像の左下の画素の、縁も数えた列と行。
    ///
    /// # 契約
    /// - 後: 部分の左下から `row` だけ上 @test(sake-gl texture::upload::tests::parts_of_images_are_replaced)
    const fn place(&self, row: u32) -> (u32, u32) {
        let [column, bottom] = self.corner;
        (column, bottom.saturating_add(row))
    }
}

/// 段の画像を読む引数の結果。
#[derive(Clone, Copy, Debug)]
pub enum Shown<'a> {
    /// 空の段。
    Empty,
    /// 番号の段の色を読むが、色の表の外の番号がある (Windows は表の後のメモリを読む)。
    Past,
    /// 読む段と色の表と、書く先の置き方。
    Read(&'a Level, Option<&'a Palette>, Image),
}

#[cfg(test)]
pub(super) mod tests;
#[cfg(kani)]
mod proofs;
