//! テクスチャと標本器の型。

use super::super::element::{Class, Element};
use super::*;
use crate::shading::output::Compare;
pub use super::wide::Wide;

/// 要素が 8 ビットのテクセルの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Octets {
    /// 赤・緑・青・アルファ。
    Rgba,
    /// 青・緑・赤・アルファ。
    Bgra,
    /// 青・緑・赤と使わない 8 ビット。
    Bgrx,
    /// アルファだけ。
    Alpha,
    /// 赤だけ。
    Red,
    /// 赤と緑。
    Pair,
}

impl Octets {
    /// テクセルが持つ要素 (赤・緑・青・アルファ)。
    ///
    /// # 契約
    /// - 後: 持たない要素は 0・0・0・1 になる @test(narrow_forms_fill_what_they_lack)
    const fn present(self) -> [bool; 4] {
        match self {
            Octets::Rgba | Octets::Bgra => [true; 4],
            Octets::Bgrx => [true, true, true, false],
            Octets::Alpha => [false, false, false, true],
            Octets::Red => [true, false, false, false],
            Octets::Pair => [true, true, false, false],
        }
    }

    /// 要素が一つか二つの形。混ぜない標本は単精度のまま読み、縁の色を 8 ビットに丸めない (guest/d3d11texels.golden)。
    ///
    /// # 契約
    /// - 後: アルファだけ、赤だけ、赤と緑 @test(narrow_forms_fill_what_they_lack)
    pub(in crate::shading) const fn narrow(self) -> bool {
        matches!(self, Octets::Alpha | Octets::Red | Octets::Pair)
    }
}

/// テクセルの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Texels {
    /// 要素が 8 ビット。
    Octets(Octets),
    /// 4×4 のテクセルの塊に縮めた並び。
    Packed(Block),
    /// 8 ビットより広いか sRGB の並び。
    Wide(Wide),
    /// 整数の並び。番地で読むだけで、標本しない。
    Whole(Element),
}

impl Texels {
    /// 読んだ値の型。
    ///
    /// # 契約
    /// - 後: 整数の並びだけが整数 @test(sake::guests d3d11intload::the_default_host_matches_windows)
    #[must_use]
    pub const fn class(self) -> Class {
        match self {
            Texels::Whole(element) => element.class(),
            Texels::Octets(_) | Texels::Packed(_) | Texels::Wide(_) => Class::Float,
        }
    }

    /// テクセルが持つ要素 (赤・緑・青・アルファ)。
    ///
    /// # 契約
    /// - 後: 持たない要素は 0・0・0・1 になる @test(narrow_forms_fill_what_they_lack)
    pub(in crate::shading) const fn present(self) -> [bool; 4] {
        match self {
            Texels::Octets(octets) => octets.present(),
            Texels::Packed(_) => [true; 4],
            Texels::Wide(kind) => kind.present(),
            Texels::Whole(element) => element.present(),
        }
    }
}

/// 標本するテクスチャ。
#[derive(Clone, Debug, Save)]
pub struct Texture {
    /// 資源の中身。
    pub memory: Contents,
    /// テクセルの並び。
    pub texels: Texels,
    /// 見える面。
    pub surfaces: Surfaces,
    /// 8 ビットの線形の標本の端数を切り捨てるか ([`Recipe::passes_through`] のシェーダーが、混ぜずに 8 ビットの描く先へ書くとき)。
    pub truncates: bool,
    /// 1D のテクスチャか。異方性の取り方でも跡を引かない (guest/d3d11line.golden)。
    pub line: bool,
}

/// テクスチャの見える面。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Surfaces {
    /// 2D: 見える枚ごとの、見える段の面 (大きい順)。一枚のテクスチャは一枚の並び。どの枚も段の数は同じ。
    Layers(Vec<Vec<Slab>>),
    /// 3D: 見える段 (大きい順) ごとの、奥行きの順の面。
    Volume(Vec<Vec<Slab>>),
    /// 立方体: +X、-X、+Y、-Y、+Z、-Z の順の面ごとの、見える段の面 (大きい順)。実機と比べた 8 ビットの形だけを持つ。
    Cube(Octets, [Vec<Slab>; 6]),
}

