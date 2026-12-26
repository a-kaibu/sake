//! テクスチャの一つの段の画像と、持ち方 (kikizake の opengl の tex-open-format-*・tex-open-source-*・tex-open-more-paletted、
//! Windows 実機)。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::error::GlError;
use crate::image::{Element, Part, PixelFormat, put_word};
use crate::light::Scales;
use crate::names::gl_enum;
use crate::number::{index, index_word, octet, unsigned};
use crate::texture::palette::Palette;
use crate::texture::{INVERSE, Target};
use crate::transfer::Change;
use crate::value::Value;

/// 画像の持つ成分。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Base {
    /// アルファ。
    #[save(1)]
    Alpha,
    /// 明るさ。
    #[save(2)]
    Luminance,
    /// 明るさとアルファ。
    #[save(3)]
    LuminanceAlpha,
    /// 強さ (色にもアルファにもなる)。
    #[save(4)]
    Intensity,
    /// 三つの色。
    #[save(5)]
    Rgb,
    /// 三つの色とアルファ。
    #[save(6)]
    Rgba,
    /// 色の表の番号。色は、テクスチャに置いた表で決まる。
    #[save(7)]
    Index,
}

/// 一つの成分の持ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Keep {
    /// 四つの成分のバイト。
    #[save(1)]
    Bytes,
    /// 持つ成分の単精度の数。
    #[save(2)]
    Floats,
}

/// 段の中の一つの画素の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At {
    /// 列。
    pub column: u32,
    /// 行。
    pub row: u32,
}

/// 渡された中の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Internal {
    /// 渡された語。
    #[save(1)]
    pub word: u32,
    /// 成分。
    #[save(2)]
    pub base: Base,
    /// 持ち方。
    #[save(3)]
    pub keep: Keep,
}

impl Internal {
    /// 語 `word` の形式。`from_index` は番号の画像か。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]、番号でない画像のパレットの形式は [`GlError::InvalidOperation`]
    /// - 後: 一つの色が 8 ビットまでの色の形式だけをバイトで持つ @test(sake-gl texture::upload::tests::images_are_kept_as_their_format)
    pub const fn new(word: u32, from_index: bool) -> Result<Internal, GlError> {
        let (base, keep) = match word {
            1 | 0x1909 | 0x803f..=0x8042 => (Base::Luminance, Keep::Floats),
            2 | 0x190a | 0x8043..=0x8048 => (Base::LuminanceAlpha, Keep::Floats),
            0x1906 | 0x803b..=0x803e => (Base::Alpha, Keep::Floats),
            0x8049..=0x804d => (Base::Intensity, Keep::Floats),
            3 | 0x1907 | 0x2a10 | 0x804f..=0x8051 => (Base::Rgb, Keep::Bytes),
            0x8052..=0x8054 => (Base::Rgb, Keep::Floats),
            4 | 0x1908 | 0x8055..=0x8058 => (Base::Rgba, Keep::Bytes),
            0x8059..=0x805b => (Base::Rgba, Keep::Floats),
            0x80e2..=0x80e7 if from_index => (Base::Index, Keep::Bytes),
            0x80e2..=0x80e7 => return Err(GlError::InvalidOperation),
            _ => return Err(GlError::InvalidEnum),
        };
        Ok(Internal { word, base, keep })
    }

    /// 赤・緑・青・アルファ・明るさ・強さのビットの数。
    ///
    /// # 契約
    /// - 後: バイトは 8、単精度の数は 24、持たない成分は 0 @test(sake-gl texture::upload::tests::proxies_answer_without_an_image)
    const fn sizes(self) -> [i32; 6] {
        let each = match self.keep {
            Keep::Bytes => 8,
            Keep::Floats => 24,
        };
        match self.base {
            Base::Alpha => [0, 0, 0, each, 0, 0],
            Base::Luminance => [0, 0, 0, 0, each, 0],
            Base::LuminanceAlpha => [0, 0, 0, each, each, 0],
            Base::Intensity => [0, 0, 0, 0, 0, each],
            Base::Rgb => [each, each, each, 0, 0, 0],
            Base::Rgba => [each, each, each, each, 0, 0],
            Base::Index => [0; 6],
        }
    }
}

