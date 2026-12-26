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
/// - 拒む: 2 の累乗でも 0 でもなければ [`GlError::InvalidValue`]
/// - 後: 両側の縁を引いた長さ @test(sake-gl texture::upload::tests::images_are_checked_in_order) @kani(gl_texture_sides)
pub(super) fn inside(side: i32, border: u32) -> Result<u32, GlError> {
    u32::try_from(side).ok().and_then(|side| side.checked_sub(border.saturating_mul(2))).filter(|side| *side == 0 || side.is_power_of_two()).ok_or(GlError::InvalidValue)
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
}

/// 段の大きさの引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Size {
    /// 縁を含む幅。
    #[save(1)]
    pub width: i32,
    /// 縁を含む高さ。一次元では使わない。
    #[save(2)]
    pub height: i32,
    /// 縁の幅。
    #[save(3)]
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
    pub fn given(target: Target, Spot { word, level }: Spot, internal: u32, size: Size, Elements { format, kind }: Elements) -> Result<(Whole, Image), GlError> {
        let place = Place::new(word)?;
        if place.target() != target {
            return Err(GlError::InvalidEnum);
        }
        let (format, packing) = source(format, kind)?;
        let whole = Whole::checked(place, level, internal, format == PixelFormat::ColorIndex, size)?;
        let Looks { width, height, .. } = whole.looks;
        Ok((whole, Image { width, height, format, packing }))
    }

    /// 面の画素を写す引数 (glCopyTexImage)。
    ///
    /// # 契約
    /// - 拒む: 先・段・大き過ぎる辺・中の形式・縁・残りの大きさの順に、合わない引数の誤り。成分の数だけの中の形式は、段より先に [`GlError::InvalidEnum`]
    /// - 後: 渡し方 @test(sake-gl texture::upload::tests::images_are_checked_in_order) @test(sake::guests gltexlev::the_default_host_matches_windows)
    pub fn copied(target: Target, Spot { word, level }: Spot, internal: u32, size: Size) -> Result<Whole, GlError> {
        only(word, target)?;
        if matches!(internal, 1..=4) {
            return Err(GlError::InvalidEnum);
        }
        numbered(level)?;
        if size.width.max(size.height).cast_unsigned() > LARGEST.saturating_add(2) {
            return Err(GlError::InvalidValue);
        }
        Whole::checked(Place::Bound(target), level, internal, false, size)
    }

    /// 段と形式と大きさの引数。
    ///
    /// # 契約
    /// - 拒む: 段・中の形式・縁・大きさの順に、合わない引数の誤り
    /// - 後: 一次元の高さは 1 と両側の縁 @test(sake-gl texture::upload::tests::images_are_checked_in_order)
    fn checked(place: Place, level: i32, internal: u32, from_index: bool, Size { width, height, border }: Size) -> Result<Whole, GlError> {
        let level = numbered(level)?;
        let internal = Internal::new(internal, from_index)?;
        let border = u32::try_from(border).ok().filter(|border| *border <= 1).ok_or(GlError::InvalidValue)?;
        let edges = border.saturating_mul(2);
        let wide = inside(width, border)?;
        let high = match place.target() {
            Target::Line => 1,
            Target::Plane => inside(height, border)?,
        };
        if matches!(place, Place::Bound(_)) && wide.max(high) > LARGEST {
            return Err(GlError::InvalidValue);
        }
        Ok(Whole { place, level, looks: Looks { width: wide.saturating_add(edges), height: high.saturating_add(edges), border, internal } })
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
    #[save(1)]
    pub x: i32,
    /// 縁の内側から数えた、下から。
    #[save(2)]
    pub y: i32,
    /// 幅。
    #[save(3)]
    pub width: i32,
    /// 高さ。
    #[save(4)]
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

impl Context {
    /// 段の一部を替える引数 (glTexSubImage・glCopyTexSubImage)。
    ///
    /// # 契約
    /// - 拒む: 先・段・大きさの順に、合わない引数の誤り。空の段は [`GlError::InvalidValue`]
    /// - 後: 段の中に収まる部分 @test(sake-gl texture::upload::tests::parts_of_images_are_replaced) @test(sake::guests gltexlev::the_default_host_matches_windows)
    pub fn texture_part(&self, shared: &Shared, target: Target, word: u32, level: i32, rect: Rect) -> Result<Part, GlError> {
        self.part_of(shared, target, (word, level), rect, true)
    }

    /// [`Context::texture_part`] と同じ部分。`takes_indices` は番号の段を受けるか。
    ///
    /// # 契約
    /// - 拒む: 番号の段を受けないのに番号の段なら、部分の場所を確かめる前に [`GlError::InvalidEnum`]
    /// - 後: 段の中に収まる部分 @test(sake-gl texture::palette::tests::parts_of_index_images_take_only_indices) @test(sake::guests glpalidx::the_default_host_matches_windows)
    fn part_of(&self, shared: &Shared, target: Target, (word, level): (u32, i32), rect: Rect, takes_indices: bool) -> Result<Part, GlError> {
        only(word, target)?;
        let level = numbered(level)?;
        let looks = self.textures.object(shared, target).level(level).ok_or(GlError::InvalidValue)?.looks();
        if looks.internal.base == Base::Index && !takes_indices {
            return Err(GlError::InvalidEnum);
        }
        let (left, width) = span(rect.x, rect.width, looks.width, looks.border)?;
        let (bottom, height) = match target {
            Target::Line => (looks.border, 1),
            Target::Plane => span(rect.y, rect.height, looks.height, looks.border)?,
        };
        Ok(Part { target, level, corner: [left, bottom], width, height, keep: looks.internal.keep, indexed: looks.internal.base == Base::Index })
    }

    /// 面の画素で段の一部を替える引数 (glCopyTexSubImage)。
    ///
    /// # 契約
    /// - 拒む: [`Context::texture_part`] の誤り。番号の段は [`GlError::InvalidEnum`]
    /// - 後: 色の段の中の部分 @test(sake-gl texture::palette::tests::images_of_indices_keep_their_low_bits) @test(sake::guests glpalidx::the_default_host_matches_windows)
    pub fn copied_part(&self, shared: &Shared, target: Target, word: u32, level: i32, rect: Rect) -> Result<Part, GlError> {
        self.part_of(shared, target, (word, level), rect, false)
    }

    /// ゲストの画像で段の一部を替える引数 (glTexSubImage)。
    ///
    /// # 契約
    /// - 拒む: 先・型・形式の誤りは [`GlError::InvalidEnum`]。他は [`Context::texture_part`]
    /// - 後: 部分と、ゲストの画像の置き方 @test(sake-gl texture::upload::tests::parts_of_images_are_replaced) @test(sake::guests gltexlev::the_default_host_matches_windows)
    pub fn given_part(&self, shared: &Shared, target: Target, Spot { word, level }: Spot, rect: Rect, Elements { format, kind }: Elements) -> Result<(Part, Image), GlError> {
        only(word, target)?;
        let (format, packing) = source(format, kind)?;
        let part = self.part_of(shared, target, (word, level), rect, format == PixelFormat::ColorIndex)?;
        Ok((part, Image { width: part.width, height: part.height, format, packing }))
    }

    /// 種類 `target` の今のテクスチャの段の画像を `image` にする。
    ///
    /// # 契約
    /// - 後: その段だけが替わる @test(sake-gl texture::upload::tests::images_are_kept_as_their_format)
    /// - 変える: self, shared
    pub fn load_texture(&mut self, shared: &mut Shared, target: Target, whole: &Whole, image: Level) {
        self.textures.object_mut(shared, target).load(whole.level, image);
    }

    /// 画像 `whole` を作れるかを確かめて、`proxy` に覚える。
    ///
    /// # 契約
    /// - 後: 作れる大きさなら大きさと形式、大き過ぎれば全ての値が 0 @test(sake-gl texture::upload::tests::proxies_answer_without_an_image)
    pub fn try_texture(&mut self, proxy: Proxy, whole: &Whole) {
        let fits = whole.looks.inner().iter().all(|side| *side <= LARGEST);
        self.textures.note(proxy.target(), whole.level, if fits { Tried::Fits(whole.looks) } else { Tried::Refused });
    }

    /// 番号の段の一部の、下から `row` 行目を `indices` にする。
    ///
    /// # 契約
    /// - 後: 部分の行だけが変わる @test(sake-gl texture::palette::tests::images_of_indices_keep_their_low_bits)
    /// - 変える: self, shared
    pub fn put_texture_indices(&mut self, shared: &mut Shared, part: &Part, row: u32, indices: &[u32]) {
        if let Some(level) = self.textures.object_mut(shared, part.target).level_mut(part.level) {
            let (column, row) = part.place(row);
            level.put_indices(At { column, row }, indices);
        }
    }

    /// 段の一部の、下から `row` 行目を `colors` にする。
    ///
    /// # 契約
    /// - 後: 部分の行だけが変わる @test(sake-gl texture::upload::tests::parts_of_images_are_replaced)
    /// - 変える: self, shared
    #[flux_rs::spec(fn(&mut Self, &mut Shared, &Part, u32, &[[f32; 4]], Offered))]
    pub fn put_texture(&mut self, shared: &mut Shared, part: &Part, row: u32, colors: &[[f32; 4]], given: Offered) {
        if let Some(level) = self.textures.object_mut(shared, part.target).level_mut(part.level) {
            let (column, row) = part.place(row);
            level.put(At { column, row }, colors, given);
        }
    }

    /// ゲストの画像 `image` の色の、段への渡し方。面の画素を写すときは `None`。
    ///
    /// # 契約
    /// - 後: 色を変えないときだけ、画像の並びを覚える @test(sake-gl texture::upload::tests::images_are_kept_as_their_format) @test(sake::guests gltexel::the_default_host_matches_windows)
    #[must_use]
    pub fn offered(&self, image: Option<&Image>) -> Offered {
        Offered { scales: Scales::new(self.format), plain: image.filter(|_| !self.change().recolors()).map(|image| image.format) }
    }

    /// 画像 `image` (`None` なら面の画素) からテクスチャを作ると、番号の面の番号から色を作ることになるか。
    ///
    /// # 契約
    /// - 後: 番号の面の文脈の、面の画素と、番号をずらさない番号の画像なら真 @test(sake-gl texture::upload::tests::numbers_of_index_surfaces_are_told)
    #[must_use]
    pub fn takes_numbers(&self, image: Option<&Image>) -> bool {
        let transfer = &self.groups.transfer;
        indexed(self.format) && image.is_none_or(|image| image.format == PixelFormat::ColorIndex && transfer.index_shift == 0 && transfer.index_offset == 0)
    }

    /// ゲストの画像 `image` を、持ち方が `keep` の段へ速く写すときの、一つの画素のバイトを読む順。
    ///
    /// # 契約
    /// - 拒む: 色を変えるときと、バイトのまま写せない画像は `None` (先頭から読む)
    /// - 後: GL_RGBA はアルファから、GL_BGR は赤から @test(sake-gl texture::upload::tests::fast_images_are_read_out_of_order) @test(sake::guests glfault::the_default_host_matches_windows)
    #[must_use]
    pub fn hurried(&self, image: &Image, keep: Keep) -> Option<Vec<u32>> {
        if keep != Keep::Bytes || image.packing != Packing::Elements(Element::UnsignedByte) || self.change().recolors() {
            return None;
        }
        match image.format {
            PixelFormat::Rgba => Some(vec![3, 0, 1, 2]),
            PixelFormat::Bgr => Some(vec![2, 1, 0]),
            PixelFormat::ColorIndex | PixelFormat::StencilIndex | PixelFormat::DepthComponent | PixelFormat::Red | PixelFormat::Green | PixelFormat::Blue | PixelFormat::Alpha | PixelFormat::Rgb | PixelFormat::Luminance | PixelFormat::LuminanceAlpha | PixelFormat::Bgra => None,
        }
    }

    /// 段の画像を読むときの、色の変え方。
    ///
    /// # 契約
    /// - 後: 色を変えるかは、前に確かめたとき ([`Context::settle_transfer`]) に決まる @test(sake-gl texture::upload::tests::images_are_read_back)
    #[must_use]
    pub fn reading(&self) -> Reading<'_> {
        Reading { change: self.change(), scales: Scales::new(self.format), absent: self.absent, palette: None }
    }

    /// 段の画像を読む引数 (glGetTexImage)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]。先・段・形式と型の順に、合わない引数の誤り。色の画像の段を番号で読むと [`GlError::InvalidOperation`]
    /// - 後: 段の画像と色の表と、書く先の置き方 @test(sake-gl texture::upload::tests::images_are_read_back) @test(sake::guests gltexlev::the_default_host_matches_windows)
    pub fn shown_texture<'a>(&'a self, shared: &'a Shared, Spot { word, level }: Spot, Elements { format, kind }: Elements) -> Result<Shown<'a>, GlError> {
        self.outside()?;
        let object = self.textures.object(shared, Target::new(word).ok_or(GlError::InvalidEnum)?);
        let level = numbered(level)?;
        let (format, packing) = source(format, kind)?;
        if packing == Packing::Bits {
            return Err(GlError::InvalidEnum);
        }
        let Some(level) = object.level(level) else { return Ok(Shown::Empty) };
        let Looks { width, height, internal, .. } = level.looks();
        if format == PixelFormat::ColorIndex && internal.base != Base::Index {
            return Err(GlError::InvalidOperation);
        }
        let palette = object.palette.as_ref();
        if format != PixelFormat::ColorIndex && !level.is_within(palette.map(|palette| palette.shape().width).absent(Absent::NotFound, Shape::START.width)) {
            return Ok(Shown::Past);
        }
        Ok(Shown::Read(level, palette, Image { width, height, format, packing }))
    }
}

#[cfg(test)]
pub(super) mod tests;
#[cfg(kani)]
mod proofs;
