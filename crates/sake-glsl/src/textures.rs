//! `texture1D`・`texture2D` とその `Proj`。読むのは画素の段の、一様変数の `sampler1D`・`sampler2D` を引く形。

use crate::Refused;
use crate::algebra::Operator;
use crate::kind::Kind;
use crate::lower::invokes;
use crate::parse::Parser;
use crate::tree::{Expr, Node, Stage, Storage};

/// テクスチャを引く組み込みの関数 `word` の、引く型と、座標を最後の成分で割るか。
///
/// # 契約
/// - 後: 他の名前は `None` @test(samplers_are_told_apart)
pub(crate) const fn lookup(word: &[u8]) -> Option<(Kind, bool)> {
    match word {
        b"texture1D" => Some((Kind::Sampler1D, false)),
        b"texture1DProj" => Some((Kind::Sampler1D, true)),
        b"texture2D" => Some((Kind::Sampler2D, false)),
        b"texture2DProj" => Some((Kind::Sampler2D, true)),
        _ => None,
    }
}

impl Parser {
    /// テクスチャを引く関数の名前の後。`kind` は引く型、`projected` は座標を最後の成分で割る形。
    pub(crate) fn sampled(&mut self, depth: u8, kind: Kind, projected: bool) -> Result<Expr, Refused> {
        // 頂点の段の標本は読まない。
        if self.shader.stage != Stage::Fragment {
            return Err(Refused::Syntax);
        }
        self.expect(b"(")?;
        let name = self.word()?;
        let sampler = |global: &&crate::tree::Global| global.variable.name == name && global.storage == Storage::Uniform && global.variable.kind == kind;
        let hidden = self.locals.iter().any(|local| local.variable.name == name);
        if hidden || !self.shader.globals.iter().any(|global| sampler(&global)) {
            return Err(Refused::Syntax);
        }
        self.expect(b",")?;
        let at = self.ternary(depth)?;
        // 三つ目の引数の偏りは読まない。
        self.expect(b")")?;
        let line = kind == Kind::Sampler1D;
        let at = if projected { divided(at, line)? } else { at };
        if at.kind != if line { Kind::Float } else { Kind::Vec2 } {
            return Err(Refused::Invalid);
        }
        // 1 次元のテクスチャは高さ 1 で、縦はいつも中央を引く。
        let at = if line { Expr { node: Node::Build(vec![at, Expr { node: Node::Literal(b"0.5".to_vec()), kind: Kind::Float }]), kind: Kind::Vec2 } } else { at };
        let name = String::from_utf8_lossy(&name).into_owned();
        Ok(Expr { node: Node::Sample(name, Box::new(at)), kind: Kind::Vec4 })
    }
}

/// 座標の始めの成分 (`line` なら一つ、他は二つ) を最後の成分で割った座標。座標は、`line` なら `vec2` か `vec4`、他は `vec3` か `vec4`。
fn divided(at: Expr, line: bool) -> Result<Expr, Refused> {
    let last = if line && at.kind == Kind::Vec2 {
        "y"
    } else if !line && at.kind == Kind::Vec3 {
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
    let (letters, kind) = if line { ("x", Kind::Float) } else { ("xy", Kind::Vec2) };
    let picked = |letters: &str, kind| Box::new(Expr { node: Node::Pick(Box::new(at.clone()), letters.to_owned()), kind });
    Ok(Expr { node: Node::Binary(Operator::Divide, picked(letters, kind), picked(last, Kind::Float)), kind })
}
