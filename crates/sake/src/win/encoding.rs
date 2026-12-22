//! 関数とウィンドウの手続きの文字種 (A 版と W 版)。

/// ウィンドウの手続きと関数の文字種 (A 版か W 版か)。クラスの文字種は登録した関数の文字種で、呼び出す側の関数の文字種とは
/// 限らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// 既定の ANSI コードページのバイト (A 版)。
    Ansi,
    /// UTF-16 の単位 (W 版)。
    Wide,
}

impl Encoding {
    /// A 版と W 版の二つから、この文字種のものを選ぶ (関数の名前など)。
    ///
    /// # 契約
    /// - 後: `Ansi` なら `ansi`、`Wide` なら `wide` @test(sake::guests widewin::the_default_host_matches_windows) @kani(user_encoding_words)
    ///
    /// 篩型で絞らない: 名前はどの値でも (選んで返すだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, &str, &str) -> &str)]
    pub const fn pick(self, ansi: &'static str, wide: &'static str) -> &'static str {
        match self {
            Encoding::Ansi => ansi,
            Encoding::Wide => wide,
        }
    }

    /// この文字種の文字列の終わりの 0 一単位のバイト。
    ///
    /// # 契約
    /// - 後: A 版は 1 バイト、W 版は 2 バイトの 0 @test(sake::guests wintext::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> &[u8])]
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

    /// 読んだ一単位 `one` (A 版なら先頭の 1 バイトだけを見る) が終わりの 0 か。
    ///
    /// # 契約
    /// - 後: 単位の全てのバイトが 0 なら真 @kani(lstrcpy_unit_ends)
    ///
    /// 篩型で絞らない: バイトはどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, [u8; 2]) -> bool)]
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
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn unicode(self) -> u32 {
        match self {
            Encoding::Ansi => 0,
            Encoding::Wide => 1,
        }
    }
}

#[cfg(kani)]
mod proofs;
