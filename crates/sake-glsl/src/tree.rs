//! 型の付いた式と文。

use crate::algebra::Operator;
use crate::kind::Kind;
use crate::records::Spec;

/// シェーダーの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// 頂点。
    Vertex,
    /// 画素。
    Fragment,
}

/// 大域の変数の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Storage {
    /// `uniform`
    Uniform,
    /// `attribute`
    Attribute,
    /// `varying`
    Varying,
    /// 修飾子の無い大域の変数。
    Private,
    /// `const`
    Constant,
}

/// 変数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Variable {
    pub(crate) name: Vec<u8>,
    pub(crate) kind: Kind,
    /// 配列なら要素の数。
    pub(crate) length: Option<u16>,
}

/// 大域の変数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Global {
    pub(crate) storage: Storage,
    pub(crate) variable: Variable,
    /// 修飾子の無い変数と `const` の初めの値 (定数式)。
    pub(crate) value: Option<Expr>,
}

/// 式の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Node {
    /// 書かれた数。
    Literal(Vec<u8>),
    /// HLSL での名前。
    Name(String),
    /// 型の組み立て。
    Build(Vec<Expr>),
    /// HLSL の関数の呼び出し。組み込み関数と、翻訳の足す関数。
    Call(String, Vec<Expr>),
    /// 利用者の関数の呼び出し。引数と、引数ごとの書き込み先かの印。
    Invoke(String, Vec<Expr>, Vec<bool>),
    /// 列の順に並べた値からの行列の組み立て。
    Columns(Vec<Expr>),
    /// 同じ大きさの二つの行列の、成分ごとの積。
    Componentwise(Vec<Expr>),
    /// 成分の取り出し。`xyzw` で書く。
    Pick(Box<Expr>, String),
    /// 一様変数の名前の `sampler2D` を、座標で標本する (`texture2D`)。
    Sample(String, Box<Expr>, Option<Box<Expr>>),
    /// HLSL での名前の配列の要素。
    Element(String, Box<Expr>),
    /// 単項の `-`。
    Negate(Box<Expr>),
    /// 単項の `!`。
    Not(Box<Expr>),
    /// `?:`
    Select(Box<Expr>, Box<Expr>, Box<Expr>),
    /// 二つの値の演算。
    Binary(Operator, Box<Expr>, Box<Expr>),
}

/// 型の付いた式。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Expr {
    pub(crate) node: Node,
    pub(crate) kind: Kind,
}

/// 引数の渡し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Passing {
    /// `in`
    In,
    /// `out`
    Out,
    /// `inout`
    Inout,
}

/// 関数の引数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Parameter {
    pub(crate) passing: Passing,
    pub(crate) variable: Variable,
}

/// 利用者の関数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Function {
    pub(crate) name: Vec<u8>,
    pub(crate) params: Vec<Parameter>,
    /// 答えの型。`void` と構造体は無し。
    pub(crate) result: Option<Kind>,
    /// 宣言の引数の型。`params` は構造体の引数を欄ごとに分け、後ろに構造体の答えの欄を持つ。
    pub(crate) signature: Vec<Spec>,
    /// 構造体の答えの型。
    pub(crate) record: Option<usize>,
    /// 中身。原型だけなら無い。
    pub(crate) body: Option<Vec<Statement>>,
    /// 中身の呼ぶ関数の番号。
    pub(crate) calls: Vec<usize>,
}

/// 代入の左辺。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    /// HLSL での名前。
    pub(crate) name: String,
    /// 名前の型。配列なら要素の型。
    pub(crate) kind: Kind,
    /// 配列なら要素の番号。
    pub(crate) element: Option<Box<Expr>>,
    /// 書く成分。`xyzw` で書き、空なら全て。
    pub(crate) picked: String,
}

impl Place {
    /// 名前の全体。
    pub(crate) const fn whole(name: String, kind: Kind) -> Self {
        Place { name, kind, element: None, picked: String::new() }
    }

    /// 左辺の今の値を読む式。型は `kind`。
    pub(crate) fn read(&self, kind: Kind) -> Expr {
        let node = match &self.element {
            Some(index) => Node::Element(self.name.clone(), index.clone()),
            None => Node::Name(self.name.clone()),
        };
        let whole = Expr { node, kind: self.kind };
        if self.picked.is_empty() { whole } else { Expr { node: Node::Pick(Box::new(whole), self.picked.clone()), kind } }
    }
}

/// 文。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Statement {
    /// HLSL での名前の変数の宣言。値を書かなければ 0 にする (言語では不定)。
    Declare(String, Kind, Option<Expr>),
    /// HLSL での名前の配列の宣言。全ての要素を 0 にする (言語では不定)。
    Array(String, Kind, u16),
    /// 代入。
    Assign(Place, Expr),
    /// `return`
    Return(Option<Expr>),
    /// 答えを使わない、利用者の関数の呼び出し。引数、書き込み先かの印、使わない答えの型。
    Invoke(String, Vec<Expr>, Vec<bool>, Option<Kind>),
    /// `{ }`
    Block(Vec<Statement>),
    /// `if` と `else`。
    If(Expr, Vec<Statement>, Vec<Statement>),
    /// `discard`
    Discard,
    /// 終わりの無い繰り返し。`for` も `while` も `do` もこの形にして、中で条件を調べて出る。
    Loop(Vec<Statement>),
    /// `break`
    Break,
    /// `continue`
    Continue,
}

/// 読み終えたシェーダー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shader {
    pub(crate) stage: Stage,
    pub(crate) globals: Vec<Global>,
    pub(crate) functions: Vec<Function>,
    /// `main` の中身。
    pub(crate) body: Vec<Statement>,
    /// `main` の呼ぶ関数の番号。
    pub(crate) calls: Vec<usize>,
    /// テクスチャの行列の配列 [`crate::TEXTURE_MATRIX`] を読む。
    pub(crate) textured: bool,
    /// 固定の行列 ([`crate::MATRICES`]) のうち使うもの。
    pub(crate) matrices: [bool; 4],
    /// `gl_TexCoord` の要素の数。使わなければ 0。
    pub(crate) coords: u8,
    /// 段の間の色 (頂点の `gl_FrontColor` か画素の `gl_Color`) を使う。
    pub(crate) fronted: bool,
    /// 頂点の段で裏の色 `gl_BackColor` を使う。
    pub(crate) backed: bool,
    /// 使う `gl_MultiTexCoord0` から `gl_MultiTexCoord7`。
    pub(crate) multi: [bool; 8],
    /// 画素の段が `gl_FragCoord` を読むか。
    pub(crate) located: bool,
    /// 画素の段が `gl_FrontFacing` を読むか。
    pub(crate) sided: bool,
    /// 画面の差 (`dFdx`・`dFdy`・`fwidth`) を読むか。
    pub(crate) sloped: bool,
    /// 画素の段が段を選ばず引く (`texture2D` など) 標本の変数の名前。
    pub(crate) implicit: Vec<Vec<u8>>,
    /// 画素の段が `gl_FragColor` と `gl_FragData` のどちらを使うか。
    pub(crate) outputs: [bool; 2],
    /// 固定の機能の色 `gl_Color` を使う。
    pub(crate) colored: bool,
    /// 頂点の段が `gl_Normal` を読むか。
    pub(crate) normal: bool,
    /// 固定の位置 `gl_Vertex` を使う。
    pub(crate) positioned: bool,
    /// 読んでいる `attribute` の名前。宣言だけの属性は、リンクで場所を持たない。
    pub(crate) reads: Vec<Vec<u8>>,
}
