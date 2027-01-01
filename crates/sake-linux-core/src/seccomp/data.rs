//! 濾過が読む `struct seccomp_data`。

/// 濾過の読むシステムコール一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Data {
    /// システムコールの番号。
    pub number: u32,
    /// AUDIT_ARCH の番号。
    pub architecture: u32,
    /// 呼び出しの次の命令の番地。
    pub pointer: u64,
    /// 引数。
    pub arguments: [u64; 6],
}

/// `struct seccomp_data` のバイト数。
pub const BYTES: u32 = 64;

/// `value` の下の 4 バイトと上の 4 バイト (小さい順に置くので、下が先)。
const fn halves(value: u64) -> [u32; 2] {
    let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
    [u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h])]
}

impl Data {
    /// 4 バイトごとの語の並び。
    ///
    /// # 契約
    /// - 後: `struct seccomp_data` を小さい順に置いたメモリの 16 語 @test(sake-linux-core seccomp::tests::data_is_laid_out_like_the_structure)
    #[must_use]
    pub const fn words(self) -> [u32; 16] {
        let [low, high] = halves(self.pointer);
        let [first, second, third, fourth, fifth, sixth] = self.arguments;
        let ([a, b], [c, d], [e, f]) = (halves(first), halves(second), halves(third));
        let ([g, h], [i, j], [k, l]) = (halves(fourth), halves(fifth), halves(sixth));
        [self.number, self.architecture, low, high, a, b, c, d, e, f, g, h, i, j, k, l]
    }
}
