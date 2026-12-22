//! 逆アセンブルの文: 色の印を付けるかどうかを決めて書く。

/// 命令の名前の色。
pub(super) const OPCODE: &str = "#ffff40";
/// 1 つの即値の色。
pub(super) const LITERAL: &str = "#00ffff";
/// 注釈の色。
pub(super) const NOTE: &str = "#a0a0a0";
/// 本文の色。
pub(super) const BODY: &str = "#e0e0e0";

/// 書いている文。
#[derive(Debug)]
pub(super) struct Text {
    /// 書いた文。
    out: Vec<u8>,
    /// 色の印 (HTML) を付けるか。
    colored: bool,
}

impl Text {
    /// 空の文。
    ///
    /// # 契約
    /// - 後: `colored` なら [`Text::mark`] が色の印を付ける文
    ///
    /// 篩型で絞らない: 色の有無はどちらでも
    #[flux_rs::spec(fn(bool) -> Self)]
    pub(super) const fn new(colored: bool) -> Self {
        Self { out: Vec::new(), colored }
    }

    /// 色の印を付けるか。
    ///
    /// # 契約
    /// - 後: 作ったときの値
    ///
    /// 篩型で絞らない: 引数はどの値でも (返すだけ)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn colored(&self) -> bool {
        self.colored
    }

    /// `text` をそのまま書く。
    ///
    /// # 契約
    /// - 変える: self
    /// - 後: 終わりに `text` が付く
    ///
    /// 篩型で絞らない: 文はどの値でも
    #[flux_rs::spec(fn(&mut Self, &str))]
    pub(super) fn push(&mut self, text: &str) {
        self.out.extend_from_slice(text.as_bytes());
    }

    /// 入れ物の中の文字 `bytes` をそのまま書く。
    ///
    /// # 契約
    /// - 変える: self
    /// - 後: 終わりに `bytes` が付く
    ///
    /// 篩型で絞らない: 文字はどの値でも
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    pub(super) fn bytes(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
    }

    /// 色 `color` を始める。
    ///
    /// # 契約
    /// - 変える: self
    /// - 後: 色の印を付ける文だけ、始まりの印が付く @test(sake::guests d3dasmflags::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 色はどの値でも
    #[flux_rs::spec(fn(&mut Self, &str))]
    pub(super) fn open(&mut self, color: &str) {
        if self.colored {
            self.push("<font color = \"");
            self.push(color);
            self.push("\">");
        }
    }

    /// 色を終える。
    ///
    /// # 契約
    /// - 変える: self
    /// - 後: 色の印を付ける文だけ、終わりの印が付く @test(sake::guests d3dasmflags::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも
    #[flux_rs::spec(fn(&mut Self))]
    pub(super) fn close(&mut self) {
        if self.colored {
            self.push("</font>");
        }
    }

    /// `text` を色 `color` で書く。
    ///
    /// # 契約
    /// - 変える: self
    /// - 後: 色の印を付けない文なら `text` だけが付く @test(sake::guests d3dasmflags::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 文も色もどの値でも
    #[flux_rs::spec(fn(&mut Self, &str, &str))]
    pub(super) fn mark(&mut self, color: &str, text: &str) {
        self.open(color);
        self.push(text);
        self.close();
    }

    /// 書いた文。
    ///
    /// # 契約
    /// - 後: 書いた順の文 (終わりの NUL は無い)
    ///
    /// 篩型で絞らない: 引数はどの値でも
    #[flux_rs::spec(fn(Self) -> Vec<u8>)]
    pub(super) fn finish(self) -> Vec<u8> {
        self.out
    }
}
