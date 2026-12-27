//! 台帳の字句。一つの欄か種類が一行になるので、変更の差分が番号ごとに見える。
//!
//! ```text
//! save = `sake::State`;
//! `sake::State` = {
//!   1 u32,
//!   2? list text,
//!   3 retired,
//! };
//! ```

use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use alloc::format;
use alloc::string::String;
use core::fmt;

use super::{Field, Ledger, Number, Shape, State, Unreadable};

impl fmt::Display for Number {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Number::Unsigned(bits) => write!(out, "u{bits}"),
            Number::Signed(bits) => write!(out, "i{bits}"),
            Number::Float(bits) => write!(out, "f{bits}"),
            Number::Size => out.write_str("usize"),
            Number::Bool => out.write_str("bool"),
        }
    }
}

/// 集まりの一つ一つの前に `gap` を置いて囲む。
fn group(out: &mut fmt::Formatter<'_>, (open, close): (char, char), gap: &str, items: impl Iterator<Item = String>) -> fmt::Result {
    write!(out, "{open}")?;
    let mut empty = true;
    for item in items {
        write!(out, "{gap}{item},")?;
        empty = false;
    }
    if !empty {
        out.write_str(if gap.starts_with('\n') { "\n" } else { " " })?;
    }
    write!(out, "{close}")
}

impl Shape {
    /// 字句にする。一番外の集まりは `gap` で区切る。
    fn put(&self, out: &mut fmt::Formatter<'_>, gap: &str) -> fmt::Result {
        match self {
            Shape::Number(number) => write!(out, "{number}"),
            Shape::NonZero(number) => write!(out, "nonzero {number}"),
            Shape::Text => out.write_str("text"),
            Shape::Packed(number) => write!(out, "packed {number}"),
            Shape::List(item) => write!(out, "list {item}"),
            Shape::Array(count, items) => write!(out, "array {count} {items}"),
            Shape::Nested(inner) => write!(out, "nested {inner}"),
            Shape::Type(name) => write!(out, "`{name}`"),
            Shape::Fields(fields) => group(out, ('{', '}'), gap, fields.iter().map(|(number, field)| match field {
                Field::Always(shape) => format!("{number} {shape}"),
                Field::Optional(shape) => format!("{number}? {shape}"),
                Field::Retired => format!("{number} retired"),
            })),
            Shape::Kinds(kinds) => group(out, ('<', '>'), gap, kinds.iter().map(|(number, shape)| format!("{number} {shape}"))),
            Shape::Named(states) => group(out, ('[', ']'), gap, states.iter().map(|(name, state)| match state {
                State::Kept(shape) => format!("`{name}` {shape}"),
                State::Retired => format!("`{name}` retired"),
            })),
        }
    }
}

impl fmt::Display for Shape {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.put(out, " ")
    }
}

/// 一つの型の定め。欄ごとに行を改める。
struct Lines<'a>(&'a Shape);

impl fmt::Display for Lines<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.put(out, "\n  ")
    }
}

impl fmt::Display for Ledger {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, shape) in &self.roots {
            writeln!(out, "{name} = {shape};")?;
        }
        for (name, shape) in &self.types {
            writeln!(out, "`{name}` = {};", Lines(shape))?;
        }
        Ok(())
    }
}

/// 読んでいる途中の字句。
struct Tokens<'a> {
    rest: &'a str,
}

impl<'a> Tokens<'a> {
    /// `wanted` が続けば読んで真。
    fn eat(&mut self, wanted: &str) -> bool {
        self.rest = self.rest.trim_start();
        let Some(rest) = self.rest.strip_prefix(wanted) else { return false };
        self.rest = rest;
        true
    }

    /// ここで読めない理由。
    fn refused(&self, wanted: &str) -> Unreadable {
        Unreadable(format!("{wanted} が要る所: {}", self.rest.chars().take(60).collect::<String>()))
    }

    /// 続くはずの `wanted` を読む。
    fn expect(&mut self, wanted: &str) -> Result<(), Unreadable> {
        if self.eat(wanted) { Ok(()) } else { Err(self.refused(wanted)) }
    }

