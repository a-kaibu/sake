//! 標本の取り方と、テクスチャの面。

use sake_save::Save;
use super::*;

/// テクスチャの外の座標の扱い (D3DTEXTUREADDRESS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Address {
    /// 繰り返す。
    Wrap,
    /// 端のテクセルで止める。
    Clamp,
}

impl Address {
    /// 長さ `len` の並びの、`index` 番のテクセルの番号。
    ///
    /// # 契約
    /// - 前: `len` は正 @caller
    /// - 後: 0 以上 `len` 未満で、内の番号は変わらない @test(sake::guests d3d9draw::the_default_host_matches_windows) @kani(d3d9_address_stays_inside)
    pub(in crate::drawing) fn index(self, index: i32, len: i32) -> i32 {
        // 内の番号は割り算をせずに返す。
        if (0..len).contains(&index) {
            return index;
        }
        match self {
            Address::Wrap => index.checked_rem_euclid(len).absent(Absent::DividedByZero, 0),
            Address::Clamp => index.clamp(0, len.saturating_sub(1).max(0)),
        }
    }
}

/// 標本の取り方 (D3DTEXTUREFILTERTYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Filter {
    /// 一番近いテクセル。
    Point,
    /// 隣り合う四つのテクセルの混ぜ。
    Linear,
}

/// 線形の標本の混ぜ方。元の形式で決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Mixing {
    /// 32 ビットの色: 1/128 より小さい端数を捨てる。
    Fine,
    /// DXT: 8 ビットより小さい端数を捨てる。
    Whole,
    /// 16 ビットの色: 段の一番大きい値 (青・緑・赤・アルファの順) で割った単精度で混ぜる。
    Levels([u8; 4]),
}

/// 描く命令が持つテクスチャ: その時の画素と、標本の取り方。
#[derive(Clone, Debug, Save)]
pub struct Sheet {
    /// 幅。
    pub width: u16,
    /// 高さ。
    pub height: u16,
    /// 行の詰まった青・緑・赤・アルファの画素。
    pub texels: Rc<Vec<u8>>,
    /// アルファを持つ形式か。持たなければ 255 として読む。
    pub alpha: bool,
    /// 横と縦の外の扱い。
    pub address: [Address; 2],
    /// 標本の取り方。
    pub filter: Filter,
    /// 線形の標本の混ぜ方。
    pub mixing: Mixing,
}

impl Sheet {
    /// 標本の計算が読む形。
    ///
    /// # 契約
    /// - 後: 同じ大きさ・画素・取り方のテクスチャ @test(sake::guests d3d9draw::the_default_host_matches_windows)
    pub(in crate::drawing) fn texture(&self) -> Texture<'_> {
        Texture { width: self.width, height: self.height, texels: self.texels.as_chunks::<4>().0, alpha: self.alpha, address: self.address, filter: self.filter, mixing: self.mixing }
    }
}
