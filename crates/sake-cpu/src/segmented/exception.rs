//! セグメントの保護で起こる例外。


/// 命令の先頭で起きる CPU の例外。状態は命令の前のままで、EIP は命令の先頭を指す。値は誤りの番号 (セレクター)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exception {
    /// 0 で割った、または商が収まらない (#DE)。
    Divide(crate::alu::DivideError),
    /// BOUND の範囲の外 (#BR)。
    Bound,
    /// 命令として定義されていない (#UD)。
    InvalidOpcode,
    /// 不在のセグメント (#NP)。
    NotPresent(u16),
    /// スタックのセグメントの上限を超えた、または不在 (#SS)。
    Stack(u16),
    /// 上限・権利・特権の違反 (#GP)。
    Protection(u16),
    /// 隠していない x87 の例外 (#MF)。
    Float(crate::fpu::FloatPending),
    /// 隠していない SSE の例外 (#XM)。
    Simd(crate::f80::Exceptions),
}

impl Exception {
    /// 割り込みの番号。
    ///
    /// # 契約
    /// - 後: 例外の割り込みの番号 (#DE 0、#BR 5、#UD 6、#NP 11、#SS 12、#GP 13、#MF 16、#XM 19) @test(exceptions_have_the_architectural_vectors)
    #[must_use]
    pub const fn vector(self) -> u8 {
        match self {
            Exception::Divide(_) => 0,
            Exception::Bound => 5,
            Exception::InvalidOpcode => 6,
            Exception::NotPresent(_) => 11,
            Exception::Stack(_) => 12,
            Exception::Protection(_) => 13,
            Exception::Float(_) => 16,
            Exception::Simd(_) => 19,
        }
    }
}