gl_enum! {
    /// 段の値の名前 (glGetTexLevelParameter)。
    LevelName {
        /// 幅。
        Width = 0x1000,
        /// 高さ。
        Height = 0x1001,
        /// 中の形式。
        Internal = 0x1003,
        /// 縁の幅。
        Border = 0x1005,
        /// 赤のビット。
        Red = 0x805c,
        /// 緑のビット。
        Green = 0x805d,
        /// 青のビット。
        Blue = 0x805e,
        /// アルファのビット。
        Alpha = 0x805f,
        /// 明るさのビット。
        Luminance = 0x8060,
        /// 強さのビット。
        Intensity = 0x8061,
    }
}

/// 段の大きさと形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Looks {
    /// 縁を含む幅。
    #[save(1)]
    pub width: u32,
    /// 縁を含む高さ。
    #[save(2)]
    pub height: u32,
    /// 縁の幅 (0 か 1)。
    #[save(3)]
    pub border: u32,
    /// 形式。
    #[save(4)]
    pub internal: Internal,
}

impl Looks {
    /// 縁を除いた幅と高さ。
    ///
    /// # 契約
    /// - 後: 両側の縁を引いた大きさ @test(sake-gl texture::upload::tests::parts_of_images_are_replaced)
    #[must_use]
    pub const fn inner(&self) -> [u32; 2] {
        let edges = self.border.saturating_mul(2);
        [self.width.saturating_sub(edges), self.height.saturating_sub(edges)]
    }

    /// 描くのに使えるか。
    ///
    /// # 契約
    /// - 後: 空の段は偽 @test(sake-gl texture::cloth::tests::only_whole_chains_are_drawn)
    pub(super) fn is_drawn(&self) -> bool {
        !self.inner().contains(&0)
    }

    /// 次の段に要る大きさと形式。
    ///
    /// # 契約
    /// - 拒む: 両方の辺が 1 なら `None`
    /// - 後: 辺を半分 (1 まで) にした、同じ形式と縁 @test(sake-gl texture::cloth::tests::only_whole_chains_are_drawn)
    pub(super) fn halved(&self) -> Option<Looks> {
        let [wide, high] = self.inner();
        let side = |length: u32| (length >> 1).max(1).saturating_add(self.border.saturating_mul(2));
        (wide > 1 || high > 1).then(|| Looks { width: side(wide), height: side(high), ..*self })
    }
}

/// 段に渡した画像の大きさと形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Tried {
    /// 渡していない。
    #[save(1)]
    Never,
    /// 作れる画像。
    #[save(2)]
    Fits(#[save(1)] Looks),
    /// 大き過ぎた画像 (確かめるだけの先)。
    #[save(3)]
    Refused,
}

impl Tried {
    /// 段の値 `name`。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]
    /// - 後: 渡していない段は大きさ 0 で形式 1、大き過ぎた画像は全て 0。一次元の高さは 1 @test(sake-gl texture::upload::tests::proxies_answer_without_an_image)
    pub(super) fn value(self, target: Target, name: u32) -> Result<Value, GlError> {
        let name = LevelName::new(name).ok_or(GlError::InvalidEnum)?;
        let looks = match self {
            Tried::Fits(looks) => looks,
            Tried::Never => return Ok(Value::Int(i32::from(name == LevelName::Internal))),
            Tried::Refused => return Ok(Value::Int(0)),
        };
        let [red, green, blue, alpha, luminance, intensity] = looks.internal.sizes();
        let count = |value: u32| value.cast_signed();
        Ok(Value::Int(match name {
            LevelName::Width => count(looks.width),
            LevelName::Height if target == Target::Line => 1,
            LevelName::Height => count(looks.height),
            LevelName::Internal => count(looks.internal.word),
            LevelName::Border => count(looks.border),
            LevelName::Red => red,
            LevelName::Green => green,
            LevelName::Blue => blue,
            LevelName::Alpha => alpha,
            LevelName::Luminance => luminance,
            LevelName::Intensity => intensity,
        }))
    }
}

