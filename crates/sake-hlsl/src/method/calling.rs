//! クラスとインターフェイスの方法の呼び出し。
use super::*;

/// `from` の値を `interface` の型 `to` で受け取れるか。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: `from` の値を `interface` の型 `to` で受け取れるか @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Type, &Type) -> Option<shapes::Fit>)]
pub(crate) fn upward(from: &Type, to: &Type) -> Option<shapes::Fit> {
    let wanted = to.as_struct().filter(|own| own.word == "interface")?;
    let found = from.as_struct().is_some_and(|own| own.is(wanted));
    Some(if found { shapes::Fit::Fits { cut: false } } else { shapes::Fit::Never })
}

impl Compiler {
    /// 構造体の外に書かれた、関数 `構造体::名前` の中身。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 構造体の外に書かれた、関数 `構造体::名前` の中身 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, (Rc<Struct>, Vec<u8>), &Head, Token, Vec<Attribute>) -> Result<(), Halt>)]
    pub(crate) fn outside(&mut self, class: (Rc<Struct>, Vec<u8>), head: &Head, token: Token, attributes: Vec<Attribute>) -> Result<(), Halt> {
        let (owner, name) = class;
        let full = owner.titled(&name);
        let skipped = self.read.text(&token).len().saturating_sub(name.len());
        let first = token.place.first.saturating_add(sake_num::len32(skipped).absent(Absent::OutOfRange, 0));
        let from = Place { first, ..token.place };
        let known = owner.body.named(&name);
        if known.is_empty() {
            self.wrong(from, "X3098", &[b"'", &full, b"': method not found in class"]);
            return Err(Halt::End);
        }
        self.expect(b"(")?;
        let fixed = head.usage.has(Word::Static);
        let this = self.frame(&owner, fixed);
        self.scopes.open();
        let parameters = self.guarded(|own| own.parameters(&full))?.absent_default(Absent::Omitted);
        let place = span(from, self.read.last);
        let semantic = self.trailer()?;
        let bodied = self.read.at(b"{")?;
        let given = self.signature(&parameters);
        let found = known.into_iter().find(|&number| {
            self.program.functions.get(number).is_some_and(|own| self.signature(&own.parameters) == given)
        });
        let own = found.and_then(|number| Some((number, self.program.functions.get(number)?.clone())));
        let Some((number, own)) = own else {
            self.wrong(place, "X3126", &[&full, b" did not match any prototype in the class"]);
            return Err(Halt::End);
        };
        if !bodied {
            self.wrong(place, "X3127", &[&full, b" cannot be redeclared"]);
        } else if own.bodied {
            self.wrong(place, "X3003", &[b"redefinition of '", &full, b"'"]);
            self.wrong(place, "X3126", &[&full, b" did not match any prototype in the class"]);
        } else if own.result != head.kind {
            self.wrong(place, "X3068", &[b"'", &full, b"': function return value differs from prototype"]);
        } else if own.fixed != fixed {
            self.wrong(place, "X3068", &[b"'", &full, b"': 'static' mismatch between declaration and definition"]);
        }
        self.settle()?;
        if let Some(kept) = self.program.functions.get_mut(number) {
            *kept = Function { parameters, closing: span(ending(from), semantic.as_ref().map(|own| own.place).absent(Absent::Omitted, place)), semantic: semantic.or(own.semantic), attributes, bodied, place: from, ..own };
        }
        self.filled(number, this)
    }

    /// 構造体の外に書かれた、`static` の変数 `構造体::名前`。`name` にその形の名前を渡す。
    ///
    /// # 契約
    /// - 後: 構造体の外に書かれた、`static` の変数 `構造体::名前`。`name` にその形の名前を渡す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u8], &Type, Option<crate::tree::Initial>, Place) -> ())]
    pub(crate) fn given_outside(&mut self, name: &[u8], kind: &Type, initial: Option<crate::tree::Initial>, place: Place) {
        let quoted = [b"'", name, b"': "].concat();
        let Some((owner, last)) = self.split(name) else {
            return self.wrong(place, "X3100", &[&quoted, b"static member not found in class"]);
        };
        let Some(number) = owner.statics().iter().find(|own| own.0 == last).map(|own| own.1) else {
            let text: &[u8] = if owner.members().iter().any(|member| member.name == last) {
                b"member not a static variable"
            } else {
                b"static member not found in class"
            };
            return self.wrong(place, "X3100", &[&quoted, text]);
        };
        let Some(variable) = self.program.variables.get_mut(number) else { return };
        if variable.kind.kind != kind.kind {
            return self.wrong(place, "X3101", &[&quoted, b"declaration type differs from definition type"]);
        }
        variable.initial = initial.map(Rc::new);
    }

    /// `interface` の関数を全部持つか確かめる。
    ///
    /// # 契約
    /// - 後: `interface` の関数を全部持つか確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Rc<Struct>, Place) -> ())]
    pub(crate) fn implemented(&mut self, owner: &Rc<Struct>, place: Place) {
        if owner.word == "interface" {
            return;
        }
        for (name, number) in owner.interfaces().iter().flat_map(|base| base.functions().to_vec()) {
            let Some(own) = self.program.functions.get(number) else { continue };
            let (signature, full) = (self.signature(&own.parameters), own.name.clone());
            let found = owner.concrete(&name).into_iter().any(|other| {
                self.program.functions.get(other).is_some_and(|own| self.signature(&own.parameters) == signature)
            });
            if !found {
                self.wrong(place, "X3108", &[b"'", &owner.name, b"': class does not implement method ", &full]);
            }
        }
    }