/// 一つの画素が読む、段の並び。
#[derive(Clone, Copy, Debug)]
pub(in crate::shading) enum Stack<'a> {
    /// 一枚の、段の面。
    Flat(&'a [Slab]),
    /// 段ごとの奥行きの面と、奥行きの座標。
    Deep(&'a [Vec<Slab>], f32),
    /// 立方体の 6 面と、画素の当たる面。
    Cube(Octets, &'a [Vec<Slab>; 6], Face),
}

impl Surfaces {
    /// 座標 `[u, v, w]` の画素の読む段の並びと、面の中の座標。2D では `w` は枚の番号で、立方体では三つが向き。
    ///
    /// # 契約
    /// - 後: 2D は `w` を偶数丸めして 0 と最後の枚の番号の間に止めた枚 (NaN は 0、枚が無ければ空)、3D は全ての段、立方体は向きの当たる面とその座標 @test(a_layer_is_rounded_to_even_and_kept_inside) @test(sake::guests d3d11sheets::the_default_host_matches_windows) @test(sake::guests d3d11cube::the_default_host_matches_windows)
    pub(in crate::shading) fn spot(&self, [u, v, w]: [f32; 3]) -> (Stack<'_>, [f32; 2]) {
        match self {
            Surfaces::Layers(layers) => {
                let rounded = if w.is_nan() { 0 } else { trunc_i32(w.round_ties_even()) };
                let index = sake_num::host_len(rounded.max(0).cast_unsigned()).min(layers.len().saturating_sub(1));
                (Stack::Flat(layers.get(index).map(Vec::as_slice).absent(sake_num::Absent::PastEnd, &[])), [u, v])
            }
            Surfaces::Volume(levels) => (Stack::Deep(levels, w), [u, v]),
            Surfaces::Cube(kind, faces) => {
                let face = Face::of([u, v, w]);
                (Stack::Cube(*kind, faces, face), face.project([u, v, w]))
            }
        }
    }

    /// 一番大きい段の初めの面。
    ///
    /// # 契約
    /// - 後: 面が無ければ `None` @test(a_layer_is_rounded_to_even_and_kept_inside)
    #[must_use]
    pub(in crate::shading) fn first(&self) -> Option<Slab> {
        match self {
            Surfaces::Layers(layers) => layers.first().and_then(|levels| levels.first()).copied(),
            Surfaces::Volume(levels) => levels.first().and_then(|slices| slices.first()).copied(),
            Surfaces::Cube(_, [right, ..]) => right.first().copied(),
        }
    }

    /// 段の数。
    ///
    /// # 契約
    /// - 後: 2D は初めの枚の段の数、3D は段の数 @test(a_layer_is_rounded_to_even_and_kept_inside)
    #[must_use]
    pub(in crate::shading) fn count(&self) -> usize {
        match self {
            Surfaces::Layers(layers) => layers.first().map(Vec::len).absent(sake_num::Absent::PastEnd, 0),
            Surfaces::Volume(levels) => levels.len(),
            Surfaces::Cube(_, [right, ..]) => right.len(),
        }
    }

    /// 3D の一番大きい段の奥行き。2D は `None`。
    ///
    /// # 契約
    /// - 後: 3D の初めの段の面の数 @test(a_layer_is_rounded_to_even_and_kept_inside)
    #[must_use]
    pub(in crate::shading) fn depth(&self) -> Option<usize> {
        match self {
            Surfaces::Layers(_) | Surfaces::Cube(..) => None,
            Surfaces::Volume(levels) => levels.first().map(Vec::len),
        }
    }
}

/// 外の座標の扱い (D3D11_TEXTURE_ADDRESS_MODE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Reach {
    /// 繰り返す。
    Wrap,
    /// 折り返す。
    Mirror,
    /// 端のテクセルで止める。
    Clamp,
    /// 外は縁の色。
    Border,
    /// 一度だけ折り返し、その外は端のテクセルで止める。
    Once,
}

impl Reach {
    /// 番号 `word` の扱い。
    ///
    /// # 契約
    /// - 拒む: 1 から 5 でなければ `None`
    /// - 後: D3D11_TEXTURE_ADDRESS_MODE の番号の扱い @kani(shading_reach_stays_inside)
    #[must_use]
    pub const fn of(word: u32) -> Option<Self> {
        Some(match word {
            1 => Reach::Wrap,
            2 => Reach::Mirror,
            3 => Reach::Clamp,
            4 => Reach::Border,
            5 => Reach::Once,
            _ => return None,
        })
    }

    /// 長さ `len` の並びの、`index` 番のテクセルの番号。
    ///
    /// # 契約
    /// - 拒む: 縁の色を読む外の番号なら `None`
    /// - 後: 0 以上 `len` 未満で、内の番号は変わらない @kani(shading_reach_stays_inside)
    pub(in crate::shading) fn index(self, index: i32, len: u16) -> Option<u32> {
        let len = u32::from(len);
        if index >= 0 && index.unsigned_abs() < len {
            return Some(index.unsigned_abs());
        }
        let last = len.saturating_sub(1);
        // 0 の左の番号の、0 から数えた隔たり。
        let folded = if index < 0 { !index.cast_unsigned() } else { index.unsigned_abs() };
        match self {
            Reach::Wrap => {
                let rest = folded.checked_rem(len)?;
                Some(if index < 0 { last.saturating_sub(rest) } else { rest })
            }
            Reach::Mirror => {
                let rest = folded.checked_rem(len)?;
                let odd = folded.checked_div(len)? & 1 == 1;
                Some(if odd { last.saturating_sub(rest) } else { rest })
            }
            Reach::Clamp => Some(if index < 0 { 0 } else { last }),
            Reach::Border => None,
            Reach::Once => Some(folded.min(last)),
        }
    }
}

/// 読んだテクセルのまとめ方 (D3D11_FILTER_REDUCTION_TYPE)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Reduction {
    /// 重みを掛けて混ぜる。
    #[default]
    Weighted,
    /// 基準と比べた 0 か 1 を混ぜる。
    Compare(Compare),
    /// 重みの付くテクセルの小さい値。
    Minimum,
    /// 重みの付くテクセルの大きい値。
    Maximum,
}

