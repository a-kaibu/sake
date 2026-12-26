//! 16 ビットの手続きがレジスタに返す値。

#[cfg(test)]
mod tests;

/// 手続きから戻ったときのレジスタ。上の 16 ビットは値に入らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answered {
    /// AX を含む 32 ビット。
    pub ax: u32,
    /// DX を含む 32 ビット。
    pub dx: u32,
}

impl Answered {
    /// DX:AX の 32 ビットの値 (ウィンドウの手続きの LRESULT)。
    ///
    /// # 契約
    /// - 後: 下の語が AX、上の語が DX @test(an_answer_reads_the_low_words)
    ///
    /// 篩型で絞らない: 値はどれでも
    #[must_use]
    pub const fn long(self) -> u32 {
        self.ax & 0xFFFF | self.dx << 16
    }

    /// AX の 16 ビットの値 (ダイアログの手続きの BOOL)。
    ///
    /// # 契約
    /// - 後: AX の語 @test(an_answer_reads_the_low_words)
    ///
    /// 篩型で絞らない: 値はどれでも
    #[must_use]
    pub const fn word(self) -> u32 {
        self.ax & 0xFFFF
    }
}
