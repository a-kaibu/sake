//! 画素の試験と、描く先への書き込み。
//!
//! 順: 反射の色を足す (D3D9.SPECULAR)、霧 (D3D9.FOG)、アルファの試験 (D3D9.ALPHATEST: 8 ビットの値どうし)、ステンシル (D3D9.STENCIL)、深度
//! (D3D9.DEPTH: 24 ビットへ、半分は偶数へ丸めた値)、混ぜ ([`super::blend`])、書く段の選択 (D3D9.COLORWRITE)。

use super::blend::Blend;
use super::color::{Rgba, bounded, color, share};
use super::format::Format;
use super::stage::{Chain, Varied};
use crate::guest::host_len;
use crate::win::single::{floor_i32, narrow};

/// 比べ方 (D3DCMPFUNC)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Compare {
    /// いつも偽。
    Never,
    /// 小さければ真。
    Less,
    /// 等しければ真。
    Equal,
    /// 小さいか等しければ真。
    LessEqual,
    /// 大きければ真。
    Greater,
    /// 違えば真。
    NotEqual,
    /// 大きいか等しければ真。
    GreaterEqual,
    /// いつも真。
    Always,
}

impl Compare {
    /// 番号 `code` (D3DCMPFUNC) の比べ方。
    ///
    /// # 契約
    /// - 拒む: 1 から 8 でなければ `None`
    /// - 後: 番号の比べ方 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(in crate::win) const fn of(code: u32) -> Option<Self> {
        Some(match code {
            1 => Compare::Never,
            2 => Compare::Less,
            3 => Compare::Equal,
            4 => Compare::LessEqual,
            5 => Compare::Greater,
            6 => Compare::NotEqual,
            7 => Compare::GreaterEqual,
            8 => Compare::Always,
            _ => return None,
        })
    }

    /// `new` を `old` と比べた答え。
    ///
    /// # 契約
    /// - 後: 比べ方の式の真偽 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, T, T) -> bool)]
    fn holds<T: PartialOrd>(self, new: T, old: T) -> bool {
        match self {
            Compare::Never => false,
            Compare::Less => new < old,
            Compare::Equal => new == old,
            Compare::LessEqual => new <= old,
            Compare::Greater => new > old,
            Compare::NotEqual => new != old,
            Compare::GreaterEqual => new >= old,
            Compare::Always => true,
        }
    }
}

/// ステンシルの値の変え方 (D3DSTENCILOP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum StencilOp {
    /// 変えない。
    Keep,
    /// 0。
    Zero,
    /// 比べる値。
    Replace,
    /// 1 を足して端で止める。
    IncrementClamped,
    /// 1 を引いて端で止める。
    DecrementClamped,
    /// 桁を裏返す。
    Invert,
    /// 1 を足して回す。
    Increment,
    /// 1 を引いて回す。
    Decrement,
}

impl StencilOp {
    /// 番号 `code` (D3DSTENCILOP) の変え方。
    ///
    /// # 契約
    /// - 拒む: 1 から 8 でなければ `None`
    /// - 後: 番号の変え方 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(in crate::win) const fn of(code: u32) -> Option<Self> {
        Some(match code {
            1 => StencilOp::Keep,
            2 => StencilOp::Zero,
            3 => StencilOp::Replace,
            4 => StencilOp::IncrementClamped,
            5 => StencilOp::DecrementClamped,
            6 => StencilOp::Invert,
            7 => StencilOp::Increment,
            8 => StencilOp::Decrement,
            _ => return None,
        })
    }

    /// 値 `value` の変えた後の値。`reference` は比べる値。
    ///
    /// # 契約
    /// - 後: 変え方の式の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれも 8 ビット
    #[flux_rs::spec(fn(Self, u8, u8) -> u8)]
    const fn value(self, value: u8, reference: u8) -> u8 {
        match self {
            StencilOp::Keep => value,
            StencilOp::Zero => 0,
            StencilOp::Replace => reference,
            StencilOp::IncrementClamped => value.saturating_add(1),
            StencilOp::DecrementClamped => value.saturating_sub(1),
            StencilOp::Invert => !value,
            StencilOp::Increment => value.wrapping_add(1),
            StencilOp::Decrement => value.wrapping_sub(1),
        }
    }
}

/// ステンシルの試験。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Stencil {
    /// 比べ方。
    pub(in crate::win) compare: Compare,
    /// 比べる値。
    pub(in crate::win) reference: u8,
    /// 比べる桁。
    pub(in crate::win) mask: u8,
    /// 書く桁。
    pub(in crate::win) write: u8,
    /// 試験に落ちた、深度に落ちた、どちらも通ったときの変え方。
    pub(in crate::win) then: [StencilOp; 3],
}

/// 深度の試験。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Depth {
    /// 比べ方。
    pub(in crate::win) compare: Compare,
    /// 通った画素の深度を書くか。
    pub(in crate::win) write: bool,
}

