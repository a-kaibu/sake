//! stdio の関数の番号と、標準出力の溜め方。ゲストのメモリもファイルも知らない計算。
//!
//! libSystem の stdio の関数はホストの呼び出し ([`CLASS`] の番号の `syscall`) で、中身は実行の側が持つ。
//! 溜め方は macOS の答え: パイプの標準出力は [`BUFFER`] バイトまで溜め、超える分が来たら一杯の分を書く。

/// ホストの呼び出しの種類の印 (RAX の上の 8 ビット)。XNU のどの種類でもない。libSystem の頁の外の `syscall` では意味を持たない。
pub const CLASS: u32 = 0x7F00_0000;

/// 標準出力が溜める長さ。
pub const BUFFER: usize = 16384;

/// ホストの呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    /// `printf`
    Printf,
    /// `fprintf`
    Fprintf,
    /// `puts`
    Puts,
    /// `fputs`
    Fputs,
    /// `putchar`
    Putchar,
    /// `fwrite`
    Fwrite,
    /// `fflush`
    Fflush,
    /// `exit` と `abort` の前の、溜めた分の書き出し (RAX の他のレジスタは変えない)。
    Flush,
    /// `__stack_chk_fail` の前の、溜めた分が無いことの確認。
    Smashed,
}

impl Function {
    /// 全ての呼び出し。番号は並びの順。
    pub const ALL: [Function; 9] = [
        Function::Printf,
        Function::Fprintf,
        Function::Puts,
        Function::Fputs,
        Function::Putchar,
        Function::Fwrite,
        Function::Fflush,
        Function::Flush,
        Function::Smashed,
    ];

    /// RAX に置く値。
    ///
    /// # 契約
    /// - 後: [`CLASS`] と番号 @test(numbers_and_functions_match)
    #[must_use]
    pub fn number(self) -> u32 {
        let at = (0..).zip(Function::ALL).find(|(_, function)| *function == self).map_or(u32::MAX, |(at, _)| at);
        CLASS | at
    }

    /// `number` の呼び出し。
    ///
    /// # 契約
    /// - 後: [`Function::number`] の逆。他の値は None @test(numbers_and_functions_match)
    ///
    /// 篩型で絞らない: どの値でも (無ければ None)
    #[must_use]
    pub fn from_number(number: u32) -> Option<Function> {
        Function::ALL.into_iter().find(|function| function.number() == number)
    }
}

/// パイプの標準出力の、まだ書いていない分。
#[derive(Debug, Default)]
pub struct Buffer(Vec<u8>);

impl Buffer {
    /// `bytes` を足し、今書く分 ([`BUFFER`] の倍数) を返す。
    ///
    /// # 契約
    /// - 後: 返した分と残りを続けると、足した順の全て。残りは [`BUFFER`] 以下で、返す分は超えたときだけ @test(what_is_written_and_held_is_what_was_given)
    ///
    /// 篩型で絞らない: どのバイト列でも
    pub fn push(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.0.extend_from_slice(bytes);
        let over = self.0.len().saturating_sub(1).checked_div(BUFFER).map_or(0, |full| full.saturating_mul(BUFFER));
        self.0.drain(..over.min(self.0.len())).collect()
    }

    /// 溜めた分を全て取り出す。
    ///
    /// # 契約
    /// - 後: 残りは空 @test(what_is_written_and_held_is_what_was_given)
    pub fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.0)
    }

    /// 溜めた分が無い。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests;
