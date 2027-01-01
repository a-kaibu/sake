//! personality と `_Unwind_*` の読み書きする枠の控え (`struct _Unwind_Context`)。ゲストのスタックに置く。

use crate::Registers;

/// 控えの語の数: 汎用レジスタ 16、命令の番地、関数の始まり、LSDA。
const WORDS: usize = 19;
/// 控えの大きさ (rsp の揃えのために 16 の倍数)。
pub const CONTEXT: usize = 160;

/// 一つの枠の控え。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Context {
    /// その枠のレジスタ。
    pub registers: Registers,
    /// 関数の始まり (`_Unwind_GetRegionStart`)。
    pub start: u64,
    /// LSDA の番地。無ければ 0。
    pub lsda: u64,
}

/// `at` 番目の語の、控えの中の位置。番号の外は `None`。
///
/// # 契約
/// - 後: 16 未満は汎用レジスタ、16 は命令の番地、17 は関数の始まり、18 は LSDA @test(a_context_is_read_as_written)
#[must_use]
pub const fn offset(at: usize) -> Option<usize> {
    if at < WORDS { Some(at.saturating_mul(8)) } else { None }
}

impl Context {
    /// ゲストに置くバイト。
    ///
    /// # 契約
    /// - 後: [`CONTEXT`] バイト @test(a_context_is_read_as_written)
    #[must_use]
    pub fn bytes(&self) -> [u8; CONTEXT] {
        let mut data = [0; CONTEXT];
        let words = self.registers.general.into_iter().chain([self.registers.ip, self.start, self.lsda]);
        for (to, word) in data.chunks_mut(8).zip(words) {
            for (byte, value) in to.iter_mut().zip(word.to_le_bytes()) {
                *byte = value;
            }
        }
        data
    }

    /// [`Context::bytes`] の形を読む。
    ///
    /// # 契約
    /// - 後: 書いた控え @test(a_context_is_read_as_written)
    #[must_use]
    pub fn read(data: &[u8; CONTEXT]) -> Context {
        let mut context = Context::default();
        let word = |at: usize| {
            let bytes = offset(at).and_then(|from| data.get(from..)).and_then(<[u8]>::first_chunk);
            match bytes {
                Some(bytes) => u64::from_le_bytes(*bytes),
                None => 0,
            }
        };
        for (at, register) in context.registers.general.iter_mut().enumerate() {
            *register = word(at);
        }
        context.registers.ip = word(16);
        context.start = word(17);
        context.lsda = word(18);
        context
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn a_context_is_read_as_written(general: [u64; 16], ip: u64, start: u64, lsda: u64, at in 0usize..30) {
            let context = Context { registers: Registers { general, ip }, start, lsda };
            let data = context.bytes();
            prop_assert_eq!(Context::read(&data), context);
            prop_assert_eq!(offset(at).is_some(), at < 19);
            if let Some(from) = offset(at) {
                let word = u64::from_le_bytes(*data[from..].first_chunk().unwrap());
                let expected = general.into_iter().chain([ip, start, lsda]).nth(at);
                prop_assert_eq!(Some(word), expected);
            }
        }
    }
}
