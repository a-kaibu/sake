//! 前の形で書いた保存を、後の形で読めるか。
//!
//! 型の名前は比べない。型を別の crate へ移しても、名前を変えても、番号と並べ方が同じなら前の保存を読める。

use sake_ordered::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::{Field, Ledger, Number, Shape, State};

/// 比べている途中。
struct Walk<'a> {
    new: &'a Ledger,
    old: &'a Ledger,
    /// もう比べたか、比べている途中の型の組。
    seen: BTreeSet<(&'a str, &'a str)>,
    /// 読めない所と、その理由。
    broken: Vec<String>,
}

/// 数 `old` のどの値も、数 `new` に在って同じ書き方か。
const fn holds(new: Number, old: Number) -> bool {
    match (new, old) {
        // 128 ビットの数だけは、いつも 16 バイトで書く。
        (Number::Unsigned(new), Number::Unsigned(old)) | (Number::Signed(new), Number::Signed(old)) => new == old || (new > old && new <= 64),
        (Number::Float(new), Number::Float(old)) => new == old,
        (Number::Size, Number::Unsigned(old)) => old <= 32,
        (Number::Unsigned(new), Number::Size) => new == 64,
        (Number::Size, Number::Size) | (Number::Bool, Number::Bool) => true,
        _ => false,
    }
}

impl<'a> Walk<'a> {
    /// `at` を読めない理由 `why` を足す。
    fn refuse(&mut self, at: &str, why: &str) {
        self.broken.push(format!("{at}: {why}"));
    }

    /// `at` の、前の形 `old` を後の形 `new` で読む。
    fn walk(&mut self, at: &str, new: &'a Shape, old: &'a Shape) {
        match (new, old) {
            (Shape::Type(now), Shape::Type(before)) if !self.seen.insert((now, before)) => {}
            (Shape::Type(name), _) => match self.new.types.get(name) {
                Some(new) => self.walk(if matches!(old, Shape::Type(_)) { name } else { at }, new, old),
                None => self.refuse(at, &format!("形の無い型 {name}")),
            },
            (_, Shape::Type(name)) => match self.old.types.get(name) {
                Some(old) => self.walk(at, new, old),
                None => self.refuse(at, &format!("形の無い型 {name}")),
            },
            (Shape::Number(now), Shape::Number(before) | Shape::NonZero(before)) | (Shape::NonZero(now), Shape::NonZero(before)) if holds(*now, *before) => {}
            (Shape::Text, Shape::Text) => {}
            (Shape::Packed(now), Shape::Packed(before)) if now == before => {}
            (Shape::List(new), Shape::List(old)) | (Shape::Nested(new), Shape::Nested(old)) => self.walk(at, new, old),
            (Shape::Array(now, new), Shape::Array(before, old)) if now == before => self.walk(at, new, old),
            (Shape::List(_) | Shape::Packed(_), Shape::Array(_, old)) => self.walk(at, new, old),
            (Shape::Fields(new), Shape::Fields(old)) => self.fields(at, new, old),
            (Shape::Kinds(new), Shape::Kinds(old)) => {
                for (tag, before) in old {
                    match new.get(tag) {
                        Some(now) => self.walk(&format!("{at} の種類 {tag}"), now, before),
                        None => self.refuse(at, &format!("種類 {tag} が無い")),
                    }
                }
            }
            (Shape::Named(new), Shape::Named(old)) => {
                for (name, before) in old {
                    match (new.get(name), before) {
                        (Some(State::Retired), _) => {}
                        (Some(State::Kept(now)), State::Kept(before)) => self.walk(&format!("{at} の {name}"), now, before),
                        (Some(State::Kept(_)), State::Retired) => self.refuse(at, &format!("やめた状態の名前 {name} を使っている")),
                        (None, _) => self.refuse(at, &format!("{name} の状態が無い")),
                    }
                }
            }
            _ => self.refuse(at, &format!("前の形は {old}、後の形は {new}")),
        }
    }

    /// 欄の集まり。
    fn fields(&mut self, at: &str, new: &'a BTreeMap<u64, Field>, old: &'a BTreeMap<u64, Field>) {
        for (number, before) in old {
            match (new.get(number), before) {
                (None, _) => self.refuse(at, &format!("欄 {number} が無い")),
                (Some(Field::Retired), _) => {}
                (Some(_), Field::Retired) => self.refuse(at, &format!("やめた欄の番号 {number} を使っている")),
                (Some(Field::Always(_)), Field::Optional(_)) => self.refuse(at, &format!("欄 {number} に absent が無い")),
                (Some(Field::Always(now) | Field::Optional(now)), Field::Always(before) | Field::Optional(before)) => self.walk(&format!("{at} の欄 {number}"), now, before),
            }
        }
        for (number, field) in new {
            if !old.contains_key(number) && matches!(field, Field::Always(_)) {
                self.refuse(at, &format!("足した欄 {number} に absent が無い"));
            }
        }
    }
}

impl Ledger {
    /// 台帳 `old` の形で書いた保存のうち、この台帳の形では読めない所。無ければ、どの保存も読める。
    ///
    /// 読めれば、`old` が読めるもっと前の台帳の保存も読める (やめた番号と absent を引き継ぐことも確かめる)。
    #[must_use]
    pub fn cannot_read(&self, old: &Ledger) -> Vec<String> {
        let mut walk = Walk { new: self, old, seen: BTreeSet::new(), broken: Vec::new() };
        for (name, before) in &old.roots {
            match self.roots.get(name) {
                Some(now) => walk.walk(name, now, before),
                None => walk.refuse(name, "入口が無い"),
            }
        }
        walk.broken
    }
}