/// 標本の取り方。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Sampler {
    /// テクセルのまとめ方。
    pub reduction: Reduction,
    /// 縮めるとき、広げるとき、段の間で混ぜるか。
    pub blends: [bool; 3],
    /// 横と縦と奥行きの外の扱い。
    pub reach: [Reach; 3],
    /// 段に足す値。
    pub bias: f32,
    /// 段の範囲。
    pub range: [f32; 2],
    /// 縁の色。
    pub border: Four<f32>,
    /// 異方性の上限。1 なら引き伸ばした向きを見ない。
    pub anisotropy: u8,
}

/// 面の中の隣り合うテクセルの混ぜ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shading) enum Blend {
    /// 最も近いテクセル。
    Nearest,
    /// 縮めるときの、四つの混ぜ。
    Shrinking,
    /// 広げるときの、四つの混ぜ。
    Widening,
}

impl Sampler {
    /// 段の選び方 `chosen` で、隣り合うテクセルを混ぜるか。
    ///
    /// # 契約
    /// - 後: 広げるときと縮めるときの取り方 @test(narrow_forms_fill_what_they_lack)
    pub(super) const fn smooth(&self, chosen: Chosen) -> bool {
        let [smaller, larger, _] = self.blends;
        if chosen.larger { larger } else { smaller }
    }

    /// 段の選び方 `chosen` の、面の中の混ぜ方。
    ///
    /// # 契約
    /// - 後: 混ぜないか、縮めるか広げる混ぜ @test(sake::guests d3d11nanmix::the_default_host_matches_windows)
    pub(super) const fn blend(&self, chosen: Chosen) -> Blend {
        match (self.smooth(chosen), chosen.larger) {
            (false, _) => Blend::Nearest,
            (true, false) => Blend::Shrinking,
            (true, true) => Blend::Widening,
        }
    }
}