    /// 英数字と `.` と `_` の語。
    fn word(&mut self) -> &'a str {
        self.rest = self.rest.trim_start();
        let end = self.rest.find(|letter: char| !letter.is_ascii_alphanumeric() && !matches!(letter, '.' | '_')).absent(Absent::NotFound, self.rest.len());
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest;
        word
    }

    /// `` ` `` で囲んだ名前。囲みが無ければ `None`。
    fn name(&mut self) -> Result<Option<String>, Unreadable> {
        if !self.eat("`") {
            return Ok(None);
        }
        let (name, rest) = self.rest.split_once('`').ok_or_else(|| self.refused("`"))?;
        self.rest = rest;
        Ok(Some(name.to_owned()))
    }

    /// 番号。
    fn number<N: core::str::FromStr>(&mut self) -> Result<N, Unreadable> {
        let refused = self.refused("番号");
        self.word().parse().map_err(|_| refused)
    }

    /// `close` までの `item` の並び。同じ見出しは二つ置けない。
    fn group<K: Ord, V>(&mut self, close: &str, item: fn(&mut Self) -> Result<(K, V), Unreadable>) -> Result<BTreeMap<K, V>, Unreadable> {
        let mut found = BTreeMap::new();
        while !self.eat(close) {
            let refused = self.refused("別の番号か名前");
            let (key, value) = item(self)?;
            self.expect(",")?;
            if found.insert(key, value).is_some() {
                return Err(refused);
            }
        }
        Ok(found)
    }

    /// 数の書き方。
    fn width(&mut self) -> Result<Number, Unreadable> {
        let refused = self.refused("数の書き方");
        let word = self.word();
        let bits = |prefix: &str| word.strip_prefix(prefix).and_then(|bits| bits.parse().ok());
        match word {
            "usize" => Ok(Number::Size),
            "bool" => Ok(Number::Bool),
            _ => bits("u").map(Number::Unsigned).or_else(|| bits("i").map(Number::Signed)).or_else(|| bits("f").map(Number::Float)).ok_or(refused),
        }
    }

    /// 一つの形。
    fn shape(&mut self) -> Result<Shape, Unreadable> {
        if let Some(name) = self.name()? {
            return Ok(Shape::Type(name));
        }
        if self.eat("{") {
            return self.group("}", Tokens::field).map(Shape::Fields);
        }
        if self.eat("<") {
            return self.group(">", |tokens| Ok((tokens.number()?, tokens.shape()?))).map(Shape::Kinds);
        }
        if self.eat("[") {
            return self.group("]", Tokens::state).map(Shape::Named);
        }
        let before = self.rest;
        match self.word() {
            "text" => Ok(Shape::Text),
            "list" => self.shape().map(Shape::list),
            "nested" => Ok(Shape::Nested(Box::new(self.shape()?))),
            "array" => Ok(Shape::Array(self.number()?, Box::new(self.shape()?))),
            "packed" => self.width().map(Shape::Packed),
            "nonzero" => self.width().map(Shape::NonZero),
            _ => {
                self.rest = before;
                self.width().map(Shape::Number)
            }
        }
    }

    /// 一つの名前の状態。
    fn state(&mut self) -> Result<(String, State), Unreadable> {
        let name = self.name()?.ok_or_else(|| self.refused("`"))?;
        let state = if self.eat("retired") { State::Retired } else { State::Kept(self.shape()?) };
        Ok((name, state))
    }

    /// 一つの欄。
    fn field(&mut self) -> Result<(u64, Field), Unreadable> {
        let number = self.number()?;
        let field = if self.eat("retired") {
            Field::Retired
        } else if self.eat("?") {
            Field::Optional(self.shape()?)
        } else {
            Field::Always(self.shape()?)
        };
        Ok((number, field))
    }
}

impl core::str::FromStr for Ledger {
    type Err = Unreadable;

    /// 書いた台帳を読む。
    fn from_str(text: &str) -> Result<Ledger, Unreadable> {
        let mut tokens = Tokens { rest: text };
        let mut ledger = Ledger::default();
        while !tokens.rest.trim_start().is_empty() {
            let refused = tokens.refused("別の名前");
            let (place, name) = match tokens.name()? {
                Some(name) => (&mut ledger.types, name),
                None => (&mut ledger.roots, tokens.word().to_owned()),
            };
            tokens.expect("=")?;
            let shape = tokens.shape()?;
            tokens.expect(";")?;
            if name.is_empty() || place.insert(name, shape).is_some() {
                return Err(refused);
            }
        }
        Ok(ledger)
    }
}
