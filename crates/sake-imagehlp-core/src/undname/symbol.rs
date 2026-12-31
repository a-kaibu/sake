//! 修飾名の全体: 名前と、その後の符号化。

use super::cursor::Reader;
use super::flag::{NAME_ONLY, NO_ACCESS_SPECIFIERS, NO_FUNCTION_RETURNS, NO_MEMBER_TYPE};
use super::function::{Level, Signature};
use super::names::{Own, qualified};
use super::render::then_space;
use super::tables::{self, Access, Kind};
use super::types::Place;

impl Reader<'_> {
    /// `?` で始まる修飾名。
    pub(super) fn symbol(&mut self) -> Option<Vec<u8>> {
        self.expect(b'?')?;
        if self.eat_str(b"?_R0") {
            let ty = self.ty(Place::Return)?;
            self.expect(b'@')?;
            self.expect(b'8')?;
            return Some([self.render(&ty, b"").as_slice(), b" `RTTI Type Descriptor'"].concat());
        }
        if self.rest().starts_with(b"?_C@_") {
            self.finish();
            return Some(b"`string'".to_vec());
        }
        // `?$name@args@`: テンプレートの名前だけ
        let alone = self.rest().starts_with(b"$");
        if alone {
            self.back();
        }
        let own = self.unqualified(false)?;
        let scopes = self.scopes()?;
        let name = qualified(&own, &scopes);
        // 符号化の前の印: `$$F` (managed の関数) は書かず、`$$J0` は extern "C"
        self.eat_str(b"$$F");
        let linkage: &[u8] = if self.eat_str(b"$$J0") { b"extern \"C\" " } else { b"" };
        let Some(code) = self.next() else {
            // 名前の後が欠けている
            let lead: &[u8] = if self.flag(NAME_ONLY) { b"" } else { b" ?? " };
            return Some([lead, &name].concat());
        };
        let declared = match code {
            b'0'..=b'4' => self.variable(code, name),
            b'6' | b'7' => self.table(name),
            b'8' => Some(name),
            b'5' => {
                let number = if self.peek().is_some() { [b"{".as_slice(), &self.signed()?, b"}"].concat() } else { Vec::new() };
                Some([name, number].concat())
            }
            b'$' => self.thunk(&name),
            _ => self.function(code, &own, &name),
        }?;
        Some([linkage, &declared].concat())
    }

    /// 変数 (`0` から `4`)。
    fn variable(&mut self, code: u8, name: Vec<u8>) -> Option<Vec<u8>> {
        let ty = self.ty(Place::Plain)?;
        // 記憶域が欠けていれば、名前の前に `??` を書く
        let (ty, declarator) = if self.peek().is_none() {
            (ty, [b" ?? ".as_slice(), &name].concat())
        } else {
            (self.storage(ty)?, [b" ".as_slice(), &name].concat())
        };
        if self.flag(NAME_ONLY) {
            return Some(name);
        }
        let access = match code {
            b'0' => Some(Access::Private),
            b'1' => Some(Access::Protected),
            b'2' => Some(Access::Public),
            _ => None,
        };
        let mut out = Vec::new();
        if let Some(access) = access {
            if !self.flag(NO_ACCESS_SPECIFIERS) {
                out.extend_from_slice(access.word().as_bytes());
            }
            if !self.flag(NO_MEMBER_TYPE) {
                out.extend_from_slice(b"static ");
            }
        }
        out.extend_from_slice(&self.render(&ty, &declarator));
        Some(out)
    }

    /// vftable と vbtable (`6`・`7`)。
    fn table(&mut self, name: Vec<u8>) -> Option<Vec<u8>> {
        let cv = self.cv_letter()?;
        let mut out = Vec::new();
        if cv.any() {
            out.extend_from_slice(cv.word().as_bytes());
            out.push(b' ');
        }
        out.extend_from_slice(&name);
        while self.peek().is_some() && !self.eat(b'@') {
            let (own, scopes) = self.full_name(true)?;
            out.extend_from_slice(&[b"{for `".as_slice(), &qualified(&own, &scopes), b"'}"].concat());
            if out.len() > super::OUT_MAX {
                return None;
            }
        }
        Some(if self.flag(NAME_ONLY) { name } else { out })
    }

    /// 関数の符号の字の後。
    fn function(&mut self, code: u8, own: &Own, name: &[u8]) -> Option<Vec<u8>> {
        let (access, kind, this) = tables::member(code)?;
        let adjust = if kind == Kind::Adjustor { Some(self.signed()?) } else { None };
        let signature = self.function_rest(this, Level::Declared)?;
        if self.flag(NAME_ONLY) {
            return Some(match own {
                Own::Conversion(_) => {
                    let returns = signature.returns.as_ref()?;
                    [name, b" ", &self.render(returns, b"")].concat()
                }
                Own::Name(_) | Own::Constructor(_) | Own::Destructor(_) => name.to_vec(),
            });
        }
        let mut out = Vec::new();
        if adjust.is_some() {
            out.extend_from_slice(b"[thunk]:");
        }
        if !self.flag(NO_ACCESS_SPECIFIERS) {
            out.extend_from_slice(access.word().as_bytes());
        }
        if !self.flag(NO_MEMBER_TYPE) {
            out.extend_from_slice(kind.word().as_bytes());
        }
        let suffix = match adjust {
            Some(adjust) => [b"`adjustor{".as_slice(), &adjust, b"}' "].concat(),
            None => Vec::new(),
        };
        out.extend_from_slice(&self.declaration(&signature, matches!(own, Own::Conversion(_)), name, &suffix));
        Some(out)
    }

    /// `$0` から `$5` の vtordisp、`$R0` から `$R5` の vtordispex、`$B` の vcall の thunk。
    fn thunk(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        let code = self.next()?;
        if code == b'B' {
            let offset = self.signed()?;
            self.expect(b'A')?;
            let convention = self.convention(Level::Declared)?;
            if self.flag(NAME_ONLY) {
                return Some([name, b"{", &offset, b"}'"].concat());
            }
            let space: &[u8] = if convention.is_empty() { b"" } else { b" " };
            return Some([b"[thunk]:".as_slice(), space, &then_space(&convention), name, b"{", &offset, b",{flat}}' }'"].concat());
        }
        let extended = code == b'R';
        let digit = if extended { self.next()? } else { code };
        let access = match digit {
            b'0' | b'1' => Access::Private,
            b'2' | b'3' => Access::Protected,
            b'4' | b'5' => Access::Public,
            _ => return None,
        };
        let count = if extended { 4 } else { 2 };
        let mut numbers = Vec::new();
        for index in 0..count {
            if index > 0 {
                numbers.push(b',');
            }
            numbers.extend_from_slice(&self.unsigned()?);
        }
        let signature = self.function_rest(true, Level::Declared)?;
        if self.flag(NAME_ONLY) {
            return Some(name.to_vec());
        }
        let mut out = b"[thunk]:".to_vec();
        if !self.flag(NO_ACCESS_SPECIFIERS) {
            out.extend_from_slice(access.word().as_bytes());
        }
        if !self.flag(NO_MEMBER_TYPE) {
            out.extend_from_slice(b"virtual ");
        }
        let kind: &[u8] = if extended { b"vtordispex" } else { b"vtordisp" };
        let suffix = [b"`".as_slice(), kind, b"{", &numbers, b"}' "].concat();
        out.extend_from_slice(&self.declaration(&signature, false, name, &suffix));
        Some(out)
    }

    /// 関数を宣言の形に書く。`conversion` は変換の演算子。
    fn declaration(&self, signature: &Signature, conversion: bool, name: &[u8], suffix: &[u8]) -> Vec<u8> {
        let mut name = name.to_vec();
        if conversion && let Some(returns) = &signature.returns {
            let space: &[u8] = if signature.returns_qualified { b" " } else { b"" };
            name = [name.as_slice(), b" ", &self.render(returns, b""), space].concat();
        }
        let arguments = [b"(".as_slice(), &signature.arguments, b")"].concat();
        let declarator = [then_space(&signature.convention).as_slice(), &name, suffix, &arguments, &signature.this].concat();
        match &signature.returns {
            Some(returns) if !conversion && !self.flag(NO_FUNCTION_RETURNS) => self.render(returns, &declarator),
            _ => declarator,
        }
    }
}
