//! テクスチャの面と段の並び。
//!
//! 一つの領域に面の順に置き、面の中では大きい順に詰め、面の始まりは 32 の倍数 (guest/d3d9cube.golden)。

/// 面の領域の境。
const FACE_ALIGN: u32 = 32;

/// テクスチャの面の数。
#[derive(Clone, Copy, Debug)]
pub struct Faces(pub u32);

/// テクスチャの中の段の番号。
#[derive(Clone, Copy, Debug)]
pub struct Step {
    /// 面の番号。
    pub face: usize,
    /// 面の中の段の番号。
    pub level: usize,
}

/// 一つの領域に置いた段。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// 面の順の段の、領域の先頭からのバイト数。
    pub starts: Vec<u32>,
    /// 領域のバイト数。
    pub size: u32,
}

impl Faces {
    /// `bytes` バイトの面を全て合わせて 32 ビットに収まるか。
    ///
    /// # 契約
    /// - 後: 面の数かける `bytes` が収まれば真 @test(levels_fill_their_faces_in_order)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (調べるだけ)
    #[must_use]
    pub const fn fits(self, bytes: u32) -> bool {
        self.0.checked_mul(bytes).is_some()
    }

    /// 面ごとに大きさ `sizes` の段を持つ領域。
    ///
    /// # 契約
    /// - 拒む: 領域が 32 ビットに収まらなければ `None`
    /// - 後: 面の順の段の始まり。面の中では順に詰め、面の始まりは 32 の倍数 @test(levels_fill_their_faces_in_order) @test(sake::guests d3d9cube::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn layout(self, sizes: &[u32]) -> Option<Layout> {
        let mut starts = Vec::new();
        let mut end = 0u32;
        for _ in 0..self.0 {
            for size in sizes {
                starts.push(end);
                end = end.checked_add(*size)?;
            }
            end = end.checked_next_multiple_of(FACE_ALIGN)?;
        }
        Some(Layout { starts, size: end })
    }

    /// 全部で `levels` 個の段の中の、段 `at` の番号。
    ///
    /// # 契約
    /// - 拒む: 面か段が無ければ `None`
    /// - 後: 面の順に数えた番号 @test(every_step_has_its_own_number) @test(sake::guests d3d9cube::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ拒む)
    #[must_use]
    pub fn number(self, levels: usize, at: Step) -> Option<usize> {
        let each = levels.checked_div(sake_num::host_len(self.0))?;
        let number = at.face.checked_mul(each)?.checked_add(at.level)?;
        (at.level < each && number < levels).then_some(number)
    }
}

impl Layout {
    /// 領域が `base` に在るときの、段の番地。
    ///
    /// # 契約
    /// - 拒む: 番地が 32 ビットに収まらなければ `None`
    /// - 後: 段の順の、`base` に始まりを足した番地 @test(levels_fill_their_faces_in_order)
    ///
    /// 篩型で絞らない: 番地はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn addresses(&self, base: u32) -> Option<Vec<u32>> {
        self.starts.iter().map(|start| base.checked_add(*start)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Faces, Step};
    use proptest::collection::vec;
    use proptest::prelude::{Just, Strategy, any, prop_assert_eq, prop_oneof, proptest};

    /// 面の数。
    fn faces() -> impl Strategy<Value = Faces> {
        prop_oneof![Just(Faces(1)), Just(Faces(6))]
    }

    proptest! {
        /// 段は面の順に、面の中では隙間なく並び、面の始まりは 32 の倍数。番地は始まりに領域の番地を足したもの。収まらない領域は作らない。
        #[test]
        fn levels_fill_their_faces_in_order(faces in faces(), sizes in vec(1u32..100_000, 1..8), base in any::<u32>(), large in (u32::MAX / 6 + 1)..=u32::MAX) {
            let count = usize::try_from(faces.0).expect("収まる");
            let layout = faces.layout(&sizes).expect("収まる");
            prop_assert_eq!(layout.starts.len(), count.saturating_mul(sizes.len()));
            let mut end = 0u32;
            for face in layout.starts.chunks(sizes.len()) {
                prop_assert_eq!(face.first().copied(), end.checked_next_multiple_of(32));
                end = end.next_multiple_of(32);
                for (start, size) in face.iter().zip(&sizes) {
                    prop_assert_eq!(*start, end);
                    end = end.saturating_add(*size);
                }
            }
            prop_assert_eq!(layout.size, end.next_multiple_of(32));
            let fits = layout.starts.iter().all(|start| u32::try_from(u64::from(base).saturating_add(u64::from(*start))).is_ok());
            prop_assert_eq!(layout.addresses(base), fits.then(|| layout.starts.iter().map(|start| base.wrapping_add(*start)).collect::<Vec<_>>()));
            prop_assert_eq!(Faces(6).layout(&[large]), None);
            prop_assert_eq!(Faces(6).fits(large), false);
            prop_assert_eq!(faces.fits(sizes.iter().copied().max().expect("段が在る")), true);
        }

        /// 在る番号は面と段の全ての組だけで、面の順に 0 から数える。
        #[test]
        fn every_step_has_its_own_number(faces in faces(), each in 1usize..12, face in 0usize..9, level in 0usize..14) {
            let count = usize::try_from(faces.0).expect("収まる");
            let levels = count.saturating_mul(each);
            let expected = (face < count && level < each).then(|| face.saturating_mul(each).saturating_add(level));
            prop_assert_eq!(faces.number(levels, Step { face, level }), expected);
        }
    }
}
