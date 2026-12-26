//! インデックスの選ぶ頂点。

use sake_raster::shading::indices::Width;
use sake_num::host_len;

use super::window::{Miss, Window};

/// 選ぶ先の頂点の並び。
#[derive(Clone, Copy, Debug)]
pub struct Source {
    /// 0 番の頂点の番地。
    pub from: u32,
    /// 頂点一つのバイト数。
    pub stride: u32,
    /// `from` から読んでよいバイト数。限りが無ければ `None`。
    pub room: Option<u32>,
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
        let numbers = width.numbers(bytes).into_iter().map(|number| number.checked_add_signed(base)).collect::<Option<Vec<u32>>>()?;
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

    /// `source` の頂点のうち、選んだ頂点を全て含むバイト。
    ///
    /// # 契約
    /// - 拒む: [`Chosen::span`] が無いか、読んでよい範囲か 32 ビットの番地を越えれば [`Miss::Outside`]
    /// - 後: [`Chosen::span`] の範囲の番地と長さ @test(the_chosen_vertices_are_the_indexed_ones)
    ///
    /// 篩型で絞らない: 番地と大きさはどの値でも (収まらなければ拒む)
    pub fn window(&self, source: Source) -> Result<Window, Miss> {
        let (skip, end) = self.span(source.stride).ok_or(Miss::Outside)?;
        if source.room.is_some_and(|room| end > room) {
            return Err(Miss::Outside);
        }
        let from = source.from.checked_add(skip).ok_or(Miss::Outside)?;
        let bytes = end.checked_sub(skip).ok_or(Miss::Outside)?;
        Ok(Window { from, bytes })
    }

    /// [`Chosen::span`] の範囲のバイト `pool` から、選んだ頂点を一つずつ番号の順に並べたものと、並びの順にそのどれを使うか。同じ番号は同じ頂点を
    /// 分け持つ。
    ///
    /// # 契約
    /// - 拒む: `pool` が範囲より短ければ `None`
    /// - 後: 使う番号ごとの一つの頂点のバイト列と、並びの順のその位置 @test(the_chosen_vertices_are_the_indexed_ones)
    ///
    /// 篩型で絞らない: バイトはどの値でも (写すだけ)
    #[must_use]
    pub fn shared(&self, pool: &[u8], stride: u32) -> Option<Shared> {
        let stride = host_len(stride);
        let mut used = self.numbers.clone();
        used.sort_unstable();
        used.dedup();
        let mut vertices = Vec::with_capacity(used.len().saturating_mul(stride));
        for number in &used {
            let start = host_len(number.checked_sub(self.least)?).checked_mul(stride)?;
            vertices.extend_from_slice(pool.get(start..start.checked_add(stride)?)?);
        }
        let order = self.numbers.iter().map(|number| used.binary_search(number).ok()).collect::<Option<Vec<usize>>>()?;
        Some(Shared { vertices, order })
    }
}

/// インデックス付きの描画の頂点。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shared {
    /// 使う頂点を一つずつ並べたバイト列。
    pub vertices: Vec<u8>,
    /// 並びの順の、頂点の位置。
    pub order: Vec<usize>,
}

#[cfg(test)]
mod tests {
    use super::{Chosen, Source};
    use crate::d3d9::window::{Miss, Window};
    use sake_raster::shading::indices::Width;
    use proptest::collection::vec;
    use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

    /// 頂点の数。
    const VERTICES: usize = 64;

    proptest! {
        /// インデックスで選んだ頂点は、使う番号ごとに一つで、並びの順にたどると番号ごとの頂点になり、読む範囲は使う番号の頂点だけを含む。足して負になる番号は拒む。
        #[test]
        fn the_chosen_vertices_are_the_indexed_ones(pool in vec(any::<u8>(), 320), wanted in vec(0u16..64, 1..20), before in 0u16..5, stride in 1u32..6, long in any::<bool>(), at in any::<u32>(), room in 0u32..400) {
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
            let shared = chosen.shared(&pool[range.clone()], stride).expect("範囲が足りる");
            let made: Vec<&[u8]> = shared.vertices.chunks_exact(usize::try_from(stride).expect("収まる")).collect();
            prop_assert_eq!(shared.order.iter().map(|at| made[*at]).collect::<Vec<_>>(), wanted.iter().map(picked).collect::<Vec<_>>());
            let mut used = wanted.clone();
            used.sort_unstable();
            used.dedup();
            prop_assert_eq!(made.len(), used.len());
            prop_assert_eq!(chosen.shared(pool[range].split_last().expect("頂点が在る").1, stride), None);
            prop_assert!(Chosen::new(&raw, width, -1000).is_none());
            let fits = to <= room && u32::try_from(u64::from(at).saturating_add(from.into())).is_ok();
            let expected = if fits { Ok(Window { from: at.wrapping_add(from), bytes: to.wrapping_sub(from) }) } else { Err(Miss::Outside) };
            prop_assert_eq!(chosen.window(Source { from: at, stride, room: Some(room) }), expected);
        }
    }
}
