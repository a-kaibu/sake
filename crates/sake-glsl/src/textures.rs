//! `texture2D`。読むのは画素の段の、一様変数の `sampler2D` を二つの座標で引く形。

use crate::Refused;
use crate::kind::Kind;
use crate::parse::Parser;
use crate::tree::{Expr, Node, Stage, Storage};

impl Parser {
    /// `texture2D` の名前の後。
    pub(crate) fn sampled(&mut self, depth: u8) -> Result<Expr, Refused> {
        // 頂点の段の標本は読まない。
        if self.shader.stage != Stage::Fragment {
            return Err(Refused::Syntax);
        }
        self.expect(b"(")?;
        let name = self.word()?;
        let sampler = |global: &&crate::tree::Global| global.variable.name == name && global.storage == Storage::Uniform && global.variable.kind == Kind::Sampler2D;
        let hidden = self.locals.iter().any(|local| local.variable.name == name);
        if hidden || !self.shader.globals.iter().any(|global| sampler(&global)) {
            return Err(Refused::Syntax);
        }
        self.expect(b",")?;
        let at = self.ternary(depth)?;
        // 三つ目の引数の偏りは読まない。
        self.expect(b")")?;
        if at.kind != Kind::Vec2 {
            return Err(Refused::Invalid);
        }
        let name = String::from_utf8_lossy(&name).into_owned();
        Ok(Expr { node: Node::Sample(name, Box::new(at)), kind: Kind::Vec4 })
    }
}
