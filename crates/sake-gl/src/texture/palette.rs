//! 色の表 (GL_EXT_paletted_texture)。番号のテクスチャの番号を色にする (guest/glcoltab.c と guest/glpalidx.c、Windows 実機)。

use crate::texture::level::At;
use crate::query::Ask;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::context::Context;
use crate::error::GlError;
use crate::image::{Image, PixelFormat};
use crate::shared::Shared;
use crate::texture::level::{Base, Internal, Keep, Level, Looks, Offered};
use crate::texture::upload::{Elements, Place, source};
use crate::texture::{INVERSE, Proxy, Target};

/// 一度も置いていない表の中の形式 (GL_RGBA)。
const START_WORD: u32 = 0x1908;

/// 表の大きさと形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shape {
    /// 渡された中の形式の語。
    #[save(1)]
    pub word: u32,
    /// 色の数。
    #[save(2)]
    pub width: u32,
}

/// 表の値の名前 (glGetColorTableParameter)。
const FORMAT: u32 = 0x80d8;
/// 色の数。
const WIDTH: u32 = 0x80d9;

impl Shape {
    /// 一度も置いていない表: 白が一つ。
    pub const START: Shape = Shape { word: START_WORD, width: 1 };

    /// 中の形式 `internal` で色が `width` 個の表。
    ///
    /// # 契約
    /// - 拒む: 三つか四つの色の形式でなければ [`GlError::InvalidEnum`]、次に数が 2 の累乗でなければ [`GlError::InvalidValue`]
    /// - 後: 渡した語と数 @test(sake-gl texture::palette::tests::tables_take_colour_formats_and_powers_of_two)
    pub fn sized(internal: u32, width: i32) -> Result<Shape, GlError> {
        match Internal::new(internal, false) {
            Ok(Internal { base: Base::Rgb | Base::Rgba, .. }) => {}
            Ok(Internal { base: Base::Alpha | Base::Luminance | Base::LuminanceAlpha | Base::Intensity | Base::Index, .. })
            | Err(GlError::InvalidEnum | GlError::InvalidValue | GlError::InvalidOperation | GlError::StackOverflow | GlError::StackUnderflow) => return Err(GlError::InvalidEnum),
        }
        let width = u32::try_from(width).ok().filter(|width| width.is_power_of_two()).ok_or(GlError::InvalidValue)?;
        Ok(Shape { word: internal, width })
    }

    /// 値 `name`。
    ///
    /// # 契約
    /// - 拒む: 知らない名前は [`GlError::InvalidEnum`]
    /// - 後: 形式は渡した語、色の数、赤・緑・青・アルファのビットはどの形式でも 8 @test(sake-gl texture::palette::tests::tables_answer_their_shape)
    pub const fn value(self, name: u32) -> Result<i32, GlError> {
        match name {
            FORMAT => Ok(self.word.cast_signed()),
            WIDTH => Ok(self.width.cast_signed()),
            0x80da..=0x80dd => Ok(8),
            _ => Err(GlError::InvalidEnum),
        }
    }

    /// この大きさの、色が全て 0 の表の画像。
    ///
    /// # 契約
    /// - 後: 色を横に並べた、四つの成分のバイトの画像 @test(sake-gl texture::palette::tests::indices_wrap_at_the_width_of_the_table)
    #[must_use]
    pub fn blank(self) -> Level {
        let internal = Internal { word: START_WORD, base: Base::Rgba, keep: Keep::Bytes };
        Level::new(Looks { width: self.width, height: 1, border: 0, internal })
    }
}

/// テクスチャに置いた表。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Palette {
    /// 渡された中の形式の語。
    #[save(1)]
    word: u32,
    /// 色を横に並べた画像。
    #[save(2)]
    colors: Level,
}

impl Palette {
    /// 中の形式の語 `word` の、色 `colors` の表。
    ///
    /// # 契約
    /// - 後: 同じ語と色 @test(sake-gl texture::palette::tests::tables_answer_their_shape)
    #[must_use]
    pub const fn new(word: u32, colors: Level) -> Palette {
        Palette { word, colors }
    }

    /// 一度も置いていない表。
    ///
    /// # 契約
    /// - 後: [`Shape::START`] の白 @test(sake-gl texture::palette::tests::unset_tables_are_one_white_entry)
    #[must_use]
    pub fn start() -> Palette {
        Palette::new(START_WORD, Shape::START.blank().whitened())
    }

    /// 大きさと形式。
    ///
    /// # 契約
    /// - 後: 置いた語と色の数 @test(sake-gl texture::palette::tests::tables_answer_their_shape)
    #[must_use]
    pub const fn shape(&self) -> Shape {
        Shape { word: self.word, width: self.colors.looks().width }
    }

