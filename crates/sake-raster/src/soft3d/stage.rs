//! テクスチャの段 0 の色とアルファの演算 (D3DTSS_COLOROP・D3DTSS_ALPHAOP) と、その引数。
//!
//! 規則は Windows 実機の出力 (guest/d3d7text.golden の operations と guest/d3d7tss.golden) で確かめる。

use sake_num::{Absent, Clamped, OrAbsent as _};

use super::texture::Color;

/// 引数の値を裏返す印 (D3DTA_COMPLEMENT) と、アルファで置き換える印 (D3DTA_ALPHAREPLICATE)。
const COMPLEMENT: u32 = 0x10;
const REPLICATE: u32 = 0x20;

/// 二つの値の演算 (D3DTEXTUREOP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// 頂点の色のまま。
    Current,
    /// 第一の引数。
    First,
    /// 第二の引数。
    Second,
    /// 積の 2^`0` 倍。
    Modulate(u32),
    /// 和。
    Add,
    /// 和から 128 を引いた値の 2^`0` 倍。
    AddSigned(u32),
    /// 差の代わりの、下の 8 ビットで回る和。
    Subtract,
    /// 和から積を引いた値。
    AddSmooth,
    /// 重みで混ぜる。
    Blend(Weight),
    /// 第二の引数をテクスチャの透け具合で弱めて足す。
    Premultiplied,
    /// 第二の引数をテクスチャのアルファで弱めて足す。
    AddColorByAlpha,
    /// 積にテクスチャのアルファを足す。
    AddAlphaToProduct,
}

/// 混ぜる演算の重み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    /// 頂点のアルファ。
    Vertex,
    /// テクスチャのアルファ。
    Texture,
    /// レンダーステート 60 の色のアルファ。
    Factor,
}

impl Operation {
    /// 番号 `code` の色の演算。ソフトウェアの装置の知らない番号は頂点の色のまま (実機: guest/d3d6mode.golden の colorop)。
    #[must_use]
    pub const fn of_color(code: u32) -> Self {
        match code {
            18 => Operation::AddColorByAlpha,
            19 => Operation::AddAlphaToProduct,
            _ => Self::of_alpha(code),
        }
    }

    /// 番号 `code` のアルファの演算。ソフトウェアの装置の知らない番号は頂点のアルファのまま (実機: guest/d3d7text.golden の alphaop)。
    #[must_use]
    pub const fn of_alpha(code: u32) -> Self {
        match code {
            2 => Operation::First,
            3 => Operation::Second,
            4 => Operation::Modulate(0),
            5 => Operation::Modulate(1),
            6 => Operation::Modulate(2),
            7 => Operation::Add,
            8 => Operation::AddSigned(0),
            9 => Operation::AddSigned(1),
            10 => Operation::Subtract,
            11 => Operation::AddSmooth,
            12 => Operation::Blend(Weight::Vertex),
            13 => Operation::Blend(Weight::Texture),
            14 => Operation::Blend(Weight::Factor),
            15 => Operation::Premultiplied,
            _ => Operation::Current,
        }
    }
}

/// 引数の値の出どころ (D3DTA_SELECTMASK の下の 4 ビット)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// 頂点の色 (DIFFUSE と段 0 の CURRENT、それ以外の番号)。
    Vertex,
    /// テクセル。
    Texture,
    /// 一定の色。
    Factor,
    /// 鏡面の色。段の演算では 0。
    Specular,
}

/// 演算の引数 (D3DTA)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Argument {
    /// 出どころ。
    pub source: Source,
    /// 値を裏返すか。
    pub complement: bool,
    /// アルファを色にも写すか。
    pub replicate: bool,
}

impl Argument {
    /// 番号 `code` の引数。
    #[must_use]
    pub const fn of(code: u32) -> Self {
        let source = match code & 0xf {
            2 => Source::Texture,
            3 => Source::Factor,
            4 => Source::Specular,
            _ => Source::Vertex,
        };
        Self { source, complement: code & COMPLEMENT != 0, replicate: code & REPLICATE != 0 }
    }

    /// 出どころの値 `color` に印を効かせる。アルファで置き換えてから裏返す。
    fn marked(self, color: Color) -> Color {
        let [.., alpha] = color;
        let color = if self.replicate { [alpha; 4] } else { color };
        if self.complement { color.map(|value| 255u32.saturating_sub(value)) } else { color }
    }
}

/// 演算一つと、二つの引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// 演算。
    pub operation: Operation,
    /// 引数。
    pub arguments: [Argument; 2],
}

