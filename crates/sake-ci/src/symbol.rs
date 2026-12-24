//! コンパイラの付けた関数の飾りの名前 (v0) から、crate・モジュール・関数の名前を読む
//! (<https://doc.rust-lang.org/rustc/symbol-mangling/v0.html>)。
//!
//! `impl` の中の関数は、型のある所でなく `impl` を書いた所のモジュールで答える。読みやすく直した名前にはその場所が残らないので、飾りの名前を読む。

/// 関数の書いてある所。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place<'a> {
    /// crate の名前 (`-` は `_`)。
    pub package: &'a str,
    /// モジュールの並び。関数の中のものや型の名前も混じるので、ファイルを引く側が、あるところまでを使う。
    pub modules: Vec<&'a str>,
    /// 関数の名前。閉包なら、それを囲む関数。
    pub function: &'a str,
}

/// 道の部品。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Package,
    Type,
    Value,
    Other,
}

struct Reader<'a> {
    /// 飾りの名前の全て (`_R` の後)。
    whole: &'a str,
    /// まだ読んでいない所。
    rest: &'a str,
    /// 今の入れ子の深さ。自分を含む所への戻り参照で止まらなくなるのを防ぐ。
    depth: usize,
}

type Path<'a> = Vec<(Kind, &'a str)>;

/// 62 進の数字。
const DIGITS: &str = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

impl<'a> Reader<'a> {
    fn peek(&self) -> Option<u8> {
        self.rest.bytes().next()
    }

    fn take(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.text(1)?;
        Some(byte)
    }

    fn skip(&mut self, wanted: u8) -> bool {
        self.peek() == Some(wanted) && self.take().is_some()
    }

    /// 続く `length` 文字。
    fn text(&mut self, length: usize) -> Option<&'a str> {
        let (text, rest) = self.rest.split_at_checked(length)?;
        self.rest = rest;
        Some(text)
    }

    /// `_` で終わる 62 進の数。
    fn number(&mut self) -> Option<usize> {
        let (digits, rest) = self.rest.split_once('_')?;
        self.rest = rest;
        if digits.is_empty() {
            return Some(0);
        }
        digits.chars().try_fold(0_usize, |value, digit| value.checked_mul(62)?.checked_add(DIGITS.find(digit)?))?.checked_add(1)
    }

    fn disambiguator(&mut self) -> Option<()> {
        if self.skip(b's') {
            self.number()?;
        }
        Some(())
    }

    fn identifier(&mut self) -> Option<&'a str> {
        self.disambiguator()?;
        self.skip(b'u');
        let digits = if self.peek() == Some(b'0') { 1 } else { self.rest.bytes().take_while(u8::is_ascii_digit).count() };
        let length = self.text(digits)?.parse().ok()?;
        self.skip(b'_');
        self.text(length)
    }

    /// 入れ子の一段を `read` で読む。
    fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        let depth = self.depth;
        self.depth = depth.checked_add(1).filter(|depth| *depth <= DEPTH)?;
        let found = read(self);
        self.depth = depth;
        found
    }

    fn path(&mut self) -> Option<Path<'a>> {
        self.nested(Self::path_here)
    }

    fn path_here(&mut self) -> Option<Path<'a>> {
        match self.take()? {
            b'C' => Some(vec![(Kind::Package, self.identifier()?)]),
            b'N' => {
                let kind = match self.take()? {
                    b't' => Kind::Type,
                    b'v' => Kind::Value,
                    _ => Kind::Other,
                };
                let mut path = self.path()?;
                path.push((kind, self.identifier()?));
                Some(path)
            }
            kind @ (b'M' | b'X') => {
                self.disambiguator()?;
                let owner = self.path()?;
                self.ty()?;
                if kind == b'X' {
                    self.path()?;
                }
                Some(owner)
            }
            b'Y' => {
                self.ty()?;
                self.path()
            }
            b'I' => {
                let path = self.path()?;
                while !self.skip(b'E') {
                    if self.skip(b'L') {
                        self.number()?;
                    } else if self.skip(b'K') {
                        self.constant()?;
                    } else {
                        self.ty()?;
                    }
                }
                Some(path)
            }
            b'B' => {
                let target = self.whole.get(self.number()?..)?;
                let back = std::mem::replace(&mut self.rest, target);
                // 道でない所 (型) への参照なら、そこに関数の名前は無い。
                let path = if self.peek().is_some_and(|byte| b"CNMXYIB".contains(&byte)) { self.path() } else { Some(Vec::new()) };
                self.rest = back;
                path
            }
            _ => None,
        }
    }

    fn constant(&mut self) -> Option<()> {
        if self.take()? != b'p' {
            self.number()?;
        }
        Some(())
    }

    fn binder(&mut self) -> Option<()> {
        if self.skip(b'G') {
            self.number()?;
        }
        Some(())
    }

    /// `E` までの型。
    fn types(&mut self) -> Option<()> {
        while !self.skip(b'E') {
            self.ty()?;
        }
        Some(())
    }

    fn ty(&mut self) -> Option<()> {
        self.nested(Self::ty_here)
    }

    fn ty_here(&mut self) -> Option<()> {
        if self.peek().is_some_and(|byte| b"CNMXYIB".contains(&byte)) {
            return self.path().map(drop);
        }
        match self.take()? {
            b'a'..=b'z' => Some(()),
            b'R' | b'Q' => {
                if self.skip(b'L') {
                    self.number()?;
                }
                self.ty()
            }
            b'P' | b'O' | b'S' => self.ty(),
            b'A' => {
                self.ty()?;
                self.constant()
            }
            b'T' => self.types(),
            b'F' => {
                self.binder()?;
                self.skip(b'U');
                if self.skip(b'K') && !self.skip(b'C') {
                    self.identifier()?;
                }
                self.types()?;
                self.ty()
            }
            b'D' => {
                self.binder()?;
                while !self.skip(b'E') {
                    self.path()?;
                    while self.skip(b'p') {
                        self.identifier()?;
                        self.ty()?;
                    }
                }
                self.skip(b'L').then_some(())?;
                self.number().map(drop)
            }
            _ => None,
        }
    }
}

