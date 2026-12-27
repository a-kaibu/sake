//! テクスチャと標本器の型。

use super::*;
pub use super::wide::Wide;

/// 要素が 8 ビットのテクセルの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Octets {
    /// 赤・緑・青・アルファ。
    #[save(1)]
    Rgba,
    /// 青・緑・赤・アルファ。
    #[save(2)]
    Bgra,
    /// 青・緑・赤と使わない 8 ビット。
    #[save(3)]
    Bgrx,
    /// アルファだけ。
    #[save(4)]
    Alpha,
    /// 赤だけ。
    #[save(5)]
    Red,
    /// 赤と緑。
    #[save(6)]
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
    #[save(1)]
    Octets(#[save(1)] Octets),
    /// 4×4 のテクセルの塊に縮めた並び。
    #[save(2)]
    Packed(#[save(1)] Block),
    /// 8 ビットより広いか sRGB の並び。
    #[save(3)]
    Wide(#[save(1)] Wide),
}

impl Texels {
    /// テクセルが持つ要素 (赤・緑・青・アルファ)。
    ///
    /// # 契約
    /// - 後: 持たない要素は 0・0・0・1 になる @test(narrow_forms_fill_what_they_lack)
    pub(in crate::shading) const fn present(self) -> [bool; 4] {
        match self {
            Texels::Octets(octets) => octets.present(),
            Texels::Packed(_) => [true; 4],
            Texels::Wide(kind) => kind.present(),
        }
    }
}

/// 標本するテクスチャ。
#[derive(Clone, Debug, Save)]
pub struct Texture {
    /// 資源の中身。
    #[save(1)]
    pub memory: Contents,
    /// テクセルの並び。
    #[save(2)]
    pub texels: Texels,
    /// 見える段の面。大きい順。
    #[save(3)]
    pub levels: Vec<Slab>,
}

/// 外の座標の扱い (D3D11_TEXTURE_ADDRESS_MODE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Reach {
    /// 繰り返す。
    #[save(1)]
    Wrap,
    /// 折り返す。
    #[save(2)]
    Mirror,
    /// 端のテクセルで止める。
    #[save(3)]
    Clamp,
    /// 外は縁の色。
    #[save(4)]
    Border,
    /// 一度だけ折り返し、その外は端のテクセルで止める。
    #[save(5)]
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

/// 標本の取り方。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Sampler {
    /// 縮めるとき、広げるとき、段の間で混ぜるか。
    #[save(1)]
    pub blends: [bool; 3],
    /// 横と縦の外の扱い。
    #[save(2)]
    pub reach: [Reach; 2],
    /// 段に足す値。
    #[save(3)]
    pub bias: f32,
    /// 段の範囲。
    #[save(4)]
    pub range: [f32; 2],
    /// 縁の色。
    #[save(5)]
    pub border: Four<f32>,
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
}
