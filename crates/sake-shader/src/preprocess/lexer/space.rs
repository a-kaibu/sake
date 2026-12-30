//! 字句の間の空白・注釈と、行のつなぎ。

use super::*;

impl Lexer {
    /// 残りの先頭の、行をつなぐ逆斜線と行の終わりの長さ。
    ///
    /// # 契約
    /// - 拒む: 行をつないでいなければ `None`
    /// - 後: 2 か 3 @test(sake::guests d3dpremix::the_default_host_matches_windows)
    pub(super) const fn splice(rest: &[u8]) -> Option<usize> {
        match rest {
            [b'\\', b'\n', ..] => Some(2),
            [b'\\', b'\r', b'\n', ..] => Some(3),
            _ => None,
        }
    }

    /// 行の終わりの前まで文字を読み飛ばし、読んだ文字のうち行のつなぎと `\r` を除いたものを返す。
    ///
    /// # 契約
    /// - 後: 注釈も文字列も見ない。行をつないでいれば続ける。次の行の終わりは今の行にあるものになる @test(sake::guests d3dpremix::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Sources) -> Vec<u8>)]
    pub(in crate::preprocess) fn skip_line(&mut self, sources: &Sources) -> Vec<u8> {
        let mut read = Vec::new();
        loop {
            let rest = self.rest(sources);
            if let Some(size) = Self::splice(rest) {
                self.wrap(size);
                continue;
            }
            match rest.first() {
                None | Some(b'\n') => break,
                Some(b'\r') => {}
                Some(&other) => read.push(other),
            }
            self.skip(1);
        }
        self.last = (self.line, self.column());
        read
    }

    /// 空白・注釈・行のつなぎを読み飛ばす。
    ///
    /// # 契約
    /// - 後: 閉じない注釈は [`Flaw::Comment`] にして終わりまで読む。読み飛ばしたら次の字句の前に間がある @test(sake::guests d3dpretok::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Sources, &mut Flaws))]
    pub(super) fn blank(&mut self, sources: &Sources, flaws: &mut Flaws) {
        loop {
            let rest = self.rest(sources);
            if let Some(size) = Self::splice(rest) {
                self.wrap(size);
            } else {
                match rest {
                    [b' ' | b'\t' | 11 | 12 | b'\r', ..] => self.skip(1),
                    [b'/', b'/', ..] => self.note(sources),
                    [b'/', b'*', ..] => self.comment(sources, flaws),
                    _ => return,
                }
            }
            self.gap = true;
        }
    }

    /// `//` の注釈を、行の終わりの前まで読み飛ばす。
    ///
    /// # 契約
    /// - 後: 行をつないでいれば次の行も注釈 @test(sake::guests d3dpremix::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Sources))]
    fn note(&mut self, sources: &Sources) {
        let last = self.last;
        self.skip_line(sources);
        self.last = last;
    }

    /// `/*` の注釈を読み飛ばす。
    ///
    /// # 契約
    /// - 後: 閉じなければ、終わりの行の、最後の字句の次の桁を [`Flaw::Comment`] の位置にする @test(sake::guests d3dpretok::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Sources, &mut Flaws))]
    fn comment(&mut self, sources: &Sources, flaws: &mut Flaws) {
        self.skip(2);
        loop {
            match self.rest(sources) {
                [] => return self.blame(flaws, Flaw::Comment, self.line, self.last.1),
                [b'*', b'/', ..] => return self.skip(2),
                [b'\n', ..] => self.wrap(1),
                _ => self.skip(1),
            }
        }
    }
}
