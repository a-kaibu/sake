//! 大域の変数の宣言。

use crate::Refused;
use crate::kind::Kind;
use crate::parse::Parser;
use crate::tokens::Version;
use crate::tree::{Expr, Global, Stage, Storage};

impl Parser {
    /// 修飾子の後の、型と名前の並び。
    pub(crate) fn global(&mut self, storage: Storage) -> Result<(), Refused> {
        self.locals.clear();
        self.scopes.clear();
        let word = self.word()?;
        if word == b"struct" || self.record_named(&word).is_some() {
            return self.record_global(storage, &word);
        }
        let sampler = (word == b"sampler2D" && storage == Storage::Uniform).then_some(Kind::Sampler2D);
        let kind = sampler.or_else(|| Kind::named(&word, self.version)).ok_or_else(|| self.no_type(&word))?;
        // `int` と `bool` は段の間を渡せない。一様変数の呼び出しは読まない。
        if matches!(kind.base(), Kind::Int | Kind::Bool) && matches!(storage, Storage::Attribute | Storage::Varying) {
            return Err(Refused::Invalid);
        }
        loop {
            self.one(storage, kind)?;
            if !self.eat(b",") {
                return self.expect(b";");
            }
        }
    }

    /// 宣言の名前一つと、初めの値。
    fn one(&mut self, storage: Storage, kind: Kind) -> Result<(), Refused> {
        let mut variable = self.declared(kind)?;
        variable.length = self.sized()?;
        if variable.length.is_some() {
            match storage {
                Storage::Private | Storage::Varying => self.uninitialized(false)?,
                Storage::Constant => self.uninitialized(true)?,
                // 一様変数の初めの値は下で断る。
                Storage::Uniform if kind == Kind::Sampler2D => return Err(Refused::Type),
                Storage::Uniform => {}
                Storage::Attribute => return Err(Refused::Invalid),
            }
        }
        let value = if self.eat(b"=") { Some(self.initial(storage, kind)?) } else { None };
        if storage == Storage::Constant && value.is_none() {
            return Err(Refused::Invalid);
        }
        if self.shader.globals.iter().any(|global| global.variable.name == variable.name) {
            return Err(Refused::Invalid);
        }
        if self.shader.functions.iter().any(|function| function.name == variable.name) {
            return Err(Refused::Name);
        }
        if storage == Storage::Attribute && self.shader.stage != Stage::Vertex {
            return Err(Refused::Invalid);
        }
        // 行列の属性は、言語では書けるが読まない。
        if storage == Storage::Attribute && kind.shape().is_some() {
            return Err(Refused::Type);
        }
        self.shader.globals.push(Global { storage, variable, value });
        Ok(())
    }

    /// `=` の後の、大域の変数の初めの値。
    fn initial(&mut self, storage: Storage, kind: Kind) -> Result<Expr, Refused> {
        match storage {
            // 1.20 の一様変数の初めの値は、呼び出しで変わるまでの値として読まない。
            Storage::Uniform if self.version == Version::V120 => Err(Refused::Type),
            Storage::Uniform | Storage::Attribute | Storage::Varying => Err(Refused::Invalid),
            Storage::Private | Storage::Constant => {
                let value = self.expression()?;
                self.fits(value.kind, kind)?;
                if self.is_constant(&value) { Ok(value) } else { Err(Refused::Invalid) }
            }
        }
    }
}
