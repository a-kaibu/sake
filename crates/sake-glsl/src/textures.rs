//! `texture2D` と `texture2DProj`。読むのは画素の段の、一様変数の `sampler2D` を引く形。

use crate::Refused;
use crate::algebra::Operator;
use crate::kind::Kind;
use crate::lower::invokes;
use crate::parse::Parser;
use crate::tree::{Expr, Node, Stage, Storage};

impl Parser {
    /// `texture2D` の名前の後。`projected` は `texture2DProj` (座標を最後の成分で割る)。
    pub(crate) fn sampled(&mut self, depth: u8, projected: bool) -> Result<Expr, Refused> {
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
        let at = if projected { divided(at)? } else { at };
        if at.kind != Kind::Vec2 {
            return Err(Refused::Invalid);
        }
        let name = String::from_utf8_lossy(&name).into_owned();
        Ok(Expr { node: Node::Sample(name, Box::new(at)), kind: Kind::Vec4 })
    }
}

/// `vec3` と `vec4` の座標の、始めの二つを最後の成分で割った座標。
fn divided(at: Expr) -> Result<Expr, Refused> {
    let last = if at.kind == Kind::Vec3 {
        "z"
    } else if at.kind == Kind::Vec4 {
        "w"
    } else {
        return Err(Refused::Invalid);
    };
    // 式を二度読むので、利用者の関数の呼び出し (書き込む引数がありうる) は読まない。
    if invokes(&at) {
        return Err(Refused::Syntax);
    }
    let picked = |letters: &str, kind| Box::new(Expr { node: Node::Pick(Box::new(at.clone()), letters.to_owned()), kind });
    Ok(Expr { node: Node::Binary(Operator::Divide, picked("xy", Kind::Vec2), picked(last, Kind::Float)), kind: Kind::Vec2 })
}