/// 読む入れ子の深さの上限 (読みやすく直す道具 rustc-demangle と同じ)。
const DEPTH: usize = 500;

/// 飾りの名前 `symbol` の関数の書いてある所。関数でなければ無い。
#[must_use]
pub fn place(symbol: &str) -> Option<Place<'_>> {
    let text = symbol.strip_prefix("_R").filter(|text| text.is_ascii())?;
    let path = Reader { whole: text, rest: text, depth: 0 }.path()?;
    let (&(first, package), rest) = path.split_first()?;
    let function = rest.iter().rev().find(|(kind, name)| *kind == Kind::Value && !name.is_empty())?.1;
    let modules = rest.iter().take_while(|(kind, name)| *kind != Kind::Value || name.is_empty()).filter(|(kind, _)| *kind == Kind::Type).map(|(_, name)| *name).collect();
    (first == Kind::Package).then_some(Place { package, modules, function })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(symbol: &str) -> Option<(String, String, String)> {
        place(symbol).map(|place| (place.package.to_owned(), place.modules.join("::"), place.function.to_owned()))
    }

    #[test]
    fn a_symbol_names_the_place_of_its_function() {
        for (symbol, package, modules, function) in [
            ("_RNvNtCs1234_7mycrate3foo3bar", "mycrate", "foo", "bar"),
            // impl の中の関数と、その中の閉包。
            ("_RNvMs_NtCs1234_4sake4menuNtB4_4Menu4draw", "sake", "menu", "draw"),
            ("_RNCNvMs_NtCs1234_4sake4menuNtB6_4Menu4draw0B8_", "sake", "menu", "draw"),
            // 型を渡した形と、関数の中の関数。
            ("_RINvNtCs1234_4sake3api4callmRShE", "sake", "api", "call"),
            ("_RNvNvNtCs1234_4sake3api5outer5inner", "sake", "api", "inner"),
            ("_RNvXs0_NtCs1234_4sake3apiNtB5_1ANtNtCs9_4core3fmt5Debug3fmt", "sake", "api", "fmt"),
        ] {
            assert_eq!(read(symbol), Some((package.to_owned(), modules.to_owned(), function.to_owned())), "{symbol}");
        }
    }

    #[test]
    fn what_is_not_a_function_has_no_place() {
        for symbol in ["main", "_R", "_RC", "_RCs1_4sake", "_RNvB_3foo", "_RB_", "_RNvC99sake3foo", "_RNvCs1_4sake", "_ZN4core3fmt17h0123456789abcdefE"] {
            assert_eq!(read(symbol), None, "{symbol}");
        }
    }
}