/// アルファの試験。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct AlphaTest {
    /// 比べ方。
    pub(in crate::win) compare: Compare,
    /// 比べる値。
    pub(in crate::win) reference: u8,
}

/// 霧の濃さの決め方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win) enum FogMode {
    /// 頂点の割合。変換した頂点なら反射の色のアルファ。
    Vertex,
    /// 奥行と濃さの積の指数。
    Exponential {
        /// D3DRS_FOGDENSITY。
        density: f32,
        /// 積を二乗するか (D3DFOG_EXP2)。
        squared: bool,
    },
    /// 奥行の一次式。
    Linear {
        /// D3DRS_FOGSTART。
        start: f32,
        /// D3DRS_FOGEND。
        end: f32,
    },
}

/// 霧。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win) struct Fog {
    /// 濃さの決め方。
    pub(in crate::win) mode: FogMode,
    /// 奥行の代わりに、カメラからの隔たり (同次の座標) で決めるか。
    pub(in crate::win) far: bool,
    /// 色 (D3DCOLOR)。
    pub(in crate::win) color: u32,
}

impl FogMode {
    /// 奥行 `z` の画素か頂点の、霧の掛からない割合。`own` は頂点の割合。
    ///
    /// # 契約
    /// - 後: 倍精度で求めて 0 から 1 で止めた割合 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, f32, f32) -> f32)]
    pub(super) fn clear(self, z: f32, own: f32) -> f32 {
        let z = f64::from(z);
        let clear = match self {
            FogMode::Vertex => f64::from(own),
            FogMode::Exponential { density, squared } => {
                let thick = z * f64::from(density);
                libm::exp(if squared { -thick * thick } else { -thick })
            }
            FogMode::Linear { start, end } if start > end => 0.0,
            FogMode::Linear { start, end } => (f64::from(end) - z) / (f64::from(end) - f64::from(start)),
        };
        narrow(clear.clamp(0.0, 1.0))
    }
}

impl Fog {
    /// 色 `under` に霧を掛けた色。`z` は奥行、`own` は頂点の割合。
    ///
    /// # 契約
    /// - 後: 倍精度で求めて 0 から 1 で止めた割合の、単精度の混ぜ。アルファは変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, [f32; _], f32, f32) -> [f32; _])]
    fn over(&self, [red, green, blue, alpha]: Rgba, z: f32, own: f32) -> Rgba {
        let clear = self.mode.clear(z, own);
        let [fr, fg, fb, _] = color(self.color);
        let mix = |value: f32, fog: f32| clear * value + (1.0 - clear) * fog;
        [mix(red, fr), mix(green, fg), mix(blue, fb), alpha]
    }
}

/// 画素の色を求めた後の状態。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win) struct Output {
    /// 反射の色を足すか (D3DRS_SPECULARENABLE)。
    pub(in crate::win) specular: bool,
    /// 霧。
    pub(in crate::win) fog: Option<Fog>,
    /// アルファの試験。
    pub(in crate::win) alpha: Option<AlphaTest>,
    /// 深度の試験。
    pub(in crate::win) depth: Option<Depth>,
    /// ステンシルの試験。
    pub(in crate::win) stencil: Option<Stencil>,
    /// 描く先との混ぜ。
    pub(in crate::win) blend: Option<Blend>,
    /// 書く段 (D3DRS_COLORWRITEENABLE)。
    pub(in crate::win) lanes: u32,
    /// ビューポートの手前と奥の奥行。書く深度をこの間で止める。
    pub(in crate::win) range: [f32; 2],
}

/// 描く先。
#[derive(Debug)]
pub(in crate::win) struct Target<'a> {
    /// 幅。
    pub(in crate::win) width: u16,
    /// 高さ。
    pub(in crate::win) height: u16,
    /// 一行のバイト数。
    pub(in crate::win) pitch: usize,
    /// 形式。
    pub(in crate::win) format: Format,
    /// 上の行からの画素。
    pub(in crate::win) pixels: &'a mut [u8],
    /// 深度の面。
    pub(in crate::win) depths: Option<Depths<'a>>,
}

/// 深度の値の細かさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Grain {
    /// 16 ビット。
    Sixteen,
    /// 24 ビット。
    TwentyFour,
}

/// 深度の面。
#[derive(Debug)]
pub(in crate::win) struct Depths<'a> {
    /// 深度の値の細かさ。
    pub(in crate::win) grain: Grain,
    /// 一行の画素の数。
    pub(in crate::win) pitch: usize,
    /// 画素ごとの、深度 (上の 24 ビット) とステンシル (下の 8 ビット)。
    pub(in crate::win) pixels: &'a mut [u32],
}

