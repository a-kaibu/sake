//! インデックスの選ぶ頂点。

use sake_num::host_len;

/// インデックス一つの幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// D3DFMT_INDEX16。
    Short,
    /// D3DFMT_INDEX32。
    Long,
}

impl Width {
    /// D3DFORMAT の語 `format` の幅。
    ///
    /// # 契約
    /// - 拒む: インデックスの形式でなければ `None`
    /// - 後: INDEX16 (101) か INDEX32 (102) の幅 @test(sake::guests d3d9copy::the_default_host_matches_windows) @kani(d3d9_index_widths)
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    #[must_use]
    pub const fn from_format(format: u32) -> Option<Self> {
        match format {
            101 => Some(Width::Short),
            102 => Some(Width::Long),
            _ => None,
        }
    }

    /// インデックス一つのバイト数。
    ///
    /// # 契約
    /// - 後: 2 か 4 @kani(d3d9_index_widths)
    #[flux_rs::spec(fn(Self) -> u32{v: v == 2 || v == 4})]
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Width::Short => 2,
            Width::Long => 4,
        }
    }
}

/// 小さい端で並ぶ幅 `width` のインデックス `bytes` に `base` を足した、頂点の番号。
///
/// # 契約
/// - 拒む: 足した番号が 32 ビットの符号の無い数にならなければ `None`
/// - 後: 並びの順の番号 @test(sake::guests d3d9copy::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトと足す数はどの値でも (収まらなければ拒む)
fn numbers(bytes: &[u8], width: Width, base: i32) -> Option<Vec<u32>> {
    match width {
        Width::Short => bytes.as_chunks::<2>().0.iter().map(|index| u32::from(u16::from_le_bytes(*index)).checked_add_signed(base)).collect(),
        Width::Long => bytes.as_chunks::<4>().0.iter().map(|index| u32::from_le_bytes(*index).checked_add_signed(base)).collect(),
    }
}

/// 図形の選ぶ頂点の番号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// 並びの順の番号。
    numbers: Vec<u32>,
    /// 一番小さい番号。
    least: u32,
    /// 一番大きい番号。
    most: u32,
}

impl Chosen {
    /// 小さい端で並ぶ幅 `width` のインデックス `bytes` に `base` を足した番号。
    ///
    /// # 契約
    /// - 拒む: 番号が無いか、足した番号が 32 ビットの符号の無い数にならなければ `None`
    /// - 後: 並びの順の番号 @test(sake::guests d3d9copy::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: バイトと足す数はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn new(bytes: &[u8], width: Width, base: i32) -> Option<Self> {
        let numbers = numbers(bytes, width, base)?;
        let (least, most) = (numbers.iter().min().copied()?, numbers.iter().max().copied()?);
        Some(Chosen { numbers, least, most })
    }

    /// 選んだ頂点を全て含むバイトの範囲 (始まりと終わり)。頂点一つは `stride` バイト。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 一番小さい番号の頂点の始まりから、一番大きい番号の頂点の終わりまで @test(the_chosen_vertices_are_the_indexed_ones)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (収まらなければ拒む)
    #[must_use]
    pub const fn span(&self, stride: u32) -> Option<(u32, u32)> {
        let (Some(from), Some(past)) = (self.least.checked_mul(stride), self.most.checked_add(1)) else { return None };
        match past.checked_mul(stride) {
            Some(to) => Some((from, to)),
            None => None,
        }
    }

    /// [`Chosen::span`] の範囲のバイト `pool` から、選んだ頂点を並びの順に並べたもの。
    ///
    /// # 契約
    /// - 拒む: `pool` が範囲より短ければ `None`
    /// - 後: 番号ごとの頂点のバイト列 @test(the_chosen_vertices_are_the_indexed_ones)
    ///
    /// 篩型で絞らない: バイトはどの値でも (写すだけ)
    #[must_use]
    pub fn gathered(&self, pool: &[u8], stride: u32) -> Option<Vec<u8>> {
        let stride = host_len(stride);
        let mut chosen = Vec::with_capacity(self.numbers.len().saturating_mul(stride));
        for number in &self.numbers {
            let start = host_len(number.checked_sub(self.least)?).checked_mul(stride)?;
            chosen.extend_from_slice(pool.get(start..start.checked_add(stride)?)?);
        }
        Some(chosen)
    }
}

#[cfg(test)]
mod tests {
    use super::{Chosen, Width};
    use proptest::collection::vec;
    use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

    /// 頂点の数。
    const VERTICES: usize = 64;

    proptest! {
        /// インデックスで選んだ頂点は、番号ごとの頂点を並べたもので、読む範囲は使う番号の頂点だけを含む。足して負になる番号は拒む。
        #[test]
        fn the_chosen_vertices_are_the_indexed_ones(pool in vec(any::<u8>(), 320), wanted in vec(0u16..64, 1..20), before in 0u16..5, stride in 1u32..6, long in any::<bool>()) {
            let numbers = wanted.iter().map(|number| number.wrapping_add(before));
            let (width, raw): (Width, Vec<u8>) = if long { (Width::Long, numbers.flat_map(|number| u32::from(number).to_le_bytes()).collect()) } else { (Width::Short, numbers.flat_map(u16::to_le_bytes).collect()) };
            let base = i32::from(before).wrapping_neg();
            let chosen = Chosen::new(&raw, width, base).expect("番号が在る");
            let vertices: Vec<&[u8]> = pool.chunks_exact(usize::try_from(stride).expect("収まる")).take(VERTICES).collect();
            let picked = |number: &u16| vertices[usize::from(*number)];
            let (from, to) = chosen.span(stride).expect("収まる");
            let range = usize::try_from(from).expect("収まる")..usize::try_from(to).expect("収まる");
            let (least, most) = (wanted.iter().min().expect("番号が在る"), wanted.iter().max().expect("番号が在る"));
            prop_assert_eq!(pool[range.clone()].to_vec(), vertices[usize::from(*least)..=usize::from(*most)].concat());
            prop_assert_eq!(chosen.gathered(&pool[range.clone()], stride), Some(wanted.iter().map(picked).collect::<Vec<_>>().concat()));
            prop_assert_eq!(chosen.gathered(pool[range].split_last().expect("頂点が在る").1, stride), None);
            prop_assert!(Chosen::new(&raw, width, -1000).is_none());
        }
    }
}
