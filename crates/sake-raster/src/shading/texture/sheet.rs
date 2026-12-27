//! 一つの面の段から、テクセルを読んで混ぜる。

use super::*;

/// 開いたテクスチャの一つの段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Sheet<'a> {
    /// 資源のバイト。
    pub(super) bytes: &'a [u8],
    /// 面。
    pub(super) surface: Slab,
}

impl Sheet<'_> {
    /// `N` バイトのテクセル。
    ///
    /// # 契約
    /// - 後: 資源の外は 0 @test(texels_are_mixed_in_order)
    pub(super) fn texel<const N: usize>(&self, column: u32, row: u32) -> [u8; N] {
        let start = host_len(row).saturating_mul(self.surface.row).saturating_add(host_len(column).saturating_mul(N)).saturating_add(self.surface.offset);
        self.bytes.get(start..).and_then(|rest| rest.first_chunk::<N>()).copied().absent(Absent::PastEnd, [0; N])
    }

    /// 種類 `kind` の塊に縮めたテクセル。
    ///
    /// # 契約
    /// - 後: 赤・緑・青・アルファ。資源の外は 0 @test(packed_texels_are_read_from_their_blocks) @test(sake::guests d3d11packed::the_default_host_matches_windows)
    pub(super) fn packed(&self, kind: Block, column: u32, row: u32) -> [u8; 4] {
        let line = host_len(row / 4).saturating_mul(self.surface.row);
        let start = host_len(column / 4).saturating_mul(kind.size()).saturating_add(line).saturating_add(self.surface.offset);
        self.bytes.get(start..).and_then(|raw| texel(kind, raw, (row & 3) << 2 | column & 3)).absent(Absent::PastEnd, [0; 4])
    }

    /// 座標 (`u`, `v`) を、テクセルを読む `load` で標本する。`blends` は隣と混ぜるか。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の、一つの段の標本 @test(texels_are_mixed_in_order)
    #[inline]
    pub(super) fn sample<T: Mixed, F: Fn(&Self, Option<(u32, u32)>) -> Four<T>>(&self, [u, v]: [f32; 2], blends: bool, reach: [Reach; 2], load: F) -> Four<T> {
        let Slab { width, height, .. } = self.surface;
        let [across, down] = reach;
        let (x, y) = (u * f32::from(width), v * f32::from(height));
        if !blends {
            return load(self, place(across.index(floor(x), width), down.index(floor(y), height)));
        }
        // 配列の `map` と `zip` は呼び出しが残って遅いので、四つのテクセルを一つずつ読む。
        let (x, y) = (floor((x - 0.5) * 256.0), floor((y - 0.5) * 256.0));
        let (left, right) = (across.index(x >> 8, width), across.index((x >> 8).saturating_add(1), width));
        let (top, bottom) = (down.index(y >> 8, height), down.index((y >> 8).saturating_add(1), height));
        let near = toward(load(self, place(left, top)), load(self, place(left, bottom)), y & 255);
        let far = toward(load(self, place(right, top)), load(self, place(right, bottom)), y & 255);
        toward(near, far, x & 255)
    }
}

/// 列と行の番号が両方在るときの、テクセルの位置。
///
/// # 契約
/// - 拒む: どちらかが縁の色なら `None`
/// - 後: (列, 行) @test(texels_are_mixed_in_order)
#[inline]
pub(super) const fn place(column: Option<u32>, row: Option<u32>) -> Option<(u32, u32)> {
    match (column, row) {
        (Some(column), Some(row)) => Some((column, row)),
        _ => None,
    }
}