impl Step {
    /// 二つの引数の値。第一の引数がテクスチャでなければ `None` (実機: 演算をせず頂点の色のまま。guest/d3d7text.golden の colorarg1)。
    ///
    /// 第二の引数は頂点の色か一定の色か 0 の鏡面の色で、テクスチャは選べず頂点の色になる (実機: guest/d3d7text.golden の colorarg2)。
    fn given(self, texel: Color, vertex: Color, factor: u32) -> Option<(Color, Color)> {
        let [first, second] = self.arguments;
        if first.source != Source::Texture {
            return None;
        }
        let other = match second.source {
            Source::Texture => return Some((first.marked(texel), vertex)),
            Source::Factor => {
                let [blue, green, red, alpha] = factor.to_le_bytes();
                [red, green, blue, alpha].map(u32::from)
            }
            Source::Specular => [0; 4],
            Source::Vertex => vertex,
        };
        Some((first.marked(texel), second.marked(other)))
    }
}

/// 段 0 の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stage {
    /// 色の演算。
    pub color: Step,
    /// アルファの演算。
    pub alpha: Step,
    /// 一定の色 (レンダーステート 60、0xAARRGGBB)。
    pub factor: u32,
}

/// 演算の、重みに使うアルファ。
#[derive(Clone, Copy)]
struct Alphas {
    vertex: u32,
    texture: u32,
    factor: u32,
}

/// 0 から 255 の値 `t` と `d` の演算。積は 256 で割って切り捨て。どちらの引数も使わない演算なら `None`。
fn operated(operation: Operation, t: u32, d: u32, alphas: Alphas) -> Option<i64> {
    let (t, d, texture) = (i64::from(t), i64::from(d), i64::from(alphas.texture));
    let part = |value: i64, weight: i64| value.wrapping_mul(weight) >> 8;
    let sum = t.wrapping_add(d);
    let value = match operation {
        Operation::Current => return None,
        Operation::First => t,
        Operation::Second => d,
        Operation::Modulate(times) => t.wrapping_mul(d).wrapping_shr(8u32.saturating_sub(times)),
        Operation::Add => sum,
        Operation::AddSigned(times) => sum.wrapping_sub(128).wrapping_shl(times),
        Operation::Subtract => sum & 255,
        Operation::AddSmooth => t.wrapping_add(part(255i64.wrapping_sub(t), d)).wrapping_sub(d),
        Operation::Blend(weight) => {
            let weight = match weight {
                Weight::Vertex => alphas.vertex,
                Weight::Texture => alphas.texture,
                Weight::Factor => alphas.factor,
            };
            d.wrapping_add(part(t.wrapping_sub(d), i64::from(weight)))
        }
        Operation::Premultiplied => t.wrapping_add(part(d, 255i64.wrapping_sub(texture))),
        Operation::AddColorByAlpha => t.wrapping_add(part(d, texture)),
        Operation::AddAlphaToProduct => part(t, d).wrapping_add(texture),
    };
    Some(value)
}

/// 0 から 255 に収めた値。
fn kept(value: i64) -> u32 {
    u32::clamped(value.clamp(0, 255))
}

impl Stage {
    /// テクスチャの色 `texel` と頂点の色 `vertex` から、画素の赤・緑・青・アルファ。
    ///
    /// 色の [`Operation::AddSmooth`] は下の 8 ビットで回り、アルファでは 0 で止まる (実機: guest/d3d7text.golden の colorop と alphaop)。
    #[must_use]
    pub fn shaded(&self, texel: Color, vertex: Color) -> Color {
        let ([.., texture], [red, green, blue, alpha]) = (texel, vertex);
        let alphas = Alphas { vertex: alpha, texture, factor: self.factor >> 24 };
        let [red, green, blue] = match self.color.given(texel, vertex, self.factor) {
            Some(([t_red, t_green, t_blue, _], [d_red, d_green, d_blue, _])) => {
                let operation = self.color.operation;
                let run = |t: u32, d: u32, bare: u32| match operated(operation, t, d, alphas) {
                    Some(value) => kept(if operation == Operation::AddSmooth { value & 255 } else { value }),
                    None => bare,
                };
                [run(t_red, d_red, red), run(t_green, d_green, green), run(t_blue, d_blue, blue)]
            }
            None => [red, green, blue],
        };
        let alpha = match self.alpha.given(texel, vertex, self.factor) {
            Some(([.., t], [.., d])) => operated(self.alpha.operation, t, d, alphas).map(kept).absent(Absent::Declined, alpha),
            None => alpha,
        };
        [red, green, blue, alpha]
    }
}
