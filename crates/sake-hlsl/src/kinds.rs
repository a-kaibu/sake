//! 高水準シェーダー言語の型と、誤りの文に出るその書き方。

pub(super) use crate::class::Class;
use core::fmt::{self, Display, Formatter};
use std::rc::Rc;

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::Place;

/// 数の元の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scalar {
    /// bool
    Bool,
    /// int
    Int,
    /// uint
    Uint,
    /// half
    Half,
    /// float
    Float,
    /// double
    Double,
    /// min16float
    Min16Float,
    /// min10float
    Min10Float,
    /// min16int
    Min16Int,
    /// min12int
    Min12Int,
    /// min16uint
    Min16Uint,
}

/// 数の並び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// 1つの数。
    One,
    /// 並び。
    Vector(u8),
    /// 行の数と列の数。
    Matrix(u8, u8),
}

/// 数の読み方の指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Norm {
    /// 指定なし。
    Plain,
    /// snorm
    Signed,
    /// unorm
    Unsigned,
}

/// 行列の置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Major {
    /// 指定なし。
    Free,
    /// row_major
    Row,
    /// column_major
    Column,
}

/// 数の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Number {
    /// 元の型。
    pub(super) scalar: Scalar,
    /// 並び方。
    pub(super) shape: Shape,
    /// 読み方。
    pub(super) norm: Norm,
    /// 置き方。
    pub(super) major: Major,
}

/// 物の型。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Object {
    /// 種類。
    pub(super) class: Class,
    /// 要素の型。
    pub(super) element: Option<Type>,
    /// 要素の数 (InputPatch・OutputPatch) か、標本の数 (Texture2DMS)。
    pub(super) count: Option<u32>,
}

/// 書かれた意味の名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Semantic {
    /// 名前。番号も付いたまま。
    pub(super) name: Vec<u8>,
    /// 番号を除いた名前。
    pub(super) stem: Vec<u8>,
    /// 名前の終わりの番号。無ければ 0。
    pub(super) number: u32,
    /// `:` から名前の終わりまでの位置。
    pub(super) place: Place,
}

impl Semantic {
    /// 位置 `place` に書かれた名前 `name` を、名前と番号に分ける。
    ///
    /// # 契約
    /// - 拒む: 番号が 32 ビットに収まらなければ `None`
    /// - 後: 終わりの数字が番号で、数字が無ければ 0 @test(sake::guests d3dcompile::the_default_host_matches_windows) @test(sake-hlsl::numbers a_number_beyond_32_bits_is_refused)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Vec<u8>, Place) -> Option<Self>)]
    pub(super) fn read(name: Vec<u8>, place: Place) -> Option<Self> {
        let mut stem = name.as_slice();
        while let Some((last, rest)) = stem.split_last()
            && last.is_ascii_digit()
        {
            stem = rest;
        }
        let written = name.get(stem.len()..)?;
        let number = if written.is_empty() { 0 } else { core::str::from_utf8(written).ok()?.parse().ok()? };
        Some(Self { stem: stem.to_vec(), number, name, place })
    }
}

/// 構造体の要素。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Member {
    /// 名前。
    pub(super) name: Vec<u8>,
    /// 型。
    pub(super) kind: Type,
    /// 意味の名前。
    pub(super) semantic: Option<Semantic>,
    /// 補間の指定。
    pub(super) usage: crate::usage::Usage,
}

/// 構造体の型。
#[derive(Debug)]
pub(super) struct Struct {
    /// 名前。無ければ空。
    pub(super) name: Vec<u8>,
    /// 継いだ構造体。
    pub(super) bases: Vec<Rc<Struct>>,
    /// 宣言の番号。同じ番号なら同じ宣言。
    pub(super) number: usize,
    /// 中身。`{` の中では、まだ何も持たない。
    pub(super) body: Body,
    /// 書き方の頭の語。
    pub(super) word: &'static str,
}

/// 構造体の波括弧の中。
#[derive(Debug, Default)]
pub(super) struct Body {
    /// 要素。継いだものを先に置く。
    pub(super) members: Vec<Member>,
    /// `static` の変数の名前と番号。
    pub(super) statics: Vec<(Vec<u8>, usize)>,
    /// 関数の名前と番号。
    pub(super) functions: Vec<(Vec<u8>, usize)>,
}

