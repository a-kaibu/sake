//! 式を読む。

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::{Kind as Lexeme, Token};
use crate::kinds::{Kind, Scalar, Shape, Type};
use crate::reader::{Halt, span};
use crate::scope::Symbol;
use crate::tree::{Binary, Expr, Node, Unary, Value};
use crate::{Compiler, Maybe, words};
mod primary;

/// 演算と、その強さ。
const OPERATORS: [(&[u8], Binary, u8); 18] = [
    (b"||", Binary::Either, 1),
    (b"&&", Binary::Both, 2),
    (b"|", Binary::Or, 3),
    (b"^", Binary::Exclusive, 4),
    (b"&", Binary::And, 5),
    (b"==", Binary::Same, 6),
    (b"!=", Binary::Differ, 6),
    (b"<", Binary::Less, 7),
    (b">", Binary::More, 7),
    (b"<=", Binary::AtMost, 7),
    (b">=", Binary::AtLeast, 7),
    (b"<<", Binary::Left, 8),
    (b">>", Binary::Right, 8),
    (b"+", Binary::Add, SUM),
    (b"-", Binary::Subtract, SUM),
    (b"*", Binary::Multiply, 10),
    (b"/", Binary::Divide, 10),
    (b"%", Binary::Modulo, 10),
];

/// 和の強さ。`<` `>` で囲む型の引数は、これより弱い演算を含まない。
pub(super) const SUM: u8 = 9;

/// 演算して代入する記号。
const MODIFIERS: [(&[u8], Binary); 10] = [
    (b"+=", Binary::Add),
    (b"-=", Binary::Subtract),
    (b"*=", Binary::Multiply),
    (b"/=", Binary::Divide),
    (b"%=", Binary::Modulo),
    (b"&=", Binary::And),
    (b"|=", Binary::Or),
    (b"^=", Binary::Exclusive),
    (b"<<=", Binary::Left),
    (b">>=", Binary::Right),
];

/// 文の頭の名前の後ろに来てよい記号。
const FOLLOWING: [&[u8]; 38] = [
    b";", b",", b".", b"?", b")", b"[", b"(", b"+", b"-", b"*", b"/", b"%", b"^", b"&", b"|", b"&&", b"||", b"<", b">", b"<=", b">=",
    b"==", b"!=", b"<<", b">>", b"=", b"+=", b"-=", b"*=", b"/=", b"%=", b"&=", b"|=", b"^=", b"<<=", b">>=", b"++", b"--",
];

/// 式の始まる場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Start {
    /// 文の頭か `(` の後ろ。型の名前も来うる。
    Loose,
    /// 式だけが来る。
    Tight,
}

impl Compiler {
    /// 読点でつながる式。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 読点でつながる式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Start) -> Result<Maybe, Halt>)]
    pub(super) fn expression(&mut self, start: Start) -> Result<Maybe, Halt> {
        let mut left = self.assignment(start)?;
        while self.read.eat(b",")? {
            let right = self.assignment(Start::Tight)?;
            left = self.comma(left, right);
        }
        Ok(left)
    }

    /// 代入の式。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 代入の式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Start) -> Result<Maybe, Halt>)]
    pub(super) fn assignment(&mut self, start: Start) -> Result<Maybe, Halt> {
        let left = self.conditional(start)?;
        if self.read.eat(b"=")? {
            let right = self.assignment(Start::Tight)?;
            return Ok(self.assign(left, right));
        }
        for (mark, operator) in MODIFIERS {
            if self.read.eat(mark)? {
                let right = self.assignment(Start::Tight)?;
                return Ok(self.modify(operator, left, right));
            }
        }
        Ok(left)
    }

    /// `? :` の式。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 条件と二つの値の型を合わせた式。`?` が続かなければ中の式のまま @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Start) -> Result<Maybe, Halt>)]
    pub(super) fn conditional(&mut self, start: Start) -> Result<Maybe, Halt> {
        let choice = self.binary(start, 1)?;
        if !self.read.eat(b"?")? {
            return Ok(choice);
        }
        let left = self.expression(Start::Tight)?;
        self.expect(b":")?;
        let right = self.assignment(Start::Tight)?;
        Ok(self.choose(choice, left, right))
    }

    /// 強さ `floor` 以上の演算でつながる式。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 強さ `floor` 以上の演算でつながる式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Start, u8) -> Result<Maybe, Halt>)]
    pub(super) fn binary(&mut self, start: Start, floor: u8) -> Result<Maybe, Halt> {
        let mut left = self.unary(start)?;
        loop {
            let mut found = None;
            for (mark, operator, strength) in OPERATORS {
                if strength >= floor && self.read.at(mark)? {
                    found = Some((operator, strength));
                }
            }
            let Some((operator, strength)) = found else { return Ok(left) };
            self.read.read_on()?;
            let right = self.binary(Start::Tight, strength.saturating_add(1))?;
            left = self.operate(operator, left, right);
        }
    }