/// 段の画素。下の行から。
#[derive(Clone, Debug, PartialEq, Save)]
enum Texels {
    /// 四つの成分のバイト。
    #[save(1)]
    Bytes(#[save(1)] Vec<[u8; 4]>),
    /// 単精度の数。持たない成分は 0。
    #[save(2)]
    Floats(#[save(1)] Vec<[f32; 4]>),
    /// 色の表の番号。
    #[save(3)]
    Indices(#[save(1)] Vec<u16>),
}

impl Base {
    /// 画像の形式 `format` の成分の並びと同じか。
    ///
    /// # 契約
    /// - 後: 同じ成分を同じ順に持てば真 @test(sake-gl texture::upload::tests::images_are_kept_as_their_format) @test(sake::guests gltexread::the_default_host_matches_windows)
    const fn laid_as(self, format: PixelFormat) -> bool {
        matches!(
            (self, format),
            (Base::Alpha, PixelFormat::Alpha)
                | (Base::Luminance | Base::Intensity, PixelFormat::Luminance)
                | (Base::LuminanceAlpha, PixelFormat::LuminanceAlpha)
                | (Base::Rgb, PixelFormat::Rgb)
                | (Base::Rgba, PixelFormat::Rgba)
        )
    }
}

/// 段へ渡す画像の色。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offered {
    /// 面の成分の倍率。
    pub scales: Scales,
    /// 数を変えていない画像の、成分の並び。変えたなら `None`。
    pub plain: Option<PixelFormat>,
}

/// 段の画像を読むときの、色の変え方 (glGetTexImage)。
#[derive(Clone, Copy, Debug)]
pub struct Reading<'a> {
    /// 画素の変え方。
    pub change: Change<'a>,
    /// 面の成分の倍率。
    pub scales: Scales,
    /// 色を変えるときの、持たない成分の値。変えなければ `None`。
    pub absent: Option<[f32; 4]>,
    /// 番号の段の色の表。置いていなければ白が一つ。
    pub palette: Option<&'a Palette>,
}

/// 成分ごとに、`own` なら `kept`、違えば `absent` の値。
///
/// # 契約
/// - 後: 赤・緑・青・アルファの順に選んだ値 @test(sake-gl texture::upload::tests::images_are_read_back)
const fn picked(own: [bool; 4], kept: [f32; 4], absent: [f32; 4]) -> [f32; 4] {
    let ([has_red, has_green, has_blue, has_alpha], [red, green, blue, alpha], [no_red, no_green, no_blue, no_alpha]) = (own, kept, absent);
    [if has_red { red } else { no_red }, if has_green { green } else { no_green }, if has_blue { blue } else { no_blue }, if has_alpha { alpha } else { no_alpha }]
}

/// 段の画像。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Level {
    /// 大きさと形式。
    #[save(1)]
    looks: Looks,
    /// 画素。
    #[save(2)]
    texels: Texels,
}

/// 0 から 1 の値 `value` のバイト。
///
/// # 契約
/// - 後: 255 を掛けて四捨五入した値 @test(sake-gl texture::upload::tests::images_are_kept_as_their_format) @kani(gl_texture_bytes)
pub(super) fn byte(value: f32) -> u8 {
    octet(unsigned(value.mul_add(255.0, 0.5)))
}

impl Level {
    /// `looks` の、画素が全て 0 の画像。
    ///
    /// # 契約
    /// - 後: 幅と高さの積の数の画素。確かめた大きさ (一辺 1026 まで) だけを渡す @test(sake-gl texture::upload::tests::images_are_kept_as_their_format)
    #[must_use]
    pub fn new(looks: Looks) -> Level {
        let count = index(looks.width).saturating_mul(index(looks.height));
        let texels = match (looks.internal.base, looks.internal.keep) {
            (Base::Index, Keep::Bytes | Keep::Floats) => Texels::Indices(vec![0; count]),
            (Base::Alpha | Base::Luminance | Base::LuminanceAlpha | Base::Intensity | Base::Rgb | Base::Rgba, Keep::Bytes) => Texels::Bytes(vec![[0; 4]; count]),
            (Base::Alpha | Base::Luminance | Base::LuminanceAlpha | Base::Intensity | Base::Rgb | Base::Rgba, Keep::Floats) => Texels::Floats(vec![[0.0; 4]; count]),
        };
        Level { looks, texels }
    }

