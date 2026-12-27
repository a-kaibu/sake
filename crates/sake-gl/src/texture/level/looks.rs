//! 段の大きさと形式。

use super::*;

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
    pub(super) const fn sizes(self) -> [i32; 6] {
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
    pub(in crate::texture) fn is_drawn(&self) -> bool {
        !self.inner().contains(&0)
    }

    /// 次の段に要る大きさと形式。
    ///
    /// # 契約
    /// - 拒む: 両方の辺が 1 なら `None`
    /// - 後: 辺を半分 (1 まで) にした、同じ形式と縁 @test(sake-gl texture::cloth::tests::only_whole_chains_are_drawn)
    pub(in crate::texture) fn halved(&self) -> Option<Looks> {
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
    pub(in crate::texture) fn value(self, target: Target, name: u32) -> Result<Value, GlError> {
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
pub(super) enum Texels {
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
    pub(super) const fn laid_as(self, format: PixelFormat) -> bool {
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
