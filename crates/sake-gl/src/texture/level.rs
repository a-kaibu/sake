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
use crate::texture::Target;
use crate::transfer::Change;
use crate::value::Value;

mod looks;
mod read;
mod shrink;

pub use looks::{At, Base, Internal, Keep, LevelName, Looks, Tried};
use looks::Texels;
pub(in crate::texture) use shrink::Unmeasured;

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
    /// RGB の段のアルファを 1 で読むか (ドライバーのある機械の文脈。guest/gl2npot.golden)。
    pub opaque: bool,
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
    looks: Looks,
    /// 画素。
    texels: Texels,
}

/// 0 から 1 の値 `value` のバイト。
///
/// # 契約
/// - 後: 255 を掛けて四捨五入した値 @test(sake-gl texture::upload::tests::images_are_kept_as_their_format) @kani(gl_texture_bytes)
pub(crate) fn byte(value: f32) -> u8 {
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
    #[flux_rs::spec(fn(&mut Self, At, &[[f32; 4]], Offered))]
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
    /// - 後: 0 から 1 の値。バイトは 255 で割った値 @test(sake-gl texture::upload::tests::parts_of_images_are_replaced)
    #[must_use]
    pub fn texel(&self, At { column, row }: At) -> Option<[f32; 4]> {
        self.texel_by(column, row, |part| f32::from(part) / 255.0)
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
}

