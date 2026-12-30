//! 引用符で囲んだ字句。

use super::*;

impl Lexer {
    /// 文字列を読む。
    ///
    /// # 契約
    /// - 後: 行の終わりまで閉じなければ、行の終わりも文字に含めて [`Flaw::Line`]。ソースの終わりまで閉じなければ、終わりの印の 0 も含めて [`Flaw::File`] @test(sake::guests d3dpretok::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Sources, &mut Flaws) -> u32)]
    pub(super) fn string(&mut self, sources: &Sources, flaws: &mut Flaws) -> u32 {
        let start = self.column();
        self.skip(1);
        loop {
            let rest = self.rest(sources);
            if let Some(size) = Self::splice(rest) {
                self.wrap(size);
                continue;
            }
            match rest {
                [] => {
                    self.blame(flaws, Flaw::File, self.line, start);
                    self.skip(1);
                    return self.at;
                }
                [b'\\'] => {
                    self.blame(flaws, Flaw::File, self.line, start);
                    self.blame(flaws, Flaw::Character, self.line, start);
                    self.skip(2);
                    return self.at;
                }
                [b'\\', _, ..] => self.skip(2),
                [b'"', ..] => {
                    self.skip(1);
                    return self.at;
                }
                [b'\n', ..] => {
                    self.skip(1);
                    self.blame(flaws, Flaw::Line, self.line, start);
                    return self.at;
                }
                _ => self.skip(1),
            }
        }
    }

    /// 取り込む名前を読む。空白の後ろが `"` (`angled` なら `<` も) のときだけ読み、逆斜線は解かない。
    ///
    /// # 契約
    /// - 拒む: 引用符で始まらなければ `None` で、空白の後ろまで進む
    /// - 後: 引用符も含む位置と、中身と、`<` で始まったか。閉じなければ文字列と同じ誤り @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Sources, &mut Flaws, bool) -> Option<(Token, bool)>)]
    pub(in crate::preprocess) fn path(&mut self, sources: &Sources, flaws: &mut Flaws, angled: bool) -> Option<(Token, bool)> {
        self.blank(sources, flaws);
        let (line, first) = (self.line, self.column());
        let (close, system) = match self.rest(sources) {
            [b'"', ..] => (b'"', false),
            [b'<', ..] if angled => (b'>', true),
            _ => return None,
        };
        self.skip(1);
        let start = self.at;
        let end = loop {
            let end = self.at;
            match self.rest(sources).first() {
                None => {
                    self.blame(flaws, Flaw::File, line, first);
                    self.skip(1);
                    break end;
                }
                Some(b'\n') => {
                    self.skip(1);
                    self.blame(flaws, Flaw::Line, line, first);
                    break end;
                }
                Some(&byte) => {
                    self.skip(1);
                    if byte == close {
                        break end;
                    }
                }
            }
        };
        let place = Place { name: self.name, line, first, last_line: line, last: self.column().wrapping_sub(1) };
        self.last = (line, self.column());
        self.quiet = false;
        Some((Token { kind: Kind::String, text: Text { source: self.source, start, end }, place, join: Join::Spaced, bare: false }, system))
    }
}
