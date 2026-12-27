//! 大きさに決まりの無いゲストの並びを、決まった大きさずつ読むための区切り。

/// 一度に読むバイト数。
pub const PIECE: u32 = 1 << 16;

/// ゲストの並び。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Data {
    /// 先頭の番地。
    pub at: u32,
    /// バイト数。
    pub length: u32,
}

impl Data {
    /// [`PIECE`] 以下の区切りに先頭から順に分ける。長さ 0 でも空の区切りを一つ返す。
    ///
    /// # 契約
    /// - 後: 区切りは隙間なく並び、合わせて元の長さになる @test(pieces_cover_the_data)
    pub fn pieces(self) -> impl Iterator<Item = Data> {
        let count = self.length.div_ceil(PIECE).max(1);
        (0..count).map(move |index| {
            let done = index.saturating_mul(PIECE);
            Data { at: self.at.wrapping_add(done), length: self.length.saturating_sub(done).min(PIECE) }
        })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Data, PIECE};

    proptest! {
        #[test]
        fn pieces_cover_the_data(at: u32, length in 0..1_000_000_u32) {
            let mut done = 0_u32;
            let mut count = 0_u32;
            for piece in (Data { at, length }).pieces() {
                prop_assert_eq!(piece.at, at.wrapping_add(done));
                prop_assert!(piece.length <= PIECE);
                done = done.saturating_add(piece.length);
                count = count.saturating_add(1);
            }
            prop_assert_eq!(done, length);
            prop_assert!(count >= 1);
        }
    }
}
