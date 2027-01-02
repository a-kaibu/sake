//! 標本器の取り方の型。

use super::*;
use crate::shading::output::Compare;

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