    /// 番号のテクスチャが持つことになる成分。
    ///
    /// # 契約
    /// - 後: 三つの色の形式なら色だけ、他は色とアルファ @test(sake-gl texture::palette::tests::tables_answer_their_shape)
    #[must_use]
    pub const fn base(&self) -> Base {
        match Internal::new(self.word, false) {
            Ok(Internal { base: Base::Rgb, .. }) => Base::Rgb,
            Ok(Internal { base: Base::Rgba | Base::Alpha | Base::Luminance | Base::LuminanceAlpha | Base::Intensity | Base::Index, .. }) | Err(GlError::InvalidEnum | GlError::InvalidValue | GlError::InvalidOperation | GlError::StackOverflow | GlError::StackUnderflow) => Base::Rgba,
        }
    }

    /// 番号 `index` の色。
    ///
    /// # 契約
    /// - 後: 番号の、色の数で割った余りの色 @test(sake-gl texture::palette::tests::indices_wrap_at_the_width_of_the_table)
    #[must_use]
    pub fn color(&self, index: u16) -> Option<[f32; 4]> {
        self.color_by(index, |part| f32::from(part) * INVERSE)
    }

    /// 番号 `index` の色の、バイトを `unit` で変えた値。
    ///
    /// # 契約
    /// - 後: [`Palette::color`] の番号の色 @test(sake::guests glpalidx::the_default_host_matches_windows)
    pub(super) fn color_by(&self, index: u16, unit: fn(u8) -> f32) -> Option<[f32; 4]> {
        self.colors.texel_by(u32::from(index) & self.colors.looks().width.wrapping_sub(1), 0, unit)
    }

    /// 色を横に並べた画像。
    ///
    /// # 契約
    /// - 後: 置いた色 @test(sake-gl texture::palette::tests::tables_answer_their_shape)
    #[must_use]
    pub const fn colors(&self) -> &Level {
        &self.colors
    }

    /// `start` 番目からの色を `colors` にする。
    ///
    /// # 契約
    /// - 後: 表の中の所だけが変わる @test(sake-gl texture::palette::tests::parts_of_tables_are_replaced)
    pub fn put(&mut self, start: u32, colors: &[[f32; 4]], given: Offered) {
        self.colors.put(At { column: start, row: 0 }, colors, given);
    }
}

/// 表の画像の形式と型。
///
/// # 契約
/// - 拒む: 画像の形式と型でないもの、番号と明るさの形式は [`GlError::InvalidEnum`]
/// - 後: 色の形式 @test(sake-gl texture::palette::tests::tables_take_colour_images)
fn colored(Elements { format, kind }: Elements) -> Result<Image, GlError> {
    let (format, packing) = source(format, kind)?;
    match format {
        PixelFormat::Red | PixelFormat::Green | PixelFormat::Blue | PixelFormat::Alpha | PixelFormat::Rgb | PixelFormat::Rgba | PixelFormat::Bgr | PixelFormat::Bgra => Ok(Image { width: 0, height: 1, format, packing }),
        PixelFormat::ColorIndex | PixelFormat::StencilIndex | PixelFormat::DepthComponent | PixelFormat::Luminance | PixelFormat::LuminanceAlpha => Err(GlError::InvalidEnum),
    }
}

/// 色の数が `count` (負と 0 は無い) の、表の画像。
///
/// # 契約
/// - 拒む: 画像の形式と型でないもの、番号と明るさの形式は [`GlError::InvalidEnum`]
/// - 後: 横に並んだ色の画像 @test(sake-gl texture::palette::tests::tables_take_colour_images)
pub fn table_image(elements: Elements, count: i32) -> Result<Image, GlError> {
    let image = colored(elements)?;
    Ok(Image { width: count.max(0).cast_unsigned(), ..image })
}

/// 表を置く引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Whole {
    /// 先。
    pub place: Place,
    /// 大きさと形式。
    pub shape: Shape,
    /// ゲストの色の画像。
    pub image: Image,
}

/// 表の一部を替える引数の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rewrite {
    /// 数が 0 以下: 何もしない。
    Nothing,
    /// 表の外に書く: 始まりが負か、始まりと数の和が 31 ビットを超える (Windows は表の外のメモリに書く)。
    Outside,
    /// 替える。
    Put {
        /// 種類。
        target: Target,
        /// 始まりの色。
        start: u32,
        /// ゲストの色の画像。
        image: Image,
    },
}

/// 置く表の中の形式の語と幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shaped {
    /// 中の形式の語。
    pub internal: u32,
    /// 色の数。
    pub width: i32,
}

/// 表の中の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// 始めの番号。
    pub start: i32,
    /// 色の数。
    pub count: i32,
}

impl Context {
    /// 表を置く引数 (glColorTableEXT)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間、中の形式、数、先、形式と型の順に誤り
    /// - 後: 置く先と大きさと画像 @test(sake-gl texture::palette::tests::errors_of_tables_come_in_order) @test(sake::guests glcoltab::the_default_host_matches_windows)
    pub fn given_table(&self, word: u32, Shaped { internal, width }: Shaped, elements: Elements) -> Result<Whole, GlError> {
        self.outside()?;
        let shape = Shape::sized(internal, width)?;
        let place = Place::new(word)?;
        let image = colored(elements)?;
        Ok(Whole { place, shape, image: Image { width: shape.width, ..image } })
    }