    /// 全ての画素を白にしたもの。
    ///
    /// # 契約
    /// - 後: バイトの画像の全ての成分が 255。他は変えない @test(sake-gl texture::palette::tests::unset_tables_are_one_white_entry)
    #[must_use]
    pub(super) fn whitened(mut self) -> Level {
        if let Texels::Bytes(texels) = &mut self.texels {
            texels.fill([u8::MAX; 4]);
        }
        self
    }

    /// 大きさと形式。
    ///
    /// # 契約
    /// - 後: 作ったときのもの @test(sake-gl texture::upload::tests::images_are_kept_as_their_format)
    #[must_use]
    pub const fn looks(&self) -> Looks {
        self.looks
    }

    /// 左から `column` 番目、下から `row` 行目の画素の番号。
    ///
    /// # 契約
    /// - 拒む: 画像の外は `None`
    /// - 後: 行の順に数えた番号 @test(sake-gl texture::upload::tests::parts_of_images_are_replaced)
    fn at(&self, column: u32, row: u32) -> Option<usize> {
        (column < self.looks.width && row < self.looks.height).then(|| index(row).saturating_mul(index(self.looks.width)).saturating_add(index(column)))
    }

    /// 下から `row` 行目の、左から `column` 番目からの画素を `colors` にする (縁も数える)。
    ///
    /// # 契約
    /// - 後: 持つ成分だけが残る。単精度の数の明るさと強さは赤の値。単精度の数は、変えていない画像の並び ([`Offered::plain`]) が持つ成分の並びと同じときだけそのままで、他は面の成分の倍率を往復する。画像の外の画素は捨てる @test(sake-gl texture::upload::tests::parts_of_images_are_replaced) @test(sake::guests gltexel::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, u32, &[[f32; 4]], Offered))]
    pub fn put(&mut self, At { column, row }: At, colors: &[[f32; 4]], given: Offered) {
        let Some(start) = self.at(column, row) else { return };
        let count = index(self.looks.width.saturating_sub(column)).min(colors.len());
        let base = self.looks.internal.base;
        match &mut self.texels {
            Texels::Bytes(texels) => {
                for (texel, color) in texels.iter_mut().skip(start).take(count).zip(colors) {
                    *texel = given.scales.round_trip(*color).map(byte);
                }
            }
            Texels::Floats(texels) => {
                let kept = given.plain.is_some_and(|format| base.laid_as(format));
                for (texel, color) in texels.iter_mut().skip(start).take(count).zip(colors) {
                    let [red, green, blue, alpha] = if kept { *color } else { given.scales.round_trip(*color) };
                    *texel = match base {
                        Base::Luminance | Base::Intensity => [red, 0.0, 0.0, 0.0],
                        Base::LuminanceAlpha => [red, 0.0, 0.0, alpha],
                        Base::Alpha => [0.0, 0.0, 0.0, alpha],
                        Base::Rgb => [red, green, blue, 0.0],
                        Base::Rgba | Base::Index => [red, green, blue, alpha],
                    };
                }
            }
            // 番号の段は色を受けない ([`Level::put_indices`])。
            Texels::Indices(_) => {}
        }
    }

    /// 下から `row` 行目の、左から `column` 番目からの番号を `indices` にする (縁も数える)。
    ///
    /// # 契約
    /// - 後: 番号の段だけが変わる。GL_COLOR_INDEX12_EXT と 16 は下の 16 ビット、他は下の 8 ビットを持つ。画像の外の番号は捨てる @test(sake-gl texture::palette::tests::images_of_indices_keep_their_low_bits) @test(sake::guests glpalidx::the_default_host_matches_windows)
    pub fn put_indices(&mut self, At { column, row }: At, indices: &[u32]) {
        let Some(start) = self.at(column, row) else { return };
        let count = index(self.looks.width.saturating_sub(column)).min(indices.len());
        let held = if matches!(self.looks.internal.word, 0x80e6 | 0x80e7) { u32::from(u16::MAX) } else { u32::from(u8::MAX) };
        if let Texels::Indices(texels) = &mut self.texels {
            for (texel, given) in texels.iter_mut().skip(start).take(count).zip(indices) {
                let [low, high, ..] = (given & held).to_le_bytes();
                *texel = u16::from_le_bytes([low, high]);
            }
        }
    }

