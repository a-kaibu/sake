//! 字句の列を比べるための指紋。

/// 字句の列の指紋 (FNV-1a の 128 ビット)。列そのものは長く、全ての窓の分を持つと大きい。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Key(u128);

impl Key {
    /// `tokens` の指紋。
    pub(super) fn of(tokens: &[String]) -> Self {
        // 字句の切れ目は、字句の中に無いバイトで分ける。
        let bytes = tokens.iter().flat_map(|token| token.bytes().chain([0xFF]));
        Self(bytes.fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d, |hash, byte| (hash ^ u128::from(byte)).wrapping_mul(0x0100_0000_0000_0000_0000_013b)))
    }
}
