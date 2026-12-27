//! System V の `va_list`: 可変長引数の次の一つが置かれた番地を順に取り出す。

/// `va_list` の 24 バイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VaList {
    /// 退避の場所の中の、次の整数の引数の位置 (48 で終わり)。
    general: u32,
    /// 退避の場所の中の、次の小数の引数の位置 (176 で終わり)。
    vector: u32,
    /// スタックの上の次の引数の番地。
    overflow: u64,
    /// レジスタの退避の場所の番地。
    saved: u64,
}

/// 整数のレジスタの退避の終わり。
const GENERAL: u32 = 48;
/// XMM のレジスタの退避の終わり。
const VECTOR: u32 = 176;

impl VaList {
    /// ゲストの並びから読む。
    ///
    /// # 契約
    /// - 後: [`VaList::bytes`] の逆 @test(arguments_follow_one_another)
    #[must_use]
    pub const fn read(bytes: [u8; 24]) -> VaList {
        let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r, s, t, u, v, w, x] = bytes;
        VaList { general: u32::from_le_bytes([a, b, c, d]), vector: u32::from_le_bytes([e, f, g, h]), overflow: u64::from_le_bytes([i, j, k, l, m, n, o, p]), saved: u64::from_le_bytes([q, r, s, t, u, v, w, x]) }
    }

    /// ゲストの並び。
    ///
    /// # 契約
    /// - 後: 二つの位置、スタックの番地、退避の番地の順 @test(arguments_follow_one_another)
    #[must_use]
    pub fn bytes(self) -> Vec<u8> {
        [&self.general.to_le_bytes()[..], &self.vector.to_le_bytes(), &self.overflow.to_le_bytes(), &self.saved.to_le_bytes()].concat()
    }

    /// スタックの次の 8 バイトの番地。
    const fn stacked(&mut self) -> u64 {
        let at = self.overflow;
        self.overflow = self.overflow.wrapping_add(8);
        at
    }

    /// 次の整数の引数の番地を取り出す。
    ///
    /// # 契約
    /// - 後: 退避の場所に残りがあればそこ、無ければスタック @test(arguments_follow_one_another)
    pub fn integer(&mut self) -> u64 {
        if self.general >= GENERAL {
            return self.stacked();
        }
        let at = self.saved.wrapping_add(u64::from(self.general));
        self.general = self.general.saturating_add(8);
        at
    }

    /// 次の小数の引数の番地を取り出す。
    ///
    /// # 契約
    /// - 後: 退避の場所に残りがあればそこ、無ければスタック @test(arguments_follow_one_another)
    pub fn double(&mut self) -> u64 {
        if self.vector >= VECTOR {
            return self.stacked();
        }
        let at = self.saved.wrapping_add(u64::from(self.vector));
        self.vector = self.vector.saturating_add(16);
        at
    }
}

#[cfg(test)]
mod tests;