impl Body {
    /// 名前 `name` の関数の番号。
    ///
    /// # 契約
    /// - 後: 書かれた順の番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Vec<usize>)]
    pub(super) fn named(&self, name: &[u8]) -> Vec<usize> {
        let mut all = Vec::new();
        for (own, number) in &self.functions {
            if own == name {
                all.push(*number);
            }
        }
        all
    }
}

impl Struct {
    /// 要素。閉じるまでは空。
    ///
    /// # 契約
    /// - 後: 要素。閉じるまでは空 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> &[Member])]
    pub(super) fn members(&self) -> &[Member] {
        &self.body.members
    }

    /// `static` の変数。
    ///
    /// # 契約
    /// - 後: `static` の変数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> &[(Vec<u8>, usize)])]
    pub(super) fn statics(&self) -> &[(Vec<u8>, usize)] {
        &self.body.statics
    }

    /// 関数。
    ///
    /// # 契約
    /// - 後: 構造体の本体に書かれた順の、関数の名前と番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> &[(Vec<u8>, usize)])]
    pub(super) fn functions(&self) -> &[(Vec<u8>, usize)] {
        &self.body.functions
    }
}

/// 型の中身。
#[derive(Clone, Debug)]
pub(super) enum Kind {
    /// void
    Void,
    /// NULL
    Null,
    /// string
    Text,
    /// 数。
    Number(Number),
    /// 物。
    Object(Rc<Object>),
    /// 構造体。
    Struct(Rc<Struct>),
    /// 並び。長さ 0 は書かれなかった長さ。
    Array(Rc<Type>, u32),
}

/// 型の名付け方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Label {
    /// 型そのものの名前。
    Own,
    /// `vector<>` か `matrix<>`。
    Generic,
    /// typedef の名前。
    Alias(Rc<[u8]>),
}

/// 式や変数の型。
#[derive(Clone, Debug)]
pub(super) struct Type {
    /// 書き換えられない。
    pub(super) constant: bool,
    /// 呼び出し側の決める値から来た。
    pub(super) uniform: bool,
    /// 名付け方。
    pub(super) label: Label,
    /// 中身。
    pub(super) kind: Kind,
}

impl Scalar {
    /// 言語での名前。
    ///
    /// # 契約
    /// - 後: 言語での名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> &str)]
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int => "int",
            Self::Uint => "uint",
            Self::Half => "half",
            Self::Float => "float",
            Self::Double => "double",
            Self::Min16Float => "min16float",
            Self::Min10Float => "min10float",
            Self::Min16Int => "min16int",
            Self::Min12Int => "min12int",
            Self::Min16Uint => "min16uint",
        }
    }

    /// 小数を持てるか。
    ///
    /// # 契約
    /// - 後: 小数を持てるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn floating(self) -> bool {
        matches!(self, Self::Half | Self::Float | Self::Double | Self::Min16Float | Self::Min10Float)
    }

    /// 符号の無い整数か。
    ///
    /// # 契約
    /// - 後: 符号の無い整数なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn unsigned(self) -> bool {
        matches!(self, Self::Uint | Self::Min16Uint)
    }
}

impl Shape {
    /// 数の個数。
    ///
    /// # 契約
    /// - 後: 数の個数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> u8)]
    pub(super) const fn size(self) -> u8 {
        match self {
            Self::One => 1,
            Self::Vector(count) => count,
            Self::Matrix(rows, columns) => rows.saturating_mul(columns),
        }
    }

    /// 1行か1列の行列を並びとみなした形。
    ///
    /// # 契約
    /// - 後: 1行か1列の行列を並びとみなした形 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(super) const fn flat(self) -> Self {
        match self {
            Self::Matrix(1, count) => Self::Vector(count),
            Self::One | Self::Vector(_) | Self::Matrix(..) => self,
        }
    }
}

impl Number {
    /// 指定の無い数の型。
    ///
    /// # 契約
    /// - 後: 指定の無い数の型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Scalar, Shape) -> Self)]
    pub(super) const fn new(scalar: Scalar, shape: Shape) -> Self {
        Self { scalar, shape, norm: Norm::Plain, major: Major::Free }
    }
}

