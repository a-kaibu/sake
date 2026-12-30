//! 一覧の JSON の読み方。

use super::*;

/// 目録の JSON の値 (要素一つ分だけ組み立てる)。
#[derive(Debug)]
pub(super) enum Value {
    Null,
    Bool,
    Number(String),
    Text(String),
    List,
    Object(Vec<(String, Value)>),
}

impl Value {
    /// 物の欄 `key` の文 (無いか文でなければ空)。
    ///
    /// # 契約
    /// - 後: 物で `key` の値が文ならその文、他は空 @test(the_manifest_is_indexed_with_titles_and_makers)
    pub(super) fn text(&self, key: &str) -> String {
        match self.field(key) {
            Some(Value::Text(text)) => text.clone(),
            Some(Value::Null | Value::Bool | Value::Number(_) | Value::List | Value::Object(_)) | None => String::new(),
        }
    }

    /// 物の欄 `key` の値。
    ///
    /// # 契約
    /// - 後: 物なら `key` の最初の値、他は `None` @test(the_manifest_is_indexed_with_titles_and_makers)
    pub(super) fn field(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(fields) => fields.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            Value::Null | Value::Bool | Value::Number(_) | Value::Text(_) | Value::List => None,
        }
    }
}

/// JSON を前から一字ずつ読むもの。
pub(super) struct Reader<R> {
    pub(super) input: R,
    /// 読んだバイト数 (誤りの位置)。
    pub(super) offset: u64,
}

impl<R: BufRead> Reader<R> {
    /// 次のバイトを見る (進めない)。
    fn peek(&mut self) -> Result<Option<u8>, String> {
        let buffer = self.input.fill_buf().map_err(|error| format!("目録を読めない: {error}"))?;
        Ok(buffer.first().copied())
    }

    /// 次のバイトを読む。
    fn byte(&mut self) -> Result<u8, String> {
        let byte = self.peek()?.ok_or_else(|| format!("目録が {} バイト目で途切れた", self.offset))?;
        self.input.consume(1);
        self.offset = self.offset.saturating_add(1);
        Ok(byte)
    }

    /// 空白を飛ばして次のバイトを見る。
    fn next(&mut self) -> Result<u8, String> {
        loop {
            match self.peek()? {
                Some(b' ' | b'\t' | b'\n' | b'\r') => {
                    self.byte()?;
                }
                Some(byte) => return Ok(byte),
                None => return Err(format!("目録が {} バイト目で途切れた", self.offset)),
            }
        }
    }

    /// 空白を飛ばして `expected` を読む。
    fn expect(&mut self, expected: u8) -> Result<(), String> {
        let byte = self.next()?;
        if byte != expected {
            return Err(format!("目録の {} バイト目: {:?} のはずが {:?}", self.offset, char::from(expected), char::from(byte)));
        }
        self.byte().map(|_| ())
    }

    /// 4 桁の 16 進 (`\u` の後)。
    fn hex4(&mut self) -> Result<u32, String> {
        let mut value = 0u32;
        for _ in 0..4 {
            let digit = char::from(self.byte()?).to_digit(16).ok_or_else(|| format!("目録の {} バイト目: \\u の後が 16 進でない", self.offset))?;
            value = value.wrapping_mul(16).wrapping_add(digit);
        }
        Ok(value)
    }

    /// 文を読む (引用符から引用符まで、逃がしを戻す)。
    ///
    /// # 契約
    /// - 拒む: 文でない、知らない逃がし、UTF-8 でない、対にならない代理なら理由
    /// - 後: 逃がしを戻した文 @test(the_manifest_is_indexed_with_titles_and_makers)
    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut bytes = Vec::new();
        loop {
            match self.byte()? {
                b'"' => break,
                b'\\' => {
                    let c = match self.byte()? {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let high = self.hex4()?;
                            let code = if (0xD800..0xDC00).contains(&high) {
                                if self.byte()? != b'\\' || self.byte()? != b'u' {
                                    return Err(format!("目録の {} バイト目: 対にならない代理", self.offset));
                                }
                                let low = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&low) {
                                    return Err(format!("目録の {} バイト目: 対にならない代理", self.offset));
                                }
                                0x10000u32.wrapping_add(high.wrapping_sub(0xD800).wrapping_shl(10)).wrapping_add(low.wrapping_sub(0xDC00))
                            } else {
                                high
                            };
                            char::from_u32(code).ok_or_else(|| format!("目録の {} バイト目: 文字でない \\u", self.offset))?
                        }
                        other => return Err(format!("目録の {} バイト目: 知らない逃がし {:?}", self.offset, char::from(other))),
                    };
                    let mut buffer = [0u8; 4];
                    bytes.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
                }
                byte => bytes.push(byte),
            }
        }
        String::from_utf8(bytes).map_err(|_| format!("目録の {} バイト目: 文が UTF-8 でない", self.offset))
    }

    /// 文字の並び (`true`・`false`・`null`・数) を読む。
    pub(super) fn word(&mut self) -> Result<String, String> {
        let mut word = String::new();
        while let Some(byte) = self.peek()? {
            if matches!(byte, b',' | b']' | b'}' | b' ' | b'\t' | b'\n' | b'\r') {
                break;
            }
            word.push(char::from(self.byte()?));
        }
        if word.is_empty() {
            return Err(format!("目録の {} バイト目: 値が無い", self.offset));
        }
        Ok(word)
    }

    /// `open` から `close` までの、`,` で区切った要素ごとに `each` を呼ぶ (`what` は誤りに書く入れ物の名前)。
    fn delimited(&mut self, open: u8, close: u8, what: &str, mut each: impl FnMut(&mut Self) -> Result<(), String>) -> Result<(), String> {
        self.expect(open)?;
        if self.next()? == close {
            return self.byte().map(|_| ());
        }
        loop {
            each(self)?;
            match self.next()? {
                b',' => {
                    self.byte()?;
                }
                other if other == close => return self.byte().map(|_| ()),
                other => return Err(format!("目録の {} バイト目: {what}の中に {:?}", self.offset, char::from(other))),
            }
        }
    }

    /// 配列の要素ごとに `each` を呼ぶ (`[` から `]` まで)。
    pub(super) fn list(&mut self, each: impl FnMut(&mut Self) -> Result<(), String>) -> Result<(), String> {
        self.delimited(b'[', b']', "配列", each)
    }

    /// 物の欄ごとに `each` を呼ぶ (`{` から `}` まで)。
    pub(super) fn object(&mut self, mut each: impl FnMut(&mut Self, String) -> Result<(), String>) -> Result<(), String> {
        self.delimited(b'{', b'}', "物", |reader| {
            let key = reader.string()?;
            reader.expect(b':')?;
            each(reader, key)
        })
    }

    /// 値を一つ読む。配列の中身は読み飛ばす (物の欄は持つ)。
    pub(super) fn value(&mut self) -> Result<Value, String> {
        match self.next()? {
            b'{' => {
                let mut fields = Vec::new();
                self.object(|reader, key| {
                    fields.push((key, reader.value()?));
                    Ok(())
                })?;
                Ok(Value::Object(fields))
            }
            b'[' => {
                self.list(|reader| reader.value().map(|_| ()))?;
                Ok(Value::List)
            }
            b'"' => self.string().map(Value::Text),
            _ => {
                let word = self.word()?;
                match word.as_str() {
                    "null" => Ok(Value::Null),
                    "true" | "false" => Ok(Value::Bool),
                    number if number.parse::<f64>().is_ok() => Ok(Value::Number(word)),
                    _ => Err(format!("目録の {} バイト目: 知らない値 {word}", self.offset)),
                }
            }
        }
    }
}
