//! 型の付いた式と文。

use core::fmt::{self, Display, Formatter};
use std::rc::Rc;

use sake_shader::preprocess::Place;
use crate::kinds::{Semantic, Type};
use crate::usage::Usage;

/// 数の値。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Value {
    /// bool
    Bool(bool),
    /// 符号のある整数。
    Int(i32),
    /// 符号の無い整数。
    Uint(u32),
    /// 小数。
    Real(f64),
}

/// 1つの式に付く演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unary {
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
pub(super) enum Binary {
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
pub(super) enum Node {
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

/// 型の付いた式。
#[derive(Clone, Debug)]
pub(super) struct Expr {
    /// 中身。
    pub(super) node: Node,
    /// 型。
    pub(super) kind: Type,
    /// 位置。
    pub(super) place: Place,
}

/// 初めの値。
#[derive(Clone, Debug)]
pub(super) enum Initial {
    /// 式。
    One(Expr),
    /// 波括弧の中の式。変数の型の数に合わせて平らにしてある。
    List(Vec<Expr>),
    /// 状態の並び。
    States,
}

/// 書かれた置き場所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Register {
    /// 種類の文字。
    pub(super) letter: u8,
    /// 書かれたままの文字。
    pub(super) written: u8,
    /// 番号。
    pub(super) number: u32,
    /// `[ ]` を足す前の番号。
    pub(super) base: u32,
    /// 定数のレジスタを番号まで決めているか。
    pub(super) exact: bool,
    /// 空間。
    pub(super) space: u32,
    /// 書かれた対象の名前。
    pub(super) profile: Option<Vec<u8>>,
    /// 名前の位置。
    pub(super) place: Place,
    /// 対象の名前からの範囲。
    pub(super) whole: Place,
}

impl Display for Register {
    /// 置き場所の、誤りの文での書き方。
    ///
    /// # 契約
    /// - 拒む: 読めない形なら `Err`
    /// - 後: 置き場所の、誤りの文での書き方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: out
    /// - 失敗: 変えうる out — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &mut Formatter) -> fmt::Result)]
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        write!(out, "{}{}", char::from(self.written), self.number)
    }
}

/// 変数の置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Home {
    /// 大域。`cbuffer` の中なら、その番号。
    Global(Option<usize>),
    /// 関数の中。
    Local,
    /// 引数。
    Parameter,
    /// 構造体の関数の `this`。
    This,
}

/// 変数。
#[derive(Clone, Debug)]
pub(super) struct Variable {
    /// 名前。
    pub(super) name: Vec<u8>,
    /// 型。
    pub(super) kind: Type,
    /// 指定。
    pub(super) usage: Usage,
    /// 置き場。
    pub(super) home: Home,
    /// 初めの値。
    pub(super) initial: Option<Rc<Initial>>,
    /// 意味の名前。
    pub(super) semantic: Option<Semantic>,
    /// 書かれた置き場所。
    pub(super) register: Option<Register>,
    /// `packoffset` の、4バイトの数で数えた位置。
    pub(super) offset: Option<u32>,
    /// 位置。
    pub(super) place: Place,
}

/// 属性。
#[derive(Clone, Debug)]
pub(super) struct Attribute {
    /// 名前。
    pub(super) name: Vec<u8>,
    /// 引数。
    pub(super) arguments: Vec<Expr>,
    /// 位置。
    pub(super) place: Place,
}

/// 文。
#[derive(Clone, Debug)]
pub(super) struct Statement {
    /// 中身。
    pub(super) action: Action,
    /// 属性。
    pub(super) attributes: Vec<Attribute>,
    /// 位置。
    pub(super) place: Place,
    /// 頭の位置。条件を持つ文なら `)` まで、持たなければ全部。
    pub(super) head: Place,
}

/// `case` か `default` と、その後ろの文。
#[derive(Clone, Debug)]
pub(super) struct Group {
    /// 値。`default` なら無い。
    pub(super) labels: Vec<(Option<Expr>, Place)>,
    /// 最後の字句の位置。
    pub(super) last: Place,
    /// 文。
    pub(super) body: Vec<Statement>,
}

/// 文の中身。
#[derive(Clone, Debug)]
pub(super) enum Action {
    /// 何もしない。
    Empty,
    /// 式。
    Express(Expr),
    /// 変数の宣言。
    Declare(Vec<usize>),
    /// `{ }`
    Block(Vec<Statement>),
    /// `if`
    If(Expr, Box<Statement>, Option<Box<Statement>>),
    /// `for`
    For(Box<Statement>, Option<Expr>, Option<Expr>, Box<Statement>),
    /// `while`
    While(Expr, Box<Statement>),
    /// `do while`
    Do(Box<Statement>, Expr),
    /// `switch`
    Switch(Expr, Vec<Group>),
    /// `return`
    Return(Option<Expr>),
    /// `break`
    Break,
    /// `continue`
    Continue,
    /// `discard`
    Discard,
}

