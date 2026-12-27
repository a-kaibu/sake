//! 型の付いた式と文。

use crate::kind::{Kind, Operator};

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
}

/// 変数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Variable {
    pub(crate) name: Vec<u8>,
    pub(crate) kind: Kind,
}

/// 大域の変数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Global {
    pub(crate) storage: Storage,
    pub(crate) variable: Variable,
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
    /// 列の順に並べた値からの行列の組み立て。
    Columns(Vec<Expr>),
    /// 対角がその値で、他が 0 の、一辺がその長さの行列。
    Diagonal(Box<Expr>, u8),
    /// 行列の、大きさを変えた写し。外の所は単位行列。
    Resized {
        value: Box<Expr>,
        /// 写す元の一辺の長さ。
        from: u8,
        /// 写した先の一辺の長さ。
        to: u8,
    },
    /// HLSL の組み込み関数の呼び出し。
    Call(&'static str, Vec<Expr>),
    /// 同じ大きさの二つの行列の、成分ごとの積。
    Componentwise(Vec<Expr>),
    /// 成分の取り出し。`xyzw` で書く。
    Pick(Box<Expr>, String),
    /// 単項の `-`。
    Negate(Box<Expr>),
    /// 二つの値の演算。
    Binary(Operator, Box<Expr>, Box<Expr>),
}

/// 型の付いた式。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Expr {
    pub(crate) node: Node,
    pub(crate) kind: Kind,
}

/// 文。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Statement {
    /// 変数の宣言。
    Declare(Variable, Expr),
    /// 代入。左辺は HLSL での書き方。
    Assign(String, Expr),
}

/// 読み終えたシェーダー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shader {
    pub(crate) stage: Stage,
    pub(crate) globals: Vec<Global>,
    pub(crate) body: Vec<Statement>,
    /// 固定の機能の行列 `gl_ModelViewProjectionMatrix` を使う。
    pub(crate) transformed: bool,
    /// 固定の機能の色 `gl_Color` を使う。
    pub(crate) colored: bool,
}