impl PartialEq for Struct {
    /// 同じ構造体か (名前ではなく、同じ宣言か)。
    ///
    /// # 契約
    /// - 後: 同じ構造体か (名前ではなく、同じ宣言か) @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &Self) -> bool)]
    fn eq(&self, other: &Self) -> bool {
        self.number == other.number
    }
}

impl PartialEq for Kind {
    /// 同じ形の型か。
    ///
    /// # 契約
    /// - 後: 同じ形の型なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &Self) -> bool)]
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Void, Self::Void) | (Self::Null, Self::Null) | (Self::Text, Self::Text) => true,
            (Self::Number(left), Self::Number(right)) => left == right,
            (Self::Object(left), Self::Object(right)) => left == right,
            (Self::Struct(left), Self::Struct(right)) => left == right,
            (Self::Array(left, count), Self::Array(right, other)) => count == other && left.kind == right.kind,
            (Self::Void | Self::Null | Self::Text | Self::Number(_) | Self::Object(_) | Self::Struct(_) | Self::Array(..), _) => false,
        }
    }
}

impl PartialEq for Type {
    /// 指定と名前を除いて同じ型か。
    ///
    /// # 契約
    /// - 後: 指定と名前を除いて同じ型なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &Self) -> bool)]
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

impl From<Kind> for Type {
    /// 指定と名前の無い、形 `kind` の型。
    ///
    /// # 契約
    /// - 後: 指定と名前の無い、形 `kind` の型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Kind) -> Self)]
    fn from(kind: Kind) -> Self {
        Self { constant: false, uniform: false, label: Label::Own, kind }
    }
}

impl Type {
    /// 数の型。
    ///
    /// # 契約
    /// - 後: 指定と名前の無い、`scalar` を `shape` の形に並べた型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Scalar, Shape) -> Self)]
    pub(super) fn number(scalar: Scalar, shape: Shape) -> Self {
        Kind::Number(Number::new(scalar, shape)).into()
    }

    /// 書き換えられない型にする。
    ///
    /// # 契約
    /// - 後: 書き換えられない型にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(super) const fn constant(mut self) -> Self {
        self.constant = true;
        self
    }

    /// 数ならその型。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 数ならその型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> Option<Number>)]
    pub(super) const fn as_number(&self) -> Option<Number> {
        match self.kind {
            Kind::Number(number) => Some(number),
            Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) | Kind::Struct(_) | Kind::Array(..) => None,
        }
    }

    /// 物ならその型。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 物ならその型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> Option<&Rc<Object>>)]
    pub(super) const fn as_object(&self) -> Option<&Rc<Object>> {
        match &self.kind {
            Kind::Object(object) => Some(object),
            Kind::Void | Kind::Null | Kind::Text | Kind::Number(_) | Kind::Struct(_) | Kind::Array(..) => None,
        }
    }

    /// 構造体ならその型。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 構造体ならその型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> Option<&Rc<Struct>>)]
    pub(super) const fn as_struct(&self) -> Option<&Rc<Struct>> {
        match &self.kind {
            Kind::Struct(shape) => Some(shape),
            Kind::Void | Kind::Null | Kind::Text | Kind::Number(_) | Kind::Object(_) | Kind::Array(..) => None,
        }
    }

    /// 並びなら要素の型と長さ。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 並びなら要素の型と長さ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> Option<(&Rc<Self>, u32)>)]
    pub(super) const fn as_array(&self) -> Option<(&Rc<Self>, u32)> {
        match &self.kind {
            Kind::Array(element, count) => Some((element, *count)),
            Kind::Void | Kind::Null | Kind::Text | Kind::Number(_) | Kind::Object(_) | Kind::Struct(_) => None,
        }
    }

    /// 中身を読む前の構造体 `own` を指す所を、中身を読んだものに替える。
    ///
    /// # 契約
    /// - 後: 型とその要素の中の、同じ宣言の構造体が `own` になる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Rc<Struct>) -> ())]
    pub(super) fn complete(&mut self, own: &Rc<Struct>) {
        match &mut self.kind {
            Kind::Struct(shape) if shape == own => *shape = Rc::clone(own),
            Kind::Array(element, _) => Rc::make_mut(element).complete(own),
            Kind::Object(object) => {
                let mut inner = object.element.clone();
                if let Some(element) = inner.as_mut() {
                    element.complete(own);
                }
                Rc::make_mut(object).element = inner;
            }
            Kind::Void | Kind::Null | Kind::Text | Kind::Number(_) | Kind::Struct(_) => {}
        }
    }

    /// 並びの一番内側の型。
    ///
    /// # 契約
    /// - 後: 並びの一番内側の型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> &Self)]
    pub(super) fn innermost(&self) -> &Self {
        self.as_array().map(|(element, _)| element.innermost()).absent(Absent::NotFound, self)
    }
}

