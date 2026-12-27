//! 利用者の関数。宣言と定義を読み、呼び出しを引数の型で一つに決める。

use crate::Refused;
use crate::builtins;
use crate::expression::spelled;
use crate::kind::Kind;
use crate::parse::{Parser, RESERVED};
use crate::tokens::{Token, Version};
use crate::tree::{Expr, Function, Node, Parameter, Passing, Variable};

/// 呼び出しと、その答えの型 (`void` は無し)。
pub(crate) struct Invocation {
    pub(crate) called: String,
    pub(crate) arguments: Vec<Expr>,
    pub(crate) written: Vec<bool>,
    pub(crate) gives: Option<Kind>,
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
            let typed = gives == b"void" || Kind::named(gives.as_slice()).is_some();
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

    /// 型の並び `given` をそのまま受けるか、`int` を `float` にして受けるか。
    fn takes(&self, function: &Function, given: &[Kind], convert: bool) -> bool {
        let fits = |(parameter, &kind): (&Parameter, &Kind)| {
            let wanted = parameter.variable.kind;
            let converted = convert && self.version == Version::V120 && parameter.passing == Passing::In && kind == Kind::Int && wanted == Kind::Float;
            wanted == kind || converted
        };
        function.params.len() == given.len() && function.params.iter().zip(given).all(fits)
    }

    /// `given` を受ける関数 `name`。二つ以上あれば決まらず、コンパイルに失敗する。
    fn only(&self, name: &[u8], given: &[Kind], convert: bool) -> Result<Option<usize>, Refused> {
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
        let arguments = self.arguments(depth)?;
        let given: Vec<Kind> = arguments.iter().map(|argument| argument.kind).collect();
        let index = match self.only(name, &given, false)? {
            Some(index) => Some(index),
            None => self.only(name, &given, true)?,
        }
        .ok_or(Refused::Invalid)?;
        let function = self.shader.functions.get(index).ok_or(Refused::Syntax)?;
        let writable = function.params.iter().zip(&arguments).all(|(parameter, argument)| parameter.passing == Passing::In || self.assignable(argument));
        if !writable {
            return Err(Refused::Invalid);
        }
        let gives = function.result;
        let written = function.params.iter().map(|parameter| parameter.passing != Passing::In).collect();
        self.calls.push(index);
        Ok(Invocation { called: mangled(index, name), arguments, written, gives })
    }

    /// 引数の一つの宣言。名前は原型では省ける。
    fn parameter(&mut self) -> Result<Parameter, Refused> {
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
        let kind = self.kind()?;
        let named = matches!(self.peek(), Some(Token::Word(_)));
        let variable = if named { self.declared(kind)? } else { Variable { name: Vec::new(), kind, length: None } };
        if named {
            self.declare(variable.clone(), constant);
        }
        Ok(Parameter { passing, variable })
    }

    /// `(` の後の引数の宣言。
    fn parameters(&mut self) -> Result<Vec<Parameter>, Refused> {
        let mut params = Vec::new();
        if self.eat_word(b"void") {
            self.expect(b")")?;
            return Ok(params);
        }
        while !self.eat(b")") {
            if !params.is_empty() {
                self.expect(b",")?;
            }
            params.push(self.parameter()?);
        }
        Ok(params)
    }

    /// 型 `result` の後の、`main` でない関数の原型か定義。
    pub(crate) fn function(&mut self, result: Option<Kind>, name: Vec<u8>) -> Result<(), Refused> {
        // 組み込み関数の置き換えは読まない。
        if builtins::is_builtin(&name) || name == b"ftransform" {
            return Err(Refused::Name);
        }
        if RESERVED.contains(&name.as_slice()) || name.starts_with(b"gl_") || Kind::named(&name).is_some() {
            return Err(Refused::Invalid);
        }
        // 大域の変数と同じ名前は、実装で答えが違う。
        if self.shader.globals.iter().any(|global| global.variable.name == name) {
            return Err(Refused::Name);
        }
        self.locals.clear();
        self.expect(b"(")?;
        let params = self.parameters()?;
        let same = |one: &Function| one.name == name && one.params.len() == params.len() && one.params.iter().zip(&params).all(|(one, other)| one.variable.kind == other.variable.kind);
        if let Some(function) = self.shader.functions.iter().find(|one| same(one)) {
            // 答えの型と渡し方は、宣言の間で同じ。
            let agrees = function.result == result && function.params.iter().zip(&params).all(|(one, other)| one.passing == other.passing);
            if !agrees {
                return Err(Refused::Invalid);
            }
        } else {
            self.shader.functions.push(Function { name: name.clone(), params: params.clone(), result, body: None, calls: Vec::new() });
        }
        let at = self.shader.functions.iter().position(same).ok_or(Refused::Syntax)?;
        if self.eat(b";") {
            return Ok(());
        }
        self.calls.clear();
        self.result = result;
        let (body, returned) = self.block()?;
        let calls = core::mem::take(&mut self.calls);
        let function = self.shader.functions.get_mut(at).ok_or(Refused::Syntax)?;
        // 二度の定義と、値を返す `return` の無い関数は、コンパイルに失敗する。
        if function.body.is_some() || (result.is_some() && !returned) {
            return Err(Refused::Invalid);
        }
        function.params = params;
        function.body = Some(body);
        function.calls = calls;
        Ok(())
    }
}
