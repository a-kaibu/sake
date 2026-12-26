//! クエリが数える画素と、答えを分けて書く位置。

/// これまでに数えた画素と、描いた一回分。
#[derive(Clone, Copy, Debug)]
pub struct Samples {
    /// これまでの数。
    pub so_far: u64,
    /// 一回の描画が書いた画素。
    pub covered: u64,
}

impl Samples {
    /// 合わせた数。
    ///
    /// # 契約
    /// - 後: 二つの和 (64 ビットで折り返す) @test(drawn_pixels_add_up)
    ///
    /// 篩型で絞らない: どの数でも (折り返す)
    #[must_use]
    pub const fn total(self) -> u64 {
        self.so_far.wrapping_add(self.covered)
    }
}

/// 閉じた OCCLUSION のクエリが答える数。
///
/// # 契約
/// - 後: 数えた画素の下の 32 ビット @test(an_occlusion_query_keeps_the_low_word)
///
/// 篩型で絞らない: どの数でも (下を取るだけ)
#[must_use]
pub const fn occluded(drawn: u64) -> u64 {
    drawn & 0xFFFF_FFFF
}

/// まだ書いていない出力先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unwritten {
    /// 次に書く番地。
    pub at: u32,
    /// 残りのバイト数。
    pub left: u32,
}

impl Unwritten {
    /// `wrote` バイト書いた後。
    ///
    /// # 契約
    /// - 後: 番地は書いた分だけ進み (32 ビットで折り返す)、残りは 0 より下がらない @test(writing_moves_forward)
    ///
    /// 篩型で絞らない: どの数でも (折り返すか 0 で止まる)
    #[must_use]
    pub const fn after(self, wrote: u32) -> Unwritten {
        Unwritten { at: self.at.wrapping_add(wrote), left: self.left.saturating_sub(wrote) }
    }
}

#[cfg(test)]
mod tests;
