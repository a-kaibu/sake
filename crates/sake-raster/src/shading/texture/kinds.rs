//! テクスチャと標本器の型。

use super::*;

/// テクセルの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Texels {
    /// 赤・緑・青・アルファの 8 ビット。
    #[save(1)]
    Rgba,
    /// 青・緑・赤・アルファの 8 ビット。
    #[save(2)]
    Bgra,
    /// アルファだけの 8 ビット。
    #[save(3)]
    Alpha,
    /// 赤だけの 16 ビット。
    #[save(4)]
    Word,
    /// 赤だけの単精度。
    #[save(5)]
    Single,
    /// 4×4 のテクセルの塊に縮めた並び。
    #[save(6)]
    Packed(#[save(1)] Block),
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