    /// 今の関数の `this`。
    ///
    /// # 契約
    /// - 後: 今の関数の `this` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Place) -> Maybe)]
    pub(crate) fn this(&self, place: Place) -> Maybe {
        let number = self.within.and_then(|own| self.program.functions.get(own)?.this)?;
        let kind = self.program.variables.get(number)?.kind.clone();
        Some(Expr { node: Node::Variable(number), kind, place })
    }

    /// 名前だけで呼べる構造体の関数。
    ///
    /// # 契約
    /// - 後: 名前だけで呼べる構造体の関数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Vec<usize>)]
    pub(crate) fn nearby(&self, name: &[u8]) -> Vec<usize> {
        if let Some((owner, last)) = self.split(name) {
            return owner.methods(&last);
        }
        let own = self.within.and_then(|number| self.program.functions.get(number)?.owner.clone());
        own.map(|owner| owner.methods(name)).absent_with(Absent::Omitted, Vec::new)
    }

    /// 名前だけの、構造体の関数の呼び出し。
    ///
    /// # 契約
    /// - 後: 名前だけの、構造体の関数の呼び出し @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[usize], Vec<Maybe>, Place) -> Maybe)]
    pub(crate) fn implicit_call(&mut self, all: &[usize], arguments: Vec<Maybe>, place: Place) -> Maybe {
        let (number, given) = self.selected(all, arguments, place, "function")?;
        let function = self.program.functions.get(number)?;
        let (full, fixed, owner) = (function.name.clone(), function.fixed, function.owner.clone()?);
        if fixed {
            return self.invoke(number, &full, given, place);
        }
        let this = self.this(place).filter(|own| own.kind.as_struct().is_some_and(|class| class.is(&owner)));
        let Some(this) = this else {
            self.instance(place);
            return None;
        };
        self.sent(this, number, &full, given, place)
    }

    /// 物の要素を、物無しで使ったと書く。
    ///
    /// # 契約
    /// - 後: 物の要素を、物無しで使ったと書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Place) -> ())]
    pub(crate) fn instance(&mut self, place: Place) {
        let own = self.within.and_then(|number| self.program.functions.get(number)).map(|own| own.name.clone()).absent_with(Absent::PastEnd, Vec::new);
        self.wrong(place, "X3097", &[b"static method ", &own, b" cannot refer to instance members"]);
    }

    /// 構造体の値 `object` の関数の呼び出し。
    ///
    /// # 契約
    /// - 後: 構造体の値 `object` の関数の呼び出し @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Expr, &[u8], Vec<Maybe>, Place) -> Maybe)]
    pub(crate) fn send(&mut self, object: Expr, name: &[u8], arguments: Vec<Maybe>, place: Place) -> Maybe {
        let all = object.kind.as_struct().map(|own| own.methods(name)).absent_with(Absent::Omitted, Vec::new);
        if all.is_empty() {
            self.wrong(place, "X3088", &[object.kind.to_string().as_bytes(), b" does not have method '", name, b"'"]);
            return None;
        }
        let (number, given) = self.selected(&all, arguments, place, "method")?;
        let function = self.program.functions.get(number)?;
        let full = function.name.clone();
        if function.fixed {
            self.wrong(place, "X3099", &[b"'", name, b"': static methods cannot be called on objects"]);
            return None;
        }
        self.sent(object, number, &full, given, place)
    }

    /// 選んだ関数 `number` に `object` を付けて呼び出す式。
    ///
    /// # 契約
    /// - 後: 選んだ関数 `number` に `object` を付けて呼び出す式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Expr, usize, &[u8], Vec<Expr>, Place) -> Maybe)]
    pub(super) fn sent(&mut self, object: Expr, number: usize, name: &[u8], given: Vec<Expr>, place: Place) -> Maybe {
        let made = self.invoke(number, name, given, place)?;
        let Node::Call(number, passed) = made.node else { return None };
        Some(Expr { node: Node::Send(Box::new(object), number, passed), kind: made.kind, place })
    }

    /// 同じ名前の構造体の関数 `all` から、引数に合うものを選ぶ。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 同じ名前の構造体の関数 `all` から、引数に合うものを選ぶ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &[usize], Vec<Maybe>, Place, &str) -> Option<(usize, Vec<Expr>)>)]
    pub(super) fn selected(&mut self, all: &[usize], arguments: Vec<Maybe>, place: Place, word: &str) -> Option<(usize, Vec<Expr>)> {
        let name = all.first().and_then(|number| self.program.functions.get(*number)).map(|own| own.name.clone())?;
        let count = arguments.len();
        let given: Option<Vec<Expr>> = arguments.into_iter().collect();
        let picked = given.as_ref().map(|given| self.nearest(all, given)).absent(Absent::Omitted, Ok(None));
        match (picked, given) {
            (Ok(Some(number)), Some(given)) => return Some((number, given)),
            (Ok(_), _) => self.wrong(place, "X3013", &[b"'", &name, format!("': no matching {count} parameter {word}").as_bytes()]),
            (Err(()), _) => self.wrong(place, "X3067", &[b"'", &name, b"': ambiguous function call"]),
        }
        None
    }
}