impl Display for Number {
    /// 言語での書き方。
    ///
    /// # 契約
    /// - 拒む: 読めない形なら `Err`
    /// - 後: 言語での書き方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: out
    /// - 失敗: 変えうる out — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &mut Formatter) -> fmt::Result)]
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        out.write_str(match self.major {
            Major::Free => "",
            Major::Row => "row_major ",
            Major::Column => "column_major ",
        })?;
        out.write_str(match self.norm {
            Norm::Plain => "",
            Norm::Signed => "snorm ",
            Norm::Unsigned => "unorm ",
        })?;
        out.write_str(self.scalar.name())?;
        match self.shape.flat() {
            Shape::One => Ok(()),
            Shape::Vector(count) => write!(out, "{count}"),
            Shape::Matrix(rows, columns) => write!(out, "{rows}x{columns}"),
        }
    }
}

impl Object {
    /// 要素の型を持たない物の型。
    ///
    /// # 契約
    /// - 後: 要素の型を持たない物の型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Class) -> Type)]
    pub(super) fn plain(class: Class) -> Type {
        Kind::Object(Rc::new(Self { class, element: None, count: None })).into()
    }
}

impl Display for Object {
    /// 言語での書き方。
    ///
    /// # 契約
    /// - 拒む: 読めない形なら `Err`
    /// - 後: 言語での書き方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: out
    /// - 失敗: 変えうる out — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &mut Formatter) -> fmt::Result)]
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        out.write_str(self.class.name())?;
        let Some(element) = &self.element else { return Ok(()) };
        match self.count.filter(|_| matches!(self.class, Class::InputPatch | Class::OutputPatch)) {
            Some(count) => write!(out, "<{element},{count}>"),
            None => write!(out, "<{element}>"),
        }
    }
}

impl Display for Type {
    /// 誤りの文での書き方。
    ///
    /// # 契約
    /// - 拒む: 読めない形なら `Err`
    /// - 後: 誤りの文での書き方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: out
    /// - 失敗: 変えうる out — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &mut Formatter) -> fmt::Result)]
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        for prefix in [(self.constant, "const "), (self.uniform, "const "), (matches!(self.label, Label::Alias(_)), "typedef ")] {
            if prefix.0 {
                out.write_str(prefix.1)?;
            }
        }
        match &self.kind {
            Kind::Void => out.write_str("void"),
            Kind::Null => out.write_str("null"),
            Kind::Text => out.write_str("string"),
            Kind::Number(number) => number.fmt(out),
            Kind::Object(object) => object.fmt(out),
            Kind::Struct(shape) => {
                let name = String::from_utf8_lossy(&shape.name);
                let mark = if shape.word == "interface" { "*" } else { "" };
                let name = if name.is_empty() { "<unnamed>".into() } else { name };
                write!(out, "{} {name}{mark}", shape.word)
            }
            Kind::Array(..) => {
                self.innermost().bare(out)?;
                let mut own = self;
                while let Some((element, count)) = own.as_array() {
                    write!(out, "[{count}]")?;
                    own = element;
                }
                Ok(())
            }
        }
    }
}

impl Type {
    /// 書き換えの印を除いて書く。
    ///
    /// # 契約
    /// - 拒む: 読めない形なら `Err`
    /// - 後: 書き換えの印を除いて書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: out
    /// - 失敗: 変えうる out — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &mut Formatter) -> fmt::Result)]
    fn bare(&self, out: &mut Formatter<'_>) -> fmt::Result {
        let own = Self { constant: false, uniform: false, label: self.label.clone(), kind: self.kind.clone() };
        own.fmt(out)
    }
}
