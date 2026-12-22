//! 頂点の形 (D3DFVF) と、そのバイトから取り出した値。

use super::light::Source;
use crate::guest::host_len;

/// 頂点の形 (D3DFVF)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Layout {
    /// 変換した位置 (XYZRHW) か。
    placed: bool,
    /// 行列を混ぜる重みの数。
    weights: u32,
    /// 法線を持つか。
    normal: bool,
    /// 点の大きさを持つか。
    size: bool,
    /// 色を持つか。
    diffuse: bool,
    /// 反射の色を持つか。
    specular: bool,
    /// 座標の組の数。
    pub(super) sets: u32,
    /// 座標の組ごとの数の印 (D3DFVF_TEXCOORDSIZE)。
    counts: u32,
}

impl Layout {
    /// 形 `fvf` の頂点。
    ///
    /// # 契約
    /// - 拒む: 位置が XYZ と XYZRHW と XYZB1 から XYZB3 でないか、測っていない桁があれば `None`
    /// - 後: 持つ値の印 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 形はどの値でも (桁を取り出すだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(in crate::win) const fn of(fvf: u32) -> Option<Self> {
        let (placed, weights) = match fvf & 0xF00F {
            2 => (false, 0),
            4 => (true, 0),
            6 => (false, 1),
            8 => (false, 2),
            10 => (false, 3),
            _ => return None,
        };
        let sets = fvf >> 8 & 0xF;
        if sets > 8 {
            return None;
        }
        Some(Layout { placed, weights, normal: fvf & 0x10 != 0, size: fvf & 0x20 != 0, diffuse: fvf & 0x40 != 0, specular: fvf & 0x80 != 0, sets, counts: fvf >> 16 })
    }

    /// 反射の色を持つか。
    ///
    /// # 契約
    /// - 後: SPECULAR なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn shines(self) -> bool {
        self.specular
    }

    /// 材質の色を `source` から取る光の計算で、この形の頂点が取る所。
    ///
    /// # 契約
    /// - 後: 頂点に無い色なら材質 @test(sake::guests d3d8light::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, Source) -> Source)]
    pub(in crate::win) const fn held(self, source: Source) -> Source {
        match source {
            Source::Diffuse if !self.diffuse => Source::Material,
            Source::Specular if !self.specular => Source::Material,
            Source::Material | Source::Diffuse | Source::Specular => source,
        }
    }

    /// 行列を混ぜる重みの数。
    ///
    /// # 契約
    /// - 後: XYZB1 から XYZB3 の数 @kani(fixed3d_layouts)
    ///
    /// 篩型で絞らない: 整数を受け取らない (覚えた数を返すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn weights(self) -> u32 {
        self.weights
    }

    /// 変換した位置か。
    ///
    /// # 契約
    /// - 後: XYZRHW なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(in crate::win) const fn is_placed(self) -> bool {
        self.placed
    }

    /// 座標の組 `set` の数。
    ///
    /// # 契約
    /// - 後: 印の 0・1・2・3 が 2・3・4・1 @kani(fixed3d_layouts)
    ///
    /// 篩型で絞らない: 番号はどの値でも (桁を取り出すだけ)
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    pub(super) const fn count(self, set: u32) -> u32 {
        match self.counts.wrapping_shr(set.wrapping_mul(2)) & 3 {
            0 => 2,
            1 => 3,
            2 => 4,
            _ => 1,
        }
    }

    /// 頂点のバイト数。
    ///
    /// # 契約
    /// - 後: 持つ値の語の数の 4 倍 @kani(fixed3d_layouts)
    ///
    /// 篩型で絞らない: 数は証明が確かめる
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(in crate::win) fn bytes(self) -> u32 {
        let mut words: u32 = if self.placed { 4 } else { 3 };
        for (has, more) in [(true, self.weights), (self.normal, 3), (self.size, 1), (self.diffuse, 1), (self.specular, 1)] {
            if has {
                words = words.saturating_add(more);
            }
        }
        (0..self.sets).fold(words, |words, set| words.saturating_add(self.count(set))).saturating_mul(4)
    }

    /// 頂点の語 `words` の値。
    ///
    /// # 契約
    /// - 拒む: 語が足りなければ `None`
    /// - 後: 形の順に取り出した値。形に無い値は `None` か空 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (足りなければ拒む)
    #[flux_rs::spec(fn(Self, &[u32]) -> Option<Raw>)]
    pub(in crate::win) fn read(self, words: &[u32]) -> Option<Raw<'_>> {
        let mut rest = words;
        let mut take = |has: bool, count: u32| {
            let (head, tail) = rest.split_at_checked(if has { host_len(count) } else { 0 })?;
            rest = tail;
            Some(head)
        };
        let place = *take(true, 3)?.first_chunk::<3>()?;
        let rhw = take(self.placed, 1)?.first().copied();
        let weights = take(true, self.weights)?;
        let normal = take(self.normal, 3)?.first_chunk::<3>().copied();
        let [size, diffuse, specular] = [take(self.size, 1)?, take(self.diffuse, 1)?, take(self.specular, 1)?].map(|word| word.first().copied());
        let mut sets = Vec::with_capacity(host_len(self.sets));
        for set in 0..self.sets {
            sets.push(take(true, self.count(set))?);
        }
        Some(Raw { place, rhw, weights, normal, size, diffuse, specular, sets })
    }
}

