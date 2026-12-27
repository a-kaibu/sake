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

/// `flags` の `keep` のビットを残し、`set` のビットを立てた語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Select {
    /// 元の語。
    pub flags: u32,
    /// 残すビット。
    pub keep: u32,
    /// 立てるビット。
    pub set: u32,
}

impl Select {
    /// 選んだ語。
    ///
    /// # 契約
    /// - 後: `set` のビットは 1、他は `keep` のビットだけ `flags` のまま @test(tests::selected_bits_are_kept_and_set)
    #[must_use]
    pub const fn apply(self) -> u32 {
        self.flags & self.keep | self.set
    }
}

/// 戻り先と引数を取り除いた後の ESP。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Popping {
    /// 戻り先を指す ESP。
    pub esp: u32,
    /// 取り除く引数の語の数。
    pub words: u32,
}

impl Popping {
    /// 戻った後の ESP。
    ///
    /// # 契約
    /// - 後: `esp + 4 * (words + 1)` (2^32 を法とする) @test(tests::returning_pops_the_address_and_arguments)
    #[must_use]
    pub const fn esp(self) -> u32 {
        self.esp.wrapping_add(self.words.wrapping_add(1).wrapping_mul(4))
    }
}

#[cfg(test)]
mod tests;
