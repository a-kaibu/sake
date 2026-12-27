//! 例外の配送がスタックに積むものの番地と、語のビット。

/// 配送で積むもののバイト数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizes {
    /// CONTEXT。
    pub context: u32,
    /// 例外の記録。
    pub record: u32,
    /// 配送の状態。
    pub block: u32,
}

/// 積んだものの番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frames {
    /// CONTEXT。
    pub context: u32,
    /// 例外の記録。
    pub record: u32,
    /// 配送の状態。
    pub block: u32,
}

impl Sizes {
    /// `sp` の下に CONTEXT (4 バイトの境)、記録、配送の状態の順に置いた番地。
    ///
    /// # 契約
    /// - 後: CONTEXT は `sp - context` を 4 の倍数へ切り下げた番地、記録と状態はその下に隙間なく並ぶ @test(tests::frames_stack_downwards)
    #[must_use]
    pub const fn below(self, sp: u32) -> Frames {
        let context = sp.wrapping_sub(self.context) & !3;
        let record = context.wrapping_sub(self.record);
        Frames { context, record, block: record.wrapping_sub(self.block) }
    }
}

/// 積む引数の下の端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arguments {
    /// 引数の上の端。
    pub top: u32,
    /// 引数の語の数。
    pub count: u32,
}

impl Arguments {
    /// 引数を積んだ後の ESP。
    ///
    /// # 契約
    /// - 後: `top - 4 * count` (2^32 を法とする) @test(tests::arguments_take_a_word_each)
    #[must_use]
    pub const fn esp(self) -> u32 {
        self.top.wrapping_sub(self.count.wrapping_mul(4))
    }
}

/// `flags` から `mask` のビットを落とした語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clear {
    /// 元の語。
    pub flags: u32,
    /// 落とすビット。
    pub mask: u32,
}

impl Clear {
    /// 落とした語。
    ///
    /// # 契約
    /// - 後: `mask` のビットは 0、他は `flags` のまま @test(tests::cleared_bits_are_gone)
    #[must_use]
    pub const fn apply(self) -> u32 {
        self.flags & !self.mask
    }
}

#[cfg(test)]
mod tests;