impl Grain {
    /// 奥行 `z` の整数。
    ///
    /// # 契約
    /// - 後: 0 から 1 で止めて一番大きい整数を掛け、最も近い整数 (半分は偶数) へ丸めた値。NaN は 0 @kani(fixed3d_depths)
    ///
    /// 篩型で絞らない: 値はどの値でも (範囲で止める)
    #[flux_rs::spec(fn(Self, f32) -> u32)]
    pub(in crate::win) fn depth(self, z: f32) -> u32 {
        let most = match self {
            Grain::Sixteen => 65_535.0,
            Grain::TwentyFour => 16_777_215.0,
        };
        floor_i32((f64::from(bounded(z)) * most).round_ties_even()).unsigned_abs()
    }
}

impl Output {
    /// 深度とステンシル `stored` の画素に奥行の整数 `new` を描くか。`stored` を書き換える。
    ///
    /// # 契約
    /// - 後: 両方の試験を通れば真。ステンシルは試験の答えで変わり、深度は通ったときだけ書く @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: stored
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, &mut u32, u32) -> bool)]
    fn passes(&self, stored: &mut u32, new: u32) -> bool {
        let near = self.depth.is_none_or(|test| test.compare.holds(new, *stored >> 8));
        if let Some(Stencil { compare, reference, mask, write, then: [fail, hidden, pass] }) = self.stencil {
            let [old, ..] = stored.to_le_bytes();
            let kept = compare.holds(u32::from(reference & mask), u32::from(old & mask));
            let change = match (kept, near) {
                (false, _) => fail,
                (true, false) => hidden,
                (true, true) => pass,
            };
            let made = (old & !write) | (change.value(old, reference) & write);
            *stored = (*stored & !0xFF) | u32::from(made);
            if !kept {
                return false;
            }
        }
        if near && self.depth.is_some_and(|test| test.write) {
            *stored = (new << 8) | (*stored & 0xFF);
        }
        near
    }

    /// 値 `input` の画素の、段の色 `made` に反射の色と霧を足した色。
    ///
    /// # 契約
    /// - 後: 反射の色は 1 で止める @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, [f32; _], &V) -> [f32; _])]
    fn finished<V: Varied>(&self, made: Rgba, input: &V) -> Rgba {
        if !self.specular && self.fog.is_none() {
            return made;
        }
        let ([red, green, blue, alpha], [r, g, b, _], own) = (made, input.specular(), input.fog());
        let made = if self.specular { [(red + r).min(1.0), (green + g).min(1.0), (blue + b).min(1.0), alpha] } else { made };
        self.fog.map_or(made, |fog| fog.over(made.map(|value| value.clamp(0.0, 1.0)), if fog.far { input.distance() } else { input.depth() }, own))
    }

    /// 描く先 `target` の画素 (`x`, `y`) に、段の手順 `chain` の色を描く。
    ///
    /// # 契約
    /// - 後: 試験を通れば、混ぜて段を選んだ色。描く先の外なら何もしない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 変える: target
    #[flux_rs::spec(fn(&Self, &mut Target, [u16; _], &Chain, &V))]
    pub(super) fn draw<V: Varied>(&self, target: &mut Target<'_>, [x, y]: [u16; 2], chain: &Chain<'_>, input: &V) {
        if x >= target.width || y >= target.height {
            return;
        }
        let (column, row) = (host_len(u32::from(x)), host_len(u32::from(y)));
        let bytes = target.format.bytes();
        let start = row.saturating_mul(target.pitch).saturating_add(column.saturating_mul(bytes));
        let Some(pixel) = target.pixels.get_mut(start..start.saturating_add(bytes)) else { return };
        let [near, far] = self.range;
        let mut tested = || {
            let Some(depths) = target.depths.as_mut() else { return true };
            let stored = depths.pixels.get_mut(row.saturating_mul(depths.pitch).saturating_add(column));
            stored.is_some_and(|stored| self.passes(stored, depths.grain.depth(input.depth().max(near).min(far))))
        };
        // アルファの試験が無ければ、隠れた画素の色は求めない。
        let made = if let Some(test) = self.alpha {
            let made = self.finished(chain.color(input), input);
            let [_, _, _, alpha] = made;
            if !test.compare.holds(alpha, share(test.reference)) || !tested() {
                return;
            }
            made
        } else {
            if !tested() {
                return;
            }
            self.finished(chain.color(input), input)
        };
        let all = self.lanes & 0xF == 0xF;
        if self.blend.is_none() && all {
            target.format.write(made, pixel);
            return;
        }
        let old = target.format.real(pixel, 0, &[]);
        let made = self.blend.map_or(made, |blend| blend.mixed(made, old, (target.format.mixes_whole(), target.format.is_padded())));
        let mut kept = made;
        for ((value, old), bit) in kept.iter_mut().zip(old).zip([1, 2, 4, 8]) {
            if self.lanes & bit == 0 {
                *value = old;
            }
        }
        target.format.write(kept, pixel);
    }
}
