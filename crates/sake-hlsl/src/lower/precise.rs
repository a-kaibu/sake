//! `precise` の付いた値に流れ込む変数と関数を探す。

use std::collections::BTreeSet;

use sake_shader::preprocess::Place;
use crate::kinds::Type;
use crate::tree::{Action, Expr, Initial, Node, Program, Statement};
use crate::usage::Word;

/// 書かれたとおりに計算する所。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Precise {
    /// 変数の番号。
    variables: BTreeSet<usize>,
    /// 答えをそう計算する関数の番号。
    functions: BTreeSet<usize>,
    /// 代入するかどうかを決める条件の位置。
    tests: BTreeSet<Place>,
}

/// 型の中に `precise` の要素があるか。
///
/// # 契約
/// - 後: 型の中に `precise` の要素があるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Type) -> bool)]
fn holds(kind: &Type) -> bool {
    kind.innermost().as_struct().is_some_and(|own| own.members().iter().any(|member| member.usage.has(Word::Precise) || holds(&member.kind)))
}

/// 式のすぐ下の式。
///
/// # 契約
/// - 後: 式のすぐ下の式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Expr) -> Vec<&Expr>)]
fn inner(expr: &Expr) -> Vec<&Expr> {
    match &expr.node {
        Node::Literal(_) | Node::Loose(_) | Node::Text | Node::Null | Node::Variable(_) => Vec::new(),
        Node::Member(own, _) | Node::Mips(own) | Node::Pick(own, _) | Node::Unary(_, own) | Node::Convert(own) => vec![own],
        Node::Step { target, .. } => vec![target],
        Node::Index(own, other) | Node::Level(own, other) | Node::Binary(_, own, other) | Node::Assign(own, other) | Node::Modify(_, own, other, _) | Node::Comma(own, other) => {
            vec![own, other]
        }
        Node::Choose(test, own, other) => vec![test, own, other],
        Node::Build(all) | Node::Call(_, all) | Node::Intrinsic(_, all) => all.iter().collect(),
        Node::Send(own, _, all) | Node::Method(own, _, all) => core::iter::once(&**own).chain(all).collect(),
    }
}

/// 初めの値の式。
///
/// # 契約
/// - 後: 初めの値の式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Option<&Initial>) -> Vec<&Expr>)]
fn starts(own: Option<&Initial>) -> Vec<&Expr> {
    match own {
        Some(Initial::One(expr)) => vec![expr],
        Some(Initial::List(all)) => all.iter().collect(),
        Some(Initial::States) | None => Vec::new(),
    }
}

impl Precise {
    /// プログラムの全部の文をたどって集める。
    ///
    /// # 契約
    /// - 後: プログラムの全部の文をたどって集める @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Program) -> Self)]
    pub(super) fn of(program: &Program) -> Self {
        let mut own = Self::default();
        for (at, variable) in (0..).zip(&program.variables) {
            if variable.usage.has(Word::Precise) {
                own.variables.insert(at);
            }
        }
        for (at, function) in (0..).zip(&program.functions) {
            if function.precise {
                own.functions.insert(at);
            }
        }
        if own == Self::default() && !program.variables.iter().any(|own| holds(&own.kind)) {
            return own;
        }
        loop {
            let before = own.clone();
            for (number, function) in program.functions.iter().enumerate() {
                for statement in function.body.iter().flat_map(|body| body.iter()) {
                    own.statement(program, number, statement, &mut Vec::new());
                }
            }
            if own == before {
                return own;
            }
        }
    }

    /// 書き先 `target` の値を、書かれたとおりに計算するか。
    ///
    /// # 契約
    /// - 後: 書き先 `target` の値を、書かれたとおりに計算するなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, &Expr) -> bool)]
    pub(super) fn target(&self, target: &Expr) -> bool {
        holds(&target.kind) || self.path(target)
    }

    /// 書き先の変数か、途中の要素に `precise` が付くか。
    ///
    /// # 契約
    /// - 後: 書き先の変数か、途中の要素に `precise` が付くなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, &Expr) -> bool)]
    fn path(&self, target: &Expr) -> bool {
        match &target.node {
            Node::Variable(number) => self.variable(*number),
            Node::Member(own, at) => own.kind.as_struct().and_then(|own| own.members().get(*at)).is_some_and(|own| own.usage.has(Word::Precise)) || self.path(own),
            Node::Index(own, _) | Node::Pick(own, _) | Node::Convert(own) => self.path(own),
            Node::Literal(_) | Node::Loose(_) | Node::Text | Node::Null | Node::Mips(_) | Node::Level(..) | Node::Unary(..) | Node::Step { .. } | Node::Binary(..) | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Build(_) | Node::Call(..) | Node::Send(..) | Node::Intrinsic(..) | Node::Method(..) => false,
        }
    }

    /// 変数 `number` の値を、書かれたとおりに計算するか。
    ///
    /// # 契約
    /// - 後: 変数 `number` の値を、書かれたとおりに計算するなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, usize) -> bool)]
    pub(super) fn variable(&self, number: usize) -> bool {
        self.variables.contains(&number)
    }

    /// 関数 `number` の答えを、書かれたとおりに計算するか。
    ///
    /// # 契約
    /// - 後: 関数 `number` の答えを、書かれたとおりに計算するなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, usize) -> bool)]
    pub(super) fn function(&self, number: usize) -> bool {
        self.functions.contains(&number)
    }

