//! SSE3 の、二つの 128 ビットの値から一つを作る命令の種類。

use crate::ieee::Size;

/// SSE3 の演算 (計算は [`crate::sse::Mxcsr::binary`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sse3 {
    /// MOVSLDUP: 二つ目のオペランドの偶数番の単精度を、2 つずつ並べる。
    EvenSingles,
    /// MOVSHDUP: 二つ目のオペランドの奇数番の単精度を、2 つずつ並べる。
    OddSingles,
    /// MOVDDUP: 二つ目のオペランドの下位の倍精度を、2 つ並べる。
    LowDouble,
    /// ADDSUBPS・ADDSUBPD: 偶数番の欄は引き、奇数番の欄は足す。
    AddSub(Size),
    /// HADDPS・HADDPD: 各オペランドの中の隣り合う欄を足し、一つ目の結果を下の半分、二つ目の結果を上の半分へ。
    HorizontalAdd(Size),
    /// HSUBPS・HSUBPD: 隣り合う欄の下から上を引き、並びは HADD と同じ。
    HorizontalSub(Size),
}

impl Sse3 {
    /// 二つ目のオペランドがメモリのとき読むバイト数。
    ///
    /// # 契約
    /// - 後: MOVDDUP は 8、他は 16 (番地は 16 の倍数) @test(random_instructions_match_the_cpu)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{v: v == 8 || v == 16})]
    pub const fn bytes(self) -> u8 {
        match self {
            Sse3::LowDouble => 8,
            Sse3::EvenSingles | Sse3::OddSingles | Sse3::AddSub(_) | Sse3::HorizontalAdd(_) | Sse3::HorizontalSub(_) => 16,
        }
    }
}
