//! シェーダーの文を語に分ける: 空白と改行は区切りで、注釈 (`;`・`//` の行末まで、`/* */`) は読み飛ばす。改行は命令を
//! 終えず、知らせの行番号だけに効く (Windows 実機 guest/asmps10.golden)。

use crate::win::cases::D3dx9Case;

/// 一つの語。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Token<'a> {
    /// 英字か `_` で始まる語 (版・命令・登録。`.` の後ろの書き込みの印も含む)。
    Word(&'a str),
    /// 数。
    Number(f32),
    /// `,`。
    Comma,
    /// 文の終わり。
    End,
}

/// 語とその行。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Placed<'a> {
    /// 語。
    pub(super) token: Token<'a>,
    /// 行 (1 から)。
    pub(super) line: u32,
}

/// 文の読みかけの場所。
#[derive(Clone, Copy, Debug)]
pub(super) struct Lexer<'a> {
    rest: &'a [u8],
    line: u32,
}

impl<'a> Lexer<'a> {
    /// 文の先頭。終わりの一つの 0 は文に含めない。
    ///
    /// # 契約
    /// - 後: 1 行目の先頭 @test(tokens_follow_the_measured_forms)
    ///
    /// 篩型で絞らない: 文はどのバイト列でも (読むだけ)
    #[flux_rs::spec(fn(&[u8]) -> Self)]
    pub(super) fn new(source: &'a [u8]) -> Lexer<'a> {
        Lexer { rest: source.strip_suffix(&[0]).unwrap_or(source), line: 1 }
    }

    /// 次の語。
    ///
    /// # 契約
    /// - 拒む: 閉じない注釈と、測っていない文字・数の書き方なら `UnmeasuredSource`
    /// - 後: 区切りと注釈の後の一つの語とその行。終わりなら何度でも `End` @test(tokens_follow_the_measured_forms)
    /// - 変える: self
    /// - 失敗: 変えうる self — 区切りを読み飛ばした後で止まる
    pub(super) fn next(&mut self) -> Result<Placed<'a>, D3dx9Case> {
        self.skip()?;
        let line = self.line;
        let Some((&first, after)) = self.rest.split_first() else { return Ok(Placed { token: Token::End, line }) };
        let token = match first {
            b',' => {
                self.rest = after;
                Token::Comma
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => Token::Word(self.take(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'.')?),
            b'0'..=b'9' | b'.' | b'+' | b'-' => self.number()?,
            _ => return Err(D3dx9Case::UnmeasuredSource),
        };
        Ok(Placed { token, line })
    }

    /// 区切りと注釈を読み飛ばす。
    ///
    /// # 契約
    /// - 拒む: 閉じない `/*` の注釈なら `UnmeasuredSource`
    /// - 後: 残りは語の先頭か終わり。行番号は越えた改行の数だけ進む @test(tokens_follow_the_measured_forms)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の区切りを読み飛ばした後で止まる
    fn skip(&mut self) -> Result<(), D3dx9Case> {
        loop {
            let len = match self.rest {
                [b' ' | b'\t' | b'\r' | b'\n', ..] => 1,
                [b';', ..] | [b'/', b'/', ..] => self.rest.iter().position(|&byte| byte == b'\n').unwrap_or(self.rest.len()),
                [b'/', b'*', ..] => {
                    let body = self.rest.get(2..).ok_or(D3dx9Case::UnmeasuredSource)?;
                    let close = body.windows(2).position(|pair| pair == b"*/").ok_or(D3dx9Case::UnmeasuredSource)?;
                    close.saturating_add(4)
                }
                _ => return Ok(()),
            };
            self.advance(len)?;
        }
    }

    /// 先頭の `len` バイトを読み進めて返す。
    ///
    /// # 契約
    /// - 拒む: `len` が残りより長ければ `UnmeasuredSource` (呼ぶ側は残りの中の長さだけを渡す)
    /// - 後: 読んだバイト列。行番号は越えた改行の数だけ進む @test(tokens_follow_the_measured_forms)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 長さはどの値でも (確かめて切るだけ)
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<&[u8], D3dx9Case>)]
    fn advance(&mut self, len: usize) -> Result<&'a [u8], D3dx9Case> {
        let (passed, rest) = self.rest.split_at_checked(len).ok_or(D3dx9Case::UnmeasuredSource)?;
        for _ in passed.iter().filter(|&&byte| byte == b'\n') {
            self.line = self.line.saturating_add(1);
        }
        self.rest = rest;
        Ok(passed)
    }

    /// 先頭から `wanted` の続くだけの文字列。
    ///
    /// # 契約
    /// - 拒む: ASCII でなければ `UnmeasuredSource` (`wanted` は ASCII だけを選ぶ)
    /// - 後: 読んだ文字列 @test(tokens_follow_the_measured_forms)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読み進めた後で止まる
    ///
    /// 篩型で絞らない: 長さは内側で残りの中に収まる (整数を受け取らず返さない)
    #[flux_rs::spec(fn(&mut Self, F) -> Result<&str, D3dx9Case>)]
    fn take<F: Fn(u8) -> bool>(&mut self, wanted: F) -> Result<&'a str, D3dx9Case> {
        let len = self.rest.iter().position(|&byte| !wanted(byte)).unwrap_or(self.rest.len());
        core::str::from_utf8(self.advance(len)?).map_err(|_| D3dx9Case::UnmeasuredSource)
    }

    /// 数: 符号、整数部、小数部、指数、`f` の印。`f` は小数部の数字があるときだけ数に含む (`1.f` の `f` は次の語)。
    ///
    /// # 契約
    /// - 拒む: 数字が無いか、測っていない後ろの文字 (`2f` など) なら `UnmeasuredSource`
    /// - 後: 最も近い単精度の数 @test(tokens_follow_the_measured_forms)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読み進めた後で止まる
    fn number(&mut self) -> Result<Token<'a>, D3dx9Case> {
        let start = *self;
        if matches!(self.rest.first(), Some(b'+' | b'-')) {
            self.advance(1)?;
        }
        let whole = self.take(|byte| byte.is_ascii_digit())?;
        let point = self.rest.first() == Some(&b'.');
        let fraction = if point {
            self.advance(1)?;
            self.take(|byte| byte.is_ascii_digit())?
        } else {
            ""
        };
        if whole.is_empty() && fraction.is_empty() {
            return Err(D3dx9Case::UnmeasuredSource);
        }
        if self.rest.first() == Some(&b'e') {
            self.advance(1)?;
            if matches!(self.rest.first(), Some(b'+' | b'-')) {
                self.advance(1)?;
            }
            if self.take(|byte| byte.is_ascii_digit())?.is_empty() {
                return Err(D3dx9Case::UnmeasuredSource);
            }
        }
        let len = start.rest.len().saturating_sub(self.rest.len());
        let text = start.rest.get(..len).and_then(|text| core::str::from_utf8(text).ok()).ok_or(D3dx9Case::UnmeasuredSource)?;
        let value = text.parse::<f32>().map_err(|_| D3dx9Case::UnmeasuredSource)?;
        if !fraction.is_empty() && self.rest.first() == Some(&b'f') {
            self.advance(1)?;
        } else if point && fraction.is_empty() && self.rest.first() == Some(&b'f') {
            return Ok(Token::Number(value));
        }
        match self.rest.first() {
            Some(byte) if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'+' | b'-') => Err(D3dx9Case::UnmeasuredSource),
            _ if value.is_infinite() => Err(D3dx9Case::UnmeasuredSource),
            _ => Ok(Token::Number(value)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{D3dx9Case, Lexer, Token};

    /// 文の全ての語と行。
    fn tokens(source: &[u8]) -> Result<Vec<(Token<'_>, u32)>, D3dx9Case> {
        let mut lexer = Lexer::new(source);
        let mut all = Vec::new();
        loop {
            let placed = lexer.next()?;
            all.push((placed.token, placed.line));
            if placed.token == Token::End {
                return Ok(all);
            }
        }
    }

    /// 区切り・注釈・行・数の書き方 (guest/asmps10.golden の comment・numbers・number.*・version.late)。
    #[test]
    fn tokens_follow_the_measured_forms() {
        let expected = vec![(Token::Word("mov"), 2), (Token::Word("r0.rgb"), 2), (Token::Comma, 2), (Token::Word("c0"), 4), (Token::End, 5)];
        assert_eq!(tokens(b"; one\nmov r0.rgb, // two\n/* three\n*/ c0\r\n\0"), Ok(expected));
        for (text, bits) in [
            ("0.299f", 0x3E99_1687), ("-1.5f", 0xBFC0_0000), (".5", 0x3F00_0000), ("1e-3", 0x3A83_126F), ("+2", 0x4000_0000), ("3.4e10f", 0x50FD_51DA),
            ("123456789", 0x4CEB_79A3), ("16777217", 0x4B80_0000), ("1.17549421e-38", 0x007F_FFFF), ("1e-45", 1), ("-0.0", 0x8000_0000), ("1.", 0x3F80_0000),
        ] {
            let read = Lexer::new(text.as_bytes()).next().map(|placed| placed.token);
            assert!(matches!(read, Ok(Token::Number(value)) if value.to_bits() == bits), "{text}: {read:?}");
        }
        assert_eq!(tokens(b"1.f"), Ok(vec![(Token::Number(1.0), 1), (Token::Word("f"), 1), (Token::End, 1)]));
        for text in ["2f", "/* open", "#define", "1e", "-", ".", "1.2.3", "1e99", "r0\0r1"] {
            assert_eq!(tokens(text.as_bytes()), Err(D3dx9Case::UnmeasuredSource), "{text}");
        }
    }
}
