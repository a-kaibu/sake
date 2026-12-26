//! 書かれた関数の呼び出しと `return`。

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::Place;
use crate::kinds::{Kind, Type};
use crate::lower::attribute::Spot;
use crate::tree::{Expr, Home, Node};
use crate::usage::Word;
use crate::lower::code::{Cell, Step};
use crate::lower::flow::{Frame, Path};
use crate::lower::{Lower, Stuck};

/// 呼び出し中の関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Called {
    /// 関数の番号。
    function: usize,
    /// `return` した印の変数。
    flag: usize,
    /// 答えの変数。
    answer: usize,
    /// 呼び出した時の、`break` の行き先の数。
    depth: usize,
}

impl<'a> Lower<'a> {
    /// 関数 `number` を引数 `all` で呼び出す。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 関数 `number` を引数 `all` で呼び出す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, usize, Option<&Expr>, &[Expr], Place) -> Result<Vec<Cell>, Stuck>)]
    pub(super) fn call(&mut self, number: usize, this: Option<&Expr>, all: &[Expr], place: Place) -> Result<Vec<Cell>, Stuck> {
        let program = self.program;
        let declared = program.functions.get(number).ok_or(Stuck::Wrong)?;
        let number = if declared.body.is_some() { Some(number) } else { self.written_as(number) };
        let Some(number) = number else {
            let text = format!("function '{}' missing implementation", String::from_utf8_lossy(&declared.name));
            return Err(self.wrong(place, "X3510", text));
        };
        let own = program.functions.get(number).ok_or(Stuck::Wrong)?;
        if self.calls.iter().any(|call| call.function == number) || self.entry == number {
            let text = format!("'{}': recursive functions not allowed in {}", String::from_utf8_lossy(&own.name), self.target.name());
            return Err(self.wrong(own.closing, "X3500", text));
        }
        let mut given = Vec::new();
        for (&parameter, passed) in own.parameters.iter().zip(all) {
            let usage = self.variable(parameter)?.usage;
            let reads = usage.has(Word::In) || !usage.has(Word::Out);
            let exact = self.precise.variable(parameter);
            let cells = if reads { self.exactly(exact, &mut |own| own.eval(passed))? } else { self.unset(Some(parameter), &passed.kind) };
            let cells = if reads && passed.kind.as_array().is_none() { self.passed(cells) } else { cells };
            given.push((parameter, self.convert(cells, &passed.kind, &self.variable(parameter)?.kind.clone())));
        }
        if let (Some(this), Some(own)) = (this, own.this) {
            let cells = self.eval(this)?;
            given.push((own, cells));
        }
        for (parameter, cells) in given {
            self.place(parameter, cells)?;
        }
        let call = Called { function: number, flag: self.flag(), answer: self.flag(), depth: self.frames.len() };
        let outer = core::mem::replace(&mut self.build.exact, false);
        let answer = self.unset(None, &own.result);
        self.env.insert(call.answer, answer);
        self.flags.push((call.flag, call.depth));
        self.calls.push(call);
        let body: &'a [crate::tree::Statement] = own.body.as_deref().map(Vec::as_slice).absent(Absent::Omitted, &[]);
        self.attributed(&own.attributes, Spot::Other)?;
        self.list(body)?;
        if !matches!(own.result.kind, Kind::Void) && self.path == Path::Alive {
            let text = format!("'{}': Not all control paths return a value", String::from_utf8_lossy(&own.name));
            return Err(self.wrong(own.closing, "X3507", text));
        }
        self.calls.pop();
        self.flags.pop();
        self.env.remove(&call.flag);
        self.woken();
        self.build.exact = outer;
        let answer = self.env.remove(&call.answer).absent_default(Absent::NotFound);
        for (&parameter, passed) in own.parameters.iter().zip(all) {
            if self.variable(parameter)?.usage.touches(Word::Out) && self.variable(parameter)?.usage.has(Word::Out) {
                let kind = self.variable(parameter)?.kind.clone();
                let spot = self.home(parameter)?;
                let cells = self.load(&spot);
                let cells = if kind.as_array().is_some() { self.torn(cells, place) } else { cells };
                if kind.as_array().is_none() && Self::hollow(&cells) {
                    let given = self.variable(parameter)?;
                    let (at, written) = (given.place, String::from_utf8_lossy(&given.name).into_owned());
                    let text = format!("'{}': output parameter '{written}' not completely initialized", String::from_utf8_lossy(&own.name));
                    return Err(self.wrong(at, "X3508", text));
                }
                let cells = self.convert(cells, &kind, &passed.kind);
                self.assign(passed, &cells)?;
            }
        }
        if let (Some(this), Some(own)) = (this, own.this) {
            let spot = self.home(own)?;
            let cells = self.load(&spot);
            self.returned(this, &cells)?;
        }
        Ok(answer)
    }

    /// 構造体の関数が書き換えた `this` を、置き場のある式なら戻す。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 構造体の関数が書き換えた `this` を、置き場のある式なら戻す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr, &[Cell]) -> Result<(), Stuck>)]
    fn returned(&mut self, this: &Expr, cells: &[Cell]) -> Result<(), Stuck> {
        let mut root = this;
        while let Node::Member(own, _) | Node::Index(own, _) = &root.node {
            root = own;
        }
        let Node::Variable(number) = root.node else { return Ok(()) };
        let own = self.variable(number)?;
        if matches!(own.home, Home::Global(_)) && !own.usage.has(Word::Static) {
            return Ok(());
        }
        if own.usage.has(Word::Const) { Ok(()) } else { self.assign(this, cells) }
    }

    /// 宣言だけの関数 `number` の、中身のある方。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 宣言だけの関数 `number` の、中身のある方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, usize) -> Option<usize>)]
    fn written_as(&self, number: usize) -> Option<usize> {
        let own = self.program.functions.get(number)?;
        let wanted = self.kinds(own);
        for (at, other) in self.program.functions.iter().enumerate() {
            if other.body.is_some() && other.name == own.name && other.owner.is_none() == own.owner.is_none() && self.kinds(other) == wanted {
                return Some(at);
            }
        }
        None
    }

    /// 関数 `function` の仮引数の型。
    ///
    /// # 契約
    /// - 後: 仮引数の順の型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, &crate::tree::Function) -> Vec<Type>)]
    fn kinds(&self, function: &crate::tree::Function) -> Vec<Type> {
        let mut made = Vec::new();
        for &at in &function.parameters {
            if let Some(own) = self.program.variables.get(at) {
                made.push(own.kind.clone());
            }
        }
        made
    }

    /// `return`
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 答えの値を今の関数の答えに置き、後ろの文を飛ばす @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Option<&Expr>) -> Result<(), Stuck>)]
    pub(super) fn give(&mut self, value: Option<&Expr>) -> Result<(), Stuck> {
        let exact = self.precise.function(self.calls.last().map(|call| call.function).absent(Absent::Empty, self.entry));
        let cells = value.map(|value| self.exactly(exact, &mut |own| own.eval(value))).absent(Absent::Omitted, Ok(Vec::new()))?;
        let cells = self.passed(cells);
        let Some(&call) = self.calls.last() else {
            self.finish(&cells)?;
            self.build.steps.push(Step::Return);
            self.path = Path::Gone;
            return Ok(());
        };
        if value.is_some() {
            self.env.insert(call.answer, cells);
        }
        self.raise(call.flag);
        let real = self.frames.iter().skip(call.depth).any(|frame| matches!(frame, Frame::Round { .. } | Frame::Switch(_)));
        if real { self.escape() } else { Ok(()) }
    }
}
