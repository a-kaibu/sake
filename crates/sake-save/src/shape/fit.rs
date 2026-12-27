//! バイト列が、台帳の形のとおりに並んでいるか。
//!
//! `Save` を手で書いた型の形が、書き方と食い違っていれば、実際の保存がここで合わない。

use sake_ordered::BTreeMap;
use alloc::format;
use alloc::string::String;

use super::{Field, Ledger, Number, Shape, State};
use crate::{chunk, number, opened};

/// 合わない所。
type Fit = Result<(), String>;

impl Ledger {
    /// 保存 `bytes` ([`crate::write`]) が、入口 `root` の形をしているか。
    ///
    /// # Errors
    ///
    /// 合わなければ、その所と理由。
    pub fn fits(&self, root: &str, bytes: &[u8]) -> Result<(), String> {
        let shape = self.roots.get(root).ok_or_else(|| format!("入口 {root} が無い"))?;
        self.whole(root, shape, bytes)
    }

    /// 先頭の印と版のある保存。
    fn whole(&self, at: &str, shape: &Shape, bytes: &[u8]) -> Fit {
        let body = opened(bytes).map_err(|error| format!("{at}: {error:?}"))?;
        self.fit(at, shape, body)
    }

    /// `at` の中身 `bytes` が `shape` の形をしているか。
    fn fit(&self, at: &str, shape: &Shape, bytes: &[u8]) -> Fit {
        match shape {
            Shape::Type(name) => self.fit(name, self.types.get(name).ok_or_else(|| format!("{at}: 台帳に無い型 {name}"))?, bytes),
            Shape::Number(Number::Unsigned(128)) => sound(at, bytes.len() == 16),
            Shape::Number(_) | Shape::NonZero(_) => sound(at, number(bytes).is_ok_and(|(_, rest)| rest.is_empty())),
            Shape::Text => sound(at, core::str::from_utf8(bytes).is_ok()),
            Shape::Packed(number) => packed(at, *number, bytes).map(|_| ()),
            Shape::Nested(inner) => self.whole(at, inner, bytes),
            Shape::List(item) => self.list(at, item, bytes).map(|_| ()),
            Shape::Array(count, items) => {
                let found = if let Shape::Packed(number) = &**items {
                    packed(at, *number, bytes)
                } else if let Shape::List(item) = &**items {
                    self.list(at, item, bytes)
                } else {
                    Err(format!("{at}: 並びでない配列"))
                }?;
                sound(at, found == *count)
            }
            Shape::Fields(fields) => self.fields(at, fields, bytes),
            Shape::Kinds(kinds) => {
                let (tag, part, rest) = numbered(at, bytes)?;
                sound(at, rest.is_empty())?;
                self.fit(&format!("{at} の種類 {tag}"), kinds.get(&tag).ok_or_else(|| format!("{at}: 台帳に無い種類 {tag}"))?, part)
            }
            Shape::Named(states) => self.named(at, states, bytes),
        }
    }

    /// `item` の並び。答えはその数。
    fn list(&self, at: &str, item: &Shape, mut bytes: &[u8]) -> Result<usize, String> {
        let mut count = 0usize;
        while !bytes.is_empty() {
            let (part, rest) = piece(at, bytes)?;
            self.fit(at, item, part)?;
            bytes = rest;
            count = count.saturating_add(1);
        }
        Ok(count)
    }

    /// 番号のついた欄の並び。
    fn fields(&self, at: &str, fields: &BTreeMap<u64, Field>, mut bytes: &[u8]) -> Fit {
        while !bytes.is_empty() {
            let (field, part, rest) = numbered(at, bytes)?;
            match fields.get(&field) {
                Some(Field::Always(shape) | Field::Optional(shape)) => self.fit(&format!("{at} の欄 {field}"), shape, part)?,
                Some(Field::Retired) => {}
                None => return Err(format!("{at}: 台帳に無い欄 {field}")),
            }
            bytes = rest;
        }
        Ok(())
    }

    /// 名前のついた状態の並び。
    fn named(&self, at: &str, states: &BTreeMap<String, State>, mut bytes: &[u8]) -> Fit {
        while !bytes.is_empty() {
            let (name, rest) = piece(at, bytes)?;
            let (part, rest) = piece(at, rest)?;
            let name = core::str::from_utf8(name).map_err(|_| format!("{at}: 名前が文字列でない"))?;
            match states.get(name) {
                Some(State::Kept(shape)) => self.fit(&format!("{at} の {name}"), shape, part)?,
                Some(State::Retired) => {}
                None => return Err(format!("{at}: 台帳に無い状態 {name}")),
            }
            bytes = rest;
        }
        Ok(())
    }
}

/// `at` の並べ方が形のとおりか。
fn sound(at: &str, sound: bool) -> Fit {
    if sound { Ok(()) } else { Err(format!("{at}: 台帳の形でない")) }
}

/// 長さのついた一切れと、その残り。
fn piece<'a>(at: &str, bytes: &'a [u8]) -> Result<(&'a [u8], &'a [u8]), String> {
    chunk(bytes).map_err(|error| format!("{at}: {error:?}"))
}

/// 番号と、その一切れと、残り。
fn numbered<'a>(at: &str, bytes: &'a [u8]) -> Result<(u64, &'a [u8], &'a [u8]), String> {
    let (tag, rest) = number(bytes).map_err(|error| format!("{at}: {error:?}"))?;
    let (part, rest) = piece(at, rest)?;
    Ok((tag, part, rest))
}

/// 詰めて書いた整数の数。
fn packed(at: &str, number: Number, bytes: &[u8]) -> Result<usize, String> {
    let (Number::Unsigned(bits) | Number::Signed(bits)) = number else { return Err(format!("{at}: 詰めて書けない数 {number}")) };
    let size = sake_num::host_len(bits / 8);
    bytes.len().checked_div(size).filter(|_| bytes.len().is_multiple_of(size)).ok_or_else(|| format!("{at}: 台帳の形でない"))
}
