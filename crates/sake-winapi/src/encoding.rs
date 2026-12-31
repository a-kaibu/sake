//! 関数とウィンドウの手続きの文字種 (A 版と W 版)。

use sake_save::Save;

/// ウィンドウの手続きと関数の文字種 (A 版か W 版か)。クラスの文字種は登録した関数の文字種で、呼び出す側の関数の文字種とは
/// 限らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Encoding {
    /// 既定の ANSI コードページのバイト (A 版)。
    Ansi,
    /// UTF-16 の単位 (W 版)。
    Wide,
}

impl Encoding {
    /// A 版と W 版の二つから、この文字種のものを選ぶ (関数の名前、構造体の大きさなど)。
    ///
    /// # 契約
    /// - 後: `Ansi` なら `ansi`、`Wide` なら `wide` @test(sake::guests widewin::the_default_host_matches_windows) @kani(user_encoding_words)
    #[must_use]
    pub const fn pick<T: Copy>(self, ansi: T, wide: T) -> T {
        match self {
            Encoding::Ansi => ansi,
            Encoding::Wide => wide,
        }
    }

    /// この文字種の文字列の終わりの 0 一単位のバイト。
    ///
    /// # 契約
    /// - 後: A 版は 1 バイト、W 版は 2 バイトの 0 @test(sake::guests wintext::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
    #[must_use]
    pub const fn terminator(self) -> &'static [u8] {
        match self {
            Encoding::Ansi => &[0],
            Encoding::Wide => &[0, 0],
        }
    }

    /// 一単位のバイト数。
    ///
    /// # 契約
    /// - 後: A 版は 1、W 版は 2 @kani(lstrcpy_unit_ends)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> usize{v: 1 <= v && v <= 2})]
    pub const fn unit_len(self) -> usize {
        match self {
            Encoding::Ansi => 1,
            Encoding::Wide => 2,
        }
    }

    /// `units` 単位のバイトの数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: A 版は単位の数、W 版はその 2 倍 @test(units_take_their_width)
    #[must_use]
    pub fn bytes(self, units: usize) -> Option<u32> {
        let units = u32::try_from(units).ok()?;
        match self {
            Encoding::Ansi => Some(units),
            Encoding::Wide => units.checked_mul(2),
        }
    }

    /// 番地 `text` からの文字列の、`units` 単位目の番地。
    ///
    /// # 契約
    /// - 拒む: 位置が 32 ビットに収まらなければ `None`
    /// - 後: `text` から [`Encoding::bytes`] だけ先 (2^32 で回る) @test(units_take_their_width)
    #[must_use]
    pub fn place(self, text: u32, units: usize) -> Option<u32> {
        Some(text.wrapping_add(self.bytes(units)?))
    }

    /// `units` 単位の文字列と終わりの 0 のバイトの数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 一つ多い単位の [`Encoding::bytes`] @test(units_take_their_width)
    #[must_use]
    pub fn terminated(self, units: usize) -> Option<u32> {
        self.bytes(units.checked_add(1)?)
    }

    /// `text` のバイト (ASCII の名前) を一単位ずつにして、終わりの 0 を足したバイト。
    ///
    /// # 契約
    /// - 後: 単位の数は `text` の長さより一つ多く、W 版の上の桁は 0 @test(a_spelled_name_reads_back)
    #[must_use]
    pub fn spelled(self, text: &str) -> Vec<u8> {
        let units = text.bytes().chain([0]);
        match self {
            Encoding::Ansi => units.collect(),
            Encoding::Wide => units.flat_map(|byte| u16::from(byte).to_le_bytes()).collect(),
        }
    }

    /// 読んだ一単位 `one` (A 版なら先頭の 1 バイトだけを見る) が終わりの 0 か。
    ///
    /// # 契約
    /// - 後: 単位の全てのバイトが 0 なら真 @kani(user_encoding_words)
    #[must_use]
    pub const fn ends(self, one: [u8; 2]) -> bool {
        let [low, high] = one;
        match self {
            Encoding::Ansi => low == 0,
            Encoding::Wide => low == 0 && high == 0,
        }
    }

    /// CreateWindowExA か CreateWindowExW の名前。
    ///
    /// # 契約
    /// - 後: この文字種のウィンドウを作る関数の名前 @test(sake::guests widewin::the_default_host_matches_windows)
    #[must_use]
    pub const fn create_window(self) -> &'static str {
        self.pick("CreateWindowExA", "CreateWindowExW")
    }

    /// DefWindowProcA か DefWindowProcW の名前。
    ///
    /// # 契約
    /// - 後: この文字種の既定の手続きの名前 @test(sake::guests widewin::the_default_host_matches_windows)
    #[must_use]
    pub const fn def_proc(self) -> &'static str {
        self.pick("DefWindowProcA", "DefWindowProcW")
    }

    /// IsWindowUnicode の、この文字種のウィンドウへの答え。
    ///
    /// # 契約
    /// - 後: W 版なら 1、A 版なら 0 @test(sake::guests widewin::the_default_host_matches_windows) @kani(user_encoding_words)
    #[must_use]
    pub const fn unicode(self) -> u32 {
        match self {
            Encoding::Ansi => 0,
            Encoding::Wide => 1,
        }
    }
}

/// 関数の版を表す型 ([`crate::args::Ansi`] か [`crate::args::Wide`])。A 版と W 版の行を、一つの処理から作る。
pub trait Form {
    /// 文字種。
    const ENCODING: Encoding;
}

impl Form for crate::args::Ansi {
    const ENCODING: Encoding = Encoding::Ansi;
}

impl Form for crate::args::Wide {
    const ENCODING: Encoding = Encoding::Wide;
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