    /// 位置 `place` の条件を、書かれたとおりに計算するか。
    ///
    /// # 契約
    /// - 後: 位置 `place` の条件を、書かれたとおりに計算するなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Place) -> bool)]
    pub(super) fn test(&self, place: Place) -> bool {
        self.tests.contains(&place)
    }

    /// 式 `expr` に出てくる変数と関数を足す。
    ///
    /// # 契約
    /// - 後: 式 `expr` に出てくる変数と関数を足す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr) -> ())]
    fn feed(&mut self, expr: &Expr) {
        match &expr.node {
            Node::Variable(number) => {
                self.variables.insert(*number);
            }
            Node::Call(number, _) => {
                self.functions.insert(*number);
            }
            Node::Send(own, number, _) => {
                self.functions.insert(*number);
                self.feed(own);
            }
            Node::Literal(_) | Node::Loose(_) | Node::Text | Node::Null | Node::Member(..) | Node::Index(..) | Node::Mips(_) | Node::Level(..) | Node::Pick(..) | Node::Unary(..) | Node::Step { .. } | Node::Binary(..) | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Convert(_) | Node::Build(_) | Node::Intrinsic(..) | Node::Method(..) => inner(expr).into_iter().for_each(|own| self.feed(own)),
        }
    }

    /// 書かれたとおりに計算する値が、`all` の式と条件 `guards` から決まる。
    ///
    /// # 契約
    /// - 後: 書かれたとおりに計算する値が、`all` の式と条件 `guards` から決まる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[&Expr], &[&Expr]) -> ())]
    fn flow(&mut self, all: &[&Expr], guards: &[&Expr]) {
        for own in all {
            self.feed(own);
        }
        for guard in guards {
            self.tests.insert(guard.place);
            self.feed(guard);
        }
    }

    /// 式の中の代入と呼び出し。
    ///
    /// # 契約
    /// - 後: 式の中の代入と呼び出し @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Program, &Expr, &[&Expr]) -> ())]
    fn express(&mut self, program: &Program, expr: &Expr, guards: &[&Expr]) {
        for own in inner(expr) {
            self.express(program, own, guards);
        }
        match &expr.node {
            Node::Assign(target, value) if self.target(target) => self.flow(&[value], guards),
            Node::Modify(_, target, value, _) if self.target(target) => self.flow(&[target, value], guards),
            Node::Step { target, .. } if self.target(target) => self.flow(&[], guards),
            Node::Call(number, all) | Node::Send(_, number, all) => {
                let Some(function) = program.functions.get(*number) else { return };
                for (&parameter, given) in function.parameters.iter().zip(all) {
                    let Some(own) = program.variables.get(parameter) else { continue };
                    if own.usage.has(Word::Out) && self.target(given) {
                        self.variables.insert(parameter);
                    }
                    if self.variable(parameter) {
                        self.flow(&[given], guards);
                    }
                }
            }
            Node::Literal(_) | Node::Loose(_) | Node::Text | Node::Null | Node::Variable(_) | Node::Member(..) | Node::Index(..) | Node::Mips(_) | Node::Level(..) | Node::Pick(..) | Node::Unary(..) | Node::Step { .. } | Node::Binary(..) | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Convert(_) | Node::Build(_) | Node::Intrinsic(..) | Node::Method(..) => {}
        }
    }

    /// 文1つ。`guards` は、そこに来るかを決める条件。
    ///
    /// # 契約
    /// - 後: 文1つ。`guards` は、そこに来るかを決める条件 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self, guards
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Program, usize, &Statement, &mut Vec<&Expr>) -> ())]
    fn statement<'a>(&mut self, program: &'a Program, function: usize, own: &'a Statement, guards: &mut Vec<&'a Expr>) {
        let depth = guards.len();
        match &own.action {
            Action::Empty | Action::Break | Action::Continue | Action::Discard | Action::Return(None) => {}
            Action::Express(expr) => self.express(program, expr, guards),
            Action::Declare(all) => {
                for &number in all {
                    let Some(own) = program.variables.get(number) else { continue };
                    let given = starts(own.initial.as_deref());
                    for own in &given {
                        self.express(program, own, guards);
                    }
                    if !given.is_empty() && (self.variable(number) || holds(&own.kind)) {
                        self.flow(&given, guards);
                    }
                }
            }
            Action::Block(all) => all.iter().for_each(|own| self.statement(program, function, own, guards)),
            Action::If(test, then, other) => {
                self.express(program, test, guards);
                guards.push(test);
                self.statement(program, function, then, guards);
                if let Some(other) = other {
                    self.statement(program, function, other, guards);
                }
            }
            Action::For(first, test, step, body) => {
                self.statement(program, function, first, guards);
                guards.extend(test);
                self.statement(program, function, body, guards);
                test.iter().chain(step).for_each(|own| self.express(program, own, guards));
            }
            Action::While(test, body) | Action::Do(body, test) => {
                guards.push(test);
                self.express(program, test, guards);
                self.statement(program, function, body, guards);
            }
            Action::Switch(choice, groups) => {
                self.express(program, choice, guards);
                guards.push(choice);
                groups.iter().flat_map(|group| &group.body).for_each(|own| self.statement(program, function, own, guards));
            }
            Action::Return(Some(value)) => {
                self.express(program, value, guards);
                if self.function(function) || holds(&value.kind) {
                    self.flow(&[value], guards);
                }
            }
        }
        guards.truncate(depth);
    }
}