    /// 頭に演算の付く式。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 頭に演算の付く式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Start) -> Result<Maybe, Halt>)]
    pub(super) fn unary(&mut self, start: Start) -> Result<Maybe, Halt> {
        let token = self.read.glance(0)?;
        for (mark, operator) in [(&b"+"[..], Unary::Plus), (b"-", Unary::Minus), (b"!", Unary::Not), (b"~", Unary::Invert)] {
            if self.read.eat(mark)? {
                let inner = self.unary(Start::Tight)?;
                let place = span(token.place, self.read.last);
                return Ok(self.single(operator, inner, place));
            }
        }
        for (mark, grow) in [(&b"++"[..], true), (b"--", false)] {
            if self.read.eat(mark)? {
                let inner = self.unary(Start::Tight)?;
                let place = span(token.place, self.read.last);
                return Ok(self.step(grow, false, inner, place));
            }
        }
        if self.read.at(b"(")? && self.type_ahead(1)?
            && let Some(cast) = self.cast()? {
                return Ok(cast);
            }
        let first = self.primary(start)?;
        self.postfix(first)
    }

    /// `(` 型 `)` 式。型の後ろが `(` なら、値を作る式なので `None`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `(` 型 `)` 式。型の後ろが `(` なら、値を作る式なので `None` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<Maybe>, Halt>)]
    fn cast(&mut self) -> Result<Option<Maybe>, Halt> {
        if self.maker_ahead(1)? {
            return Ok(None);
        }
        let open = self.read.read_on()?;
        let wanted = self.guarded(|own| {
            let (_, kind) = own.specifier(super::usage::Spot::Bare)?;
            own.dimensions(kind)
        })?;
        let inner = self.unary(Start::Tight)?;
        let place = span(open.place, self.read.last);
        let (Some(wanted), Some(inner)) = (wanted, inner) else { return Ok(Some(None)) };
        Ok(Some(self.convert_to(inner, &wanted.kind, place)))
    }

    /// `(` の後ろを `body` で読み、`)` で閉じる。誤りがあれば `)` まで飛ばす。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `(` の後ろを `body` で読み、`)` で閉じる。誤りがあれば `)` まで飛ばす @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, _) -> Result<Option<T>, Halt>)]
    pub(super) fn guarded<T>(&mut self, body: impl FnOnce(&mut Self) -> Result<T, Halt>) -> Result<Option<T>, Halt> {
        let result = body(self).and_then(|value| self.expect(b")").map(|_| value));
        match result {
            Ok(value) => Ok(Some(value)),
            Err(Halt::Syntax) => {
                self.read.skip(b")")?;
                Ok(None)
            }
            Err(halt) => Err(halt),
        }
    }

    /// 引数の並び。`(` を取った後から読む。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 引数の並び。`(` を取った後から読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<Vec<Maybe>>, Halt>)]
    pub(super) fn arguments(&mut self) -> Result<Option<Vec<Maybe>>, Halt> {
        self.guarded(|own| {
            let mut all = Vec::new();
            if own.read.at(b")")? {
                return Ok(all);
            }
            loop {
                all.push(own.assignment(Start::Tight)?);
                if !own.read.eat(b",")? {
                    return Ok(all);
                }
            }
        })
    }

    /// 後ろに付くもの: `.名前` `[ ]` `++` `--`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 後ろに付くもの: `.名前` `[ ]` `++` `--` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Maybe) -> Result<Maybe, Halt>)]
    fn postfix(&mut self, first: Maybe) -> Result<Maybe, Halt> {
        let mut own = first;
        let from = own.as_ref().map(|expr| expr.place).absent(Absent::Omitted, self.read.last);
        loop {
            if self.read.eat(b".")? {
                let token = self.declarator()?;
                let name = self.read.text(&token).to_vec();
                if self.read.eat(b"(")? {
                    let arguments = self.arguments()?.absent_default(Absent::Omitted);
                    own = self.unseen(|this| this.method(own, &name, arguments, span(from, this.read.last)));
                } else {
                    own = self.subscript(own, &name, span(from, token.place));
                }
            } else if self.read.eat(b"[")? {
                let index = self.expression(Start::Tight)?;
                self.expect(b"]")?;
                own = self.unseen(|this| this.index(own, index, span(from, this.read.last)));
            } else if self.read.at(b"++")? || self.read.at(b"--")? {
                let grow = self.read.at(b"++")?;
                self.read.read_on()?;
                own = self.step(grow, true, own, span(from, self.read.last));
            } else if self.read.at(b"`")? {
                self.read.read_on()?;
                return Err(self.unexpected());
            } else {
                return Ok(own);
            }
        }
    }
}