    /// 左から `column` 番目、下から `row` 行目の番号 (縁も数える)。
    ///
    /// # 契約
    /// - 拒む: 画像の外と、番号でない段は `None`
    /// - 後: 持つ番号 @test(sake-gl texture::palette::tests::images_of_indices_keep_their_low_bits)
    #[must_use]
    pub fn index_at(&self, At { column, row }: At) -> Option<u16> {
        match &self.texels {
            Texels::Indices(texels) => texels.get(self.at(column, row)?).copied(),
            Texels::Bytes(_) | Texels::Floats(_) => None,
        }
    }

    /// 持つ番号が全て `width` より小さいか。番号でない段は真。
    ///
    /// # 契約
    /// - 後: 表の外を指す番号が無ければ真 @test(sake-gl texture::palette::tests::images_of_indices_keep_their_low_bits)
    #[must_use]
    pub(super) fn is_within(&self, width: u32) -> bool {
        match &self.texels {
            Texels::Indices(texels) => texels.iter().all(|held| u32::from(*held) < width),
            Texels::Bytes(_) | Texels::Floats(_) => true,
        }
    }

    /// 左から `column` 番目、下から `row` 行目の、描くときの色。番号の段は表 `palette` の色。
    ///
    /// # 契約
    /// - 拒む: 画像の外は `None`
    /// - 後: 表を置いていない番号の段は白 @test(sake-gl texture::palette::tests::unset_tables_are_one_white_entry)
    #[must_use]
    pub(super) fn drawn(&self, palette: Option<&Palette>, column: u32, row: u32) -> Option<[f32; 4]> {
        match &self.texels {
            Texels::Indices(_) => {
                let held = self.index_at(At { column, row })?;
                palette.map(|palette| palette.color(held)).absent(Absent::NotFound, Some([1.0; 4]))
            }
            Texels::Bytes(_) | Texels::Floats(_) => self.texel(At { column, row }),
        }
    }

    /// 左から `column` 番目、下から `row` 行目の画素 (縁も数える)。
    ///
    /// # 契約
    /// - 拒む: 画像の外は `None`
    /// - 後: 0 から 1 の値。バイトは 255 の逆数を掛けた値 @test(sake-gl texture::upload::tests::parts_of_images_are_replaced)
    #[must_use]
    pub fn texel(&self, At { column, row }: At) -> Option<[f32; 4]> {
        self.texel_by(column, row, |part| f32::from(part) * INVERSE)
    }

    /// 左から `column` 番目、下から `row` 行目の画素の、バイトを `unit` で変えた値。
    ///
    /// # 契約
    /// - 拒む: 画像の外は `None`
    /// - 後: 単精度の数はそのまま @test(sake-gl texture::upload::tests::parts_of_images_are_replaced)
    pub(super) fn texel_by(&self, column: u32, row: u32, unit: fn(u8) -> f32) -> Option<[f32; 4]> {
        let at = self.at(column, row)?;
        match &self.texels {
            Texels::Bytes(texels) => texels.get(at).map(|texel| texel.map(unit)),
            Texels::Floats(texels) => texels.get(at).copied(),
            Texels::Indices(_) => None,
        }
    }

    /// 左から `column` 番目、下から `row` 行目の画素を、`reading` で四つの成分にした値。`is_plain` は持つ数をそのまま写すか。
    ///
    /// # 契約
    /// - 拒む: 画像の外は `None`
    /// - 後: 単精度の数の、持たない色は 0、持たないアルファは 1。色を変えるときは `reading` の持つ値で、明るさとアルファの両方を持つ画像は、行の数の並びの `column` 番目を両方に使う @test(sake-gl texture::upload::tests::images_are_read_back) @test(sake::guests gltexread::the_default_host_matches_windows)
    fn spread(&self, reading: &Reading<'_>, is_plain: bool, column: u32, row: u32) -> Option<[f32; 4]> {
        let Internal { base, keep, .. } = self.looks.internal;
        let pair = (keep, base) == (Keep::Floats, Base::LuminanceAlpha);
        let texel = match self.index_at(At { column, row }) {
            Some(held) => reading.palette.map(|palette| palette.color_by(held, |part| f32::from(part) / 255.0)).absent(Absent::NotFound, Some([1.0; 4]))?,
            None => self.texel_by(if pair && reading.absent.is_some() { column / 2 } else { column }, row, |part| f32::from(part) / 255.0)?,
        };
        let [red, _, _, alpha] = texel;
        let texel = match reading.absent {
            Some(_) if pair && column.is_multiple_of(2) => [red; 4],
            Some(_) if pair => [alpha; 4],
            _ => texel,
        };
        let own = match (keep, base) {
            (Keep::Bytes, _) | (Keep::Floats, Base::Rgba | Base::Index) => [true; 4],
            (Keep::Floats, Base::Luminance | Base::Intensity) => [true, false, false, false],
            (Keep::Floats, Base::LuminanceAlpha) => [true, false, false, true],
            (Keep::Floats, Base::Alpha) => [false, false, false, true],
            (Keep::Floats, Base::Rgb) => [true, true, true, false],
        };
        Some(match reading.absent {
            None if is_plain => texel,
            None => reading.scales.round_trip(picked(own, texel, [0.0, 0.0, 0.0, 1.0])),
            Some(absent) => {
                picked(own, reading.change.texel(texel, reading.scales), reading.scales.round_trip(absent))
            }
        })
    }

