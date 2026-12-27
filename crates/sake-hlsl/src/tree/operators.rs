//! 式の節と演算子。
use super::*;

/// 1つの式に付く演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unary {
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `!`
    Not,
    /// `~`
    Invert,
}

/// 2つの式の間の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Binary {
    /// `*`
    Multiply,
    /// `/`
    Divide,
    /// `%`
    Modulo,
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `<<`
    Left,
    /// `>>`
    Right,
    /// `<`
    Less,
    /// `>`
    More,
    /// `<=`
    AtMost,
    /// `>=`
    AtLeast,
    /// `==`
    Same,
    /// `!=`
    Differ,
    /// `&`
    And,
    /// `^`
    Exclusive,
    /// `|`
    Or,
    /// `&&`
    Both,
    /// `||`
    Either,
}

/// 式の中身。
#[derive(Clone, Debug)]
pub(crate) enum Node {
    /// 書かれた値。
    Literal(Value),
    /// 後ろに型の文字の付かない、書かれた数。相手の型に合わせられる。
    Loose(Value),
    /// 文字列。
    Text,
    /// NULL
    Null,
    /// 変数の番号。
    Variable(usize),
    /// 構造体の要素の番号。
    Member(Box<Expr>, usize),
    /// 添え字。
    Index(Box<Expr>, Box<Expr>),
    /// 物の `.mips`。
    Mips(Box<Expr>),
    /// `.mips` に段を付けたもの。
    Level(Box<Expr>, Box<Expr>),
    /// 並びや行列の要素の選び出し。行列は 行×4+列。
    Pick(Box<Expr>, Vec<u8>),
    /// 1つの式の演算。
    Unary(Unary, Box<Expr>),
    /// `++` か `--`。増やすか、後ろに付くか。
    Step {
        /// 増やす。
        grow: bool,
        /// 後ろに付く。
        after: bool,
        /// 書き換えるもの。
        target: Box<Expr>,
    },
    /// 2つの式の演算。
    Binary(Binary, Box<Expr>, Box<Expr>),
    /// 代入。
    Assign(Box<Expr>, Box<Expr>),
    /// 演算して代入。演算の型を持つ。
    Modify(Binary, Box<Expr>, Box<Expr>, Type),
    /// `? :`
    Choose(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `,`
    Comma(Box<Expr>, Box<Expr>),
    /// 型の変換。
    Convert(Box<Expr>),
    /// 値を並べて作る。
    Build(Vec<Expr>),
    /// 関数の番号と引数。
    Call(usize, Vec<Expr>),
    /// 構造体の値と、その関数の番号と引数。
    Send(Box<Expr>, usize, Vec<Expr>),
    /// 組み込み関数の名前と引数。
    Intrinsic(&'static str, Vec<Expr>),
    /// 物と、メソッドの名前と引数。
    Method(Box<Expr>, &'static str, Vec<Expr>),
}

impl Binary {
    /// 整数だけの演算か。
    ///
    /// # 契約
    /// - 後: 整数だけの演算なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(crate) const fn integral(self) -> bool {
        matches!(self, Self::Left | Self::Right | Self::And | Self::Exclusive | Self::Or)
    }

    /// 比べる演算か。
    ///
    /// # 契約
    /// - 後: 比べる演算なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(crate) const fn compares(self) -> bool {
        matches!(self, Self::Less | Self::More | Self::AtMost | Self::AtLeast | Self::Same | Self::Differ)
    }

    /// ずらす演算か。
    ///
    /// # 契約
    /// - 後: ずらす演算なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(crate) const fn shifts(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// 論理の演算か。
    ///
    /// # 契約
    /// - 後: 論理の演算なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(crate) const fn logical(self) -> bool {
        matches!(self, Self::Both | Self::Either)
    }
}
