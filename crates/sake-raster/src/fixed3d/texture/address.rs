//! テクスチャの外の座標の扱い (D3D9.TEX.ADDRESS)。

use sake_num::{Absent, OrAbsent as _};

/// テクスチャの外の座標の扱い (D3DTEXTUREADDRESS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    /// 繰り返す。
    Wrap,
    /// 裏返して繰り返す。
    Mirror,
    /// 端のテクセルで止める。
    Clamp,
    /// 縁の色を読む。
    Border,
    /// 一度だけ裏返して、端で止める。
    MirrorOnce,
}

impl Address {
    /// 番号 `code` (D3DTEXTUREADDRESS) の扱い。
    ///
    /// # 契約
    /// - 拒む: 1 から 5 でなければ `None` (x86 の実行系は描くと落ちる: D3D9.TEX.ADDRESSX86)
    /// - 後: 番号の扱い @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(code: u32) -> Option<Self> {
        Some(match code {
            1 => Address::Wrap,
            2 => Address::Mirror,
            3 => Address::Clamp,
            4 => Address::Border,
            5 => Address::MirrorOnce,
            _ => return None,
        })
    }

    /// 長さ `len` の並びの、`index` 番のテクセルの番号。
    ///
    /// # 契約
    /// - 前: `len` は正 @caller
    /// - 拒む: 縁の色を読む番号なら `None`
    /// - 後: 0 以上 `len` 未満で、内の番号は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows) @kani(fixed3d_addresses)
    pub(in crate::fixed3d) fn index(self, index: i32, len: i32) -> Option<i32> {
        if (0..len).contains(&index) {
            return Some(index);
        }
        let last = len.saturating_sub(1).max(0);
        // 裏返しは -1 を 0 に、-2 を 1 に写す。
        let folded = if index < 0 { !index } else { index };
        Some(match self {
            Address::Wrap => index.checked_rem_euclid(len).absent(Absent::DividedByZero, 0),
            Address::Mirror => {
                let at = folded.checked_rem_euclid(len.saturating_mul(2)).absent(Absent::DividedByZero, 0);
                if at < len { at } else { last.saturating_sub(at.saturating_sub(len)) }
            }
            Address::Clamp => index.clamp(0, last),
            Address::Border => return None,
            Address::MirrorOnce => folded.min(last),
        })
    }
}
