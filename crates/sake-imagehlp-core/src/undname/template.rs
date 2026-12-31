//! テンプレートの引数の並び。

use super::OUT_MAX;
use super::cursor::Reader;
use super::names::qualified;
use super::types::Place;

/// テンプレートの引数 1 つ。
enum Argument {
    /// 空のパック。何も書かない。
    Pack,
    Text(Vec<u8>),
}

impl Reader<'_> {
    /// `<引数>`。`base` はこのテンプレートの名前で、引数の中の表の初めの名前になる。
    pub(super) fn template_arguments(&mut self, base: Option<&[u8]>) -> Option<Vec<u8>> {
        self.deeper(64, |reader| {
            let names = core::mem::take(&mut reader.names);
            let params = core::mem::take(&mut reader.params);
            if let Some(base) = base {
                reader.remember(base);
            }
            let list = reader.template_list();
            reader.names = names;
            reader.params = params;
            let list = list?;
            let close: &[u8] = if list.ends_with(b">") { b" >" } else { b">" };
            Some([b"<".as_slice(), &list, close].concat())
        })
    }

    /// `@` までの引数を `,` でつなぐ。
    fn template_list(&mut self) -> Option<Vec<u8>> {
        let mut out: Vec<u8> = Vec::new();
        let mut any = false;
        while let Some(next) = self.peek() {
            if next == b'@' {
                self.skip(1);
                break;
            }
            if let Argument::Text(argument) = self.template_argument()? {
                if any {
                    out.push(b',');
                }
                any = true;
                out.extend_from_slice(&argument);
            }
            // 名前を指し直すと段ごとに字が倍になる。Windows の戻し方も入れ物の長さに上限がある
            if out.len() >= OUT_MAX {
                return None;
            }
        }
        Some(out)
    }

    /// 引数 1 つ。
    fn template_argument(&mut self) -> Option<Argument> {
        if self.eat_str(b"$$V") || self.eat_str(b"$$Z") || self.eat_str(b"$S") {
            return Some(Argument::Pack);
        }
        if self.peek() == Some(b'$') && self.peek_next() != Some(b'$') {
            self.skip(1);
            return Some(Argument::Text(self.value_argument()?));
        }
        if self.peek() == Some(b'?') && !matches!(self.peek_next(), Some(b'A' | b'B')) {
            self.skip(1);
            return Some(Argument::Text([b"`template-parameter-".as_slice(), &self.signed()?, b"'"].concat()));
        }
        if self.eat(b'X') {
            return Some(Argument::Text(b"void".to_vec()));
        }
        let ty = self.ty(Place::Plain)?;
        Some(Argument::Text(self.render(&ty, b"")))
    }

    /// `$` の後の、型でない引数。
    fn value_argument(&mut self) -> Option<Vec<u8>> {
        let code = self.next()?;
        Some(match code {
            b'0' => self.signed()?,
            b'1' => [b"&".as_slice(), &self.nested_name()?].concat(),
            b'E' => self.nested_name()?,
            b'D' => [b"`template-parameter".as_slice(), &self.signed()?, b"'"].concat(),
            b'Q' => [b"`non-type-template-parameter".as_slice(), &self.signed()?, b"'"].concat(),
            b'F' => self.braced(&[false, false])?,
            b'G' => self.braced(&[false, false, false])?,
            b'H' => self.braced(&[true, false])?,
            b'I' => self.braced(&[true, false, false])?,
            b'J' => self.braced(&[true, false, false, false])?,
            b'2' => {
                let (_, mantissa) = self.number()?;
                let exponent = self.signed()?;
                [mantissa.to_string().as_bytes(), b"e", &exponent].concat()
            }
            _ => return None,
        })
    }

    /// `{a,b,...}`。`named` の初めの要素が真なら名前、偽なら数。
    fn braced(&mut self, named: &[bool]) -> Option<Vec<u8>> {
        let mut out = b"{".to_vec();
        for (index, &is_name) in named.iter().enumerate() {
            if index > 0 {
                out.push(b',');
            }
            let part = if is_name { self.nested_name()? } else { self.signed()? };
            out.extend_from_slice(&part);
        }
        out.push(b'}');
        Some(out)
    }

    /// テンプレートの引数に使う修飾名の全体。名前だけを答える。
    pub(super) fn nested_name(&mut self) -> Option<Vec<u8>> {
        self.deeper(64, |reader| {
            reader.expect(b'?')?;
            let (own, scopes) = reader.full_name(false)?;
            let name = qualified(&own, &scopes);
            reader.skip_encoding()?;
            Some(name)
        })
    }

    /// テンプレートの引数の記号の、符号化を読み飛ばす。
    fn skip_encoding(&mut self) -> Option<()> {
        let code = self.next()?;
        if let b'0'..=b'4' = code {
            let ty = self.ty(Place::Plain)?;
            self.storage(ty)?;
        } else {
            let (_, _, this) = super::tables::member(code)?;
            self.function_rest(this)?;
        }
        Some(())
    }
}
