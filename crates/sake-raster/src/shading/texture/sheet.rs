//! 一つの面の段から、テクセルを読んで混ぜる。

use super::*;
use super::super::element::Element;
use super::mixing::{across, across_from_step};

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

    /// 整数の形 `element` のテクセルの四つの語。
    ///
    /// # 契約
    /// - 後: 資源の外は 0 のバイトの値 @test(sake::guests d3d11intload::the_default_host_matches_windows)
    pub(in crate::shading) fn whole(&self, element: Element, column: u32, row: u32) -> [u32; 4] {
        let size = host_len(element.size());
        let start = host_len(row).saturating_mul(self.surface.row).saturating_add(host_len(column).saturating_mul(size)).saturating_add(self.surface.offset);
        element.read(self.bytes.get(start..start.saturating_add(size)).absent(Absent::PastEnd, &[]))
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

    /// 座標 (`u`, `v`) を、テクセルを読む `load` で標本する。`moved` は列と行の番号に足すずれ (端の扱いはずらした後の番号に掛かる)。
    /// `blend` は隣との混ぜ方。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の、一つの段の標本 @test(texels_are_mixed_in_order)
    #[inline]
    pub(in crate::shading) fn sample<T: Mixed, F: Fn(&Self, Option<(u32, u32)>) -> Four<T>>(&self, [u, v]: [f32; 2], [over, under, _]: [i32; 3], blend: Blend, sampler: &Sampler, load: F) -> Four<T> {
        let Slab { width, height, .. } = self.surface;
        let ([sideways, downward, _], reduction) = (sampler.reach, sampler.reduction);
        let (x, y) = (u * f32::from(width), v * f32::from(height));
        if blend == Blend::Nearest {
            return load(self, place(sideways.index(floor(x).saturating_add(over), width), downward.index(floor(y).saturating_add(under), height)));
        }
        // 配列の `map` と `zip` は呼び出しが残って遅いので、四つのテクセルを一つずつ読む。
        let (x, y) = (floor((x - 0.5) * 256.0), floor((y - 0.5) * 256.0));
        let (column, row) = ((x >> 8).saturating_add(over), (y >> 8).saturating_add(under));
        let (left, right) = (sideways.index(column, width), sideways.index(column.saturating_add(1), width));
        let (top, bottom) = (downward.index(row, height), downward.index(row.saturating_add(1), height));
        // 一つしかテクセルの無い向きは、隣が縁の色でなければ混ぜない。他は端数が 0 でも混ぜる。
        let mix = (height > 1 || top != bottom).then_some((reduction, y & 255));
        // 横にも混ぜるか。広げるときに両方の向きを混ぜる場合だけ、縦の混ぜは差の側から足す (guest/d3d11nanmix.golden)。
        // 幅が 1 の面では順が変わらない (guest/d3d11texels.golden)。
        let beside = width > 1 || left != right;
        let widening = blend == Blend::Widening && beside;
        // 列の、上の行のテクセル。`mix` があれば下の行と混ぜる。クロージャや関数にすると展開されず、テクセルを読むたびに
        // 呼び出しが残るので、マクロで書き下す。
        macro_rules! down {
            ($column:expr) => {{
                let column = $column;
                let above = load(self, place(column, top));
                match mix {
                    Some((reduction, share)) if widening => across_from_step(reduction, above, load(self, place(column, bottom)), share),
                    Some((reduction, share)) => across(reduction, above, load(self, place(column, bottom)), share),
                    None => above,
                }
            }};
        }
        let near = down!(left);
        if beside { across(reduction, near, down!(right), x & 255) } else { near }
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