/// 書く頂点の中の、語の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Places {
    /// 点の大きさ。
    pub(super) size: usize,
    /// 色。
    pub(super) diffuse: usize,
    /// 反射の色。
    pub(super) specular: usize,
    /// 初めの座標の組。
    pub(super) sets: usize,
}

impl Layout {
    /// `source` の頂点を変換して書く先にできるか。
    ///
    /// # 契約
    /// - 後: 座標の組が `source` の数より少なくなく、組ごとの数の印の桁 (組の無い番号のものも) を全て持てば真 @test(sake::guests d3d8process::the_default_host_matches_windows) @kani(fixed3d_layouts)
    #[flux_rs::spec(fn(Self, Self) -> bool)]
    pub(super) const fn takes(self, source: Self) -> bool {
        self.sets >= source.sets && self.counts & source.counts == source.counts
    }

    /// 座標の組 `set` に、`count` 語を書けるか。
    ///
    /// # 契約
    /// - 後: 組の数の印が、`count` の印の桁を全て持てば真 @test(sake::guests d3d8process::the_default_host_matches_windows) @kani(fixed3d_layouts)
    ///
    /// 篩型で絞らない: 番号と数はどの値でも (桁を比べるだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> bool)]
    pub(super) const fn holds(self, set: u32, count: u32) -> bool {
        let asked = match count {
            1 => 3,
            3 => 1,
            4 => 2,
            _ => 0,
        };
        self.counts.wrapping_shr(set.wrapping_mul(2)) & asked == asked
    }

    /// 値の語の番号。形に無い値は、在れば置かれる所。
    ///
    /// # 契約
    /// - 後: 前にある値の語の数の和 @test(sake::guests d3d8process::the_default_host_matches_windows) @kani(fixed3d_layouts)
    #[flux_rs::spec(fn(Self) -> Places)]
    pub(super) fn places(self) -> Places {
        let after = |at: usize, has: bool| at.saturating_add(usize::from(has));
        let size = host_len(if self.placed { 4 } else { 3u32.saturating_add(self.weights) }).saturating_add(if self.normal { 3 } else { 0 });
        let diffuse = after(size, self.size);
        let specular = after(diffuse, self.diffuse);
        Places { size, diffuse, specular, sets: after(specular, self.specular) }
    }

    /// 持つ値: 点の大きさ、色、反射の色。
    ///
    /// # 契約
    /// - 後: 形の印 @kani(fixed3d_layouts)
    #[flux_rs::spec(fn(Self) -> (bool, bool, bool))]
    pub(super) const fn holdings(self) -> (bool, bool, bool) {
        (self.size, self.diffuse, self.specular)
    }
}

/// 頂点から取り出した値。色の他は単精度の語。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) struct Raw<'a> {
    /// 位置。
    pub(in crate::win) place: [u32; 3],
    /// 変換した位置の、同次の座標の逆数。
    pub(in crate::win) rhw: Option<u32>,
    /// 行列を混ぜる重み。
    pub(in crate::win) weights: &'a [u32],
    /// 法線。
    pub(in crate::win) normal: Option<[u32; 3]>,
    /// 点の大きさ。
    pub(in crate::win) size: Option<u32>,
    /// 色 (D3DCOLOR)。
    pub(in crate::win) diffuse: Option<u32>,
    /// 反射の色 (D3DCOLOR)。
    pub(in crate::win) specular: Option<u32>,
    /// 座標の組。
    pub(in crate::win) sets: Vec<&'a [u32]>,
}