    /// 種類 `target` の今のテクスチャの表を `palette` にする。
    ///
    /// # 契約
    /// - 後: そのテクスチャの表だけが替わる @test(sake-gl texture::palette::tests::each_texture_has_its_own_table)
    /// - 変える: self, shared
    pub fn load_table(&mut self, shared: &mut Shared, target: Target, palette: Palette) {
        self.textures.object_mut(shared, target).palette = Some(palette);
    }

    /// 確かめるだけの先に表の大きさを覚える。
    ///
    /// # 契約
    /// - 後: 大きさに限りは無い @test(sake-gl texture::palette::tests::proxies_remember_the_shape)
    pub const fn try_table(&mut self, proxy: Proxy, shape: Shape) {
        *self.textures.tables.get_mut(proxy.target()) = shape;
    }

    /// 表の一部を替える引数 (glColorSubTableEXT)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]、知らない先と形式と型は [`GlError::InvalidEnum`]、表の後に出れば [`GlError::InvalidValue`]
    /// - 後: 何もしないか、表の外に書くか、表の中の始まり @test(sake-gl texture::palette::tests::parts_of_tables_are_checked) @test(sake::guests glcoltab::the_default_host_matches_windows)
    pub fn table_part(&self, shared: &Shared, word: u32, Run { start, count }: Run, elements: Elements) -> Result<Rewrite, GlError> {
        self.outside()?;
        let target = Target::new(word).ok_or(GlError::InvalidEnum)?;
        let image = colored(elements)?;
        let width = self.table_shape(shared, target).width;
        let Some(count) = u32::try_from(count).ok().filter(|count| *count > 0) else { return Ok(Rewrite::Nothing) };
        let Some(end) = start.checked_add_unsigned(count) else { return Ok(Rewrite::Outside) };
        if i64::from(end) > i64::from(width) {
            return Err(GlError::InvalidValue);
        }
        let Ok(start) = u32::try_from(start) else { return Ok(Rewrite::Outside) };
        Ok(Rewrite::Put { target, start, image: Image { width: count, ..image } })
    }

    /// 種類 `target` の今のテクスチャの表の大きさと形式。
    ///
    /// # 契約
    /// - 後: 置いていなければ [`Shape::START`] @test(sake-gl texture::palette::tests::unset_tables_are_one_white_entry)
    fn table_shape(&self, shared: &Shared, target: Target) -> Shape {
        self.textures.object(shared, target).palette.as_ref().map(Palette::shape).absent(Absent::NotFound, Shape::START)
    }

    /// 種類 `target` の今のテクスチャの表の `start` 番目からを `colors` にする。
    ///
    /// # 契約
    /// - 後: 置いていない表は白の表から替える @test(sake-gl texture::palette::tests::parts_of_tables_are_replaced)
    /// - 変える: self, shared
    pub fn put_table(&mut self, shared: &mut Shared, target: Target, start: u32, colors: &[[f32; 4]], given: Offered) {
        self.textures.object_mut(shared, target).palette.get_or_insert_with(Palette::start).put(start, colors, given);
    }

    /// 表を読む引数 (glGetColorTableEXT)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]、知らない先と形式と型は [`GlError::InvalidEnum`]
    /// - 後: 表の色の画像と、書く先の置き方 @test(sake-gl texture::palette::tests::tables_answer_their_shape) @test(sake::guests glcoltab::the_default_host_matches_windows)
    pub fn shown_table(&self, shared: &Shared, word: u32, elements: Elements) -> Result<(Level, Image), GlError> {
        self.outside()?;
        let target = Target::new(word).ok_or(GlError::InvalidEnum)?;
        let image = colored(elements)?;
        let palette = self.textures.object(shared, target).palette.clone();
        let palette = palette.absent_with(Absent::NotFound, Palette::start);
        let width = palette.shape().width;
        Ok((palette.colors, Image { width, ..image }))
    }

    /// 表の値 (glGetColorTableParameter)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]、知らない先と名前は [`GlError::InvalidEnum`]
    /// - 後: 今のテクスチャか、確かめるだけの先の値 @test(sake-gl texture::palette::tests::proxies_remember_the_shape) @test(sake::guests glcoltab::the_default_host_matches_windows)
    pub fn table_value(&self, shared: &Shared, Ask { of: word, name }: Ask) -> Result<i32, GlError> {
        self.outside()?;
        let shape = match Place::new(word)? {
            Place::Bound(target) => self.table_shape(shared, target),
            Place::Proxy(proxy) => *self.textures.tables.get(proxy.target()),
        };
        shape.value(name)
    }
}

#[cfg(test)]
mod tests;
