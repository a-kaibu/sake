//! 宣言の頭: 指定の語と型。

use std::rc::Rc;

use sake_shader::preprocess::{Kind as Lexeme, Place};
use crate::kinds::{Class, Kind, Label, Major, Norm, Number, Object, Scalar, Shape, Type};
use crate::reader::{Halt, span};
use crate::scope::Symbol;
use crate::usage::{Spot, Usage, Word};
use crate::{Compiler, words};
mod generic;

/// 型の並びの長さの限り。
const LONGEST: i64 = 65536;

/// 名前の後ろまで読んだ型。
#[derive(Clone, Debug)]
pub(super) struct Shaped {
    /// 型。
    pub(super) kind: Type,
    /// 長さに誤りが無い。
    pub(super) sound: bool,
    /// 名前の次の字句の位置。
    pub(super) open: Place,
}

/// 物の要素の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Element {
    /// 書かない。
    None,
    /// 書かなくてもよい。書かなければ float4。
    Optional,
    /// 書く。
    Required,
}

impl Compiler {
    /// `at` 個先の字句から型の名前が始まるか。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `at` 個先の字句から型の名前が始まるか @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<bool, Halt>)]
    pub(super) fn type_ahead(&mut self, at: usize) -> Result<bool, Halt> {
        let token = self.read.glance(at)?;
        if token.kind != Lexeme::Word {
            return Ok(false);
        }
        let name = self.read.text(&token).to_vec();
        Ok(self.type_word(&name))
    }

    /// 語 `name` が型の名前の頭になるか。
    ///
    /// # 契約
    /// - 後: 語 `name` が型の名前の頭になるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &[u8]) -> bool)]
    pub(super) fn type_word(&self, name: &[u8]) -> bool {
        matches!(name, b"void" | b"string" | b"vector" | b"matrix" | b"struct" | b"class" | b"interface" | b"unsigned" | b"snorm" | b"unorm")
            || matches!(name, b"row_major" | b"column_major" | b"const")
            || words::object(name).is_some()
            || match self.lookup(name) {
                Some(Symbol::Type(_)) => true,
                Some(Symbol::Variable(_) | Symbol::Function(_) | Symbol::Member | Symbol::Other) => false,
                None => words::number(name).is_some() || words::builtin(name).is_some(),
            }
    }

    /// 式の頭にある型の後ろが `(` か。型の引数 `< >` は飛ばす。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 式の頭にある型の後ろが `(` か。型の引数 `< >` は飛ばす @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<bool, Halt>)]
    pub(super) fn maker_ahead(&mut self, from: usize) -> Result<bool, Halt> {
        let mut at = from.saturating_add(1);
        let next = self.read.glance(at)?;
        if self.read.text(&next) == b"<" {
            loop {
                let token = self.read.glance(at)?;
                at = at.saturating_add(1);
                if token.kind == Lexeme::End || self.read.text(&token) == b">" {
                    break;
                }
            }
        }
        let after = self.read.glance(at)?;
        Ok(after.kind == Lexeme::Mark && self.read.text(&after) == b"(")
    }

    /// 場所 `spot` の宣言の頭を読む。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 場所 `spot` の宣言の頭を読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Spot) -> Result<(Usage, Type), Halt>)]
    pub(super) fn specifier(&mut self, spot: Spot) -> Result<(Usage, Type), Halt> {
        let start = self.read.glance(0)?.place;
        let mut usage = Usage::default();
        loop {
            let token = self.read.glance(0)?;
            let Some(word) = Word::of(self.read.text(&token)).filter(|word| word.allowed(spot)) else { break };
            self.read.read_on()?;
            if usage.touches(word) && (word == Word::Both || usage.has(word)) {
                self.wrong(span(start, token.place), "X3048", &[b"duplicate usages specified"]);
            }
            usage = usage.with(word);
            self.exclusive(usage, span(start, token.place));
        }
        let (mut kind, _) = self.type_name()?;
        let place = span(start, self.read.last);
        if usage.touches(Word::Row) || usage.touches(Word::Column) {
            let major = if usage.touches(Word::Row) { Major::Row } else { Major::Column };
            match kind.as_number() {
                Some(number) if matches!(number.shape, Shape::Matrix(..)) => kind.kind = Kind::Number(Number { major, ..number }),
                Some(_) | None => self.wrong(place, "X3077", &[b"non-matrix types cannot be declared 'row_major' or 'column_major'"]),
            }
        }
        if usage.touches(Word::Const) {
            kind.constant = true;
        }
        Ok((usage, kind))
    }

