//! 一つの面の段から、テクセルを読んで混ぜる。

use super::*;
use super::mixing::across;

/// 開いたテクスチャの一つの段。
#[derive(Clone, Copy, Debug)]
pub(in crate::shading) struct Sheet<'a> {
    /// 資源のバイト。
    pub(in crate::shading) bytes: &'a [u8],
    /// 面。
    pub(in crate::shading) surface: Slab,
}

impl Sheet<'_> {
    /// `N` バイトのテクセル。
    ///
    /// # 契約
    /// - 後: 資源の外は 0 @test(texels_are_mixed_in_order)
    pub(in crate::shading) fn texel<const N: usize>(&self, column: u32, row: u32) -> [u8; N] {
        let start = host_len(row).saturating_mul(self.surface.row).saturating_add(host_len(column).saturating_mul(N)).saturating_add(self.surface.offset);
        self.bytes.get(start..).and_then(|rest| rest.first_chunk::<N>()).copied().absent(Absent::PastEnd, [0; N])
    }

    /// 8 ビットの形 `kind` のテクセルの、赤・緑・青・アルファ。
    ///
    /// # 契約
    /// - 後: 持たない要素は 0・0・0・255。資源の外の持つ要素は 0 @test(narrow_forms_fill_what_they_lack)
    pub(in crate::shading) fn octets(&self, kind: Octets, column: u32, row: u32) -> [u8; 4] {
        match kind {
            Octets::Rgba => self.texel(column, row),
            Octets::Bgra => {
                let [blue, green, red, alpha] = self.texel(column, row);
                [red, green, blue, alpha]
            }
            Octets::Bgrx => {
                let [blue, green, red, _] = self.texel(column, row);
                [red, green, blue, u8::MAX]
            }
            Octets::Alpha => {
                let [alpha] = self.texel(column, row);
                [0, 0, 0, alpha]
            }
            Octets::Red => {
                let [red] = self.texel(column, row);
                [red, 0, 0, u8::MAX]
            }
            Octets::Pair => {
                let [red, green] = self.texel(column, row);
                [red, green, 0, u8::MAX]
            }
        }
    }

    /// 広い形 `kind` のテクセル。
    ///
    /// # 契約
    /// - 後: 資源の外は 0 のバイトの値 @test(narrow_forms_fill_what_they_lack)
    pub(in crate::shading) fn wide(&self, kind: Wide, column: u32, row: u32) -> [f32; 4] {
        let size = kind.size();
        let start = host_len(row).saturating_mul(self.surface.row).saturating_add(host_len(column).saturating_mul(size)).saturating_add(self.surface.offset);
        let mut raw = [0; 16];
        if let Some(found) = self.bytes.get(start..start.saturating_add(size)) {
            for (to, from) in raw.iter_mut().zip(found) {
                *to = *from;
            }
        }
        kind.read(raw)
    }

    /// 種類 `kind` の塊に縮めたテクセル。
    ///
    /// # 契約
    /// - 後: 赤・緑・青・アルファ。資源の外は 0 @test(packed_texels_are_read_from_their_blocks) @test(sake::guests d3d11packed::the_default_host_matches_windows)
    pub(in crate::shading) fn packed(&self, kind: Block, column: u32, row: u32) -> [u8; 4] {
        let line = host_len(row / 4).saturating_mul(self.surface.row);
        let start = host_len(column / 4).saturating_mul(kind.size()).saturating_add(line).saturating_add(self.surface.offset);
        self.bytes.get(start..).and_then(|raw| texel(kind, raw, (row & 3) << 2 | column & 3)).absent(Absent::PastEnd, [0; 4])
    }

    /// 座標 (`u`, `v`) を、テクセルを読む `load` で標本する。`blends` は隣と混ぜるか。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の、一つの段の標本 @test(texels_are_mixed_in_order)
    #[inline]
    pub(in crate::shading) fn sample<T: Mixed, F: Fn(&Self, Option<(u32, u32)>) -> Four<T>>(&self, [u, v]: [f32; 2], blends: bool, sampler: &Sampler, load: F) -> Four<T> {
        let Slab { width, height, .. } = self.surface;
        let ([sideways, downward, _], reduction) = (sampler.reach, sampler.reduction);
        let (x, y) = (u * f32::from(width), v * f32::from(height));
        if !blends {
            return load(self, place(sideways.index(floor(x), width), downward.index(floor(y), height)));
        }
        // 配列の `map` と `zip` は呼び出しが残って遅いので、四つのテクセルを一つずつ読む。
        let (x, y) = (floor((x - 0.5) * 256.0), floor((y - 0.5) * 256.0));
        let (left, right) = (sideways.index(x >> 8, width), sideways.index((x >> 8).saturating_add(1), width));
        let (top, bottom) = (downward.index(y >> 8, height), downward.index((y >> 8).saturating_add(1), height));
        // 一つしかテクセルの無い向きは、隣が縁の色でなければ混ぜない。他は端数が 0 でも混ぜる。
        let mix = (height > 1 || top != bottom).then_some((reduction, y & 255));
        let near = self.down(left, [top, bottom], mix, &load);
        if width > 1 || left != right { across(reduction, near, self.down(right, [top, bottom], mix, &load), x & 255) } else { near }
    }

    /// 列 `column` の、上の行のテクセル。`mix` があれば、下の行とその混ぜ方と端数で混ぜる。
    ///
    /// 画素ごとに二度呼ぶので呼び出し元へ展開する (クロージャにすると展開されず、テクセルを読むたびに呼び出しが残る)。
    ///
    /// # 契約
    /// - 後: `mix` が無ければ上の行のテクセル @test(texels_are_mixed_in_order)
    #[inline(always)]
    fn down<T: Mixed, F: Fn(&Self, Option<(u32, u32)>) -> Four<T>>(&self, column: Option<u32>, [top, bottom]: [Option<u32>; 2], mix: Option<(Reduction, i32)>, load: &F) -> Four<T> {
        let above = load(self, place(column, top));
        match mix {
            Some((reduction, share)) => across(reduction, above, load(self, place(column, bottom)), share),
            None => above,
        }
    }
}

/// 列と行の番号が両方在るときの、テクセルの位置。
///
/// # 契約
/// - 拒む: どちらかが縁の色なら `None`
/// - 後: (列, 行) @test(texels_are_mixed_in_order)
#[inline]
pub(in crate::shading) const fn place(column: Option<u32>, row: Option<u32>) -> Option<(u32, u32)> {
    match (column, row) {
        (Some(column), Some(row)) => Some((column, row)),
        _ => None,
    }
}