    /// 読んだ色 `color` の明るさ。
    ///
    /// # 契約
    /// - 後: 1 に止めた三つの色の和。色を変えない (`recolors` が偽の) 単精度の数の明るさと強さは赤のまま @test(sake-gl texture::upload::tests::images_are_read_back) @test(sake::guests gltexread::the_default_host_matches_windows)
    fn luminance(&self, color: [f32; 4], recolors: bool) -> f32 {
        let [red, green, blue, _] = color;
        let is_sole = !recolors && self.looks.internal.keep == Keep::Floats && matches!(self.looks.internal.base, Base::Luminance | Base::Intensity);
        if is_sole { red } else { ((green + red) + blue).min(1.0) }
    }

    /// 形式 `format` で読むとき、単精度の数を倍率に通さずに写すか。
    ///
    /// # 契約
    /// - 後: 持つ成分の並びと同じ並びで読むときだけ @test(sake-gl texture::upload::tests::images_are_read_back) @test(sake::guests gltexel::the_default_host_matches_windows)
    fn is_plain(&self, format: PixelFormat) -> bool {
        self.looks.internal.keep == Keep::Floats && (self.looks.internal.base.laid_as(format) || matches!((self.looks.internal.base, format), (Base::Luminance | Base::Intensity, PixelFormat::Red)))
    }

    /// 下から `row` 行目を、画像 `image` の並びで `out` へ書く (glGetTexImage)。番号の段の色は `reading` の色の表の色。
    ///
    /// # 契約
    /// - 後: 色の変え方 `reading` を通した値。足りない所は書かない @test(sake-gl texture::upload::tests::images_are_read_back)
    /// - 変える: なし
    #[flux_rs::spec(fn(&Self, &Reading, &PixelFormat, Element, bool, u32, &mut [u8]))]
    pub fn read(&self, reading: &Reading<'_>, format: &PixelFormat, element: Element, swap: bool, row: u32, out: &mut [u8]) {
        let mut slots = out.chunks_exact_mut(element.bytes());
        if *format == PixelFormat::ColorIndex {
            for (held, slot) in (0..self.looks.width).map_while(|column| self.index_at(At { column, row })).zip(&mut slots) {
                put_word(slot, element.from_index(index_word(reading.change.index(f64::from(held)))), swap);
            }
            return;
        }
        let is_plain = self.is_plain(*format) || (*format == PixelFormat::Bgra && matches!(element, Element::Float | Element::Int | Element::UnsignedInt) && self.looks.internal.keep == Keep::Bytes);
        for color in (0..self.looks.width).map_while(|column| self.spread(reading, is_plain, column, row)) {
            let [red, green, blue, alpha] = color;
            for (part, slot) in format.parts().iter().zip(&mut slots) {
                let value = match part {
                    Part::Red => red,
                    Part::Green => green,
                    Part::Blue => blue,
                    Part::Alpha => alpha,
                    Part::Luminance => self.luminance(color, reading.absent.is_some()),
                    Part::Depth | Part::Stencil | Part::Index => 0.0,
                };
                put_word(slot, element.from_texel(value), swap);
            }
        }
    }
}