    /// 一緒に書けない語を確かめる。
    ///
    /// # 契約
    /// - 後: 一緒に書けない語を確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Usage, Place) -> ())]
    fn exclusive(&mut self, usage: Usage, place: Place) {
        if usage.touches(Word::Row) && usage.touches(Word::Column) {
            self.wrong(place, "X3048", &[b"matrix types cannot be both column_major and row_major"]);
        }
        if usage.touches(Word::Flat) && [Word::Linear, Word::Screen, Word::Centroid].into_iter().any(|word| usage.touches(word)) {
            self.wrong(place, "X3048", &[b"constinterp usage cannot be used with linear, noperspective, or centroid usage"]);
        }
    }

    /// 型の名前を読む。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 型の名前を読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<(Type, Place), Halt>)]
    pub(super) fn type_name(&mut self) -> Result<(Type, Place), Halt> {
        let token = self.read.glance(0)?;
        if token.kind != Lexeme::Word {
            return Err(self.unexpected());
        }
        let name = self.read.text(&token).to_vec();
        let kind = match name.as_slice() {
            b"unsigned" | b"snorm" | b"unorm" => self.signed(&name)?,
            b"struct" | b"class" | b"interface" => self.structure()?,
            b"void" => {
                self.read.read_on()?;
                Kind::Void.into()
            }
            b"string" => {
                self.read.read_on()?;
                Kind::Text.into()
            }
            b"vector" => self.vector()?,
            b"matrix" => self.matrix()?,
            _ => self.named(&name)?,
        };
        Ok((kind, span(token.place, self.read.last)))
    }

    /// 名前で書かれた型。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 名前で書かれた型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<Type, Halt>)]
    fn named(&mut self, name: &[u8]) -> Result<Type, Halt> {
        if let Some(class) = words::object(name) {
            return self.object(class);
        }
        if words::reserved(name) {
            return Err(self.unexpected());
        }
        let token = self.read.glance(0)?;
        match self.lookup(name) {
            Some(Symbol::Type(kind)) => {
                let kind = kind.clone();
                self.read.read_on()?;
                Ok(kind)
            }
            Some(Symbol::Variable(_) | Symbol::Function(_) | Symbol::Member | Symbol::Other) => {
                self.unrecognized(&token);
                Err(Halt::End)
            }
            None => {
                let Some(kind) = words::number(name).or_else(|| words::builtin(name)) else {
                    self.unrecognized(&token);
                    return Err(Halt::End);
                };
                self.read.read_on()?;
                Ok(kind)
            }
        }
    }

    /// 数の頭の `unsigned` `snorm` `unorm`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 数の頭の `unsigned` `snorm` `unorm` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<Type, Halt>)]
    fn signed(&mut self, word: &[u8]) -> Result<Type, Halt> {
        let start = self.read.read_on()?.place;
        let token = self.read.glance(0)?;
        let text = self.read.text(&token).to_vec();
        if token.kind != Lexeme::Word || matches!(text.as_slice(), b"unsigned" | b"snorm" | b"unorm")
            || !self.type_word(&text)
            || words::object(&text).is_some()
            || matches!(text.as_slice(), b"string" | b"void" | b"struct" | b"class" | b"interface")
        {
            return Err(self.unexpected());
        }
        let (kind, _) = self.type_name()?;
        let number = kind.as_number();
        let changed = match (word, number) {
            (b"unsigned", Some(number)) if number.scalar == Scalar::Int => Some(Number { scalar: Scalar::Uint, ..number }),
            (b"snorm", Some(number)) if number.scalar.floating() => Some(Number { norm: Norm::Signed, ..number }),
            (b"unorm", Some(number)) if number.scalar.floating() => Some(Number { norm: Norm::Unsigned, ..number }),
            (_, _) => None,
        };
        let Some(changed) = changed else {
            self.wrong(span(start, self.read.last), "X3085", &[word, b" can not be used with type"]);
            return Ok(kind);
        };
        Ok(Kind::Number(changed).into())
    }
}
