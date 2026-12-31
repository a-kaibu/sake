//! 利用者の関数。宣言と定義を読み、呼び出しを引数の型で一つに決める。

use crate::Refused;
use crate::builtins;
use crate::expression::spelled;
use crate::kind::Kind;
use crate::parse::{Parser, RESERVED};
use crate::records::Spec;
use crate::tokens::{Token, Version};
use crate::tree::{Expr, Function, Node, Parameter, Passing, Variable};

/// 呼び出しと、その答えの型 (`void` は無し)。
pub(crate) struct Invocation {
    /// 構造体の答えの型と、答えの欄を受ける変数の型。
    pub(crate) record: Option<usize>,
    pub(crate) receivers: Vec<Kind>,
    pub(crate) called: String,
    pub(crate) arguments: Vec<Expr>,
    pub(crate) written: Vec<bool>,
    pub(crate) gives: Option<Kind>,
}

/// 呼び出しの引数。
pub(crate) enum Argument {
    Plain(Expr),
    /// 構造体の型と欄の値と、書き込み先にできるか。
    Record(usize, Vec<Expr>, bool),
}

/// 関数の HLSL での名前。
pub(crate) fn mangled(index: usize, name: &[u8]) -> String {
    spelled(&format!("f{index}_"), name)
}

/// 呼び出しの先をたどって、自分に戻る関数があるか。
pub(crate) fn recurses(functions: &[Function]) -> bool {
    // 0 はまだ、1 はたどっている途中、2 は戻らないと分かった。
    fn visit(functions: &[Function], at: usize, seen: &mut [u8]) -> bool {
        match seen.get(at).copied() {
            Some(0) => {}
            state => return state == Some(1),
        }
        if let Some(state) = seen.get_mut(at) {
            *state = 1;
        }
        for &next in functions.get(at).map(|function| function.calls.as_slice()).into_iter().flatten() {
            if visit(functions, next, seen) {
                return true;
            }
        }
        if let Some(state) = seen.get_mut(at) {
            *state = 2;
        }
        false
    }
    let mut seen = vec![0; functions.len()];
    (0..functions.len()).any(|at| visit(functions, at, &mut seen))
}

impl Parser {
    /// 利用者の関数の名前か。変数が隠していれば違う。
    pub(crate) fn calls_function(&self, name: &[u8]) -> bool {
        let hidden = self.locals.iter().any(|local| local.variable.name == name);
        !hidden && self.shader.functions.iter().any(|function| function.name == name)
    }

    /// 後ろで宣言する関数の名前か。宣言の前の呼び出しは、コンパイルに失敗する。
    pub(crate) fn declares_later(&self, name: &[u8]) -> bool {
        for at in self.at..self.tokens.len() {
            let Some(Token::Word(gives)) = self.tokens.get(at) else { continue };
            let Some(Token::Word(named)) = self.tokens.get(at.saturating_add(1)) else { continue };
            let Some(Token::Mark(open)) = self.tokens.get(at.saturating_add(2)) else { continue };
            let typed = gives == b"void" || Kind::named(gives.as_slice(), self.version).is_some();
            if typed && named.as_slice() == name && open == b"(" {
                return true;
            }
        }
        false
    }

    /// 書ける値を指す式か。
    fn assignable(&self, value: &Expr) -> bool {
        match &value.node {
            Node::Name(text) => {
                !self.constant(text) && ["l", "g_", "o.", "o_color"].iter().any(|writable| text.starts_with(writable))
            }
            Node::Element(array, _) => !self.constant(array) && ["l", "g_", "o."].iter().any(|writable| array.starts_with(writable)),
            Node::Pick(whole, letters) => {
                let twice = letters.chars().enumerate().any(|(at, one)| letters.chars().skip(at.saturating_add(1)).any(|other| other == one));
                !twice && self.assignable(whole)
            }
            Node::Literal(_) | Node::Sample(..) | Node::Build(_) | Node::Call(..) | Node::Invoke(..) | Node::Columns(_) | Node::Componentwise(_) | Node::Negate(_) | Node::Not(_) | Node::Select(..) | Node::Binary(..) => false,
        }
    }

    /// 引数の並びをそのまま受けるか、`int` を `float` にして受けるか。
    fn takes(&self, function: &Function, given: &[Argument], convert: bool) -> bool {
        let convert = convert && self.version == Version::V120;
        let mut passings = function.params.iter();
        function.signature.len() == given.len() && function.signature.iter().zip(given).all(|(&wanted, argument)| {
            let width = match argument {
                Argument::Plain(_) => 1,
                Argument::Record(_, values, _) => values.len(),
            };
            let passing = passings.next().map(|parameter| parameter.passing);
            passings.by_ref().take(width.saturating_sub(1)).for_each(drop);
            passing.is_some_and(|passing| Self::argument_fits(wanted, passing, argument, convert))
        })
    }

    /// `given` を受ける関数 `name`。二つ以上あれば決まらず、コンパイルに失敗する。
    fn only(&self, name: &[u8], given: &[Argument], convert: bool) -> Result<Option<usize>, Refused> {
        let mut found = None;
        for (index, function) in self.shader.functions.iter().enumerate() {
            if function.name == name && self.takes(function, given, convert) {
                if found.is_some() {
                    return Err(Refused::Invalid);
                }
                found = Some(index);
            }
        }
        Ok(found)
    }

