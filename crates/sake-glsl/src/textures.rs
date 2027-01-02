//! `texture1D`・`texture2D` とその `Proj`・`Lod`。読むのは一様変数の `sampler1D`・`sampler2D` を引く形。

use crate::Refused;
use crate::algebra::Operator;
use crate::kind::Kind;
use crate::lower::invokes;
use crate::parse::Parser;
use crate::tree::{Expr, Node, Stage, Storage};

/// テクスチャを引く組み込みの関数の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Form {
    /// 引く型。
    pub(crate) kind: Kind,
    /// 座標を最後の成分で割る。
    pub(crate) projected: bool,
    /// 三つ目の引数で段を指す。
    pub(crate) levelled: bool,
}

impl Form {
    const fn of(kind: Kind) -> Self {
        Self { kind, projected: false, levelled: false }
    }

    const fn projected(self) -> Self {
        Self { projected: true, ..self }
    }

    const fn levelled(self) -> Self {
        Self { levelled: true, ..self }
    }
}

/// テクスチャを引く組み込みの関数 `word` の形。
///
/// # 契約
/// - 後: 他の名前は `None` @test(samplers_are_told_apart)
pub(crate) const fn lookup(word: &[u8]) -> Option<Form> {
    match word {
        b"texture1D" => Some(Form::of(Kind::Sampler1D)),
        b"texture1DProj" => Some(Form::of(Kind::Sampler1D).projected()),
        b"texture1DLod" => Some(Form::of(Kind::Sampler1D).levelled()),
        b"texture1DProjLod" => Some(Form::of(Kind::Sampler1D).projected().levelled()),
        b"texture2D" => Some(Form::of(Kind::Sampler2D)),
        b"texture2DProj" => Some(Form::of(Kind::Sampler2D).projected()),
        b"texture2DLod" => Some(Form::of(Kind::Sampler2D).levelled()),
        b"texture2DProjLod" => Some(Form::of(Kind::Sampler2D).projected().levelled()),
        _ => None,
    }
}

impl Parser {
    /// テクスチャを引く関数の名前の後。
    pub(crate) fn sampled(&mut self, depth: u8, Form { kind, projected, levelled }: Form) -> Result<Expr, Refused> {
        let vertex = self.shader.stage == Stage::Vertex;
        // 画素の段の段を指す形は、拡張が要る。
        if levelled && !vertex && !self.lod {
            return Err(Refused::Invalid);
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
        let level = if levelled {
            self.expect(b",")?;
            let level = self.ternary(depth)?;
            if level.kind != Kind::Float {
                return Err(Refused::Invalid);
            }
            Some(level)
        } else {
            // 頂点の段には微分が無く、段を指さない形は初めの段を引く。
            vertex.then(|| Expr { node: Node::Literal(b"0.0".to_vec()), kind: Kind::Float })
        };
        // 画素の段の三つ目の引数の偏りは読まない。
        self.expect(b")")?;
        let line = kind == Kind::Sampler1D;
        let at = if projected { divided(at, line)? } else { at };
        if at.kind != if line { Kind::Float } else { Kind::Vec2 } {
            return Err(Refused::Invalid);
        }
        // 1 次元のテクスチャは高さ 1 で、縦はいつも中央を引く。
        let at = if line { Expr { node: Node::Build(vec![at, Expr { node: Node::Literal(b"0.5".to_vec()), kind: Kind::Float }]), kind: Kind::Vec2 } } else { at };
        if level.is_none() && !self.shader.implicit.contains(&name) {
            self.shader.implicit.push(name.clone());
        }
        let name = String::from_utf8_lossy(&name).into_owned();
        Ok(Expr { node: Node::Sample(name, Box::new(at), level.map(Box::new)), kind: Kind::Vec4 })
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