/// 関数。
#[derive(Clone, Debug)]
pub(super) struct Function {
    /// 名前。
    pub(super) name: Vec<u8>,
    /// 答えの型。
    pub(super) result: Type,
    /// 引数の変数の番号。
    pub(super) parameters: Vec<usize>,
    /// 名前の終わりから、引数の並びと意味の名前の終わりまでの位置。
    pub(super) closing: Place,
    /// 答えの意味の名前。
    pub(super) semantic: Option<Semantic>,
    /// 中身。宣言だけなら無い。
    pub(super) body: Option<Rc<Vec<Statement>>>,
    /// 属性。
    pub(super) attributes: Vec<Attribute>,
    /// 中身が書かれているか。
    pub(super) bodied: bool,
    /// 名前の位置。
    pub(super) place: Place,
    /// 構造体の関数なら、その構造体。
    pub(super) owner: Option<Rc<crate::kinds::Struct>>,
    /// 構造体の `static` の関数か。
    pub(super) fixed: bool,
    /// 答えに `precise` が付くか。
    pub(super) precise: bool,
    /// `this` の変数の番号。
    pub(super) this: Option<usize>,
}

/// `cbuffer` か `tbuffer`。
#[derive(Clone, Debug)]
pub(super) struct Block {
    /// 名前。
    pub(super) name: Vec<u8>,
    /// `tbuffer` か。
    pub(super) texture: bool,
    /// 書かれた置き場所。
    pub(super) register: Option<Register>,
    /// 中の変数の番号。
    pub(super) variables: Vec<usize>,
}

/// 翻訳の途中のプログラム。
#[derive(Clone, Debug, Default)]
pub struct Program {
    /// 変数。
    pub(super) variables: Vec<Variable>,
    /// 関数。
    pub(super) functions: Vec<Function>,
    /// `cbuffer` と `tbuffer`。
    pub(super) blocks: Vec<Block>,
    /// 2つ以上の番号を書かれた物の、位置と番号の並び。
    pub(super) doubled: Vec<(Place, String)>,
}

impl Expr {
    /// 相手の型に合わせられる、書かれた数か。
    ///
    /// # 契約
    /// - 後: 相手の型に合わせられる、書かれた数なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) fn loose(&self) -> bool {
        match &self.node {
            Node::Loose(_) => true,
            Node::Unary(Unary::Plus | Unary::Minus, inner) => inner.loose(),
            Node::Literal(_) | Node::Text | Node::Null | Node::Variable(_) | Node::Member(..) | Node::Index(..) | Node::Mips(_) | Node::Level(..) | Node::Pick(..) | Node::Unary(..) | Node::Step { .. } | Node::Binary(..) | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Convert(_) | Node::Build(_) | Node::Call(..) | Node::Send(..) | Node::Intrinsic(..) | Node::Method(..) => false,
        }
    }

    /// 書かれた値だけの式か。
    ///
    /// # 契約
    /// - 後: 書かれた値だけの式なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) fn written(&self) -> bool {
        match &self.node {
            Node::Literal(_) | Node::Loose(_) => true,
            Node::Unary(_, inner) | Node::Convert(inner) => inner.written(),
            Node::Binary(_, left, right) => left.written() && right.written(),
            Node::Build(all) => all.iter().all(Self::written),
            Node::Text | Node::Null | Node::Variable(_) | Node::Member(..) | Node::Index(..) | Node::Mips(_) | Node::Level(..) | Node::Pick(..) | Node::Step { .. } | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Call(..) | Node::Send(..) | Node::Intrinsic(..) | Node::Method(..) => false,
        }
    }
}

impl Binary {
    /// 整数だけの演算か。
    ///
    /// # 契約
    /// - 後: 整数だけの演算なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn integral(self) -> bool {
        matches!(self, Self::Left | Self::Right | Self::And | Self::Exclusive | Self::Or)
    }

    /// 比べる演算か。
    ///
    /// # 契約
    /// - 後: 比べる演算なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn compares(self) -> bool {
        matches!(self, Self::Less | Self::More | Self::AtMost | Self::AtLeast | Self::Same | Self::Differ)
    }

    /// ずらす演算か。
    ///
    /// # 契約
    /// - 後: ずらす演算なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn shifts(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// 論理の演算か。
    ///
    /// # 契約
    /// - 後: 論理の演算なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn logical(self) -> bool {
        matches!(self, Self::Both | Self::Either)
    }
}