    /// 利用者の関数 `name` の呼び出し。名前の後から。
    pub(crate) fn invocation_of(&mut self, name: &[u8], depth: u8) -> Result<Invocation, Refused> {
        self.expect(b"(")?;
        let mut given = Vec::new();
        while !self.eat(b")") {
            if !given.is_empty() {
                self.expect(b",")?;
            }
            given.push(self.argument(depth)?);
        }
        let index = match self.only(name, &given, false)? {
            Some(index) => Some(index),
            None => self.only(name, &given, true)?,
        }
        .ok_or(Refused::Invalid)?;
        let mut arguments = Vec::new();
        let mut settable = Vec::new();
        for argument in given {
            match argument {
                Argument::Plain(value) => {
                    settable.push(self.assignable(&value));
                    arguments.push(value);
                }
                Argument::Record(_, values, named) => {
                    for value in values {
                        settable.push(named && self.assignable(&value));
                        arguments.push(value);
                    }
                }
            }
        }
        let function = self.shader.functions.get(index).ok_or(Refused::Syntax)?;
        if !function.params.iter().zip(&settable).all(|(parameter, &settable)| parameter.passing == Passing::In || settable) {
            return Err(Refused::Invalid);
        }
        let gives = function.result;
        let record = function.record;
        let receivers = function.params.iter().skip(arguments.len()).map(|parameter| parameter.variable.kind).collect();
        let written = function.params.iter().map(|parameter| parameter.passing != Passing::In).collect();
        self.calls.push(index);
        Ok(Invocation { record, receivers, called: mangled(index, name), arguments, written, gives })
    }

    /// 引数の一つの宣言。名前は原型では省ける。
    fn parameter(&mut self) -> Result<(Spec, Vec<Parameter>), Refused> {
        let constant = self.eat_word(b"const");
        let passing = if self.eat_word(b"out") {
            Passing::Out
        } else if self.eat_word(b"inout") {
            Passing::Inout
        } else {
            // 何も書かなければ `in`。
            self.eat_word(b"in");
            Passing::In
        };
        if constant && passing != Passing::In {
            return Err(Refused::Invalid);
        }
        if let Some(id) = self.peek().and_then(|token| if let Token::Word(word) = token { self.record_named(word) } else { None }) {
            self.at = self.at.saturating_add(1);
            // 名前の無い構造体の引数は読まない。
            if !matches!(self.peek(), Some(Token::Word(_))) {
                return Err(Refused::Syntax);
            }
            return Ok((Spec::Record(id), self.record_parameter(id, passing, constant)?));
        }
        let kind = self.kind()?;
        let named = matches!(self.peek(), Some(Token::Word(_)));
        let variable = if named { self.declared(kind)? } else { Variable { name: Vec::new(), kind, length: None } };
        if named {
            self.declare(variable.clone(), constant);
        }
        Ok((Spec::Plain(kind), vec![Parameter { passing, variable }]))
    }

    /// `(` の後の引数の宣言。
    fn parameters(&mut self) -> Result<(Vec<Spec>, Vec<Parameter>), Refused> {
        let mut signature = Vec::new();
        let mut params = Vec::new();
        if self.eat_word(b"void") {
            self.expect(b")")?;
            return Ok((signature, params));
        }
        while !self.eat(b")") {
            if !signature.is_empty() {
                self.expect(b",")?;
            }
            let (spec, parts) = self.parameter()?;
            signature.push(spec);
            params.extend(parts);
        }
        Ok((signature, params))
    }

    /// 型 `result` の後の、`main` でない関数の原型か定義。
    pub(crate) fn function(&mut self, result: Option<Kind>, record: Option<usize>, name: Vec<u8>) -> Result<(), Refused> {
        // 組み込み関数の置き換えは読まない。
        if builtins::is_builtin(&name, self.version) || name == b"ftransform" {
            return Err(Refused::Name);
        }
        if RESERVED.contains(&name.as_slice()) || name.starts_with(b"gl_") || Kind::named(&name, self.version).is_some() {
            return Err(Refused::Invalid);
        }
        // 大域の変数と同じ名前は、実装で答えが違う。
        if self.shader.globals.iter().any(|global| global.variable.name == name) {
            return Err(Refused::Name);
        }
        self.locals.clear();
        self.expect(b"(")?;
        let (signature, mut params) = self.parameters()?;
        if let Some(id) = record {
            params.extend(self.record_outputs(id)?);
        }
        let same = |one: &Function| one.name == name && one.signature == signature;
        if let Some(function) = self.shader.functions.iter().find(|one| same(one)) {
            // 答えの型と渡し方は、宣言の間で同じ。
            let agrees = function.result == result && function.record == record && function.params.iter().zip(&params).all(|(one, other)| one.passing == other.passing);
            if !agrees {
                return Err(Refused::Invalid);
            }
        } else {
            self.shader.functions.push(Function { name: name.clone(), params: params.clone(), result, signature: signature.clone(), record, body: None, calls: Vec::new() });
        }
        let at = self.shader.functions.iter().position(same).ok_or(Refused::Syntax)?;
        if self.eat(b";") {
            return Ok(());
        }
        self.calls.clear();
        self.result = result;
        self.gives = record;
        let (body, returned) = self.block()?;
        let calls = core::mem::take(&mut self.calls);
        let function = self.shader.functions.get_mut(at).ok_or(Refused::Syntax)?;
        // 二度の定義と、値を返す `return` の無い関数は、コンパイルに失敗する。
        if function.body.is_some() || ((result.is_some() || record.is_some()) && !returned) {
            return Err(Refused::Invalid);
        }
        function.params = params;
        function.body = Some(body);
        function.calls = calls;
        Ok(())
    }
}
